//! The kit's defaults: what every game starts with, built into the programs.
//!
//! The files of `defaults/` mirror a game's `assets/` folder (`themes/`,
//! `fonts/`, `icons/`, `text/<code>/ui.ron`, `theme.ron`, `light.ron`,
//! `effects.ron`). A game's own file always wins; the default only fills
//! what the game does not have, so a game folder holds just what is its own
//! and a new kit version improves every game that did not override the file.
//! Paths are `/`-separated and relative to `assets/`.

include!(concat!(env!("OUT_DIR"), "/files.rs"));

/// The default file at `path` (`themes/isekai.ron`), if the kit has one.
pub fn file(path: &str) -> Option<&'static [u8]> {
    FILES
        .binary_search_by(|(p, _)| (*p).cmp(path))
        .ok()
        .and_then(|i| FILES.get(i))
        .map(|(_, bytes)| *bytes)
}

/// The default file at `path` as text.
pub fn text(path: &str) -> Option<&'static str> {
    file(path).and_then(|b| std::str::from_utf8(b).ok())
}

/// The names of the files directly in `dir` (`icons`), sorted.
pub fn files_in(dir: &str) -> Vec<&'static str> {
    children(dir, false)
}

/// The names of the folders directly in `dir` (`text`), sorted.
pub fn dirs_in(dir: &str) -> Vec<&'static str> {
    children(dir, true)
}

fn children(dir: &str, folders: bool) -> Vec<&'static str> {
    let prefix = if dir.is_empty() {
        String::new()
    } else {
        format!("{dir}/")
    };
    let mut out: Vec<&'static str> = FILES
        .iter()
        .filter_map(|(p, _)| p.strip_prefix(prefix.as_str()))
        .filter_map(|rest| match rest.split_once('/') {
            Some((folder, _)) => folders.then_some(folder),
            None => (!folders).then_some(rest),
        })
        .collect();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_files_and_folders() {
        assert!(text("themes/isekai.ron").is_some());
        assert!(file("fonts/Exo2-Regular.ttf").is_some());
        assert!(file("nope.ron").is_none());
        assert!(files_in("themes").contains(&"ember.ron"));
        assert!(dirs_in("text").contains(&"en"));
        assert!(files_in("").contains(&"theme.ron"));
        assert!(dirs_in("").contains(&"icons"));
    }

    #[test]
    fn defaults_have_no_downloaded_font() {
        assert!(files_in("fonts").iter().all(|f| !f.ends_with(".ttc")));
    }
}
