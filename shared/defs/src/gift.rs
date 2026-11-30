//! Gifts at character creation (`content/creation/gifts.ron`), a "god's
//! gift": an optional list the player picks one from beside the look, a
//! starting technique or item. Off without the file or with
//! `enabled: false`, so a game turns it on from the editor.
//!
//! ```ron
//! (
//!     enabled: true,
//!     choices: [
//!         (id: "warrior", gift: Technique("cleave")),
//!         (id: "blade", gift: Item(item: "rusty_sword", qty: 1)),
//!     ],
//! )
//! ```
//!
//! Texts: `gift.<id>.name` and `gift.<id>.desc`. Ids only grow (a
//! character's gift is never taken back; the id just names the choice).

use crate::npc::valid_id;
use base::{ItemId, TechniqueId, TextId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Most choices in the list (positions travel as `u8`).
pub const MAX_GIFTS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gift {
    /// Learned at level 1, as if a trainer taught it.
    Technique(TechniqueId),
    /// In the backpack.
    Item { item: ItemId, qty: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GiftDef {
    pub id: String,
    /// `gift.<id>.name`.
    pub name: TextId,
    /// `gift.<id>.desc`.
    pub description: TextId,
    pub gift: Gift,
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) enum GiftFile {
    Technique(#[cfg_attr(feature = "editor", schemars(with = "crate::editor::TechniqueRef"))] String),
    Item {
        #[cfg_attr(feature = "editor", schemars(with = "crate::editor::ItemRef"))]
        item: String,
        #[serde(default = "one")]
        qty: u32,
    },
}

fn one() -> u32 {
    1
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct ChoiceFile {
    #[cfg_attr(feature = "editor", schemars(with = "crate::editor::GiftId"))]
    pub id: String,
    pub gift: GiftFile,
}

/// `creation/gifts.ron`.
#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct GiftsFile {
    /// The list shows at character creation.
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub choices: Vec<ChoiceFile>,
}

pub fn gift_name_key(id: &str) -> String {
    format!("gift.{id}.name")
}

pub fn gift_desc_key(id: &str) -> String {
    format!("gift.{id}.desc")
}

/// The choices, checked; empty when the list is off. `items` gives an
/// item's id, its stack size, whether it is unique per server and whether
/// it is bound.
pub(crate) fn validate_gifts(
    text: Option<&str>,
    keys: &i18n::KeyTable,
    techniques: &BTreeMap<String, TechniqueId>,
    items: impl Fn(&str) -> Option<(ItemId, u16, bool, bool)>,
    mut err: impl FnMut(String),
) -> Vec<GiftDef> {
    let Some(text) = text else {
        return Vec::new();
    };
    let file: GiftsFile = match ron::from_str(text) {
        Ok(f) => f,
        Err(e) => {
            err(e.to_string());
            return Vec::new();
        }
    };
    if file.choices.len() > MAX_GIFTS {
        err(format!("at most {MAX_GIFTS} choices"));
    }
    if file.enabled && file.choices.is_empty() {
        err("enabled with no choices: add one or turn it off".into());
    }
    let mut out: Vec<GiftDef> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for c in file.choices {
        let at = format!("choice `{}`", c.id);
        if !valid_id(&c.id) || seen.contains(&c.id) {
            err(format!("{at}: invalid or repeated id"));
            continue;
        }
        seen.push(c.id.clone());
        let gift = match &c.gift {
            GiftFile::Technique(t) => match techniques.get(t) {
                Some(id) => Gift::Technique(*id),
                None => {
                    err(format!("{at}: technique `{t}` not found"));
                    continue;
                }
            },
            GiftFile::Item { item, qty } => match items(item) {
                Some((_, _, true, _)) => {
                    err(format!(
                        "{at}: `{item}` is unique per server: it cannot be everyone's gift"
                    ));
                    continue;
                }
                // Free, a gift would move to another account: one player
                // with many accounts would gather every gift.
                Some((_, _, _, false)) => {
                    err(format!(
                        "{at}: `{item}` must be bound (binding: Character or Account), so a gift stays with who chose it"
                    ));
                    continue;
                }
                Some((id, stack, false, true)) if *qty >= 1 && *qty <= u32::from(stack.max(1)) => {
                    Gift::Item { item: id, qty: *qty }
                }
                Some((_, stack, _, _)) => {
                    err(format!(
                        "{at}: qty goes from 1 to {} (the item's stack)",
                        stack.max(1)
                    ));
                    continue;
                }
                None => {
                    err(format!("{at}: item `{item}` not found"));
                    continue;
                }
            },
        };
        let (name, desc) = (gift_name_key(&c.id), gift_desc_key(&c.id));
        let (Some(n), Some(d)) = (keys.id(&name), keys.id(&desc)) else {
            err(format!("{at}: needs the text keys `{name}` and `{desc}`"));
            continue;
        };
        out.push(GiftDef {
            id: c.id,
            name: n,
            description: d,
            gift,
        });
    }
    if file.enabled { out } else { Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys() -> i18n::KeyTable {
        let text = r#"{ "gift.a.name": "A", "gift.a.desc": "a", "gift.b.name": "B", "gift.b.desc": "b" }"#;
        i18n::KeyTable::from_source(&[("gifts.ron", text)]).unwrap()
    }

    fn run(text: &str) -> (Vec<GiftDef>, Vec<String>) {
        let mut techniques = BTreeMap::new();
        techniques.insert("cleave".to_owned(), TechniqueId::new(3));
        let mut errs = Vec::new();
        let items = |n: &str| match n {
            "sword" => Some((ItemId::new(1), 1, false, true)),
            "herb" => Some((ItemId::new(2), 50, false, true)),
            "relic" => Some((ItemId::new(3), 1, true, true)),
            "free" => Some((ItemId::new(4), 1, false, false)),
            _ => None,
        };
        let out = validate_gifts(Some(text), &keys(), &techniques, items, |e| errs.push(e));
        (out, errs)
    }

    #[test]
    fn choices_become_gifts() {
        let (g, e) = run(
            r#"(enabled: true, choices: [(id: "a", gift: Technique("cleave")), (id: "b", gift: Item(item: "herb", qty: 5))])"#,
        );
        assert!(e.is_empty(), "{e:?}");
        assert_eq!(g[0].gift, Gift::Technique(TechniqueId::new(3)));
        assert_eq!(
            g[1].gift,
            Gift::Item {
                item: ItemId::new(2),
                qty: 5
            }
        );
        let (off, e) = run(r#"(enabled: false, choices: [(id: "a", gift: Technique("cleave"))])"#);
        assert!(off.is_empty() && e.is_empty(), "off: checked, not offered");
    }

    #[test]
    fn problems() {
        let (_, e) = run(r#"(enabled: true, choices: [
                (id: "a", gift: Technique("nope")),
                (id: "b", gift: Item(item: "sword", qty: 2)),
                (id: "c", gift: Item(item: "relic")),
                (id: "a", gift: Item(item: "herb")),
            ])"#);
        assert_eq!(e.len(), 4, "{e:?}");
        let (_, e) = run("(enabled: true)");
        assert_eq!(e.len(), 1);
    }
}
