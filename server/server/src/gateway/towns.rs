//! Town treasuries: the gateway is the only writer. Zones report the taxes
//! their shops and trades took; they are summed per town and put in the
//! treasury in one transaction, and what a ceiling does not hold is
//! destroyed ([D113](../../../docs/decisions.md)).

use super::world_quests::WorldDone;
use super::*;
use std::collections::BTreeMap;

impl Gateway {
    pub(super) fn collect_taxes(&mut self, rows: Vec<(String, sim::TaxKind, u64)>) {
        let content = crate::content::slot_get(&self.cfg.slot);
        let at = login::now_unix();
        let mut by_town: BTreeMap<String, Vec<(String, u64)>> = BTreeMap::new();
        for (town, kind, amount) in rows {
            by_town
                .entry(town)
                .or_default()
                .push((kind.name().to_owned(), amount));
        }
        // Donations make the people trust the town more.
        for (town, taxes) in &by_town {
            let given: u64 = taxes
                .iter()
                .filter(|(flow, _)| flow == sim::TaxKind::Donation.name())
                .map(|(_, n)| *n)
                .sum();
            let legit = content
                .catalog
                .towns()
                .iter()
                .find(|t| t.id == *town)
                .and_then(|t| t.legitimacy);
            if let Some(l) = legit
                && l.donation_unit > 0
                && l.donation_gain > 0
                && given > 0
            {
                let gain = given / u64::from(l.donation_unit) * u64::from(l.donation_gain);
                let delta = i32::try_from(gain).unwrap_or(i32::MAX);
                let (repo, done, id) = (self.repo.clone(), self.done_tx.clone(), town.clone());
                tokio::spawn(async move {
                    if let Ok(now_legit) = repo
                        .town_legitimacy_add(at, id.clone(), delta, l.start, false)
                        .await
                    {
                        let _ = done.send(Done::World(WorldDone::Legitimacy {
                            town: id,
                            legitimacy: now_legit,
                            guards_paid: None,
                        }));
                    }
                });
            }
        }
        for (town, taxes) in by_town {
            let Some(def) = content.catalog.towns().iter().find(|t| t.id == town) else {
                // Content changed under the report: the town is gone.
                warn!(%town, "taxes for a town that no longer exists: dropped");
                continue;
            };
            let (start, ceiling) = (def.treasury, def.ceiling);
            let repo = self.repo.clone();
            tokio::spawn(async move {
                match repo.town_collect(at, town.clone(), start, ceiling, taxes).await {
                    Ok(0) => {}
                    Ok(over) => info!(%town, over, "the treasury is full: the excess is destroyed"),
                    Err(e) => warn!(%town, error = %e, "taxes not saved"),
                }
            });
        }
    }
}

/// One town as the gateway follows it.
#[derive(Default)]
pub(crate) struct TownRun {
    /// `None` until read from the database or first needed.
    pub(crate) legitimacy: Option<u16>,
    /// Guards the last pay covered (`None`: all).
    pub(crate) guards_paid: Option<u16>,
    /// Unix second of the last guards' pay and of the last window (0: not
    /// started: the timer starts at the first second the town is seen).
    wage_at: u64,
    window_at: u64,
}

#[derive(Default)]
pub(crate) struct TownsLive {
    pub(crate) states: BTreeMap<String, TownRun>,
    pub(crate) treasuries: BTreeMap<String, u64>,
    /// What was last sent to the zones.
    sent: (Vec<sim::TownNow>, Vec<String>),
    /// Laws the designer switched live: `(town, law)` -> on.
    pub(crate) law_switch: BTreeMap<(String, String), bool>,
    /// Events running, by the unix second each ends.
    pub(crate) events: BTreeMap<String, u64>,
    /// Rows of the towns' policy tables that hold: `(town, row)` -> on.
    pub(crate) policy: BTreeMap<(String, usize), bool>,
    next_read: u64,
}

impl TownsLive {
    /// A number of a town, for a signal.
    pub(crate) fn stat(&self, town: &str, stat: defs::TownStat) -> Option<u64> {
        match stat {
            defs::TownStat::Treasury => self.treasuries.get(town).copied(),
            defs::TownStat::Legitimacy => self.states.get(town).and_then(|t| t.legitimacy).map(u64::from),
        }
    }
}

impl Gateway {
    /// Reads the towns' legitimacy and treasuries once, before anyone enters.
    pub(super) async fn load_towns(&mut self) {
        match self.repo.town_states().await {
            Ok(rows) => {
                for r in rows {
                    let t = self.towns.states.entry(r.town).or_default();
                    t.legitimacy = Some(r.legitimacy);
                    t.wage_at = r.wage_at;
                    t.window_at = r.window_at;
                    t.guards_paid = r.guards_paid;
                }
            }
            Err(e) => warn!(error = %e, "cannot read the towns' legitimacy"),
        }
        if let Ok(rows) = self.repo.town_treasuries().await {
            self.towns.treasuries = rows.into_iter().collect();
        }
        match self.repo.town_laws().await {
            Ok(rows) => {
                self.towns.law_switch = rows.into_iter().map(|(t, l, on)| ((t, l), on)).collect();
            }
            Err(e) => warn!(error = %e, "cannot read the live laws"),
        }
        match self.repo.town_policy().await {
            Ok(rows) => {
                self.towns.policy = rows
                    .into_iter()
                    .map(|(t, r, on)| ((t, usize::from(r)), on))
                    .collect();
            }
            Err(e) => warn!(error = %e, "cannot read the policy tables"),
        }
        match self.repo.live_events().await {
            Ok(rows) => self.towns.events = rows.into_iter().collect(),
            Err(e) => warn!(error = %e, "cannot read the running events"),
        }
    }

    /// The laws in force in a town: its file's list, the designer's live
    /// switches over it, and the laws of the events running.
    pub(super) fn laws_in(&self, town: &defs::TownDef, cat: &defs::ValidatedCatalog) -> Vec<String> {
        let mut on: std::collections::BTreeSet<String> = town.laws.iter().cloned().collect();
        // The town's own policy table: its rows that hold turn laws on.
        for (i, row) in town.policy.iter().enumerate() {
            if let defs::PolicyDo::Law(law) = &row.then
                && self
                    .towns
                    .policy
                    .get(&(town.id.clone(), i))
                    .copied()
                    .unwrap_or(false)
            {
                on.insert(law.clone());
            }
        }
        // The designer's live switches win over both.
        for ((t, law), set) in &self.towns.law_switch {
            if *t == town.id {
                if *set {
                    on.insert(law.clone());
                } else {
                    on.remove(law);
                }
            }
        }
        for ev in cat
            .events()
            .iter()
            .filter(|e| self.towns.events.contains_key(&e.id))
        {
            for effect in &ev.effects {
                if let defs::EventEffect::Law { town: t, law } = effect
                    && *t == town.id
                {
                    on.insert(law.clone());
                }
            }
        }
        on.into_iter().collect()
    }

    /// How a town treats the citizens of `home`: the last law in force that
    /// relates to it, or the town file's relation (D122).
    pub(super) fn stance_of(
        &self,
        town: &defs::TownDef,
        cat: &defs::ValidatedCatalog,
        home: &str,
    ) -> Option<defs::Stance> {
        self.laws_in(town, cat)
            .iter()
            .filter_map(|id| cat.laws().iter().find(|l| l.id == *id))
            .flat_map(|l| l.effects.iter())
            .filter_map(|e| match e {
                defs::LawEffect::Relate { town: t, stance } if t == home => Some(*stance),
                _ => None,
            })
            .next_back()
            .or_else(|| town.stance_to(home))
    }

    /// The foreign rate of a town as the zones apply it: the file's, or the
    /// last law in force that sets it (D121).
    pub(super) fn foreign_rate(
        &self,
        town: &defs::TownDef,
        cat: &defs::ValidatedCatalog,
        sort: defs::TaxSort,
    ) -> u16 {
        let file = match sort {
            defs::TaxSort::ForeignShop => town.foreign.shop_permille,
            defs::TaxSort::ForeignTrade => town.foreign.trade_permille,
            defs::TaxSort::Shop => town.taxes.shop_permille,
            defs::TaxSort::Trade => town.taxes.trade_permille,
        };
        self.laws_in(town, cat)
            .iter()
            .filter_map(|id| cat.laws().iter().find(|l| l.id == *id))
            .flat_map(|l| l.effects.iter())
            .filter_map(|e| match e {
                defs::LawEffect::TaxRate { kind, permille } if *kind == sort => Some(*permille),
                _ => None,
            })
            .next_back()
            .unwrap_or(file)
    }

    /// How each town stands (legitimacy, evasion, guards paid, laws) and the
    /// events running, to one zone (or to all when it changed since last told).
    pub(super) fn send_towns(&mut self, zone: Option<base::ZoneId>) {
        let content = crate::content::slot_get(&self.cfg.slot);
        let rows: Vec<sim::TownNow> = content
            .catalog
            .towns()
            .iter()
            .map(|t| {
                let run = self.towns.states.get(&t.id);
                let legitimacy = run
                    .and_then(|r| r.legitimacy)
                    .unwrap_or_else(|| t.legitimacy.map_or(defs::MAX_LEGITIMACY, |l| l.start));
                sim::TownNow {
                    town: t.id.clone(),
                    legitimacy,
                    evasion: t.evasion_at(legitimacy),
                    guards_paid: run
                        .and_then(|r| r.guards_paid)
                        .unwrap_or_else(|| t.guards.as_ref().map_or(0, |g| g.wanted)),
                    laws: self.laws_in(t, &content.catalog),
                    votes: self.council.open_in(&t.id),
                }
            })
            .collect();
        let events: Vec<String> = self.towns.events.keys().cloned().collect();
        let cmd = || {
            crate::zone_link::ToZone::Command(sim::Command::Towns {
                rows: rows.clone(),
                events: events.clone(),
            })
        };
        match zone {
            Some(z) => self.to_zone(z, cmd()),
            None if (&rows, &events) != (&self.towns.sent.0, &self.towns.sent.1) => {
                for z in self.zones.keys() {
                    self.to_zone(*z, cmd());
                }
            }
            None => {}
        }
        self.towns.sent = (rows, events);
    }

    /// The designer turns a law on or off in a town, live.
    pub(super) fn live_law(&mut self, town: &str, law: &str, on: bool) {
        let content = crate::content::slot_get(&self.cfg.slot);
        let cat = &content.catalog;
        let (Some(t), Some(l)) = (
            cat.towns().iter().find(|t| t.id == town),
            cat.laws().iter().find(|l| l.id == law),
        ) else {
            warn!(
                town,
                law, "a live law of a town or law that does not exist: ignored"
            );
            return;
        };
        let was = self.laws_in(t, cat).iter().any(|x| x == law);
        self.towns
            .law_switch
            .insert((town.to_owned(), law.to_owned()), on);
        let repo = self.repo.clone();
        let (tn, ln) = (town.to_owned(), law.to_owned());
        tokio::spawn(async move {
            if let Err(e) = repo.town_law_set(tn, ln, on).await {
                warn!(error = %e, "a live law was not saved");
            }
        });
        info!(town, law, on, "a law was switched");
        if was != on {
            let key = if on { "system.law_on" } else { "system.law_off" };
            self.tell_everyone(
                key,
                vec![
                    Arg::Ref(Box::new(TextRef::new(l.name))),
                    Arg::Ref(Box::new(TextRef::new(t.name))),
                ],
            );
        }
        self.send_towns(None);
    }

    /// The designer starts or stops an event, live.
    pub(super) fn live_event(&mut self, event: &str, start: bool) {
        let content = crate::content::slot_get(&self.cfg.slot);
        let cat = &content.catalog;
        let Some(ev) = cat.events().iter().find(|e| e.id == event) else {
            warn!(event, "a live event that does not exist: ignored");
            return;
        };
        let now = login::now_unix();
        let running = self.towns.events.contains_key(event);
        let repo = self.repo.clone();
        let name = Arg::Ref(Box::new(TextRef::new(ev.name)));
        if start {
            let ends = now.saturating_add(u64::from(ev.duration_secs));
            self.towns.events.insert(event.to_owned(), ends);
            let (r, e) = (repo.clone(), event.to_owned());
            tokio::spawn(async move {
                if let Err(err) = r.live_event_set(e, Some(ends)).await {
                    warn!(error = %err, "an event was not saved");
                }
            });
            if !running {
                self.tell_everyone("system.event_on", vec![name]);
                // What an event does once, when it starts.
                for effect in &ev.effects {
                    if let defs::EventEffect::Legitimacy { town, delta } = effect {
                        self.move_legitimacy(town, i32::from(*delta), now);
                    }
                }
            }
        } else if running {
            self.towns.events.remove(event);
            let e = event.to_owned();
            tokio::spawn(async move {
                if let Err(err) = repo.live_event_set(e, None).await {
                    warn!(error = %err, "an event was not saved");
                }
            });
            self.tell_everyone("system.event_off", vec![name]);
        }
        info!(event, start, "an event was switched");
        self.send_towns(None);
    }

    /// Moves a town's legitimacy (an event's start).
    fn move_legitimacy(&self, town: &str, delta: i32, at: u64) {
        let content = crate::content::slot_get(&self.cfg.slot);
        let Some(legit) = content
            .catalog
            .towns()
            .iter()
            .find(|t| t.id == town)
            .and_then(|t| t.legitimacy)
        else {
            return;
        };
        let (repo, done, id) = (self.repo.clone(), self.done_tx.clone(), town.to_owned());
        tokio::spawn(async move {
            if let Ok(l) = repo
                .town_legitimacy_add(at, id.clone(), delta, legit.start, false)
                .await
            {
                let _ = done.send(Done::World(WorldDone::Legitimacy {
                    town: id,
                    legitimacy: l,
                    guards_paid: None,
                }));
            }
        });
    }

    /// Whether a condition of a policy row holds for a town now.
    fn policy_holds(
        &self,
        town: &defs::TownDef,
        cat: &defs::ValidatedCatalog,
        cond: &defs::PolicyCond,
    ) -> bool {
        let treasury = self
            .towns
            .treasuries
            .get(&town.id)
            .copied()
            .unwrap_or(town.treasury);
        let legitimacy = self
            .towns
            .states
            .get(&town.id)
            .and_then(|t| t.legitimacy)
            .or_else(|| town.legitimacy.map(|l| l.start))
            .unwrap_or(defs::MAX_LEGITIMACY);
        let signal_on = |id: &str| {
            cat.signals()
                .iter()
                .find(|s| s.id == id)
                .is_some_and(|s| self.world.is_on(s))
        };
        match cond {
            defs::PolicyCond::TreasuryBelow(n) => treasury < *n,
            defs::PolicyCond::TreasuryAbove(n) => treasury > *n,
            defs::PolicyCond::LegitimacyBelow(n) => legitimacy < *n,
            defs::PolicyCond::LegitimacyAbove(n) => legitimacy > *n,
            defs::PolicyCond::SignalOn(id) => signal_on(id),
            defs::PolicyCond::SignalCalm(id) => !signal_on(id),
        }
    }

    /// Once a second, the policy tables: a row begins to hold when its `on`
    /// does and stops when its `off` does (or when `on` stops, without one).
    /// A law of a row is on while it holds; an event of a row starts once
    /// when it begins to hold.
    pub(super) fn policy_second(&mut self) {
        let content = crate::content::slot_get(&self.cfg.slot);
        let cat = &content.catalog;
        let mut changes: Vec<(String, usize, bool)> = Vec::new();
        for town in cat.towns() {
            for (i, row) in town.policy.iter().enumerate() {
                let cur = self
                    .towns
                    .policy
                    .get(&(town.id.clone(), i))
                    .copied()
                    .unwrap_or(false);
                let on = self.policy_holds(town, cat, &row.on);
                let next = if cur {
                    let stop = row.off.as_ref().map_or(!on, |o| self.policy_holds(town, cat, o));
                    !stop
                } else {
                    on
                };
                if next != cur {
                    changes.push((town.id.clone(), i, next));
                }
            }
        }
        for (town_id, i, next) in changes {
            let Some(town) = cat.towns().iter().find(|t| t.id == town_id) else {
                continue;
            };
            let Some(row) = town.policy.get(i) else { continue };
            let law = match &row.then {
                defs::PolicyDo::Law(l) => Some(l.clone()),
                defs::PolicyDo::Event(_) => None,
            };
            let before = law.as_ref().is_some_and(|l| self.laws_in(town, cat).contains(l));
            self.towns.policy.insert((town_id.clone(), i), next);
            let (repo, t) = (self.repo.clone(), town_id.clone());
            let row_no = u16::try_from(i).unwrap_or(u16::MAX);
            tokio::spawn(async move {
                if let Err(e) = repo.town_policy_set(t, row_no, next).await {
                    warn!(error = %e, "a policy row was not saved");
                }
            });
            info!(town = %town_id, row = i + 1, on = next, "a policy row changed");
            match &row.then {
                defs::PolicyDo::Law(l) => {
                    let after = self.laws_in(town, cat).contains(l);
                    if before != after
                        && let Some(def) = cat.laws().iter().find(|d| d.id == *l)
                    {
                        let key = if after { "system.law_on" } else { "system.law_off" };
                        self.tell_everyone(
                            key,
                            vec![
                                Arg::Ref(Box::new(TextRef::new(def.name))),
                                Arg::Ref(Box::new(TextRef::new(town.name))),
                            ],
                        );
                    }
                }
                defs::PolicyDo::Event(e) if next => self.live_event(e, true),
                defs::PolicyDo::Event(_) => {}
            }
        }
        self.send_towns(None);
    }

    /// Once a second: the guards' pay, the windows of legitimacy, and the
    /// treasuries the signals read.
    pub(super) fn towns_second(&mut self, now: u64) {
        self.policy_second();
        let content = crate::content::slot_get(&self.cfg.slot);
        let over: Vec<String> = self
            .towns
            .events
            .iter()
            .filter(|(_, ends)| now >= **ends)
            .map(|(e, _)| e.clone())
            .collect();
        for event in over {
            self.live_event(&event, false);
        }
        for town in content.catalog.towns() {
            let (Some(legit), guards) = (town.legitimacy, town.guards.clone()) else {
                continue;
            };
            let run = self.towns.states.entry(town.id.clone()).or_default();
            if run.legitimacy.is_none() {
                run.legitimacy = Some(legit.start);
            }
            let (start, ceiling) = (town.treasury, town.ceiling);
            if run.window_at == 0 {
                run.window_at = now;
            } else if now >= run.window_at.saturating_add(u64::from(legit.window_secs)) {
                run.window_at = now;
                // Drifts back toward where it started when nothing else moves it.
                let have = run.legitimacy.unwrap_or(legit.start);
                let step = i32::from(legit.recover_per_window);
                let delta = (i32::from(legit.start) - i32::from(have)).clamp(-step, step);
                if delta != 0 {
                    let (repo, done, id) = (self.repo.clone(), self.done_tx.clone(), town.id.clone());
                    tokio::spawn(async move {
                        if let Ok(l) = repo
                            .town_legitimacy_add(now, id.clone(), delta, legit.start, true)
                            .await
                        {
                            let _ = done.send(Done::World(WorldDone::Legitimacy {
                                town: id,
                                legitimacy: l,
                                guards_paid: None,
                            }));
                        }
                    });
                }
            }
            let Some(g) = guards else { continue };
            if run.wage_at == 0 {
                run.wage_at = now;
            } else if now >= run.wage_at.saturating_add(u64::from(g.pay_every_secs)) {
                run.wage_at = now;
                let (repo, done, id) = (self.repo.clone(), self.done_tx.clone(), town.id.clone());
                tokio::spawn(async move {
                    match repo
                        .town_wages(
                            now,
                            id.clone(),
                            start,
                            ceiling,
                            u64::from(g.wage),
                            g.wanted,
                            legit.unpaid_guard,
                            legit.start,
                        )
                        .await
                    {
                        Ok((paid, l)) => {
                            if paid < g.wanted {
                                info!(town = %id, paid, wanted = g.wanted, legitimacy = l, "the treasury could not pay every guard");
                            }
                            let _ = done.send(Done::World(WorldDone::Legitimacy {
                                town: id,
                                legitimacy: l,
                                guards_paid: Some(paid),
                            }));
                        }
                        Err(e) => warn!(town = %id, error = %e, "guards not paid"),
                    }
                });
            }
        }
        // The treasuries move with every tax: read them every few seconds.
        if now >= self.towns.next_read {
            self.towns.next_read = now.saturating_add(5);
            let (repo, done) = (self.repo.clone(), self.done_tx.clone());
            tokio::spawn(async move {
                if let Ok(rows) = repo.town_treasuries().await {
                    let _ = done.send(Done::World(WorldDone::Treasuries(rows)));
                }
            });
        }
    }
}
