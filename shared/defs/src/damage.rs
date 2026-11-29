//! Damage types: what a blow is made of (fire, frost, cutting...), and
//! what resists it.
//!
//! ```ron
//! // content/damage_types/fire.ron
//! (icon: "fire")
//! ```
//!
//! The name is the text `damage_type.<id>.name`. A game with no file in
//! `damage_types/` has only untyped blows, as before. Techniques, weapons
//! and monsters name the type of their blows; monsters, equipment and
//! titles name resistances in thousandths: 250 takes a quarter less,
//! 1000 is immunity, -500 is a weakness that takes half more.

use crate::npc::valid_id;
use base::{DamageTypeId, TextId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Highest resistance a single line may give (immunity).
pub const RESIST_MAX: i16 = 1000;
/// Lowest resistance a single line may give (double damage).
pub const RESIST_MIN: i16 = -1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DamageTypeDef {
    pub id: String,
    /// `damage_type.<id>.name`.
    pub name: TextId,
    /// Icon name (`assets/icons/`); empty: generic.
    pub icon: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct DamageTypeFile {
    /// Picture shown beside the type's name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[cfg_attr(feature = "editor", schemars(with = "crate::editor::IconRef"))]
    pub icon: String,
}

pub fn damage_type_name_key(id: &str) -> String {
    format!("damage_type.{id}.name")
}

pub(crate) fn parse_damage_type(id: &str, text: &str) -> Result<DamageTypeFile, String> {
    if !valid_id(id) {
        return Err(format!("damage type id `{id}` must be [a-z0-9_]"));
    }
    ron::from_str(text).map_err(|e| format!("{id}.ron: {e}"))
}

/// Ids of the damage types, positions in the sorted file list.
pub(crate) fn ids(files: &BTreeMap<String, String>) -> BTreeMap<String, DamageTypeId> {
    files
        .keys()
        .enumerate()
        .filter_map(|(i, k)| Some((k.clone(), DamageTypeId::new(u32::try_from(i).ok()?))))
        .collect()
}

/// A blow's type: empty is untyped.
pub(crate) fn resolve_type(
    name: &str,
    ids: &BTreeMap<String, DamageTypeId>,
) -> Result<Option<DamageTypeId>, String> {
    if name.is_empty() {
        return Ok(None);
    }
    ids.get(name)
        .copied()
        .map(Some)
        .ok_or_else(|| format!("damage type `{name}` not found"))
}

/// Resistances, each type at most once, sorted by type.
pub(crate) fn resolve_resist(
    list: &[(String, i16)],
    ids: &BTreeMap<String, DamageTypeId>,
) -> Result<Vec<(DamageTypeId, i16)>, String> {
    let mut out: Vec<(DamageTypeId, i16)> = Vec::with_capacity(list.len());
    for (name, permille) in list {
        let Some(&id) = ids.get(name) else {
            return Err(format!("resist: damage type `{name}` not found"));
        };
        check_resist(*permille)?;
        if out.iter().any(|(t, _)| *t == id) {
            return Err(format!("resist: damage type `{name}` twice"));
        }
        out.push((id, *permille));
    }
    out.sort_by_key(|(t, _)| *t);
    Ok(out)
}

pub(crate) fn check_resist(permille: i16) -> Result<(), String> {
    if !(RESIST_MIN..=RESIST_MAX).contains(&permille) || permille == 0 {
        return Err(format!(
            "resist: thousandths are {RESIST_MIN} to {RESIST_MAX}, never 0"
        ));
    }
    Ok(())
}

/// Damage types, checked (`content/damage_types/<id>.ron`), sorted by id.
pub(crate) fn validate_damage_types(
    files: &BTreeMap<String, String>,
    keys: &i18n::KeyTable,
    mut err: impl FnMut(String, String),
) -> Vec<DamageTypeDef> {
    let mut out = Vec::with_capacity(files.len());
    for (id, text) in files {
        let path = format!("damage_types/{id}.ron");
        let f = match parse_damage_type(id, text) {
            Ok(f) => f,
            Err(m) => {
                err(path, m);
                continue;
            }
        };
        let name = keys.id(&damage_type_name_key(id)).unwrap_or_else(|| {
            err(
                path.clone(),
                format!("no text key `{}`", damage_type_name_key(id)),
            );
            TextId::new(0)
        });
        out.push(DamageTypeDef {
            id: id.clone(),
            name,
            icon: f.icon,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> BTreeMap<String, DamageTypeId> {
        let mut files = BTreeMap::new();
        files.insert("fire".to_owned(), "()".to_owned());
        files.insert("frost".to_owned(), "()".to_owned());
        ids(&files)
    }

    #[test]
    fn a_damage_type_needs_a_clean_id() {
        assert!(parse_damage_type("fire", "()").is_ok());
        assert!(parse_damage_type("fire", r#"(icon: "fire")"#).is_ok());
        assert!(parse_damage_type("Fire!", "()").is_err());
        assert!(parse_damage_type("fire", "(power: 2)").is_err());
    }

    #[test]
    fn resistances_resolve_once_per_type_and_in_range() {
        let ids = table();
        let r = |k: &str, p: i16| (k.to_owned(), p);
        let ok = resolve_resist(&[r("frost", -500), r("fire", 1000)], &ids).unwrap();
        assert_eq!(
            ok,
            vec![(DamageTypeId::new(0), 1000), (DamageTypeId::new(1), -500)]
        );
        assert!(resolve_resist(&[r("fire", 100), r("fire", 200)], &ids).is_err());
        assert!(resolve_resist(&[r("acid", 100)], &ids).is_err());
        assert!(resolve_resist(&[r("fire", 1001)], &ids).is_err());
        assert!(resolve_resist(&[r("fire", 0)], &ids).is_err());
        assert_eq!(resolve_type("", &ids), Ok(None));
        assert_eq!(resolve_type("frost", &ids), Ok(Some(DamageTypeId::new(1))));
        assert!(resolve_type("acid", &ids).is_err());
    }
}
