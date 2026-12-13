//! World quests: quests the state of the world switches on and off
//! ([world quests](../../../docs/world-quests.md)). Zones only measure
//! (`FromZone::Signals`) and report who took or finished a quest
//! (`FromZone::WorldQuests`); the gateway, the one place that sees every
//! zone and the only writer of the database, sums the measures, follows each
//! signal's streak, holds the town's coins in escrow when a quest is
//! offered, and tells every zone which quests are on offer
//! (`Command::WorldQuests`). A withdrawn quest returns what nobody earned to
//! the town; whoever already took it keeps it and is still paid.

use super::*;
use defs::Streak;
use persistence::WorldQuestRow;
use std::collections::{BTreeMap, BTreeSet};

/// One signal as the gateway follows it.
#[derive(Default)]
struct Following {
    streak: Streak,
    /// Unix second the next window ends (0: not started).
    next: u64,
}

/// A quest on offer.
struct OnOffer {
    /// Unix second the offer began.
    since: u64,
    /// Players who took it in this offer.
    cycle: u32,
}

#[derive(Default)]
pub(crate) struct WorldQuests {
    /// Latest measure of each signal by zone: `(unix second, value)`.
    values: BTreeMap<String, BTreeMap<ZoneId, (u64, u64)>>,
    signals: BTreeMap<String, Following>,
    offered: BTreeMap<String, OnOffer>,
    /// Quests being opened or closed in the database right now.
    busy: BTreeSet<String>,
    /// A quest that could not be funded is tried again after this second.
    retry: BTreeMap<String, u64>,
    /// Unix second of the next look at withdrawn quests that still hold coins.
    next_sweep: u64,
}

/// A withdrawn quest keeps the pay of its takers this long; then what they
/// never finished goes back to the town.
const HOLD_SECS: u64 = 7 * 24 * 60 * 60;
/// How often withdrawn quests are looked at.
const SWEEP_EVERY: u64 = 60 * 60;

/// What a database task tells the gateway.
pub enum WorldDone {
    Opened {
        quest: String,
        ok: bool,
    },
    Closed {
        quest: String,
        refunded: u64,
        destroyed: u64,
    },
    Taken {
        quest: String,
        cycle: Option<u32>,
    },
    /// A town's legitimacy changed (wages, a window, a quest done).
    Legitimacy {
        town: String,
        legitimacy: u16,
        /// Set by a pay of the guards.
        guards_paid: Option<u16>,
    },
    /// The treasuries, read from the database.
    Treasuries(Vec<(String, u64)>),
}

impl WorldQuests {
    /// Whether a signal is on now: high for its patience.
    pub(crate) fn is_on(&self, def: &defs::SignalDef) -> bool {
        self.signals.get(&def.id).is_some_and(|f| f.streak.on(def))
    }

    /// The quests on offer, sorted.
    fn ids(&self) -> Vec<String> {
        self.offered.keys().cloned().collect()
    }
}

impl Gateway {
    /// Reads the escrows once, before anyone enters: an offer survives a
    /// restart with what it had.
    pub(super) async fn load_world_quests(&mut self) {
        match self.repo.world_quests().await {
            Ok(rows) => {
                for WorldQuestRow {
                    quest,
                    open,
                    since,
                    cycle,
                    ..
                } in rows
                {
                    if open {
                        self.world.offered.insert(
                            quest,
                            OnOffer {
                                since,
                                cycle: u32::try_from(cycle).unwrap_or(u32::MAX),
                            },
                        );
                    }
                }
            }
            Err(e) => warn!(error = %e, "cannot read the world quests"),
        }
    }

    /// The quests on offer, to one zone (or every zone).
    pub(super) fn send_world_quests(&self, zone: Option<ZoneId>) {
        let ids = self.world.ids();
        let cmd = || ToZone::Command(Command::WorldQuests { ids: ids.clone() });
        match zone {
            Some(z) => self.to_zone(z, cmd()),
            None => {
                for z in self.zones.keys() {
                    self.to_zone(*z, cmd());
                }
            }
        }
    }

    /// What a zone measured at the end of a window.
    pub(super) fn on_signals(&mut self, zone: ZoneId, rows: Vec<(String, u64)>) {
        let now = login::now_unix();
        for (signal, value) in rows {
            self.world
                .values
                .entry(signal)
                .or_default()
                .insert(zone, (now, value));
        }
    }

    /// A zone is gone: what it last measured no longer counts.
    pub(super) fn forget_signals_of(&mut self, zone: ZoneId) {
        for by_zone in self.world.values.values_mut() {
            by_zone.remove(&zone);
        }
    }

    /// Players took or completed world quests in a zone.
    pub(super) fn on_world_quest_events(&mut self, events: Vec<(String, sim::WorldQuestEvent)>) {
        let at = login::now_unix();
        for (quest, event) in events {
            let repo = self.repo.clone();
            let done = self.done_tx.clone();
            match event {
                sim::WorldQuestEvent::Taken => {
                    tokio::spawn(async move {
                        let cycle = repo.world_quest_take(quest.clone()).await.unwrap_or_else(|e| {
                            warn!(%quest, error = %e, "a taker of a world quest was not counted");
                            None
                        });
                        let _ = done.send(Done::World(WorldDone::Taken { quest, cycle }));
                    });
                }
                sim::WorldQuestEvent::Paid(coins) => {
                    self.quest_paid_legitimacy(&quest, at);
                    tokio::spawn(async move {
                        match repo.world_quest_pay(at, quest.clone(), coins).await {
                            Ok(0) => {}
                            Ok(lacking) => {
                                warn!(%quest, lacking, "a world quest paid more than its escrow held")
                            }
                            Err(e) => warn!(%quest, error = %e, "the pay of a world quest was not written"),
                        }
                    });
                }
            }
        }
    }

    /// The answer of a database task.
    pub(super) fn on_world_done(&mut self, done: WorldDone) {
        let now = login::now_unix();
        match done {
            WorldDone::Opened { quest, ok } => {
                self.world.busy.remove(&quest);
                if ok {
                    info!(%quest, "a world quest is on offer");
                    self.tell_quest("system.world_quest_on", &quest);
                    self.world.offered.insert(quest, OnOffer { since: now, cycle: 0 });
                    self.send_world_quests(None);
                } else if let Some(w) = self.cfg_catalog_world(&quest) {
                    // The town cannot pay yet: try again in a window.
                    let wait = self.window_of(&w.signal);
                    self.world.retry.insert(quest, now.saturating_add(wait));
                }
            }
            WorldDone::Closed {
                quest,
                refunded,
                destroyed,
            } => {
                self.world.busy.remove(&quest);
                self.world.offered.remove(&quest);
                info!(%quest, refunded, destroyed, "a world quest was withdrawn");
                self.tell_quest("system.world_quest_off", &quest);
                self.send_world_quests(None);
            }
            WorldDone::Legitimacy {
                town,
                legitimacy,
                guards_paid,
            } => {
                let run = self.towns.states.entry(town).or_default();
                run.legitimacy = Some(legitimacy);
                if guards_paid.is_some() {
                    run.guards_paid = guards_paid;
                }
                self.send_towns(None);
            }
            WorldDone::Treasuries(rows) => self.towns.treasuries = rows.into_iter().collect(),
            WorldDone::Taken { quest, cycle } => {
                if let (Some(c), Some(o)) = (cycle, self.world.offered.get_mut(&quest)) {
                    o.cycle = c;
                }
            }
        }
    }

    /// A line to everyone with the name of the quest.
    fn tell_quest(&self, key: &str, quest: &str) {
        let content = crate::content::slot_get(&self.cfg.slot);
        if let Some((_, q)) = content.catalog.quest_by_name(quest) {
            self.tell_everyone(key, vec![Arg::Ref(Box::new(TextRef::new(q.name)))]);
        }
    }

    /// A completed world quest lifts the legitimacy of the town that paid it.
    fn quest_paid_legitimacy(&self, quest: &str, at: u64) {
        let content = crate::content::slot_get(&self.cfg.slot);
        let Some(w) = content
            .catalog
            .quest_by_name(quest)
            .and_then(|(_, q)| q.world().cloned())
        else {
            return;
        };
        let Some(legit) = content
            .catalog
            .towns()
            .iter()
            .find(|t| t.id == w.town)
            .and_then(|t| t.legitimacy)
        else {
            return;
        };
        if legit.quest_completed == 0 {
            return;
        }
        let (repo, done, town) = (self.repo.clone(), self.done_tx.clone(), w.town);
        tokio::spawn(async move {
            let delta = i32::from(legit.quest_completed);
            if let Ok(l) = repo
                .town_legitimacy_add(at, town.clone(), delta, legit.start, false)
                .await
            {
                let _ = done.send(Done::World(WorldDone::Legitimacy {
                    town,
                    legitimacy: l,
                    guards_paid: None,
                }));
            }
        });
    }

    fn cfg_catalog_world(&self, quest: &str) -> Option<defs::WorldOffer> {
        let content = crate::content::slot_get(&self.cfg.slot);
        content
            .catalog
            .quest_by_name(quest)
            .and_then(|(_, q)| q.world().cloned())
    }

    /// The window of a signal, in seconds (a minute when it is gone).
    fn window_of(&self, signal: &str) -> u64 {
        let content = crate::content::slot_get(&self.cfg.slot);
        content
            .catalog
            .signals()
            .iter()
            .find(|s| s.id == signal)
            .map_or(60, |s| u64::from(s.window_secs))
    }

    /// Once a second: closes the windows that ended, then opens and
    /// withdraws world quests.
    pub(super) fn world_quests_second(&mut self, now: u64) {
        let content = crate::content::slot_get(&self.cfg.slot);
        let cat = &content.catalog;
        // The windows that ended: one step of each signal's streak.
        let mut measured: Vec<(String, u64, u16, u16)> = Vec::new();
        for def in cat.signals() {
            let follow = self.world.signals.entry(def.id.clone()).or_default();
            let window = u64::from(def.window_secs);
            if follow.next == 0 {
                follow.next = now.saturating_add(window);
                continue;
            }
            if now < follow.next {
                continue;
            }
            follow.next = now.saturating_add(window);
            let sum = if let defs::Measure::TownStat { town, stat } = &def.measure {
                // The gateway keeps a town's numbers itself.
                match self.towns.stat(town, *stat) {
                    Some(v) => v,
                    None => continue,
                }
            } else {
                // Zones that stopped reporting (down, or no longer hold the
                // content) do not count after three windows.
                let fresh: Vec<u64> = self
                    .world
                    .values
                    .get(&def.id)
                    .into_iter()
                    .flatten()
                    .filter(|(_, (at, _))| now.saturating_sub(*at) <= window.saturating_mul(3))
                    .map(|(_, (_, v))| *v)
                    .collect();
                if fresh.is_empty() {
                    continue;
                }
                fresh.iter().fold(0u64, |a, v| a.saturating_add(*v))
            };
            follow.streak.step(def, def.high(sum));
            measured.push((def.id.clone(), sum, follow.streak.high, follow.streak.calm));
        }
        self.world
            .signals
            .retain(|id, _| cat.signals().iter().any(|s| s.id == *id));
        if !measured.is_empty() {
            let repo = self.repo.clone();
            tokio::spawn(async move {
                if let Err(e) = repo.signals_save(now, measured).await {
                    warn!(error = %e, "signal values not written");
                }
            });
        }
        // Withdrawn quests whose takers never came back give their coins
        // back to the town.
        if now >= self.world.next_sweep {
            self.world.next_sweep = now.saturating_add(SWEEP_EVERY);
            let towns: BTreeMap<String, (u64, u64)> = cat
                .towns()
                .iter()
                .map(|t| (t.id.clone(), (t.treasury, t.ceiling)))
                .collect();
            let repo = self.repo.clone();
            tokio::spawn(async move {
                let Ok(rows) = repo.world_quests().await else {
                    return;
                };
                for w in rows
                    .iter()
                    .filter(|w| !w.open && w.since.saturating_add(HOLD_SECS) <= now)
                {
                    let (start, ceiling) = towns.get(&w.town).copied().unwrap_or((0, u64::MAX));
                    match repo
                        .world_quest_release(now, w.quest.clone(), start, ceiling)
                        .await
                    {
                        Ok((refunded, _)) => {
                            info!(quest = %w.quest, refunded, "the pay of takers who never finished went back to the town");
                        }
                        Err(e) => {
                            warn!(quest = %w.quest, error = %e, "a withdrawn world quest was not released")
                        }
                    }
                }
            });
        }
        // The quests.
        for q in cat.quests() {
            let Some(w) = q.world() else { continue };
            if self.world.busy.contains(&q.id) {
                continue;
            }
            let Some(def) = cat.signals().iter().find(|s| s.id == w.signal) else {
                continue;
            };
            let streak = self
                .world
                .signals
                .get(&def.id)
                .map(|f| f.streak)
                .unwrap_or_default();
            let town = cat.towns().iter().find(|t| t.id == w.town);
            if let Some(on) = self.world.offered.get(&q.id) {
                let expired = now >= on.since.saturating_add(u64::from(w.expires_secs));
                let calm = streak.calm >= u16::from(w.withdraw_after);
                let full = on.cycle >= w.max_takers;
                if expired || calm || full {
                    self.world.busy.insert(q.id.clone());
                    let (repo, done, quest) = (self.repo.clone(), self.done_tx.clone(), q.id.clone());
                    let (start, ceiling) = town.map_or((0, u64::MAX), |t| (t.treasury, t.ceiling));
                    tokio::spawn(async move {
                        let (refunded, destroyed) = repo
                            .world_quest_close(now, quest.clone(), start, ceiling)
                            .await
                            .unwrap_or_else(|e| {
                                warn!(%quest, error = %e, "a world quest was not withdrawn");
                                (0, 0)
                            });
                        let _ = done.send(Done::World(WorldDone::Closed {
                            quest,
                            refunded,
                            destroyed,
                        }));
                    });
                }
            } else if streak.on(def)
                && let Some(town) = town
                && self.world.retry.get(&q.id).is_none_or(|t| now >= *t)
            {
                self.world.busy.insert(q.id.clone());
                let (repo, done, quest) = (self.repo.clone(), self.done_tx.clone(), q.id.clone());
                let (town_id, start, ceiling) = (town.id.clone(), town.treasury, town.ceiling);
                let (each, capacity) = (q.coins(), w.max_takers);
                tokio::spawn(async move {
                    let ok = repo
                        .world_quest_open(now, quest.clone(), town_id, start, ceiling, each, capacity)
                        .await
                        .unwrap_or_else(|e| {
                            warn!(%quest, error = %e, "a world quest was not offered");
                            false
                        });
                    let _ = done.send(Done::World(WorldDone::Opened { quest, ok }));
                });
            }
        }
    }
}
