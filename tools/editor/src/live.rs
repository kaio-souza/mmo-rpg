//! The editor on a published game ([E3–E5](../../../docs/editor-live.md)):
//! edits go to a **draft** (`content-draft/`), checked as they are typed;
//! **Publish** writes the draft over the running content, which the server
//! (`--watch-content`) reloads within seconds; every publish is a
//! **version** in `content-history/<n>/` with who, when and what, and
//! **Restore** brings an older one back. Guards: published content is
//! never removed (ids are forever), and a change the running zones cannot
//! take (a map of another size, a new zone) asks for a restart.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub struct Live {
    /// The content the server runs.
    pub content: PathBuf,
    /// Where the editor writes.
    pub draft: PathBuf,
    pub history: PathBuf,
}

/// One file of the draft that differs from the running content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Change {
    pub path: String,
    /// `added`, `changed` or `removed`.
    pub what: &'static str,
    /// The content kind (`item`, `quest`...) and id, or `text` and its
    /// language, for a plain list.
    pub kind: String,
    pub id: String,
}

/// What Publish would do.
#[derive(Debug, Default, Serialize)]
pub struct Preview {
    pub changes: Vec<Change>,
    /// Removals: refused.
    pub removed: Vec<String>,
    /// Zones whose map changed size or that are new: the running zones
    /// take them after a restart.
    pub restart: Vec<String>,
}

/// A published version: `content-history/<n>/meta.ron` beside its files.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    pub n: u32,
    pub who: String,
    /// Unix seconds.
    pub at: u64,
    pub note: String,
    /// One line per change.
    pub summary: Vec<String>,
}

impl Live {
    pub fn new(content: PathBuf, draft: Option<PathBuf>, history: Option<PathBuf>) -> Live {
        let game = content.parent().map(Path::to_path_buf).unwrap_or_default();
        Live {
            draft: draft.unwrap_or_else(|| game.join("content-draft")),
            history: history.unwrap_or_else(|| game.join("content-history")),
            content,
        }
    }

    /// The draft starts as a copy of the running content.
    pub fn prepare(&self) -> Result<(), String> {
        if !self.draft.is_dir() {
            copy_dir(&self.content, &self.draft)?;
        }
        std::fs::create_dir_all(&self.history).map_err(|e| format!("{}: {e}", self.history.display()))
    }

    /// The draft against the running content.
    pub fn preview(&self) -> Result<Preview, String> {
        let live = files(&self.content)?;
        let draft = files(&self.draft)?;
        Ok(diff(&live, &draft))
    }

    /// Writes the draft over the running content and keeps it as a new
    /// version. Refused with a removal or a draft that does not load.
    pub fn publish(&self, who: &str, note: &str, now: u64) -> Result<(Version, Preview), String> {
        let draft = files(&self.draft)?;
        let live = files(&self.content)?;
        let preview = diff(&live, &draft);
        if !preview.removed.is_empty() {
            return Err(format!(
                "published content is never removed (saved characters and other content may name it): {}",
                preview.removed.join(", ")
            ));
        }
        if preview.changes.is_empty() {
            return Err("nothing to publish: the draft is the running content".into());
        }
        let n = self.versions()?.last().map_or(1, |v| v.n + 1);
        // The first publish also keeps what ran before it, to go back to.
        if n == 1 {
            self.keep(
                0,
                &live,
                &Version {
                    n: 0,
                    who: "before the first publish".into(),
                    at: now,
                    note: String::new(),
                    summary: Vec::new(),
                },
            )?;
        }
        let version = Version {
            n: n.max(1),
            who: who.to_owned(),
            at: now,
            note: note.to_owned(),
            summary: preview.changes.iter().map(line).collect(),
        };
        self.keep(version.n, &draft, &version)?;
        for c in &preview.changes {
            let text = draft.get(&c.path).map_or("", String::as_str);
            write_atomic(&self.content.join(&c.path), text)?;
        }
        Ok((version, preview))
    }

    /// Every version, oldest first.
    pub fn versions(&self) -> Result<Vec<Version>, String> {
        let mut out = Vec::new();
        let Ok(rd) = std::fs::read_dir(&self.history) else {
            return Ok(out);
        };
        for e in rd.flatten() {
            let meta = e.path().join("meta.ron");
            if let Ok(text) = std::fs::read_to_string(&meta) {
                out.push(ron::from_str::<Version>(&text).map_err(|e| format!("{}: {e}", meta.display()))?);
            }
        }
        out.sort_by_key(|v| v.n);
        Ok(out)
    }

    /// Restore: version `n`'s files become the draft; content added after
    /// it stays (it cannot be removed). Then Publish makes it run.
    pub fn restore(&self, n: u32) -> Result<(), String> {
        let dir = self.history.join(n.to_string()).join("content");
        if !dir.is_dir() {
            return Err(format!("no version {n}"));
        }
        for (path, text) in files(&dir)? {
            write_atomic(&self.draft.join(path), &text)?;
        }
        Ok(())
    }

    fn keep(&self, n: u32, files: &BTreeMap<String, String>, v: &Version) -> Result<(), String> {
        let dir = self.history.join(n.to_string());
        for (path, text) in files {
            write_atomic(&dir.join("content").join(path), text)?;
        }
        let meta =
            ron::ser::to_string_pretty(v, ron::ser::PrettyConfig::default()).map_err(|e| e.to_string())?;
        write_atomic(&dir.join("meta.ron"), &meta)
    }
}

/// One line of the plain list: "changed item `iron_sword`".
pub fn line(c: &Change) -> String {
    format!("{} {} `{}`", c.what, c.kind, c.id)
}

fn diff(live: &BTreeMap<String, String>, draft: &BTreeMap<String, String>) -> Preview {
    let mut p = Preview::default();
    for (path, text) in draft {
        let what = match live.get(path) {
            None => "added",
            Some(t) if t != text => "changed",
            Some(_) => continue,
        };
        let (kind, id) = kind_of(path);
        p.changes.push(Change {
            path: path.clone(),
            what,
            kind,
            id,
        });
        if let ["zones", zone, file] = path.split('/').collect::<Vec<_>>().as_slice() {
            let grew = match (*file, live.get(path)) {
                ("map.ron", Some(old)) => map_size(old) != map_size(text),
                ("zone.ron", None) | ("map.ron", None) => true,
                _ => false,
            };
            if grew && !p.restart.iter().any(|z| z == zone) {
                p.restart.push((*zone).to_owned());
            }
        }
    }
    for path in live.keys().filter(|p| !draft.contains_key(*p)) {
        p.removed.push(path.clone());
    }
    p
}

/// A file's kind and id for people: `items/iron.ron` is `item iron`,
/// `text/pt-BR/kit.ron` is `text pt-BR/kit`.
fn kind_of(path: &str) -> (String, String) {
    if let Some((k, id)) = defs::editor::kind_of(path) {
        let id = if id.is_empty() { path.to_owned() } else { id };
        return (k.name.to_owned(), id);
    }
    match path.strip_prefix("text/") {
        Some(rest) => ("text".into(), rest.trim_end_matches(".ron").to_owned()),
        None => ("file".into(), path.to_owned()),
    }
}

/// Rows and the widest row of a `map.ron` (its quoted lines).
fn map_size(text: &str) -> (usize, usize) {
    let rows: Vec<usize> = text
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with('"'))
        .map(|l| l.trim_end_matches(',').trim_matches('"').chars().count())
        .collect();
    (rows.len(), rows.into_iter().max().unwrap_or(0))
}

/// Every `.ron` under `dir`, by path under it.
fn files(dir: &Path) -> Result<BTreeMap<String, String>, String> {
    Ok(defs::read_files(dir)
        .map_err(|e| e.to_string())?
        .into_iter()
        .collect())
}

fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let tmp = path.with_extension("ron.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    for (path, text) in files(from)? {
        write_atomic(&to.join(path), &text)?;
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn game() -> (PathBuf, Live) {
        let dir = std::env::temp_dir().join(format!(
            "editor-live-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let content = dir.join("content");
        copy_dir(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates/new-game/content"),
            &content,
        )
        .unwrap();
        let live = Live::new(content, None, None);
        live.prepare().unwrap();
        (dir, live)
    }

    #[test]
    fn publish_writes_the_draft_keeps_versions_and_restores() {
        let (dir, live) = game();
        assert!(live.preview().unwrap().changes.is_empty());
        let item = live.draft.join("items/herb.ron");
        let before = std::fs::read_to_string(&item).unwrap();
        let after = format!("{before}// cheaper\n");
        std::fs::write(&item, &after).unwrap();
        let p = live.preview().unwrap();
        assert_eq!(p.changes.len(), 1);
        assert_eq!(line(&p.changes[0]), "changed item `herb`");
        let (v, _) = live.publish("editor:ana", "cheaper herbs", 100).unwrap();
        assert_eq!(v.n, 1);
        assert_eq!(
            std::fs::read_to_string(live.content.join("items/herb.ron")).unwrap(),
            after
        );
        assert_eq!(
            live.versions().unwrap().iter().map(|v| v.n).collect::<Vec<_>>(),
            vec![0, 1]
        );
        assert!(live.publish("x", "", 101).unwrap_err().contains("nothing"));
        // Back to what ran before.
        live.restore(0).unwrap();
        assert_eq!(std::fs::read_to_string(&item).unwrap(), before);
        assert_eq!(live.publish("x", "undo", 102).unwrap().0.n, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn removals_are_refused_and_bigger_maps_ask_for_a_restart() {
        let (dir, live) = game();
        std::fs::remove_file(live.draft.join("items/herb.ron")).unwrap();
        assert!(live.publish("x", "", 1).unwrap_err().contains("never removed"));
        std::fs::write(
            live.draft.join("items/herb.ron"),
            std::fs::read_to_string(live.content.join("items/herb.ron")).unwrap(),
        )
        .unwrap();
        let map = std::fs::read_dir(live.draft.join("zones"))
            .unwrap()
            .flatten()
            .next()
            .unwrap()
            .path()
            .join("map.ron");
        let text = std::fs::read_to_string(&map).unwrap();
        let wider = text.replacen("\"~", "\"~~", 1);
        std::fs::write(&map, wider).unwrap();
        assert_eq!(live.preview().unwrap().restart.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
