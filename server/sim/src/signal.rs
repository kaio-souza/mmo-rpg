//! Signals: what this zone measures for the world quests
//! (`signals/<id>.ron`). The zone only counts, once per window and on the
//! tick the window ends; the gateway sums every zone, keeps the streaks and
//! decides which world quests are on offer (`Command::WorldQuests`).
//! Windows are numbered by tick, so the count is deterministic.

use crate::fight::MonsterComp;
use crate::types::TickOutput;
use crate::zone::Zone;
use defs::Measure;

/// Deaths older than this are forgotten (the longest window, in ticks).
const KEEP_TICKS: u64 = defs::WINDOW_SECS_MAX * defs::TICKS_PER_SECOND;
/// Most deaths kept: a zone that loses more in a window reports this much.
const KEEP_DEATHS: usize = 4096;

/// A player fell now.
pub(crate) fn note_death(z: &mut Zone) {
    let now = z.tick.0;
    z.death_ticks.push(now);
    if z.death_ticks.len() > KEEP_DEATHS {
        z.death_ticks.remove(0);
    }
}

/// Reports the signals whose window ends this tick and hands the world
/// quest events of the tick to the output.
pub(crate) fn run(z: &mut Zone, out: &mut TickOutput) {
    out.world_quests.append(&mut z.world_events);
    out.council.append(&mut z.council_acts);
    for player in std::mem::take(&mut z.standing_dirty) {
        z.push_standing(player, out);
    }
    for (town, coins) in z.donations.drain(..) {
        out.taxes.push((town, crate::TaxKind::Donation, coins));
    }
    let now = z.tick.0;
    z.death_ticks.retain(|t| now.saturating_sub(*t) <= KEEP_TICKS);
    let content = z.content.clone();
    for def in content.catalog.signals() {
        // The gateway measures a town's numbers.
        if def.is_town_stat() {
            continue;
        }
        let window = def.window_ticks();
        if window == 0 || !now.is_multiple_of(window) {
            continue;
        }
        if def.zone().is_some_and(|zone| zone != z.zone_id()) {
            continue;
        }
        let value = match &def.measure {
            Measure::MonstersAlive { monster, .. } => z
                .world
                .query::<&MonsterComp>()
                .iter()
                .filter(|(_, m)| m.monster == *monster)
                .count() as u64,
            Measure::TownStat { .. } => continue,
            Measure::PlayerDeaths { .. } => z
                .death_ticks
                .iter()
                .filter(|t| now.saturating_sub(**t) < window)
                .count() as u64,
        };
        out.signals.push((def.id.clone(), value));
    }
}
