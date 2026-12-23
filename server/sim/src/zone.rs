mod commands;
mod entities;
mod reload;
mod snapshot;
mod spawn;

use crate::Content;
use crate::actions::place_bag;
use crate::craft::NodeComp;
use crate::fight::{self, Fighter, MonsterComp};
use crate::gear::Gear;
use crate::growth::Growth;
use crate::player::PlayerData;
use crate::replay::{ReplayLog, TickRecord, ZoneState};
use crate::scratch::Scratch;
use crate::shop::{ShopComp, ShopOpen};
use crate::social::Social;
use crate::types::{CharacterSheet, Command, DialogueOut, EntityState, Refusal, TickInput, TickOutput};
use crate::{interest, movement};
use base::{
    DialogueId, EntityId, Fnv64, IdBlock, NpcId, PlayerId, RegionId, Rng64, TextId, Tick, TilePos, ZoneId,
};
use defs::{MonsterSpawn, RegionDef};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::sync::Arc;
use world::{MapError, SpatialGrid, Tile, TileMap};

/// Ticks per walked tile; a step along the screen's horizontal takes
/// `base::WIDE_STEP_TICKS` instead (`Direction::step_ticks`).
pub const STEP_TICKS: u64 = base::STEP_TICKS;
/// Farthest `Move` destination, in tiles (same as `protocol::MAX_MOVE_DISTANCE`).
pub const MAX_MOVE_DISTANCE: u32 = 32;
/// A* gives up after this many expanded nodes.
pub const PATH_MAX_NODES: u32 = 4096;
/// A walker waits this long for an occupied tile before giving up (2 s).
pub const BLOCKED_GIVE_UP_TICKS: u32 = 40;
/// How close a player must be to talk to an NPC, in tiles.
pub const TALK_RADIUS: u32 = 2;
/// How far from the spawn to look for a free tile when it is crowded.
const SPAWN_SEARCH_RADIUS: i32 = 8;

// Components.

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Body {
    pub id: EntityId,
    pub pos: TilePos,
    pub facing: base::Direction,
    /// Last tick this entity changed tile (interest sends it as `moved`).
    pub moved_tick: u64,
    /// Last tick its HP or look changed (interest sends it as `updated`).
    pub status_tick: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Walk {
    pub steps: VecDeque<TilePos>,
    /// Earliest tick of the next step. Re-sending `Move` does not reset it.
    pub ready: u64,
    /// Ticks spent waiting for an occupied tile to clear.
    pub blocked: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PlayerComp {
    pub player: PlayerId,
    /// Name and look; coins, backpack, quests and affinity live in `data`
    /// while in the zone and are written back on the way out.
    pub sheet: crate::CharacterSheet,
    pub data: PlayerData,
    /// Entities this player knows about, sorted.
    pub known: Vec<EntityId>,
    /// The backpack changed: send `Inventory` at the end of the tick.
    pub dirty_bag: bool,
    /// Quests or anything they count changed: send `QuestLog`.
    pub dirty_quests: bool,
    /// Level, attributes, class, proficiencies, techniques, titles, counters.
    pub growth: Growth,
    /// Level, HP, points or equipment changed: send `Stats`.
    pub dirty_stats: bool,
    /// Set by death, saved with the sheet.
    pub locked_until: u64,
    /// Phase 5: tick at which each used consumable may be used again,
    /// sorted (not saved: cooldowns are short).
    pub item_ready: Vec<(base::ItemId, u64)>,
    /// Phase 7: the list of NPCs with a shop still has to be sent (on
    /// entering and after a reload).
    pub dirty_shops: bool,
    /// Phase 9: first tick the player may emote again.
    pub emote_ready: u64,
    /// In someone else's home (arrived as their visitor): tends nothing.
    #[serde(default)]
    pub guest: bool,
}

/// A content NPC placed in the zone by `npcs.ron`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct NpcComp {
    pub npc: NpcId,
    /// `npc.<id>.name`, translated by the client.
    pub name: TextId,
    pub dialogue: Option<DialogueId>,
}

/// The dialogue a player currently has open.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DialogueComp {
    pub npc: EntityId,
    pub dialogue: DialogueId,
    pub node: u16,
    /// Positions in the node of the options shown, in order: `ChooseOption`
    /// picks among these.
    pub shown: Vec<u16>,
}

#[derive(Debug)]
pub enum ZoneError {
    UnknownZone(ZoneId),
    Map(MapError),
    /// New content without an item, quest or NPC the running one has:
    /// removing needs a migration and a restart.
    Removed(String),
}

impl fmt::Display for ZoneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownZone(id) => write!(f, "zone {} not in the catalog", id.get()),
            Self::Map(e) => write!(f, "zone map: {e}"),
            Self::Removed(what) => write!(f, "new content removes {what}: restart to apply"),
        }
    }
}

impl std::error::Error for ZoneError {}

/// One zone. `Send`: the binary runs each zone as a task in its pool.
pub struct Zone {
    pub(crate) world: hecs::World,
    pub(crate) map: TileMap,
    pub(crate) grid: SpatialGrid,
    pub(crate) view_radius: u16,
    /// Overload level of the tick being run (an input, recorded for replays).
    pub(crate) load: crate::types::LoadLevel,
    /// Definitions; replaced only by `reload`.
    pub(crate) content: Arc<Content>,
    zone_id: ZoneId,
    spawn: TilePos,
    spawn_radius: u16,
    pub(crate) seed: u64,
    pub(crate) tick: Tick,
    pub(crate) next_id: u32,
    pub(crate) by_id: BTreeMap<EntityId, hecs::Entity>,
    pub(crate) by_player: BTreeMap<PlayerId, hecs::Entity>,
    /// `Command::Taken` for players not in the zone yet: applied when they
    /// enter or arrive, before their titles are checked.
    pub(crate) early_taken: BTreeMap<PlayerId, Vec<String>>,
    /// Unique items that exist somewhere on the server (`Command::TakenItems`
    /// plus those made here since): never made again.
    pub(crate) taken_items: std::collections::BTreeSet<base::ItemId>,
    /// Server goals reached (`Command::GoalsDone`).
    pub(crate) goals_done: std::collections::BTreeSet<String>,
    /// How each town stands (`Command::Towns`).
    pub(crate) towns_now: std::collections::BTreeMap<String, crate::TownNow>,
    /// Events running now (`Command::Towns`).
    pub(crate) events_now: std::collections::BTreeSet<String>,
    /// The entity that stands at each entry of `npcs.ron`, by position in the
    /// file (so a guard can leave and come back).
    pub(crate) npc_places: std::collections::BTreeMap<usize, EntityId>,
    /// Players whose standing with a faction changed this tick.
    pub(crate) standing_dirty: Vec<PlayerId>,
    /// Motions put to a vote and votes cast since the last tick's output.
    pub(crate) council_acts: Vec<crate::CouncilAct>,
    /// Coins players donated this tick: `(town, coins)`.
    pub(crate) donations: Vec<(String, u64)>,
    /// World quests on offer (`Command::WorldQuests`).
    pub(crate) offered: std::collections::BTreeSet<base::QuestId>,
    /// The same by name, kept to resolve again when content reloads (ids
    /// are positions in the list).
    pub(crate) offered_names: std::collections::BTreeSet<String>,
    /// World quests taken or paid since the last tick's output.
    pub(crate) world_events: Vec<(String, crate::WorldQuestEvent)>,
    /// When players fell, newest last: what `PlayerDeaths` signals count.
    pub(crate) death_ticks: Vec<u64>,
    /// Teleports asked this tick (a dialogue), done after movement.
    pub(crate) teleports: Vec<(PlayerId, TilePos)>,
    /// Lore opened this tick: `(player, lore id, first reading)`.
    pub(crate) lore_opened: Vec<(PlayerId, String, bool)>,
    replay: ReplayLog,
    /// The zone's random numbers (combat, loot, spawns): saved in snapshots.
    pub(crate) rng: Rng64,
    /// Item ids reserved in the database (`Command::ItemIds`).
    pub(crate) item_ids: Option<IdBlock>,
    /// `(tick, entry of monsters.ron)` waiting to spawn.
    pub(crate) respawns: Vec<(u64, u16)>,
    pub(crate) regions: Vec<RegionDef>,
    pub(crate) monster_spawns: Vec<MonsterSpawn>,
    /// Wall clock of the current tick (from `TickInput`).
    pub(crate) now_unix: u64,
    /// Buffers the tick reuses; never state ([`crate::scratch`]).
    pub(crate) scratch: Scratch,
    /// Phase 9: groups, invites and trades.
    pub(crate) social: Social,
    /// Phase 10: own tiles and neighbors (fixed by the content).
    pub(crate) seam: crate::seam::Seam,
    /// Phase 10: entities of the neighbors near the seam.
    pub(crate) ghosts: crate::seam::Ghosts,
    /// Rule 4: deposits waiting for the database.
    pub(crate) escrows: crate::escrow::Escrows,
    /// The dungeon run of this copy: its stage and the kills in it.
    pub(crate) run: crate::dungeon::Run,
}

impl Zone {
    pub fn new(content: Arc<Content>, zone: ZoneId, seed: u64) -> Result<Zone, ZoneError> {
        let catalog = &content.catalog;
        let def = catalog.zone(zone).ok_or(ZoneError::UnknownZone(zone))?;
        let map = crate::seam::world_map(catalog, zone)?;
        let grid = SpatialGrid::new(&map);
        let mut zone = Zone {
            world: hecs::World::new(),
            map,
            grid,
            view_radius: def.view_radius,
            load: crate::types::LoadLevel::N0,
            content: content.clone(),
            zone_id: zone,
            spawn: def.spawn,
            spawn_radius: def.spawn_radius,
            seed,
            tick: Tick::ZERO,
            next_id: crate::seam::first_entity_id(zone),
            by_id: BTreeMap::new(),
            by_player: BTreeMap::new(),
            early_taken: BTreeMap::new(),
            teleports: Vec::new(),
            lore_opened: Vec::new(),
            taken_items: std::collections::BTreeSet::new(),
            goals_done: std::collections::BTreeSet::new(),
            towns_now: std::collections::BTreeMap::new(),
            events_now: std::collections::BTreeSet::new(),
            npc_places: std::collections::BTreeMap::new(),
            standing_dirty: Vec::new(),
            council_acts: Vec::new(),
            donations: Vec::new(),
            offered: std::collections::BTreeSet::new(),
            offered_names: std::collections::BTreeSet::new(),
            world_events: Vec::new(),
            death_ticks: Vec::new(),
            replay: ReplayLog::new(def.name.clone(), catalog.content_hash(), seed),
            rng: Rng64::new(seed),
            item_ids: None,
            respawns: Vec::new(),
            regions: def.regions.clone(),
            monster_spawns: def.monsters.clone(),
            now_unix: 0,
            scratch: Scratch::default(),
            social: Social::default(),
            seam: crate::seam::Seam::of(catalog, zone),
            ghosts: crate::seam::Ghosts::default(),
            escrows: crate::escrow::Escrows::default(),
            run: crate::dungeon::Run::default(),
        };
        zone.spawn_npcs(def);
        zone.spawn_nodes(def);
        zone.spawn_all_monsters();
        let state = zone.snapshot();
        zone.replay.start(state);
        Ok(zone)
    }

    pub fn tick_count(&self) -> Tick {
        self.tick
    }

    pub fn map(&self) -> &TileMap {
        &self.map
    }

    pub fn view_radius(&self) -> u16 {
        self.view_radius
    }

    /// `true` when a player stands within `radius` tiles of `pos`.
    pub(crate) fn player_near(&self, pos: TilePos, radius: u16) -> bool {
        self.world
            .query::<(&PlayerComp, &Body)>()
            .iter()
            .any(|(_, (_, b))| b.pos.distance(pos) <= u32::from(radius))
    }

    pub fn player_count(&self) -> usize {
        self.by_player.len()
    }

    pub fn replay_log(&self) -> &ReplayLog {
        &self.replay
    }

    pub fn position_of(&self, player: PlayerId) -> Option<TilePos> {
        let e = *self.by_player.get(&player)?;
        self.world.get::<&Body>(e).ok().map(|b| b.pos)
    }

    /// Sheet and position of every player, sorted by `PlayerId`: one
    /// consistent picture of the zone for a batch save.
    pub fn players(&self) -> Vec<(PlayerId, CharacterSheet, TilePos)> {
        self.by_player
            .iter()
            .filter_map(|(player, &h)| {
                let pos = self.world.get::<&Body>(h).ok()?.pos;
                Some((*player, self.export_handle(h)?, pos))
            })
            .collect()
    }

    /// Every entity of the zone as a client would see it, sorted by id:
    /// what the replay viewer draws (read only, no effect on the state).
    pub fn entity_states(&self) -> Vec<EntityState> {
        self.by_id
            .keys()
            .filter_map(|id| self.entity_state(*id))
            .collect()
    }

    /// A repeatable quest whose cooldown ended since `before` is offered
    /// again: its player's markers and log are sent anew.
    fn cooldowns_ended(&mut self, before: u64) {
        let cat = &self.content.catalog;
        let now = self.now_unix;
        for (_, p) in self.world.query_mut::<&mut PlayerComp>() {
            if p.data.cooldown_ended(cat, before, now) {
                p.dirty_quests = true;
            }
        }
    }

    /// Runs one tick. `out` is cleared first and reused.
    pub fn tick(&mut self, input: &TickInput, out: &mut TickOutput) {
        self.tick_with(input, out, &mut |_| {});
    }

    /// [`Zone::tick`], calling `mark` after each system with its name. The
    /// zone reads no clock: the caller may time the gaps between marks to
    /// find what a slow tick spent its time on. Marks change nothing.
    pub fn tick_with(&mut self, input: &TickInput, out: &mut TickOutput, mark: &mut dyn FnMut(&'static str)) {
        self.tick = self.tick.next();
        out.clear();
        out.tick = self.tick;
        self.load = input.load;
        let before = std::mem::replace(&mut self.now_unix, input.now_unix);
        if before != 0 && before < input.now_unix {
            self.cooldowns_ended(before);
        }
        for cmd in input.commands {
            self.apply(cmd, out);
        }
        mark("commands");
        movement::run(self);
        mark("movement");
        crate::portal::reached(self);
        crate::portal::run(self, out);
        mark("portals");
        fight::ai(self, out);
        mark("fight::ai");
        crate::companion::ai(self, out);
        mark("companion::ai");
        crate::home::run(self);
        mark("home");
        fight::attacks(self, out);
        mark("fight::attacks");
        crate::status::run(self, out);
        mark("status");
        fight::regen(self);
        mark("fight::regen");
        fight::burn(self, out);
        mark("fight::burn");
        fight::fallen(self, out);
        mark("fight::fallen");
        fight::respawn(self);
        mark("fight::respawn");
        crate::signal::run(self, out);
        mark("signal");
        self.close_far_dialogues(out);
        mark("close_far_dialogues");
        self.close_far_shops(out);
        mark("close_far_shops");
        self.flush_player_views(out);
        mark("flush_player_views");
        self.flush_shops(out);
        mark("flush_shops");
        crate::home_storage::close_far(self, out);
        mark("home_storage::close_far");
        crate::home_storage::flush(self, out);
        mark("home_storage::flush");
        self.flush_lore(out);
        mark("flush_lore");
        self.flush_shop_npcs(out);
        mark("flush_shop_npcs");
        self.run_social(out);
        mark("run_social");
        self.drain_coins(out);
        mark("drain_coins");
        self.expire_ghosts();
        mark("expire_ghosts");
        interest::run(self, out);
        mark("interest");
        // After the views: the step that crossed reaches its player from
        // this zone, on time; the next zone goes on from there.
        self.handoffs(out);
        mark("handoffs");
        self.border(out);
        mark("border");
        let record = TickRecord {
            tick: self.tick,
            now_unix: input.now_unix,
            load: input.load,
            commands: input.commands.to_vec(),
            state_hash: self
                .tick
                .0
                .is_multiple_of(crate::replay::HASH_EVERY)
                .then(|| self.state_hash()),
        };
        if self.replay.push(record) {
            let state = self.snapshot();
            self.replay.set_checkpoint(state);
        }
        mark("replay");
        // The world and the two indexes have to agree
        // ([`crate::zone::entities`]); only debug builds pay for the check.
        debug_assert!(
            self.index_error().is_none(),
            "zone index: {}",
            self.index_error().unwrap_or_default()
        );
    }

    /// Sheet with the zone's data written back as text ids.
    fn export(&self, p: &PlayerComp, gear: &Gear) -> CharacterSheet {
        let cat = &self.content.catalog;
        let mut sheet = p.sheet.clone();
        p.data.export(cat, &mut sheet);
        sheet.progress = p.growth.export(cat);
        sheet.items = gear.export(cat);
        sheet.locked_until = p.locked_until;
        sheet
    }

    /// Exports one player in the zone (sheet, HP), without removing it.
    pub(crate) fn export_handle(&self, h: hecs::Entity) -> Option<CharacterSheet> {
        let p = self.world.get::<&PlayerComp>(h).ok()?;
        let gear = self.world.get::<&Gear>(h).ok()?;
        let mut sheet = self.export(&p, &gear);
        sheet.hp = self.world.get::<&Fighter>(h).map_or(0, |f| f.hp);
        Some(sheet)
    }

    /// `Inventory` and `QuestLog` for players whose data changed (with the
    /// quest markers of the zone's NPCs).
    fn flush_player_views(&mut self, out: &mut TickOutput) {
        let content = self.content.clone();
        let now = self.now_unix;
        let offered = self.offered.clone();
        // Quest markers read every NPC of the zone, and only a player whose
        // quests changed asks for them: on a tick where nothing changed the
        // list is not built at all.
        let mut npcs = std::mem::take(&mut self.scratch.npcs);
        npcs.clear();
        if self
            .world
            .query_mut::<&PlayerComp>()
            .into_iter()
            .any(|(_, p)| p.dirty_bag || p.dirty_quests)
        {
            npcs.extend(self.by_id.iter().filter_map(|(id, h)| {
                self.world
                    .get::<&NpcComp>(*h)
                    .ok()
                    .map(|n| (*id, n.npc, n.dialogue))
            }));
        }
        self.with_players(|z, players| {
            for &(player, handle) in players {
                let pos = z.world.get::<&Body>(handle).map(|b| b.pos).ok();
                let Ok(p) = z.world.query_one_mut::<&mut PlayerComp>(handle) else {
                    continue;
                };
                if p.dirty_bag {
                    p.dirty_bag = false;
                    // Item objectives of active quests count the backpack;
                    // completed quests do not change with it.
                    p.dirty_quests |= p.data.quests.iter().any(|q| !q.completed);
                    out.inventories.push((player, p.data.inventory_view()));
                }
                if p.dirty_quests {
                    p.dirty_quests = false;
                    out.quest_logs.push((player, p.data.quest_views(&content, pos)));
                    let marks = npcs
                        .iter()
                        .filter_map(|(id, npc, dialogue)| {
                            Some((
                                *id,
                                p.data.marker(&content.catalog, *npc, *dialogue, now, &offered)?,
                            ))
                        })
                        .collect();
                    out.markers.push((player, marks));
                }
            }
            for &(player, handle) in players {
                if let Some(stats) = z.stats_view(handle) {
                    out.stats.push((player, stats));
                }
            }
        });
        npcs.clear();
        self.scratch.npcs = npcs;
        // Backpacks with items with identity carry their details.
        for (player, view) in &mut out.inventories {
            if let Some(&h) = self.by_player.get(player)
                && let Ok(g) = self.world.get::<&Gear>(h)
            {
                let cat = &self.content.catalog;
                view.instances = g.bag.iter().map(|(slot, i)| i.view(*slot, cat)).collect();
                view.instances.sort_by_key(|i| i.slot);
                // What is worn too: slot 0 weapon, 1 armor, 2 off hand.
                view.equipped = g.equipped.iter().map(|(s, i)| i.view(s.index(), cat)).collect();
            }
        }
    }

    /// Moves the coins created and destroyed this tick out of the players
    /// and into the output, for the economy telemetry (phase 7).
    fn drain_coins(&mut self, out: &mut TickOutput) {
        for (_, p) in self.world.query_mut::<&mut PlayerComp>() {
            out.coins.append(&mut p.data.coin_log);
        }
        out.coins.sort();
    }

    /// The laws in force in this zone's town: what the gateway last told
    /// (content, live switches and running events), or the town's own list
    /// before it says anything.
    pub(crate) fn laws_in_force(&self) -> Vec<&defs::LawDef> {
        let cat = &self.content.catalog;
        let Some((_, town)) = cat.town_of_zone(self.zone_id) else {
            return Vec::new();
        };
        let names: &[String] = self
            .towns_now
            .get(&town.id)
            .map_or(town.laws.as_slice(), |t| t.laws.as_slice());
        names
            .iter()
            .filter_map(|n| cat.laws().iter().find(|l| l.id == *n))
            .collect()
    }

    /// Whether the town's shops refuse this item.
    pub(crate) fn banned(&self, item: base::ItemId) -> bool {
        self.laws_in_force()
            .iter()
            .flat_map(|l| l.effects.iter())
            .any(|e| matches!(e, defs::LawEffect::BanItem(i) if *i == item))
    }

    /// The ids of the world quests on offer, from their names.
    pub(crate) fn resolve_offered(&mut self) {
        let cat = &self.content.catalog;
        self.offered = self
            .offered_names
            .iter()
            .filter_map(|n| cat.quest_by_name(n).map(|(q, _)| q))
            .collect();
    }

    pub fn content(&self) -> &Arc<Content> {
        &self.content
    }

    /// Phase 10: the zones beyond this zone's seam.
    pub fn neighbors(&self) -> Vec<ZoneId> {
        self.seam.neighbors.iter().map(|(z, _)| *z).collect()
    }

    pub fn zone_id(&self) -> ZoneId {
        self.zone_id
    }
}

/// The tile map of a zone definition (also used by the server for the
/// chunks it sends).
pub fn zone_map(def: &defs::ZoneDef) -> Result<TileMap, MapError> {
    let tiles = def
        .tiles
        .iter()
        .map(|t| Tile {
            floor: t.floor,
            blocks_movement: t.blocks_movement,
            blocks_sight: t.blocks_sight,
            region: RegionId::new(0),
            switch: t.switch.unwrap_or(0),
        })
        .collect();
    TileMap::new(def.origin, def.width, def.height, tiles)
}
