//! The game's art and sound on the server: the manifest clients compare
//! with what they have, the files they ask for, and a watcher that tells the
//! gateway when `assets/` changes, so new art reaches players without a new
//! client ([D112](../../../docs/decisions.md)).
//!
//! What is offered: every `.png`, `.ogg` and `.ron` below `assets/` except
//! `text/` (the interface texts are the client's own and the kit's) and
//! `fonts/` (the kit has them; the CJK font is too big). Hidden files and
//! files over `MAX_ASSET_BYTES` are left out.

use bytes::Bytes;
use protocol::{AssetEntry, MAX_ASSET_BYTES, MAX_ASSET_FILES, ServerMsg, asset_hash, manifest_hash};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use tokio::sync::mpsc;
use tracing::{info, warn};

/// How often the watcher looks at the files.
const WATCH_EVERY: Duration = Duration::from_secs(2);

/// Top folders of `assets/` that are not offered.
const SKIPPED: [&str; 2] = ["text", "fonts"];

/// One version of the game's assets: the list, and where to read each file.
#[derive(Clone)]
pub struct AssetSet {
    dir: PathBuf,
    pub hash: u64,
    pub files: Vec<AssetEntry>,
    /// The `AssetManifest` frames, encoded once.
    pub frames: Vec<Bytes>,
}

impl AssetSet {
    /// No assets: a server without an `assets/` folder offers nothing.
    pub fn empty() -> AssetSet {
        AssetSet::build(PathBuf::new(), Vec::new())
    }

    fn build(dir: PathBuf, files: Vec<AssetEntry>) -> AssetSet {
        let hash = manifest_hash(&files);
        let frames = protocol::asset_manifest_parts(hash, &files)
            .iter()
            .filter_map(|m| {
                let mut buf = Vec::new();
                protocol::encode(m, &mut buf).ok().map(|()| Bytes::from(buf))
            })
            .collect();
        AssetSet {
            dir,
            hash,
            files,
            frames,
        }
    }

    /// The bytes of file `index`, if it is still the file the manifest names
    /// (a file edited since the last scan is not served: the next scan
    /// brings a new manifest).
    pub fn read(&self, index: u16) -> Option<(u16, Vec<u8>)> {
        let entry = self.files.get(usize::from(index))?;
        let bytes = std::fs::read(self.dir.join(&entry.path)).ok()?;
        (asset_hash(&bytes) == entry.hash && bytes.len() == entry.size as usize).then_some((index, bytes))
    }

    /// `AssetFile` frames of file `index`.
    pub fn file_frames(&self, index: u16) -> Vec<ServerMsg> {
        self.read(index)
            .map(|(i, bytes)| protocol::asset_file_parts(self.hash, i, &bytes))
            .unwrap_or_default()
    }
}

/// What the scan remembers of a file to avoid reading it again.
type Seen = BTreeMap<String, (SystemTime, u64, u64)>;

/// Scans `dir`. A file whose modified time and size did not change keeps
/// its hash from `seen`.
pub fn scan(dir: &Path, seen: &mut Seen) -> AssetSet {
    let mut found = Vec::new();
    walk(dir, "", &mut found);
    found.sort();
    let mut files = Vec::new();
    let mut now = Seen::new();
    for (path, full) in found {
        if files.len() >= MAX_ASSET_FILES {
            warn!("more than {MAX_ASSET_FILES} asset files: the rest are not offered");
            break;
        }
        let Ok(meta) = std::fs::metadata(&full) else {
            continue;
        };
        let (Ok(modified), len) = (meta.modified(), meta.len()) else {
            continue;
        };
        let remembered = seen.get(&path).filter(|(m, l, _)| *m == modified && *l == len);
        let hash = match remembered {
            Some((_, _, h)) => *h,
            None => match std::fs::read(&full) {
                Ok(bytes) => asset_hash(&bytes),
                Err(_) => continue,
            },
        };
        let Ok(size) = u32::try_from(len) else {
            continue;
        };
        now.insert(path.clone(), (modified, len, hash));
        files.push(AssetEntry { path, hash, size });
    }
    *seen = now;
    AssetSet::build(dir.to_path_buf(), files)
}

fn offered(path: &str, size: u64) -> bool {
    let top = path.split('/').next().unwrap_or_default();
    let ext = path.rsplit('.').next().unwrap_or_default();
    protocol::valid_asset_path(path)
        && !SKIPPED.contains(&top)
        && ["png", "ogg", "ron"].contains(&ext)
        && size > 0
        && size <= MAX_ASSET_BYTES as u64
}

fn walk(dir: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let path = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        let Ok(meta) = e.metadata() else {
            continue;
        };
        if meta.is_dir() {
            if !(prefix.is_empty() && SKIPPED.contains(&name.as_str())) {
                walk(&e.path(), &path, out);
            }
        } else if offered(&path, meta.len()) {
            out.push((path, e.path()));
        }
    }
}

/// The first scan, and a watcher that sends a new [`AssetSet`] whenever the
/// files change. `None` without a folder.
pub fn start(dir: &Path, watch: bool) -> (AssetSet, Option<mpsc::UnboundedReceiver<AssetSet>>) {
    if !dir.is_dir() {
        return (AssetSet::empty(), None);
    }
    let mut seen = Seen::new();
    let first = scan(dir, &mut seen);
    info!(files = first.files.len(), hash = %format!("{:016x}", first.hash), "assets offered to clients");
    if !watch {
        return (first, None);
    }
    let (tx, rx) = mpsc::unbounded_channel();
    let dir = dir.to_path_buf();
    let last = first.hash;
    tokio::spawn(async move {
        let mut last = last;
        let mut tick = tokio::time::interval(WATCH_EVERY);
        loop {
            tick.tick().await;
            let d = dir.clone();
            let remembered = std::mem::take(&mut seen);
            let Ok((set, remembered)) = tokio::task::spawn_blocking(move || {
                let mut s = remembered;
                let set = scan(&d, &mut s);
                (set, s)
            })
            .await
            else {
                continue;
            };
            seen = remembered;
            if set.hash == last {
                continue;
            }
            last = set.hash;
            info!(files = set.files.len(), hash = %format!("{:016x}", set.hash), "assets changed");
            if tx.send(set).is_err() {
                return;
            }
        }
    });
    (first, Some(rx))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("assets-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn offers_art_and_sound_only_and_sees_changes() {
        let d = dir("scan");
        for (p, b) in [
            ("icons/a.png", &b"png"[..]),
            ("sounds/ui/x.ogg", b"ogg"),
            ("tiles.ron", b"{}"),
            ("text/en/ui.ron", b"{}"),
            ("fonts/f.ttf", b"font"),
            ("CREDITS.md", b"credits"),
            ("icons/.hidden.png", b"h"),
            ("icons/empty.png", b""),
        ] {
            let f = d.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, b).unwrap();
        }
        let mut seen = Seen::new();
        let a = scan(&d, &mut seen);
        let paths: Vec<&str> = a.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["icons/a.png", "sounds/ui/x.ogg", "tiles.ron"]);
        assert_eq!(a.read(0).unwrap().1, b"png");
        assert!(a.read(9).is_none());
        assert_eq!(scan(&d, &mut seen).hash, a.hash);
        std::fs::write(d.join("icons/a.png"), b"new!").unwrap();
        let b = scan(&d, &mut seen);
        assert_ne!(b.hash, a.hash);
        // The old manifest no longer serves a file that changed under it.
        assert!(a.read(0).is_none());
        assert_eq!(b.read(0).unwrap().1, b"new!");
        assert_eq!(b.frames.len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }
}
