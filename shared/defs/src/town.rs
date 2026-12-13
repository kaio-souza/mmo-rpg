//! Towns (`content/towns/<id>.ron`): a treasury, taxes and a ceiling for the
//! zones a town holds ([towns](../../../docs/towns-and-politics.md)). A tax is
//! a share of what already changes hands there: of each NPC shop purchase
//! and of the coins a player trade moves. The share goes to the treasury
//! instead of being destroyed; prices do not change ([D56](../../../docs/decisions.md)).
//! Above the ceiling, the overflow is destroyed (a sink).
//!
//! ```ron
//! // content/towns/hollow.ron
//! (
//!     zones: ["meadow"],
//!     treasury: 5000,     // coins the town starts with
//!     ceiling: 200000,    // above it, the overflow is destroyed
//!     taxes: (shop_permille: 50, trade_permille: 20),
//! )
//! ```
//!
//! A town may also pay guards and have a legitimacy, which is how it falls
//! into (and climbs out of) a spiral: an empty treasury cannot pay the guards,
//! legitimacy falls, taxes are evaded, less is collected ([D115](../../../docs/decisions.md)).
//!
//! ```ron
//!     guards: Some((npc: Some("guard"), wanted: 4, wage: 20, pay_every_secs: 3600)),
//!     legitimacy: Some((start: 700, unpaid_guard: -15, quest_completed: 5, recover_per_window: 1, window_secs: 600)),
//!     evasion: [(below: 400, permille: 300), (below: 200, permille: 700)],
//! ```
//!
//! Text: `town.<id>.name`.

use crate::npc::valid_id;
use base::{TextId, ZoneId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Tax rates in thousandths (0..=1000).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct Taxes {
    /// Of each NPC shop purchase in the town's zones.
    pub shop_permille: u16,
    /// Of the coins each side gives in a player trade in the town's zones.
    pub trade_permille: u16,
}

/// Guards the town pays out of its treasury. The NPC that stands for them
/// (`npc`, placed in the town's zones like any NPC) is on duty in the share
/// of its places that the pay covers.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Guards {
    /// The NPC that stands for a guard (none: only paid, never seen).
    #[serde(default)]
    #[cfg_attr(feature = "editor", schemars(with = "Option<crate::editor::NpcRef>"))]
    pub npc: Option<String>,
    /// How many it pays.
    pub wanted: u16,
    /// Coins per guard per pay.
    pub wage: u32,
    /// Seconds between pays.
    pub pay_every_secs: u32,
}

/// How legitimacy moves (0..=1000).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Legitimacy {
    /// Where it starts and where it drifts back to.
    pub start: u16,
    /// Added for each guard left unpaid at a pay (negative).
    pub unpaid_guard: i16,
    /// Added when a world quest this town funded is completed.
    #[serde(default)]
    pub quest_completed: u16,
    /// Steps toward `start` each window when nothing else happens.
    #[serde(default)]
    pub recover_per_window: u16,
    /// Seconds per window.
    pub window_secs: u32,
    /// Every `donation_unit` coins donated to the town (`Donate`) add
    /// `donation_gain` (0: a donation only fills the treasury).
    #[serde(default)]
    pub donation_unit: u32,
    #[serde(default)]
    pub donation_gain: u16,
}

/// Taxes not collected while legitimacy is below `below`: the share goes
/// to the sink instead of the treasury.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Evasion {
    pub below: u16,
    /// Of the tax that is not collected (0 to 1000).
    pub permille: u16,
}

/// Legitimacy range.
pub const MAX_LEGITIMACY: u16 = 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TownDef {
    pub id: String,
    /// `town.<id>.name`.
    pub name: TextId,
    pub zones: Vec<ZoneId>,
    /// Coins the treasury starts with.
    pub treasury: u64,
    /// Above this the treasury overflows and the excess is destroyed.
    pub ceiling: u64,
    pub taxes: Taxes,
    pub guards: Option<Guards>,
    pub legitimacy: Option<Legitimacy>,
    /// By `below`, ascending.
    pub evasion: Vec<Evasion>,
    /// The laws it starts with (the designer turns them on and off live).
    pub laws: Vec<String>,
}

impl TownDef {
    /// The thousandths of a tax that are not collected at this legitimacy:
    /// of the lowest band the town is under.
    pub fn evasion_at(&self, legitimacy: u16) -> u16 {
        self.evasion
            .iter()
            .find(|e| legitimacy < e.below)
            .map_or(0, |e| e.permille)
    }

    /// The part of `amount` a tax of `permille` takes (rounded down).
    pub fn share(amount: u64, permille: u16) -> u64 {
        let p = u128::from(permille.min(1000));
        u64::try_from(u128::from(amount) * p / 1000).unwrap_or(0)
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct TownFile {
    /// The zones whose shops and trades pay this town's taxes.
    #[cfg_attr(feature = "editor", schemars(with = "Vec<crate::editor::ZoneRef>"))]
    pub zones: Vec<String>,
    /// Coins the treasury starts with.
    #[serde(default)]
    pub treasury: u64,
    /// Above this the overflow is destroyed.
    pub ceiling: u64,
    #[serde(default)]
    pub taxes: Taxes,
    /// Guards the town pays.
    #[serde(default)]
    pub guards: Option<Guards>,
    /// How its legitimacy moves.
    #[serde(default)]
    pub legitimacy: Option<Legitimacy>,
    /// Taxes evaded at low legitimacy.
    #[serde(default)]
    pub evasion: Vec<Evasion>,
    /// Laws in force from the start.
    #[serde(default)]
    #[cfg_attr(feature = "editor", schemars(with = "Vec<crate::editor::LawRef>"))]
    pub laws: Vec<String>,
}

pub fn town_name_key(id: &str) -> String {
    format!("town.{id}.name")
}

pub(crate) fn parse_town(id: &str, text: &str) -> Result<TownFile, String> {
    if !valid_id(id) {
        return Err(format!("town id `{id}` must be [a-z0-9_]"));
    }
    let f: TownFile = ron::from_str(text).map_err(|e| format!("{id}.ron: {e}"))?;
    if f.zones.is_empty() {
        return Err("a town holds at least one zone".into());
    }
    if f.ceiling == 0 {
        return Err("the ceiling must be at least 1".into());
    }
    if f.treasury > f.ceiling {
        return Err("the starting treasury is above the ceiling".into());
    }
    for (name, v) in [
        ("shop_permille", f.taxes.shop_permille),
        ("trade_permille", f.taxes.trade_permille),
    ] {
        if v > 1000 {
            return Err(format!("taxes.{name} is {v}: a rate is 0 to 1000 thousandths"));
        }
    }
    if let Some(g) = &f.guards
        && (g.wanted == 0 || g.wage == 0 || g.pay_every_secs < 10)
    {
        return Err("guards: wanted and wage at least 1, pay_every_secs at least 10".into());
    }
    if let Some(l) = &f.legitimacy {
        if l.start > MAX_LEGITIMACY || l.window_secs < 10 {
            return Err(format!(
                "legitimacy: start goes to {MAX_LEGITIMACY}, window_secs is at least 10"
            ));
        }
        if l.unpaid_guard > 0 {
            return Err("legitimacy: unpaid_guard is a loss (zero or negative)".into());
        }
    }
    if !f.evasion.is_empty() && f.legitimacy.is_none() {
        return Err("evasion needs legitimacy".into());
    }
    let mut last = 0;
    for e in &f.evasion {
        if e.permille > 1000 || e.below > MAX_LEGITIMACY || e.below <= last {
            return Err(
                "evasion: bands go by ascending `below` (1 to 1000) with a permille of 0 to 1000".into(),
            );
        }
        last = e.below;
    }
    Ok(f)
}

/// Towns, checked, sorted by id. `zone_id` finds a zone by name; a zone
/// belongs to one town at most.
pub(crate) fn validate_towns(
    files: &BTreeMap<String, String>,
    keys: &i18n::KeyTable,
    zone_id: impl Fn(&str) -> Option<ZoneId>,
    npc_exists: impl Fn(&str) -> bool,
    law_exists: impl Fn(&str) -> bool,
    mut err: impl FnMut(String, String),
) -> Vec<TownDef> {
    let mut out: Vec<TownDef> = Vec::with_capacity(files.len());
    let mut held: BTreeMap<ZoneId, String> = BTreeMap::new();
    for (id, text) in files {
        let path = format!("towns/{id}.ron");
        let f = match parse_town(id, text) {
            Ok(f) => f,
            Err(m) => {
                err(path, m);
                continue;
            }
        };
        let mut zones = Vec::new();
        let mut ok = true;
        for law in f.laws.iter().filter(|l| !law_exists(l)) {
            err(path.clone(), format!("law `{law}` not found"));
            ok = false;
        }
        if let Some(npc) = f.guards.as_ref().and_then(|g| g.npc.as_deref())
            && !npc_exists(npc)
        {
            err(path.clone(), format!("guards: npc `{npc}` not found"));
            ok = false;
        }
        for name in &f.zones {
            let Some(z) = zone_id(name) else {
                err(path.clone(), format!("zone `{name}` not found"));
                ok = false;
                continue;
            };
            if let Some(other) = held.get(&z) {
                err(
                    path.clone(),
                    format!("zone `{name}` already belongs to the town `{other}`"),
                );
                ok = false;
            } else {
                held.insert(z, id.clone());
                zones.push(z);
            }
        }
        let Some(name) = keys.id(&town_name_key(id)) else {
            err(path, format!("text `{}` missing", town_name_key(id)));
            continue;
        };
        if ok {
            out.push(TownDef {
                id: id.clone(),
                name,
                zones,
                treasury: f.treasury,
                ceiling: f.ceiling,
                taxes: f.taxes,
                guards: f.guards,
                legitimacy: f.legitimacy,
                evasion: f.evasion,
                laws: f.laws,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_checks_the_numbers() {
        let ok = r#"(zones: ["meadow"], treasury: 10, ceiling: 100, taxes: (shop_permille: 50))"#;
        let f = parse_town("hollow", ok).unwrap();
        assert_eq!(
            (
                f.treasury,
                f.ceiling,
                f.taxes.shop_permille,
                f.taxes.trade_permille
            ),
            (10, 100, 50, 0)
        );
        for bad in [
            r#"(zones: [], ceiling: 100)"#,
            r#"(zones: ["a"], ceiling: 0)"#,
            r#"(zones: ["a"], treasury: 101, ceiling: 100)"#,
            r#"(zones: ["a"], ceiling: 100, taxes: (shop_permille: 1001))"#,
            r#"(zones: ["a"], ceiling: 100, colour: 1)"#,
        ] {
            assert!(parse_town("hollow", bad).is_err(), "{bad}");
        }
        assert!(parse_town("Bad", ok).is_err());
    }

    #[test]
    fn guards_legitimacy_and_evasion_are_checked() {
        let ok = r#"(zones: ["a"], ceiling: 100,
            guards: Some((wanted: 2, wage: 5, pay_every_secs: 60)),
            legitimacy: Some((start: 700, unpaid_guard: -50, window_secs: 600)),
            evasion: [(below: 200, permille: 700), (below: 400, permille: 300)])"#;
        let f = parse_town("hollow", ok).unwrap();
        let town = TownDef {
            id: "hollow".into(),
            name: base::TextId::new(0),
            zones: Vec::new(),
            treasury: 0,
            ceiling: 100,
            taxes: Taxes::default(),
            guards: f.guards,
            legitimacy: f.legitimacy,
            evasion: f.evasion,
            laws: f.laws,
        };
        // The lowest band the town is under; none at 400 or more.
        assert_eq!(
            [100, 199, 200, 399, 400, 1000].map(|l| town.evasion_at(l)),
            [700, 700, 300, 300, 0, 0]
        );
        for bad in [
            r#"(zones: ["a"], ceiling: 100, guards: Some((wanted: 0, wage: 5, pay_every_secs: 60)))"#,
            r#"(zones: ["a"], ceiling: 100, legitimacy: Some((start: 1001, unpaid_guard: -1, window_secs: 60)))"#,
            r#"(zones: ["a"], ceiling: 100, legitimacy: Some((start: 500, unpaid_guard: 5, window_secs: 60)))"#,
            r#"(zones: ["a"], ceiling: 100, evasion: [(below: 400, permille: 300)])"#,
            r#"(zones: ["a"], ceiling: 100, legitimacy: Some((start: 500, unpaid_guard: -1, window_secs: 60)), evasion: [(below: 400, permille: 300), (below: 200, permille: 700)])"#,
        ] {
            assert!(parse_town("hollow", bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_share_rounds_down_and_never_overflows() {
        assert_eq!(TownDef::share(1000, 50), 50);
        assert_eq!(TownDef::share(19, 50), 0);
        assert_eq!(TownDef::share(u64::MAX, 1000), u64::MAX);
        assert_eq!(TownDef::share(100, 5000), 100);
    }
}
