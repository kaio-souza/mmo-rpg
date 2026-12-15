//! Laws (`content/laws/<id>.ron`): rules a town may have on. A law is a
//! closed block of effects, not a script. A town lists the laws it starts
//! with (`laws: ["..."]` in `towns/<id>.ron`); the designer turns one on or
//! off live from the editor, and an [event](crate::event) can turn one on
//! for a while ([D116](../../../docs/decisions.md)).
//!
//! ```ron
//! // content/laws/tax_holiday.ron
//! (effects: [TaxRate(kind: Shop, permille: 0), TaxRate(kind: Trade, permille: 0)])
//! ```
//!
//! Texts: `law.<id>.name` and `law.<id>.desc`.

use crate::npc::valid_id;
use base::{ItemId, TextId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Most effects in one law.
pub const MAX_LAW_EFFECTS: usize = 8;

/// Which tax a law sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
pub enum TaxSort {
    /// The share of an NPC shop purchase.
    Shop,
    /// The share of the coins in a player trade.
    Trade,
    /// What a player who is not a citizen of the town pays on top of a
    /// shop price ([D121](../../../docs/decisions.md)).
    ForeignShop,
    /// What a player who is not a citizen pays of the coins they receive
    /// in a trade, on top of the trade tax.
    ForeignTrade,
}

/// What a law does (appended over time).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LawEffect {
    /// The town's tax of this sort is `permille` thousandths, whatever its file says.
    TaxRate { kind: TaxSort, permille: u16 },
    /// The town's shops neither sell nor buy this item.
    BanItem(ItemId),
    /// Players cannot attack players in the town's zones, `Pvp` ground included.
    ForbidPvp,
    /// The town treats the citizens of `town` this way, whatever its file's
    /// `relations` say ([D122](../../../docs/decisions.md)); a motion, a policy
    /// row or an event can then make an alliance, a tariff or an embargo.
    Relate { town: String, stance: crate::Stance },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LawDef {
    pub id: String,
    /// `law.<id>.name`.
    pub name: TextId,
    /// `law.<id>.desc`.
    pub description: TextId,
    pub effects: Vec<LawEffect>,
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
pub(crate) enum LawEffectFile {
    TaxRate {
        kind: TaxSort,
        permille: u16,
    },
    BanItem(#[cfg_attr(feature = "editor", schemars(with = "crate::editor::ItemRef"))] String),
    ForbidPvp,
    Relate {
        #[cfg_attr(feature = "editor", schemars(with = "crate::editor::TownRef"))]
        town: String,
        stance: crate::Stance,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct LawFile {
    pub effects: Vec<LawEffectFile>,
}

pub fn law_name_key(id: &str) -> String {
    format!("law.{id}.name")
}

pub fn law_desc_key(id: &str) -> String {
    format!("law.{id}.desc")
}

pub(crate) fn parse_law(id: &str, text: &str) -> Result<LawFile, String> {
    if !valid_id(id) {
        return Err(format!("law id `{id}` must be [a-z0-9_]"));
    }
    let f: LawFile = ron::from_str(text).map_err(|e| format!("{id}.ron: {e}"))?;
    if f.effects.is_empty() || f.effects.len() > MAX_LAW_EFFECTS {
        return Err(format!("a law has 1 to {MAX_LAW_EFFECTS} effects"));
    }
    for e in &f.effects {
        if let LawEffectFile::TaxRate { permille, .. } = e
            && *permille > 1000
        {
            return Err(format!("TaxRate: {permille} thousandths; a rate is 0 to 1000"));
        }
        if let LawEffectFile::Relate {
            stance: crate::Stance::Tariff(t),
            ..
        } = e
            && (t.shop_permille > 1000 || t.trade_permille > 1000)
        {
            return Err("Relate: a tariff is 0 to 1000 thousandths".into());
        }
    }
    Ok(f)
}

/// Laws, checked, sorted by id.
pub(crate) fn validate_laws(
    files: &BTreeMap<String, String>,
    keys: &i18n::KeyTable,
    item_id: impl Fn(&str) -> Option<ItemId>,
    town_exists: impl Fn(&str) -> bool,
    mut err: impl FnMut(String, String),
) -> Vec<LawDef> {
    let mut out = Vec::with_capacity(files.len());
    for (id, text) in files {
        let path = format!("laws/{id}.ron");
        let f = match parse_law(id, text) {
            Ok(f) => f,
            Err(m) => {
                err(path, m);
                continue;
            }
        };
        let (Some(name), Some(description)) = (keys.id(&law_name_key(id)), keys.id(&law_desc_key(id))) else {
            err(
                path,
                format!("texts `{}` and `{}` missing", law_name_key(id), law_desc_key(id)),
            );
            continue;
        };
        let mut ok = true;
        let mut effects = Vec::with_capacity(f.effects.len());
        for e in &f.effects {
            match e {
                LawEffectFile::TaxRate { kind, permille } => effects.push(LawEffect::TaxRate {
                    kind: *kind,
                    permille: *permille,
                }),
                LawEffectFile::BanItem(item) => match item_id(item) {
                    Some(i) => effects.push(LawEffect::BanItem(i)),
                    None => {
                        err(path.clone(), format!("item `{item}` not found"));
                        ok = false;
                    }
                },
                LawEffectFile::ForbidPvp => effects.push(LawEffect::ForbidPvp),
                LawEffectFile::Relate { town, stance } => {
                    if town_exists(town) {
                        effects.push(LawEffect::Relate {
                            town: town.clone(),
                            stance: *stance,
                        });
                    } else {
                        err(path.clone(), format!("Relate: town `{town}` not found"));
                        ok = false;
                    }
                }
            }
        }
        if ok {
            out.push(LawDef {
                id: id.clone(),
                name,
                description,
                effects,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_checks_a_law() {
        let ok = r#"(effects: [TaxRate(kind: Shop, permille: 0), BanItem("poison"), ForbidPvp])"#;
        assert_eq!(parse_law("holiday", ok).unwrap().effects.len(), 3);
        for bad in [
            r#"(effects: [])"#,
            r#"(effects: [TaxRate(kind: Shop, permille: 1001)])"#,
            r#"(effects: [ForbidPvp], colour: 1)"#,
        ] {
            assert!(parse_law("holiday", bad).is_err(), "{bad}");
        }
        assert!(parse_law("Bad", ok).is_err());
    }
}
