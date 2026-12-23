//! The group finder ([D136](../../../../docs/decisions.md)): players queue
//! alone, from any zone, for dungeons with `finder: true`. The zone checks
//! the level and that the player is not in a group (`FromZone::FinderJoins`);
//! the gateway keeps the queues, since it sees every zone.
//!
//! Once a second, a dungeon whose queue holds its `party.min` free players
//! forms a group of the first ones (up to `party.max`); each gets a ready
//! check in the dungeon window with `FINDER_READY_SECS` to accept. When all
//! accept, they go to the dungeon's spawn in one copy, keyed by the first;
//! a decline or the time running out takes those who did not accept out of
//! every queue, and the others stay at the front.

use super::{Gateway, Phase};
use base::PlayerId;
use protocol::{FinderDungeon, FinderInfo, FinderReady, ServerMsg};
use sim::Command;
use std::collections::{BTreeMap, BTreeSet};

/// A group found, waiting for its members to accept.
pub(crate) struct Found {
    dungeon: String,
    players: Vec<PlayerId>,
    yes: BTreeSet<PlayerId>,
    /// Unix second the ready check ends.
    until: u64,
}

#[derive(Default)]
pub(crate) struct FinderLive {
    /// Dungeon id → players in queue order.
    queues: BTreeMap<String, Vec<PlayerId>>,
    found: Vec<Found>,
}

impl FinderLive {
    fn found_of(&self, player: PlayerId) -> Option<&Found> {
        self.found.iter().find(|f| f.players.contains(&player))
    }

    /// Takes `player` out of every queue.
    fn forget(&mut self, player: PlayerId) {
        for q in self.queues.values_mut() {
            q.retain(|p| *p != player);
        }
    }
}

impl Gateway {
    /// Dungeons offered in the finder, in content order: their place is
    /// the index the client sends.
    fn finder_dungeons(cat: &defs::ValidatedCatalog) -> Vec<&defs::DungeonDef> {
        cat.dungeons().iter().filter(|d| d.finder).collect()
    }

    /// Players the zone let queue: in, unless locked out or in a copy.
    pub(super) fn on_finder_joins(&mut self, joins: Vec<(PlayerId, String)>) {
        let content = crate::content::slot_get(&self.cfg.slot);
        for (player, dungeon) in joins {
            let Some(d) = content.catalog.dungeons().iter().find(|d| d.id == dungeon) else {
                continue;
            };
            let Some(w) = self.in_game.get(&player) else {
                continue;
            };
            if self.instances.live.contains_key(&w.zone) {
                continue;
            }
            if let Some((name, hours)) = self.locked_hours(w.character, d.zone) {
                if let Some(&c) = self.players.get(&player) {
                    let args = vec![
                        base::Arg::Ref(Box::new(base::TextRef::new(name))),
                        base::Arg::Int(i64::try_from(hours).unwrap_or(i64::MAX)),
                    ];
                    self.system(c, "system.dungeon_locked", args);
                }
                continue;
            }
            let q = self.finder.queues.entry(dungeon).or_default();
            if !q.contains(&player) {
                q.push(player);
            }
        }
    }

    /// The window's Join button: the zone checks, then `on_finder_joins`.
    pub(super) fn finder_join(&mut self, player: PlayerId, index: u8) {
        let content = crate::content::slot_get(&self.cfg.slot);
        let Some(d) = Self::finder_dungeons(&content.catalog)
            .get(usize::from(index))
            .map(|d| d.id.clone())
        else {
            return;
        };
        self.to_player(player, Command::FinderJoin { player, dungeon: d });
    }

    /// The window's Leave queue button.
    pub(super) fn finder_leave(&mut self, player: PlayerId, index: u8) {
        let content = crate::content::slot_get(&self.cfg.slot);
        if let Some(d) = Self::finder_dungeons(&content.catalog).get(usize::from(index))
            && let Some(q) = self.finder.queues.get_mut(&d.id)
        {
            q.retain(|p| *p != player);
        }
    }

    /// Accept or decline the group found.
    pub(super) fn finder_answer(&mut self, player: PlayerId, yes: bool) {
        let Some(f) = self.finder.found.iter_mut().find(|f| f.players.contains(&player)) else {
            return;
        };
        if yes {
            f.yes.insert(player);
        } else {
            // Ends the check now: those who did not accept leave the queues.
            f.until = 0;
        }
    }

    /// Once a second: checks that ended, groups that are ready to go, new
    /// groups, and the window of every player who sees it.
    pub(super) fn finder_second(&mut self, now: u64) {
        let content = crate::content::slot_get(&self.cfg.slot);
        let cat = &content.catalog;
        let offered = Self::finder_dungeons(cat);
        if offered.is_empty() {
            return;
        }
        // Players gone from the game leave the queues and their group.
        let gone: Vec<PlayerId> = self
            .finder
            .queues
            .values()
            .flatten()
            .filter(|p| !self.in_game.contains_key(p))
            .copied()
            .collect();
        for p in gone {
            self.finder.forget(p);
            for f in &mut self.finder.found {
                if f.players.contains(&p) {
                    f.until = 0;
                }
            }
        }
        // Everyone accepted: off they go, together.
        let mut go: Vec<(String, Vec<PlayerId>)> = Vec::new();
        let mut failed: Vec<Vec<PlayerId>> = Vec::new();
        self.finder.found.retain(|f| {
            if f.players.iter().all(|p| f.yes.contains(p)) {
                go.push((f.dungeon.clone(), f.players.clone()));
                false
            } else if now >= f.until {
                failed.push(f.players.iter().filter(|p| !f.yes.contains(p)).copied().collect());
                false
            } else {
                true
            }
        });
        for out in failed.into_iter().flatten() {
            self.finder.forget(out);
        }
        for (dungeon, players) in go {
            let Some(d) = cat.dungeons().iter().find(|d| d.id == dungeon) else {
                continue;
            };
            let Some(to) = cat.zone(d.zone).map(|z| z.spawn) else {
                continue;
            };
            let Some(&leader) = players.first() else { continue };
            for p in players {
                self.finder.forget(p);
                self.to_player(
                    p,
                    Command::FinderGo {
                        player: p,
                        to,
                        leader,
                    },
                );
            }
        }
        // New groups from the queues, first come first served.
        for d in &offered {
            let busy: BTreeSet<PlayerId> = self.finder.found.iter().flat_map(|f| f.players.clone()).collect();
            let free: Vec<PlayerId> = self
                .finder
                .queues
                .get(&d.id)
                .into_iter()
                .flatten()
                .filter(|p| !busy.contains(p))
                .filter(|p| {
                    self.in_game
                        .get(p)
                        .is_some_and(|w| !self.instances.live.contains_key(&w.zone))
                })
                .copied()
                .collect();
            if free.len() >= usize::from(d.party.0) && !free.is_empty() {
                let players: Vec<PlayerId> = free.into_iter().take(usize::from(d.party.1)).collect();
                self.finder.found.push(Found {
                    dungeon: d.id.clone(),
                    players,
                    yes: BTreeSet::new(),
                    until: now + u64::from(defs::FINDER_READY_SECS),
                });
            }
        }
        self.finder_windows(cat, &offered, now);
    }

    /// Every player in a zone sees the finder, again only when it changed.
    fn finder_windows(&mut self, cat: &defs::ValidatedCatalog, offered: &[&defs::DungeonDef], now: u64) {
        let mut sends = Vec::new();
        for (player, c) in &self.players {
            let Some(conn) = self.conns.get(c) else { continue };
            if !matches!(conn.phase, Phase::InZone(_)) {
                continue;
            }
            let info = self.finder_info(*player, cat, offered, now);
            if conn.finder_sent.as_ref() != Some(&info) {
                sends.push((*c, info));
            }
        }
        for (c, info) in sends {
            self.net.send_msg(c, &ServerMsg::Finder(Box::new(info.clone())));
            if let Some(conn) = self.conns.get_mut(&c) {
                conn.finder_sent = Some(info);
            }
        }
    }

    fn finder_info(
        &self,
        player: PlayerId,
        cat: &defs::ValidatedCatalog,
        offered: &[&defs::DungeonDef],
        now: u64,
    ) -> FinderInfo {
        let dungeons = offered
            .iter()
            .map(|d| {
                let q = self.finder.queues.get(&d.id);
                FinderDungeon {
                    name: d.name,
                    level: d.level,
                    party: d.party,
                    queued: q.is_some_and(|q| q.contains(&player)),
                    waiting: q.map_or(0, |q| u16::try_from(q.len()).unwrap_or(u16::MAX)),
                }
            })
            .collect();
        let ready = self.finder.found_of(player).and_then(|f| {
            let d = cat.dungeons().iter().find(|d| d.id == f.dungeon)?;
            Some(FinderReady {
                dungeon: d.name,
                secs_left: u32::try_from(f.until.saturating_sub(now)).unwrap_or(u32::MAX),
                accepted: u8::try_from(f.yes.len()).unwrap_or(u8::MAX),
                size: u8::try_from(f.players.len()).unwrap_or(u8::MAX),
                answered: f.yes.contains(&player),
            })
        });
        FinderInfo { dungeons, ready }
    }
}
