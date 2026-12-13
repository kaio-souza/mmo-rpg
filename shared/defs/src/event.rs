//! Events (`content/events/<id>.ron`): a shock that lasts a while. The
//! designer starts or stops one live from the editor; while it runs, its
//! laws are on in their towns and dialogues can ask `EventActive("<id>")`
//! ([D116](../../../docs/decisions.md)).
//!
//! ```ron
//! // content/events/harvest_fair.ron
//! (
//!     duration_secs: 3600,
//!     effects: [Law(town: "meadow_town", law: "tax_holiday"), Legitimacy(town: "meadow_town", delta: 50)],
//! )
//! ```
//!
//! Text: `event.<id>.name`.

use crate::npc::valid_id;
use base::TextId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Shortest and longest an event may last, in seconds.
pub const EVENT_SECS: (u32, u32) = (60, 7 * 24 * 60 * 60);
/// Most effects in one event.
pub const MAX_EVENT_EFFECTS: usize = 8;

/// What an event does (appended over time).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventEffect {
    /// The law is on in the town while the event runs.
    Law { town: String, law: String },
    /// The town's legitimacy moves once, when the event starts.
    Legitimacy { town: String, delta: i16 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventDef {
    pub id: String,
    /// `event.<id>.name`.
    pub name: TextId,
    pub duration_secs: u32,
    pub effects: Vec<EventEffect>,
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
pub(crate) enum EventEffectFile {
    Law {
        #[cfg_attr(feature = "editor", schemars(with = "crate::editor::TownRef"))]
        town: String,
        #[cfg_attr(feature = "editor", schemars(with = "crate::editor::LawRef"))]
        law: String,
    },
    Legitimacy {
        #[cfg_attr(feature = "editor", schemars(with = "crate::editor::TownRef"))]
        town: String,
        delta: i16,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct EventFile {
    pub duration_secs: u32,
    #[serde(default)]
    pub effects: Vec<EventEffectFile>,
}

pub fn event_name_key(id: &str) -> String {
    format!("event.{id}.name")
}

pub(crate) fn parse_event(id: &str, text: &str) -> Result<EventFile, String> {
    if !valid_id(id) {
        return Err(format!("event id `{id}` must be [a-z0-9_]"));
    }
    let f: EventFile = ron::from_str(text).map_err(|e| format!("{id}.ron: {e}"))?;
    if !(EVENT_SECS.0..=EVENT_SECS.1).contains(&f.duration_secs) {
        return Err(format!(
            "duration_secs goes from {} to {}",
            EVENT_SECS.0, EVENT_SECS.1
        ));
    }
    if f.effects.len() > MAX_EVENT_EFFECTS {
        return Err(format!("an event has at most {MAX_EVENT_EFFECTS} effects"));
    }
    Ok(f)
}

/// Events, checked, sorted by id. `has_law(town, law)` says whether the
/// town exists (the first lookup) and the law does; `legitimacy(town)`
/// whether the town has a legitimacy to move.
pub(crate) fn validate_events(
    files: &BTreeMap<String, String>,
    keys: &i18n::KeyTable,
    town_exists: impl Fn(&str) -> bool,
    law_exists: impl Fn(&str) -> bool,
    town_has_legitimacy: impl Fn(&str) -> bool,
    mut err: impl FnMut(String, String),
) -> Vec<EventDef> {
    let mut out = Vec::with_capacity(files.len());
    for (id, text) in files {
        let path = format!("events/{id}.ron");
        let f = match parse_event(id, text) {
            Ok(f) => f,
            Err(m) => {
                err(path, m);
                continue;
            }
        };
        let Some(name) = keys.id(&event_name_key(id)) else {
            err(path, format!("text `{}` missing", event_name_key(id)));
            continue;
        };
        let mut ok = true;
        let mut effects = Vec::with_capacity(f.effects.len());
        for e in &f.effects {
            match e {
                EventEffectFile::Law { town, law } => {
                    if !town_exists(town) {
                        err(path.clone(), format!("town `{town}` not found"));
                        ok = false;
                    }
                    if !law_exists(law) {
                        err(path.clone(), format!("law `{law}` not found"));
                        ok = false;
                    }
                    effects.push(EventEffect::Law {
                        town: town.clone(),
                        law: law.clone(),
                    });
                }
                EventEffectFile::Legitimacy { town, delta } => {
                    if !town_exists(town) {
                        err(path.clone(), format!("town `{town}` not found"));
                        ok = false;
                    } else if !town_has_legitimacy(town) {
                        err(path.clone(), format!("town `{town}` has no legitimacy"));
                        ok = false;
                    }
                    effects.push(EventEffect::Legitimacy {
                        town: town.clone(),
                        delta: *delta,
                    });
                }
            }
        }
        if ok {
            out.push(EventDef {
                id: id.clone(),
                name,
                duration_secs: f.duration_secs,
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
    fn parses_and_checks_an_event() {
        let ok = r#"(duration_secs: 3600, effects: [Law(town: "a", law: "b"), Legitimacy(town: "a", delta: -20)])"#;
        assert_eq!(parse_event("fair", ok).unwrap().effects.len(), 2);
        for bad in [
            r#"(duration_secs: 10)"#,
            r#"(duration_secs: 99999999)"#,
            r#"(duration_secs: 3600, colour: 1)"#,
        ] {
            assert!(parse_event("fair", bad).is_err(), "{bad}");
        }
    }
}
