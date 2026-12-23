//! Dungeon runs: the stages of a copy (`stages` in `dungeons/<id>.ron`).
//! Each stage is `count` kills of a monster, done in order; a kill counts
//! only for the stage the run is on, and finishing the last one clears the
//! run. Every player inside sees the run in the dungeon window, with a
//! button to leave ([D135](../../../docs/decisions.md)).

use crate::types::{Refusal, RunView, TickOutput};
use crate::zone::Zone;
use base::{Arg, MonsterId, PlayerId, TextRef};
use serde::{Deserialize, Serialize};

/// Where a run stands: the stage it is on and the kills made in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Run {
    pub(crate) stage: u8,
    pub(crate) kills: u16,
}

impl Zone {
    /// The run as the window shows it; `None` outside a dungeon.
    fn run_view(&self) -> Option<RunView> {
        let cat = &self.content.catalog;
        let d = cat.dungeon_of_zone(self.zone_id())?;
        let stages = d
            .stages
            .iter()
            .filter_map(|s| cat.monster(s.monster).map(|m| (m.name, s.count)))
            .collect();
        let limit = cat
            .zone(self.zone_id())
            .and_then(|z| z.instance)
            .map_or(0, |r| r.time_limit_secs);
        let secs = self.tick.0 / base::TICKS_PER_SECOND;
        let secs_left =
            (limit > 0).then(|| u32::try_from(u64::from(limit).saturating_sub(secs)).unwrap_or(u32::MAX));
        // Each player inside counts once for every role its techniques have.
        let mut have = [0u8; 3];
        for h in self.by_player.values() {
            if let Ok(p) = self.world.get::<&crate::zone::PlayerComp>(*h) {
                let mut can = [false; 3];
                for t in &p.growth.sheet.techniques {
                    if let Some(r) = cat.technique(t.id).and_then(|t| t.role)
                        && let Some(c) = can.get_mut(usize::from(r.index()))
                    {
                        *c = true;
                    }
                }
                for (n, c) in have.iter_mut().zip(can) {
                    *n = n.saturating_add(u8::from(c));
                }
            }
        }
        let roles = d
            .roles
            .iter()
            .map(|r| {
                let n = have.get(usize::from(r.role.index())).copied().unwrap_or(0);
                (r.role.index(), n, r.count)
            })
            .collect();
        Some(RunView {
            name: d.name,
            stages,
            stage: self.run.stage,
            kills: self.run.kills,
            secs_left,
            roles,
            players: u8::try_from(self.by_player.len()).unwrap_or(u8::MAX),
            raid: d.raid,
        })
    }

    /// Tells `player` the run (or that there is none): on entering a zone.
    pub(crate) fn push_run(&self, player: PlayerId, out: &mut TickOutput) {
        out.runs.retain(|(q, _)| *q != player);
        out.runs.push((player, self.run_view()));
    }

    /// Tells everyone inside the run.
    fn push_run_all(&self, out: &mut TickOutput) {
        let view = self.run_view();
        for p in self.by_player.keys() {
            out.runs.retain(|(q, _)| q != p);
            out.runs.push((*p, view.clone()));
        }
    }

    /// A monster died here: it counts for the stage the run is on.
    /// Returns true when that finished the last stage (the run is cleared).
    pub(crate) fn stage_kill(&mut self, monster: MonsterId, out: &mut TickOutput) -> bool {
        let content = self.content.clone();
        let Some(d) = content.catalog.dungeon_of_zone(self.zone_id()) else {
            return false;
        };
        let Some(stage) = d.stages.get(usize::from(self.run.stage)) else {
            return false;
        };
        if stage.monster != monster {
            return false;
        }
        self.run.kills = self.run.kills.saturating_add(1);
        let mut cleared = false;
        if self.run.kills >= stage.count {
            self.run.stage = self.run.stage.saturating_add(1);
            self.run.kills = 0;
            cleared = usize::from(self.run.stage) >= d.stages.len();
            if !cleared {
                let n = i64::from(self.run.stage);
                let total = i64::try_from(d.stages.len()).unwrap_or(i64::MAX);
                let players: Vec<PlayerId> = self.by_player.keys().copied().collect();
                for p in players {
                    let args = smallvec::smallvec![
                        Arg::Ref(Box::new(TextRef::new(d.name))),
                        Arg::Int(n),
                        Arg::Int(total)
                    ];
                    self.tell(out, p, "system.dungeon_stage", args);
                }
            }
        }
        self.push_run_all(out);
        cleared
    }

    /// A player asks to queue in the finder for `dungeon`: it is offered
    /// there and the level fits. Alone, the player queues; the leader of a
    /// group queues the whole group, when every member's level fits and the
    /// group is not larger than the dungeon's; another member is told to
    /// ask the leader. Returns who queues; told why when nobody does.
    pub(crate) fn finder_join(
        &mut self,
        player: PlayerId,
        dungeon: &str,
        out: &mut TickOutput,
    ) -> Result<Vec<PlayerId>, Refusal> {
        let content = self.content.clone();
        let d = content
            .catalog
            .dungeons()
            .iter()
            .find(|d| d.id == dungeon && d.finder)
            .ok_or(Refusal::RequirementsNotMet)?;
        let members: Vec<PlayerId> = match self.party_members(player) {
            Some(m) if m.len() > 1 => {
                if m.first() != Some(&player) {
                    self.tell(out, player, "system.finder_leader", smallvec::smallvec![]);
                    return Err(Refusal::RequirementsNotMet);
                }
                m.to_vec()
            }
            _ => vec![player],
        };
        let level_of = |z: &Zone, p: &PlayerId| {
            z.by_player
                .get(p)
                .and_then(|h| z.world.get::<&crate::zone::PlayerComp>(*h).ok())
                .map_or(0, |c| c.growth.sheet.level)
        };
        let fits = members
            .iter()
            .all(|p| (d.level.0..=d.level.1).contains(&level_of(self, p)))
            && members.len() <= usize::from(d.party.1);
        if !fits {
            let int = |v: u8| Arg::Int(i64::from(v));
            let args = smallvec::smallvec![
                Arg::Ref(Box::new(TextRef::new(d.name))),
                int(d.level.0),
                int(d.level.1),
                int(d.party.0),
                int(d.party.1)
            ];
            self.tell(out, player, "system.dungeon_requirements", args);
            return Err(Refusal::RequirementsNotMet);
        }
        Ok(members)
    }

    /// In a raid every player inside rolls their own loot from a kill;
    /// anywhere else only the looter does. True when it was a raid.
    pub(crate) fn raid_loot(&mut self, monster: MonsterId, out: &mut TickOutput) -> bool {
        let raid = self
            .content
            .catalog
            .dungeon_of_zone(self.zone_id())
            .is_some_and(|d| d.raid);
        if raid {
            let inside: Vec<hecs::Entity> = self.by_player.values().copied().collect();
            for h in inside {
                crate::fight::loot(self, h, monster, out);
            }
        }
        raid
    }

    /// A player leaves the dungeon copy from the window: to its exit.
    pub(crate) fn dungeon_leave(&mut self, player: PlayerId, out: &mut TickOutput) -> Result<(), Refusal> {
        let content = self.content.clone();
        let cat = &content.catalog;
        cat.dungeon_of_zone(self.zone_id())
            .ok_or(Refusal::RequirementsNotMet)?;
        let exit = cat
            .zone(self.zone_id())
            .and_then(|z| z.instance)
            .ok_or(Refusal::RequirementsNotMet)?
            .exit;
        if !self.by_player.contains_key(&player) {
            return Err(Refusal::RequirementsNotMet);
        }
        crate::portal::teleport(self, player, exit, out);
        Ok(())
    }
}
