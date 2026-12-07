//! Player homes and farming ([homes](../../../docs/player-homes.md)).
//!
//! A home is a copy of an instance zone that its owner enters with the
//! deed: the gateway keys the copy by the player, because the deed's
//! teleport names the player as its own party. Visitors the gateway lets in
//! (`Command::Visit`) arrive keyed by the owner and are marked `guest`:
//! they see the home and tend nothing. What grows is kept in the
//! owner's sheet (`SavedPlot`), so the copy itself keeps nothing:
//!
//! - The first tick someone stands in the copy, its plots appear from that
//!   player's sheet.
//! - A gather on a plot plants the first seed of the backpack (empty),
//!   harvests (ripe) or says how long is left (growing); the sheet follows.
//! - A crop's stage is counted from the world day it was planted, so an
//!   empty home costs nothing and nothing dies of neglect (D63).

use crate::Zone;
use crate::types::{Refusal, SavedFurniture, SavedPlot, TickOutput};
use crate::zone::{Body, PlayerComp, TALK_RADIUS, Walk};
use base::{Arg, EntityId, PlayerId, TextRef};
use defs::{CropDef, HomeDef, ValidatedCatalog};
use serde::{Deserialize, Serialize};

/// A plot of the home standing in the copy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PlotComp {
    /// Position in the home's `plots`.
    pub plot: u16,
    pub owner: PlayerId,
    /// What grows: crop id and the world day it was planted.
    pub crop: Option<(String, u64)>,
    /// The stage the view last showed (refreshes it when it grows).
    pub shown: u8,
}

/// A piece of furniture placed in the home: the item it came from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct FurnitureComp {
    pub item: base::ItemId,
    pub owner: PlayerId,
}

/// Ticks between looks at the crops' stages (a world day is long).
const GROWTH_CHECK_TICKS: u64 = 100;

/// The world day at a unix second: days since the world began.
pub(crate) fn world_day(cat: &ValidatedCatalog, now_unix: u64) -> u64 {
    now_unix
        .checked_div(u64::from(cat.formulas().progression.day_secs))
        .unwrap_or(0)
}

/// The sprite of a plot: empty, or its crop's stage.
pub(crate) fn sprite<'a>(
    cat: &'a ValidatedCatalog,
    home: &'a HomeDef,
    plot: &PlotComp,
    today: u64,
) -> &'a str {
    plot.crop
        .as_ref()
        .and_then(|(id, planted)| {
            let c = cat.crop_by_name(id)?;
            c.stages.get(c.stage(*planted, today)).map(String::as_str)
        })
        .unwrap_or(&home.plot_sprite)
}

/// The name a plot shows: its crop's, or the home's empty plot.
pub(crate) fn label(cat: &ValidatedCatalog, home: &HomeDef, plot: &PlotComp) -> base::TextId {
    plot.crop
        .as_ref()
        .and_then(|(id, _)| cat.crop_by_name(id))
        .map_or(home.plot_name, |c| c.name)
}

/// Every tick in a home copy: plots appear for the first one inside, and
/// a crop that reached a new stage refreshes its picture.
pub(crate) fn run(z: &mut Zone) {
    let content = z.content.clone();
    let cat = &content.catalog;
    let Some(home) = cat.home_of_zone(z.zone_id()) else {
        return;
    };
    let any = z.world.query::<&PlotComp>().iter().next().is_some()
        || z.world.query::<&FurnitureComp>().iter().next().is_some();
    if !any {
        // The owner's sheet, never a visitor's.
        let first = z
            .by_player
            .iter()
            .find(|(_, h)| z.world.get::<&PlayerComp>(**h).is_ok_and(|p| !p.guest))
            .map(|(p, h)| (*p, *h));
        if let Some((owner, h)) = first {
            let (plots, furniture) = z
                .world
                .get::<&PlayerComp>(h)
                .map(|p| (p.data.home_plots.clone(), p.data.home_furniture.clone()))
                .unwrap_or_default();
            spawn_plots(z, home, owner, &plots);
            for f in &furniture {
                if let Some((item, _)) = cat.item_by_name(&f.item)
                    && z.free(f.pos)
                {
                    spawn_furniture(z, item, owner, f.pos);
                }
            }
        }
    }
    let now = z.tick.0;
    if !now.is_multiple_of(GROWTH_CHECK_TICKS) {
        return;
    }
    let today = world_day(cat, z.now_unix);
    for (_, (plot, body)) in z.world.query_mut::<(&mut PlotComp, &mut Body)>() {
        let stage = plot
            .crop
            .as_ref()
            .and_then(|(id, planted)| Some(cat.crop_by_name(id)?.stage(*planted, today)))
            .map_or(0, |s| u8::try_from(s).unwrap_or(u8::MAX));
        if stage != plot.shown {
            plot.shown = stage;
            body.status_tick = now;
        }
    }
}

fn spawn_furniture(z: &mut Zone, item: base::ItemId, owner: PlayerId, pos: base::TilePos) {
    let id = EntityId::new(z.next_id);
    z.next_id = z.next_id.saturating_add(1);
    z.insert_entity(
        id,
        pos,
        (
            Body {
                id,
                pos,
                facing: base::Direction::S,
                moved_tick: 0,
                status_tick: 0,
            },
            Walk::default(),
            FurnitureComp { item, owner },
        ),
    );
}

fn spawn_plots(z: &mut Zone, home: &HomeDef, owner: PlayerId, saved: &[SavedPlot]) {
    for (i, pos) in home.plots.iter().enumerate() {
        let Ok(index) = u16::try_from(i) else {
            break;
        };
        let crop = saved
            .iter()
            .find(|s| s.plot == index)
            .map(|s| (s.crop.clone(), s.planted_day));
        let id = EntityId::new(z.next_id);
        z.next_id = z.next_id.saturating_add(1);
        z.insert_entity(
            id,
            *pos,
            (
                Body {
                    id,
                    pos: *pos,
                    facing: base::Direction::S,
                    moved_tick: 0,
                    status_tick: 0,
                },
                Walk::default(),
                PlotComp {
                    plot: index,
                    owner,
                    crop,
                    shown: 0,
                },
            ),
        );
    }
}

impl Zone {
    /// A gather on a plot of the home: plant, harvest, or hear how long
    /// is left. Only the owner tends it.
    pub(crate) fn tend(
        &mut self,
        player: PlayerId,
        target: EntityId,
        out: &mut TickOutput,
    ) -> Result<(), Refusal> {
        let content = self.content.clone();
        let cat = &content.catalog;
        cat.home_of_zone(self.zone_id()).ok_or(Refusal::NothingToGather)?;
        let h = *self.by_player.get(&player).ok_or(Refusal::NothingToGather)?;
        let th = *self.by_id.get(&target).ok_or(Refusal::NothingToGather)?;
        let pos = self.pos_of_handle(h).ok_or(Refusal::NothingToGather)?;
        let plot_pos = self.pos_of_handle(th).ok_or(Refusal::NothingToGather)?;
        if pos.distance(plot_pos) > TALK_RADIUS {
            return Err(Refusal::TooFar);
        }
        let plot = self
            .world
            .get::<&PlotComp>(th)
            .map(|p| PlotComp::clone(&p))
            .map_err(|_| Refusal::NothingToGather)?;
        if plot.owner != player {
            return Err(Refusal::NothingToGather);
        }
        let today = world_day(cat, self.now_unix);
        match &plot.crop {
            None => self.plant(player, h, th, plot.plot, today, out),
            Some((id, planted)) => {
                let crop = cat.crop_by_name(id).ok_or(Refusal::NothingToGather)?;
                if crop.ripe(*planted, today) {
                    self.harvest(player, h, th, crop, plot.plot, out)
                } else {
                    let ripe_day = planted.saturating_add(
                        u64::from(crop.days_per_stage)
                            .saturating_mul(u64::try_from(crop.stages.len().saturating_sub(1)).unwrap_or(0)),
                    );
                    let left = ripe_day.saturating_sub(today);
                    self.tell(
                        out,
                        player,
                        "system.crop_growing",
                        smallvec::smallvec![
                            Arg::Ref(Box::new(TextRef::new(crop.name))),
                            Arg::Int(i64::try_from(left).unwrap_or(i64::MAX))
                        ],
                    );
                    Ok(())
                }
            }
        }
    }

    /// Plants the first seed of the backpack.
    fn plant(
        &mut self,
        player: PlayerId,
        h: hecs::Entity,
        th: hecs::Entity,
        index: u16,
        today: u64,
        out: &mut TickOutput,
    ) -> Result<(), Refusal> {
        let content = self.content.clone();
        let cat = &content.catalog;
        let crop = {
            let p = self
                .world
                .get::<&PlayerComp>(h)
                .map_err(|_| Refusal::NothingToGather)?;
            let seed = (0..p.data.slots.len())
                .filter_map(|i| p.data.stack_at(i))
                .find(|item| cat.crop_of_seed(*item).is_some());
            match seed.and_then(|s| cat.crop_of_seed(s)) {
                Some(c) => c,
                None => {
                    drop(p);
                    self.tell(out, player, "system.plot_no_seed", smallvec::smallvec![]);
                    return Ok(());
                }
            }
        };
        let points = self
            .world
            .get::<&PlayerComp>(h)
            .map(|p| p.growth.sheet.proficiency(crop.proficiency))
            .unwrap_or(0);
        if points < crop.min_points {
            return Err(Refusal::RequirementsNotMet);
        }
        {
            let p = self
                .world
                .query_one_mut::<&mut PlayerComp>(h)
                .map_err(|_| Refusal::NothingToGather)?;
            p.data.take(crop.seed, 1).map_err(|_| Refusal::NothingToGather)?;
            p.dirty_bag = true;
            set_plot(&mut p.data.home_plots, index, Some((crop.id.clone(), today)));
        }
        self.show_plot(th, Some((crop.id.clone(), today)));
        self.tell(
            out,
            player,
            "system.crop_planted",
            smallvec::smallvec![Arg::Ref(Box::new(TextRef::new(crop.name)))],
        );
        Ok(())
    }

    fn harvest(
        &mut self,
        player: PlayerId,
        h: hecs::Entity,
        th: hecs::Entity,
        crop: &CropDef,
        index: u16,
        out: &mut TickOutput,
    ) -> Result<(), Refusal> {
        let content = self.content.clone();
        let table = content
            .catalog
            .loot_table(crop.loot)
            .ok_or(Refusal::NothingToGather)?;
        let (coins, got) = self.roll_table(table);
        if let Ok(p) = self.world.query_one_mut::<&mut PlayerComp>(h) {
            set_plot(&mut p.data.home_plots, index, None);
        }
        self.show_plot(th, None);
        crate::fight::give_loot(self, h, coins, &got, crate::types::CoinFlow::Gift, out);
        self.reward_work(h, player, crop.proficiency, crop.xp, 1000, out);
        Ok(())
    }

    /// The plot's crop changed: the view refreshes it.
    fn show_plot(&mut self, th: hecs::Entity, crop: Option<(String, u64)>) {
        let now = self.tick.0;
        if let Ok((plot, body)) = self.world.query_one_mut::<(&mut PlotComp, &mut Body)>(th) {
            plot.crop = crop;
            plot.shown = 0;
            body.status_tick = now;
        }
    }

    /// Using a deed: the holder goes to their home, a copy of its zone
    /// that only they enter.
    pub(crate) fn go_home(
        &mut self,
        player: PlayerId,
        home: &HomeDef,
        out: &mut TickOutput,
    ) -> Result<(), Refusal> {
        if self.zone_id() == home.zone {
            return Err(Refusal::NothingToUse);
        }
        let spawn = self
            .content
            .catalog
            .zone(home.zone)
            .map(|z| z.spawn)
            .ok_or(Refusal::NothingToUse)?;
        crate::portal::teleport_as(self, player, spawn, Some(player), out);
        Ok(())
    }
}

impl Zone {
    /// Using a piece of furniture in the owner's home: it stands on the
    /// tile the player faces (or the first free one around), never on a
    /// plot, a portal or the arrival tile.
    pub(crate) fn place_furniture(
        &mut self,
        player: PlayerId,
        item: base::ItemId,
        out: &mut TickOutput,
    ) -> Result<(), Refusal> {
        let content = self.content.clone();
        let cat = &content.catalog;
        let home = cat.home_of_zone(self.zone_id()).ok_or(Refusal::NothingToUse)?;
        let zone = cat.zone(self.zone_id()).ok_or(Refusal::NothingToUse)?;
        let h = *self.by_player.get(&player).ok_or(Refusal::NothingToUse)?;
        let (pos, facing) = self
            .world
            .get::<&Body>(h)
            .map(|b| (b.pos, b.facing))
            .map_err(|_| Refusal::NothingToUse)?;
        let guest = self.world.get::<&PlayerComp>(h).is_ok_and(|p| p.guest);
        let mine = self
            .world
            .query::<&PlotComp>()
            .iter()
            .next()
            .is_none_or(|(_, p)| p.owner == player);
        if guest || !mine {
            return Err(Refusal::NothingToUse);
        }
        let placed = self.world.query::<&FurnitureComp>().iter().count();
        if placed >= usize::from(home.max_furniture) {
            self.tell(
                out,
                player,
                "system.furniture_limit",
                smallvec::smallvec![Arg::Int(i64::from(home.max_furniture))],
            );
            return Ok(());
        }
        let around = std::iter::once(facing).chain(base::Direction::ALL);
        let spot = around.map(|d| pos.step(d)).find(|t| {
            self.free(*t)
                && *t != zone.spawn
                && !home.plots.contains(t)
                && !zone.portals.iter().any(|p| p.holds(*t))
        });
        let Some(spot) = spot else {
            self.tell(out, player, "system.furniture_no_room", smallvec::smallvec![]);
            return Ok(());
        };
        let def = cat.item(item).ok_or(Refusal::NothingToUse)?;
        {
            let p = self
                .world
                .query_one_mut::<&mut PlayerComp>(h)
                .map_err(|_| Refusal::NothingToUse)?;
            p.data.take(item, 1).map_err(|_| Refusal::InvalidSlot)?;
            p.dirty_bag = true;
            p.data.home_furniture.push(SavedFurniture {
                item: def.id.clone(),
                pos: spot,
            });
        }
        spawn_furniture(self, item, player, spot);
        Ok(())
    }

    /// Its owner takes a piece of furniture back to the backpack; a piece
    /// whose storage slots are still in use stays.
    pub(crate) fn pick_up(
        &mut self,
        player: PlayerId,
        target: EntityId,
        out: &mut TickOutput,
    ) -> Result<(), Refusal> {
        let content = self.content.clone();
        let cat = &content.catalog;
        let h = *self.by_player.get(&player).ok_or(Refusal::NothingToGather)?;
        let th = *self.by_id.get(&target).ok_or(Refusal::NothingToGather)?;
        let pos = self.pos_of_handle(h).ok_or(Refusal::NothingToGather)?;
        let at = self.pos_of_handle(th).ok_or(Refusal::NothingToGather)?;
        if pos.distance(at) > TALK_RADIUS {
            return Err(Refusal::TooFar);
        }
        let f = self
            .world
            .get::<&FurnitureComp>(th)
            .map(|f| FurnitureComp::clone(&f))
            .map_err(|_| Refusal::NothingToGather)?;
        if f.owner != player {
            return Err(Refusal::NothingToGather);
        }
        let gives = crate::home_storage::slots_of(cat, f.item);
        if gives > 0 {
            let (slots, used) = self
                .world
                .get::<&PlayerComp>(h)
                .map(|p| {
                    (
                        crate::home_storage::slots(cat, &p.data),
                        p.data.home_storage.len(),
                    )
                })
                .map_err(|_| Refusal::NothingToGather)?;
            if usize::from(slots.saturating_sub(gives)) < used {
                self.tell(out, player, "system.storage_not_empty", smallvec::smallvec![]);
                return Ok(());
            }
        }
        {
            let p = self
                .world
                .query_one_mut::<&mut PlayerComp>(h)
                .map_err(|_| Refusal::NothingToGather)?;
            p.data.give(cat, f.item, 1).map_err(|_| Refusal::InventoryFull)?;
            p.dirty_bag = true;
            if let Some(i) = p.data.home_furniture.iter().position(|s| s.pos == at) {
                p.data.home_furniture.remove(i);
            }
        }
        self.remove_entity(target);
        Ok(())
    }
}

/// Writes what grows on plot `index` in the sheet's list (kept sorted).
fn set_plot(list: &mut Vec<SavedPlot>, index: u16, crop: Option<(String, u64)>) {
    list.retain(|s| s.plot != index);
    if let Some((crop, planted_day)) = crop {
        let at = list.partition_point(|s| s.plot < index);
        list.insert(
            at,
            SavedPlot {
                plot: index,
                crop,
                planted_day,
            },
        );
    }
}
