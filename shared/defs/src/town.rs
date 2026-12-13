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
}

impl TownDef {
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
    Ok(f)
}

/// Towns, checked, sorted by id. `zone_id` finds a zone by name; a zone
/// belongs to one town at most.
pub(crate) fn validate_towns(
    files: &BTreeMap<String, String>,
    keys: &i18n::KeyTable,
    zone_id: impl Fn(&str) -> Option<ZoneId>,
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
    fn a_share_rounds_down_and_never_overflows() {
        assert_eq!(TownDef::share(1000, 50), 50);
        assert_eq!(TownDef::share(19, 50), 0);
        assert_eq!(TownDef::share(u64::MAX, 1000), u64::MAX);
        assert_eq!(TownDef::share(100, 5000), 100);
    }
}
