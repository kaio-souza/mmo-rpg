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
    /// Unix second of the last guards' pay and of the last window (0: not
    /// started: the timer starts at the first second the town is seen).
    wage_at: u64,
    window_at: u64,
}

#[derive(Default)]
pub(crate) struct TownsLive {
    pub(crate) states: BTreeMap<String, TownRun>,
    pub(crate) treasuries: BTreeMap<String, u64>,
    /// The evasion last sent to the zones, by town.
    sent: BTreeMap<String, u16>,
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
                }
            }
            Err(e) => warn!(error = %e, "cannot read the towns' legitimacy"),
        }
        if let Ok(rows) = self.repo.town_treasuries().await {
            self.towns.treasuries = rows.into_iter().collect();
        }
    }

    /// Thousandths of tax each town's people evade now, to one zone (or all).
    pub(super) fn send_evasion(&mut self, zone: Option<base::ZoneId>) {
        let content = crate::content::slot_get(&self.cfg.slot);
        let rows: Vec<(String, u16)> = content
            .catalog
            .towns()
            .iter()
            .filter_map(|t| {
                let legit = self.towns.states.get(&t.id)?.legitimacy?;
                let e = t.evasion_at(legit);
                (e > 0).then(|| (t.id.clone(), e))
            })
            .collect();
        let current: BTreeMap<String, u16> = rows.iter().cloned().collect();
        let cmd = || crate::zone_link::ToZone::Command(sim::Command::TownEvasion { rows: rows.clone() });
        match zone {
            Some(z) => self.to_zone(z, cmd()),
            None if current != self.towns.sent => {
                for z in self.zones.keys() {
                    self.to_zone(*z, cmd());
                }
            }
            None => {}
        }
        self.towns.sent = current;
    }

    /// Once a second: the guards' pay, the windows of legitimacy, and the
    /// treasuries the signals read.
    pub(super) fn towns_second(&mut self, now: u64) {
        let content = crate::content::slot_get(&self.cfg.slot);
        for town in content.catalog.towns() {
            let (Some(legit), guards) = (town.legitimacy, town.guards) else {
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
