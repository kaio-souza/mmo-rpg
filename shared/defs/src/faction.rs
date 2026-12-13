//! Factions (`content/factions/<id>.ron`): groups a character has a standing
//! with, -1000 to 1000, kept in the character's sheet. Dialogues move it
//! (`FactionChange`) and read it (`FactionStanding`), so what an NPC says or
//! offers follows how a character treats its people ([D117](../../../docs/decisions.md)).
//!
//! ```ron
//! // content/factions/meadow_folk.ron
//! (start: 0)       // the standing of a character who never did anything for or against them
//! ```
//!
//! Text: `faction.<id>.name`.

use crate::npc::valid_id;
use base::TextId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Standing goes from `-STANDING_MAX` to `STANDING_MAX`.
pub const STANDING_MAX: i32 = 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactionDef {
    pub id: String,
    /// `faction.<id>.name`.
    pub name: TextId,
    pub start: i32,
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct FactionFile {
    /// The standing of a character who has done nothing yet.
    #[serde(default)]
    pub start: i32,
}

pub fn faction_name_key(id: &str) -> String {
    format!("faction.{id}.name")
}

pub(crate) fn parse_faction(id: &str, text: &str) -> Result<FactionFile, String> {
    if !valid_id(id) {
        return Err(format!("faction id `{id}` must be [a-z0-9_]"));
    }
    let f: FactionFile = ron::from_str(text).map_err(|e| format!("{id}.ron: {e}"))?;
    if f.start.abs() > STANDING_MAX {
        return Err(format!("start goes from -{STANDING_MAX} to {STANDING_MAX}"));
    }
    Ok(f)
}

/// Factions, checked, sorted by id.
pub(crate) fn validate_factions(
    files: &BTreeMap<String, String>,
    keys: &i18n::KeyTable,
    mut err: impl FnMut(String, String),
) -> Vec<FactionDef> {
    let mut out = Vec::with_capacity(files.len());
    for (id, text) in files {
        let path = format!("factions/{id}.ron");
        let f = match parse_faction(id, text) {
            Ok(f) => f,
            Err(m) => {
                err(path, m);
                continue;
            }
        };
        let Some(name) = keys.id(&faction_name_key(id)) else {
            err(path, format!("text `{}` missing", faction_name_key(id)));
            continue;
        };
        out.push(FactionDef {
            id: id.clone(),
            name,
            start: f.start,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_checks_a_faction() {
        assert_eq!(parse_faction("folk", "(start: -20)").unwrap().start, -20);
        assert_eq!(parse_faction("folk", "()").unwrap().start, 0);
        assert!(parse_faction("folk", "(start: 1001)").is_err());
        assert!(parse_faction("folk", "(colour: 1)").is_err());
        assert!(parse_faction("Folk", "()").is_err());
    }
}
