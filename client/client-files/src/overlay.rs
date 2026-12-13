//! Files the server sent (new art and sound), laid over the game's folder:
//! a read finds them first, a listing includes them, and their "modified"
//! changes with each new version, so the client's own hot reload picks them
//! up. Kept in memory; the client saves them in its cache apart.

use crate::Entry;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};

struct File {
    bytes: Vec<u8>,
    /// Which `set` put it here: a bigger number is a newer file.
    version: u64,
}

#[derive(Default)]
struct Overlay {
    files: BTreeMap<PathBuf, File>,
    version: u64,
}

static OVERLAY: Mutex<Overlay> = Mutex::new(Overlay {
    files: BTreeMap::new(),
    version: 0,
});

fn with<T>(f: impl FnOnce(&mut Overlay) -> T) -> T {
    f(&mut OVERLAY.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Puts `bytes` at `path`, over whatever the game has there.
pub fn set(path: impl AsRef<Path>, bytes: Vec<u8>) {
    with(|o| {
        o.version += 1;
        let version = o.version;
        o.files
            .insert(path.as_ref().to_path_buf(), File { bytes, version });
    });
}

/// Forgets every file under `dir` (the game changed).
pub fn clear(dir: impl AsRef<Path>) {
    with(|o| o.files.retain(|p, _| !p.starts_with(dir.as_ref())));
}

pub(crate) fn get(path: &Path) -> Option<Vec<u8>> {
    with(|o| o.files.get(path).map(|f| f.bytes.clone()))
}

/// A moment far ahead of any real file's change plus one second per version:
/// a folder's "newest file" moves whenever an overlay file is replaced, on
/// every platform (a browser has no clock to ask).
const BASE_SECS: u64 = 4_000_000_000;

pub(crate) fn modified(path: &Path) -> Option<SystemTime> {
    with(|o| {
        o.files
            .get(path)
            .map(|f| SystemTime::UNIX_EPOCH + Duration::from_secs(BASE_SECS + f.version))
    })
}

/// Forgets one file.
pub fn remove(path: impl AsRef<Path>) {
    with(|o| o.files.remove(path.as_ref()));
}

/// The overlay's entries directly in `dir`: files, and folders that hold some.
pub(crate) fn list(dir: &Path) -> Vec<Entry> {
    with(|o| {
        let mut out: Vec<Entry> = Vec::new();
        for p in o.files.keys() {
            let Ok(rest) = p.strip_prefix(dir) else {
                continue;
            };
            let mut parts = rest.components();
            let Some(first) = parts.next() else {
                continue;
            };
            out.push(Entry {
                path: dir.join(first.as_os_str()),
                is_dir: parts.next().is_some(),
            });
        }
        out.dedup();
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_reads_lists_and_versions() {
        let base = Path::new("/overlay-test/assets");
        set(base.join("icons/a.png"), vec![1]);
        set(base.join("icons/sub/b.png"), vec![2]);
        set(base.join("tiles.ron"), vec![3]);
        assert_eq!(get(&base.join("icons/a.png")), Some(vec![1]));
        assert!(get(&base.join("icons/zzz.png")).is_none());
        let mut names: Vec<_> = list(&base.join("icons"))
            .into_iter()
            .map(|e| {
                (
                    e.path.file_name().unwrap().to_string_lossy().into_owned(),
                    e.is_dir,
                )
            })
            .collect();
        names.sort();
        assert_eq!(names, [("a.png".to_owned(), false), ("sub".to_owned(), true)]);
        let first = modified(&base.join("icons/a.png")).unwrap();
        set(base.join("icons/a.png"), vec![9]);
        assert!(modified(&base.join("icons/a.png")).unwrap() > first);
        clear(base);
        assert!(get(&base.join("icons/a.png")).is_none());
    }
}
