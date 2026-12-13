//! Signals (`content/signals/<id>.ron`): a number the zones measure in the
//! world once per window, and when it counts as "high". A
//! [world quest](../../../docs/world-quests.md) is switched on by a signal
//! that stays high for `patience` windows in a row, and withdrawn when it
//! stays calm.
//!
//! ```ron
//! // content/signals/wolves_crowd.ron
//! (
//!     measure: MonstersAlive(monster: "wolf"),   // or PlayerDeaths; both take zone: Some("meadow"); or TownStat(town: "meadow_town", stat: Legitimacy)
//!     window_secs: 60,       // measured once per window
//!     threshold: 12,         // high means >= 12 (Above) or <= 12 (Below)
//!     direction: Above,
//!     patience: 3,           // windows in a row before it counts as on
//!     gap_tolerance: 1,      // calm windows a streak survives
//! )
//! ```
//!
//! The zones count, the gateway sums them (zones share no state, D11). The
//! window is written in seconds; the zone converts it to ticks.

use crate::npc::valid_id;
use base::{MonsterId, ZoneId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Ticks per second the content's seconds are converted with.
pub const TICKS_PER_SECOND: u64 = 20;
/// Shortest and longest window, in seconds.
pub const WINDOW_SECS: (u32, u32) = (5, 86_400);
/// The longest window, in seconds, as a tick factor.
pub const WINDOW_SECS_MAX: u64 = 86_400;
/// Most windows of patience or tolerance.
pub const MAX_WINDOWS: u8 = 100;

/// A number the gateway keeps about a town.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
pub enum TownStat {
    /// Coins in its treasury.
    Treasury,
    /// Its legitimacy, 0 to 1000 (the town must have `legitimacy`).
    Legitimacy,
}

/// What is measured (appended over time).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Measure {
    /// Monsters of this kind alive now, in one zone or in all of them.
    MonstersAlive {
        monster: MonsterId,
        zone: Option<ZoneId>,
    },
    /// Players who fell during the window.
    PlayerDeaths { zone: Option<ZoneId> },
    /// A number of a town; the gateway measures it, not the zones.
    TownStat { town: String, stat: TownStat },
}

/// Which side of the threshold is "high".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
pub enum Direction {
    /// A value at or above the threshold.
    #[default]
    Above,
    /// A value at or below the threshold.
    Below,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignalDef {
    pub id: String,
    pub measure: Measure,
    pub window_secs: u32,
    pub threshold: u64,
    pub direction: Direction,
    pub patience: u8,
    pub gap_tolerance: u8,
}

impl SignalDef {
    /// Whether `value` is high.
    pub fn high(&self, value: u64) -> bool {
        match self.direction {
            Direction::Above => value >= self.threshold,
            Direction::Below => value <= self.threshold,
        }
    }

    /// The window in simulation ticks.
    pub fn window_ticks(&self) -> u64 {
        u64::from(self.window_secs).saturating_mul(TICKS_PER_SECOND)
    }

    /// The zone the measure is limited to.
    pub fn zone(&self) -> Option<ZoneId> {
        match self.measure {
            Measure::MonstersAlive { zone, .. } | Measure::PlayerDeaths { zone } => zone,
            Measure::TownStat { .. } => None,
        }
    }

    /// The gateway measures it (the zones do not).
    pub fn is_town_stat(&self) -> bool {
        matches!(self.measure, Measure::TownStat { .. })
    }
}

/// The streak of a signal over the windows seen: how many windows in a row
/// it was high, and how many calm ones the streak has survived.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Streak {
    pub high: u16,
    pub calm: u16,
}

impl Streak {
    /// One more window with a value that is `high` or not.
    pub fn step(&mut self, def: &SignalDef, high: bool) {
        if high {
            self.high = self.high.saturating_add(1);
            self.calm = 0;
        } else {
            self.calm = self.calm.saturating_add(1);
            if self.calm > u16::from(def.gap_tolerance) {
                self.high = 0;
            }
        }
    }

    /// The signal is on: high for `patience` windows.
    pub fn on(&self, def: &SignalDef) -> bool {
        self.high >= u16::from(def.patience.max(1))
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
pub(crate) enum MeasureFile {
    MonstersAlive {
        #[cfg_attr(feature = "editor", schemars(with = "crate::editor::MonsterRef"))]
        monster: String,
        #[cfg_attr(feature = "editor", schemars(with = "Option<crate::editor::ZoneRef>"))]
        #[serde(default)]
        zone: Option<String>,
    },
    PlayerDeaths {
        #[cfg_attr(feature = "editor", schemars(with = "Option<crate::editor::ZoneRef>"))]
        #[serde(default)]
        zone: Option<String>,
    },
    TownStat {
        #[cfg_attr(feature = "editor", schemars(with = "crate::editor::TownRef"))]
        town: String,
        stat: TownStat,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct SignalFile {
    pub measure: MeasureFile,
    pub window_secs: u32,
    pub threshold: u64,
    #[serde(default)]
    pub direction: Direction,
    #[serde(default = "one")]
    pub patience: u8,
    #[serde(default)]
    pub gap_tolerance: u8,
}

fn one() -> u8 {
    1
}

pub(crate) fn parse_signal(id: &str, text: &str) -> Result<SignalFile, String> {
    if !valid_id(id) {
        return Err(format!("signal id `{id}` must be [a-z0-9_]"));
    }
    let f: SignalFile = ron::from_str(text).map_err(|e| format!("{id}.ron: {e}"))?;
    if !(WINDOW_SECS.0..=WINDOW_SECS.1).contains(&f.window_secs) {
        return Err(format!(
            "window_secs goes from {} to {}",
            WINDOW_SECS.0, WINDOW_SECS.1
        ));
    }
    if f.patience == 0 || f.patience > MAX_WINDOWS || f.gap_tolerance > MAX_WINDOWS {
        return Err(format!(
            "patience goes from 1 to {MAX_WINDOWS} and gap_tolerance from 0 to {MAX_WINDOWS}"
        ));
    }
    Ok(f)
}

/// Signals, checked, sorted by id. `monster_id` and `zone_id` find content
/// by name.
pub(crate) fn validate_signals(
    files: &BTreeMap<String, String>,
    monster_id: impl Fn(&str) -> Option<MonsterId>,
    zone_id: impl Fn(&str) -> Option<ZoneId>,
    towns: &[crate::TownDef],
    mut err: impl FnMut(String, String),
) -> Vec<SignalDef> {
    let mut out = Vec::with_capacity(files.len());
    for (id, text) in files {
        let path = format!("signals/{id}.ron");
        let f = match parse_signal(id, text) {
            Ok(f) => f,
            Err(m) => {
                err(path, m);
                continue;
            }
        };
        if let MeasureFile::TownStat { town, stat } = &f.measure {
            match towns.iter().find(|t| t.id == *town) {
                None => err(path, format!("town `{town}` not found")),
                Some(t) if *stat == TownStat::Legitimacy && t.legitimacy.is_none() => {
                    err(path, format!("town `{town}` has no legitimacy"));
                }
                Some(_) => out.push(SignalDef {
                    id: id.clone(),
                    measure: Measure::TownStat {
                        town: town.clone(),
                        stat: *stat,
                    },
                    window_secs: f.window_secs,
                    threshold: f.threshold,
                    direction: f.direction,
                    patience: f.patience,
                    gap_tolerance: f.gap_tolerance,
                }),
            }
            continue;
        }
        let (monster, zone_name) = match &f.measure {
            MeasureFile::MonstersAlive { monster, zone } => (Some(monster), zone),
            MeasureFile::PlayerDeaths { zone } => (None, zone),
            MeasureFile::TownStat { .. } => continue,
        };
        let mut ok = true;
        let zone = match zone_name.as_deref() {
            None => None,
            Some(name) => {
                let z = zone_id(name);
                if z.is_none() {
                    err(path.clone(), format!("zone `{name}` not found"));
                    ok = false;
                }
                z
            }
        };
        let measure = match monster {
            None => Measure::PlayerDeaths { zone },
            Some(name) => match monster_id(name) {
                Some(monster) => Measure::MonstersAlive { monster, zone },
                None => {
                    err(path.clone(), format!("monster `{name}` not found"));
                    continue;
                }
            },
        };
        if ok {
            out.push(SignalDef {
                id: id.clone(),
                measure,
                window_secs: f.window_secs,
                threshold: f.threshold,
                direction: f.direction,
                patience: f.patience,
                gap_tolerance: f.gap_tolerance,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(direction: Direction, patience: u8, gap: u8) -> SignalDef {
        SignalDef {
            id: "s".into(),
            measure: Measure::PlayerDeaths { zone: None },
            window_secs: 60,
            threshold: 10,
            direction,
            patience,
            gap_tolerance: gap,
        }
    }

    #[test]
    fn high_follows_the_direction() {
        assert!(def(Direction::Above, 1, 0).high(10));
        assert!(!def(Direction::Above, 1, 0).high(9));
        assert!(def(Direction::Below, 1, 0).high(10));
        assert!(!def(Direction::Below, 1, 0).high(11));
    }

    #[test]
    fn a_streak_needs_patience_and_survives_a_gap() {
        let d = def(Direction::Above, 3, 1);
        let mut s = Streak::default();
        s.step(&d, true);
        s.step(&d, true);
        assert!(!s.on(&d));
        s.step(&d, false); // one calm window: tolerated
        assert_eq!(s.high, 2);
        s.step(&d, true);
        assert!(s.on(&d));
        s.step(&d, false);
        s.step(&d, false); // two calm in a row: the streak is gone
        assert_eq!((s.high, s.on(&d)), (0, false));
    }

    #[test]
    fn parses_and_checks_the_numbers() {
        let ok = r#"(measure: MonstersAlive(monster: "wolf"), window_secs: 60, threshold: 12, patience: 3)"#;
        assert!(parse_signal("wolves", ok).is_ok());
        for bad in [
            r#"(measure: PlayerDeaths(), window_secs: 1, threshold: 1)"#,
            r#"(measure: PlayerDeaths(), window_secs: 60, threshold: 1, patience: 0)"#,
            r#"(measure: PlayerDeaths(), window_secs: 60, threshold: 1, colour: 1)"#,
        ] {
            assert!(parse_signal("deaths", bad).is_err(), "{bad}");
        }
        assert!(parse_signal("Bad", ok).is_err());
    }
}
