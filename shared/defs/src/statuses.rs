//! Statuses (`content/statuses/<id>.ron`): what a blow leaves on whoever
//! it hits, by name ("Burning", "Frozen"), each built on one of the
//! engine's effects ([`StatusKind`]: poison, stun, slow). Techniques and
//! monster phases pick a status from this list and set how long and how
//! strong.
//!
//! ```ron
//! // content/statuses/burning.ron
//! (effect: Poison)
//! ```
//!
//! Texts: `status.<id>.name` (told to the player: "Burning for 5 s") and
//! `status.<id>.desc`. Two statuses of the same effect replace each other
//! on a target.

use crate::StatusKind;
use crate::npc::valid_id;
use base::TextId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusDef {
    pub id: String,
    /// `status.<id>.name`.
    pub name: TextId,
    /// `status.<id>.desc`.
    pub description: TextId,
    pub effect: StatusKind,
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct StatusFile {
    /// What it does: Poison loses HP every second, Stun stops the target,
    /// Slow spaces its blows.
    pub effect: StatusKind,
}

pub fn status_name_key(id: &str) -> String {
    format!("status.{id}.name")
}

pub fn status_desc_key(id: &str) -> String {
    format!("status.{id}.desc")
}

/// Statuses, checked, sorted by id.
pub(crate) fn validate_statuses(
    files: &BTreeMap<String, String>,
    keys: &i18n::KeyTable,
    mut err: impl FnMut(String, String),
) -> Vec<StatusDef> {
    let mut out = Vec::with_capacity(files.len());
    for (id, text) in files {
        let path = format!("statuses/{id}.ron");
        if !valid_id(id) {
            err(path, format!("status id `{id}` must be [a-z0-9_]"));
            continue;
        }
        let f: StatusFile = match ron::from_str(text) {
            Ok(f) => f,
            Err(e) => {
                err(path, e.to_string());
                continue;
            }
        };
        let (n, d) = (status_name_key(id), status_desc_key(id));
        let (Some(name), Some(description)) = (keys.id(&n), keys.id(&d)) else {
            err(path, format!("needs the text keys `{n}` and `{d}`"));
            continue;
        };
        out.push(StatusDef {
            id: id.clone(),
            name,
            description,
            effect: f.effect,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_need_an_effect_and_texts() {
        let keys = i18n::KeyTable::from_source(&[(
            "s.ron",
            r#"{ "status.burning.name": "Burning", "status.burning.desc": "Hurts" }"#,
        )])
        .unwrap();
        let mut files = BTreeMap::new();
        files.insert("burning".to_owned(), "(effect: Poison)".to_owned());
        files.insert("frozen".to_owned(), "(effect: Stun)".to_owned());
        let mut errs = Vec::new();
        let out = validate_statuses(&files, &keys, |p, m| errs.push(format!("{p}: {m}")));
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].effect, StatusKind::Poison);
        assert!(errs[0].contains("status.frozen.name"), "{errs:?}");
    }
}
