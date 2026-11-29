//! Lore: written pieces of the world (a book, a notice, a chronicle page),
//! told in pages.
//!
//! ```ron
//! // content/lore/old_road.ron
//! (pages: 2)
//! ```
//!
//! The title is the text `lore.<id>.title`; page `n` (from 1) is
//! `lore.<id>.page.<n>`. Every page's text must exist in the English
//! table and in every active language, like any other content text.

use crate::npc::valid_id;
use base::TextId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Most pages one piece of lore may have.
pub const MAX_LORE_PAGES: u8 = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoreDef {
    pub id: String,
    /// `lore.<id>.title`.
    pub title: TextId,
    /// `lore.<id>.page.<n>` for n from 1, in order.
    pub pages: Vec<TextId>,
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct LoreFile {
    /// How many pages the text has (at least 1).
    pub pages: u8,
}

pub fn lore_title_key(id: &str) -> String {
    format!("lore.{id}.title")
}

pub fn lore_page_key(id: &str, page: u8) -> String {
    format!("lore.{id}.page.{page}")
}

pub(crate) fn parse_lore(id: &str, text: &str) -> Result<LoreFile, String> {
    if !valid_id(id) {
        return Err(format!("lore id `{id}` must be [a-z0-9_]"));
    }
    let f: LoreFile = ron::from_str(text).map_err(|e| format!("{id}.ron: {e}"))?;
    if f.pages == 0 || f.pages > MAX_LORE_PAGES {
        return Err(format!("pages must be from 1 to {MAX_LORE_PAGES}"));
    }
    Ok(f)
}

/// Lore, checked (`content/lore/<id>.ron`), sorted by id.
pub(crate) fn validate_lore(
    files: &BTreeMap<String, String>,
    keys: &i18n::KeyTable,
    mut err: impl FnMut(String, String),
) -> Vec<LoreDef> {
    let mut out = Vec::with_capacity(files.len());
    for (id, text) in files {
        let path = format!("lore/{id}.ron");
        let f = match parse_lore(id, text) {
            Ok(f) => f,
            Err(m) => {
                err(path, m);
                continue;
            }
        };
        let title_key = lore_title_key(id);
        let title = keys.id(&title_key).unwrap_or_else(|| {
            err(path.clone(), format!("no text key `{title_key}`"));
            TextId::new(0)
        });
        let mut pages = Vec::with_capacity(usize::from(f.pages));
        for n in 1..=f.pages {
            let key = lore_page_key(id, n);
            let page = keys.id(&key).unwrap_or_else(|| {
                err(path.clone(), format!("no text key `{key}`"));
                TextId::new(0)
            });
            pages.push(page);
        }
        out.push(LoreDef {
            id: id.clone(),
            title,
            pages,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_piece_of_lore_has_one_to_sixty_four_pages() {
        assert_eq!(parse_lore("old_road", "(pages: 2)").map(|f| f.pages), Ok(2));
        assert!(parse_lore("old_road", "(pages: 0)").is_err());
        assert!(parse_lore("old_road", "(pages: 65)").is_err());
        assert!(parse_lore("old_road", "()").is_err());
    }

    #[test]
    fn lore_ids_are_clean_and_keys_follow_the_id() {
        assert!(parse_lore("Old Road", "(pages: 1)").is_err());
        assert_eq!(lore_title_key("old_road"), "lore.old_road.title");
        assert_eq!(lore_page_key("old_road", 3), "lore.old_road.page.3");
    }
}
