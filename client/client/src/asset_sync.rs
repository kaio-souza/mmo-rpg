//! New art and sound without a new client ([D112](../../../docs/decisions.md)):
//! after login the server sends the list of its files with a hash of each;
//! the client keeps what it already has (its own `assets/` folder or its
//! cache), asks for the rest, checks every file against the list and lays
//! it over the game's folder (`client_files::overlay`), where the usual hot
//! reload of art, sounds, effects and the theme finds it. Until a file
//! arrives the game draws what it had (or the generic shape).

use client_state::{ReceivedAsset, ReceivedManifest};
use protocol::{AssetEntry, ClientMsg, MAX_ASSET_BYTES, asset_hash, valid_asset_path};
use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;
use tracing::{info, warn};

/// Files asked for at once; the next batch goes when these arrived.
const BATCH: usize = 24;

pub struct AssetSync {
    /// The game's `assets/`.
    dir: PathBuf,
    /// `<cache>/<game>/assets`, one file per content hash; `None`: memory only.
    cache: Option<PathBuf>,
    /// The manifest was asked for on this connection.
    asked: bool,
    manifest: Option<(u64, Vec<AssetEntry>)>,
    pending: VecDeque<u16>,
    in_flight: BTreeSet<u16>,
    /// Paths laid over the game's folder, to take back when a manifest
    /// no longer lists them.
    overlaid: BTreeSet<String>,
    downloaded: u32,
}

impl AssetSync {
    pub fn none() -> AssetSync {
        AssetSync::with_cache(PathBuf::new(), None)
    }

    pub fn new(dir: PathBuf) -> AssetSync {
        // A browser keeps files in `localStorage`, too small for art.
        let cache = if cfg!(target_arch = "wasm32") {
            None
        } else {
            client_files::cache_base().map(|b| b.join(client_ui::game_id()).join("assets"))
        };
        AssetSync::with_cache(dir, cache)
    }

    fn with_cache(dir: PathBuf, cache: Option<PathBuf>) -> AssetSync {
        AssetSync {
            dir,
            cache,
            asked: false,
            manifest: None,
            pending: VecDeque::new(),
            in_flight: BTreeSet::new(),
            overlaid: BTreeSet::new(),
            downloaded: 0,
        }
    }

    /// Back at the login screen: the next connection asks again.
    pub fn reset(&mut self) {
        self.asked = false;
        self.pending.clear();
        self.in_flight.clear();
    }

    /// `RequestAssetManifest`, once per connection.
    pub fn ask(&mut self) -> Option<ClientMsg> {
        if self.asked || self.dir.as_os_str().is_empty() {
            return None;
        }
        self.asked = true;
        Some(ClientMsg::RequestAssetManifest)
    }

    fn cache_file(&self, hash: u64) -> Option<PathBuf> {
        Some(self.cache.as_ref()?.join(format!("{hash:016x}")))
    }

    fn lay(&mut self, entry: &AssetEntry, bytes: Vec<u8>) {
        if let Some(file) = self.cache_file(entry.hash)
            && !file.exists()
        {
            let stored = self
                .cache
                .as_deref()
                .map_or(Ok(()), client_files::create_dir_all)
                .and_then(|()| client_files::write(&file, &bytes));
            if let Err(e) = stored {
                warn!(file = %file.display(), "asset not cached: {e}");
            }
        }
        client_files::overlay::set(self.dir.join(&entry.path), bytes);
        self.overlaid.insert(entry.path.clone());
    }

    fn is(entry: &AssetEntry, bytes: &[u8]) -> bool {
        bytes.len() == entry.size as usize && asset_hash(bytes) == entry.hash
    }

    /// A new list: what the client has is kept, what it can take from its
    /// cache is laid over the folder, the rest is queued to be asked for.
    pub fn on_manifest(&mut self, m: ReceivedManifest) {
        let files: Vec<AssetEntry> = m
            .files
            .into_iter()
            .filter(|f| valid_asset_path(&f.path) && f.size as usize <= MAX_ASSET_BYTES)
            .collect();
        let listed: BTreeSet<&str> = files.iter().map(|f| f.path.as_str()).collect();
        let dropped: Vec<String> = self
            .overlaid
            .iter()
            .filter(|p| !listed.contains(p.as_str()))
            .cloned()
            .collect();
        for p in dropped {
            client_files::overlay::remove(self.dir.join(&p));
            self.overlaid.remove(&p);
        }
        self.pending.clear();
        self.in_flight.clear();
        for (i, entry) in files.iter().enumerate() {
            let Ok(index) = u16::try_from(i) else {
                break;
            };
            let have = client_files::read(self.dir.join(&entry.path))
                .ok()
                .is_some_and(|b| Self::is(entry, &b));
            if have {
                continue;
            }
            let cached = self
                .cache_file(entry.hash)
                .and_then(|f| client_files::read(f).ok())
                .filter(|b| Self::is(entry, b));
            match cached {
                Some(bytes) => self.lay(entry, bytes),
                None => self.pending.push_back(index),
            }
        }
        self.prune_cache(&files);
        info!(
            files = files.len(),
            missing = self.pending.len(),
            "asset manifest from the server"
        );
        self.manifest = Some((m.hash, files));
    }

    /// Cached files no list names any more are deleted.
    fn prune_cache(&self, files: &[AssetEntry]) {
        let Some(dir) = &self.cache else { return };
        let keep: BTreeSet<String> = files.iter().map(|f| format!("{:016x}", f.hash)).collect();
        for e in client_files::list(dir).into_iter().flatten() {
            let name = e.path.file_name().map(|n| n.to_string_lossy().into_owned());
            if !e.is_dir
                && name.is_some_and(|n| !keep.contains(&n))
                && let Err(e) = std::fs::remove_file(&e.path)
            {
                warn!("asset cache not pruned: {e}");
            }
        }
    }

    /// A file the server sent: checked against the list, then laid over the
    /// folder.
    pub fn on_file(&mut self, f: ReceivedAsset) {
        let Some((hash, files)) = &self.manifest else {
            return;
        };
        if f.hash != *hash {
            return;
        }
        self.in_flight.remove(&f.index);
        let Some(entry) = files.get(usize::from(f.index)).cloned() else {
            return;
        };
        if !Self::is(&entry, &f.data) {
            warn!(path = %entry.path, "a file from the server does not match the list: dropped");
            return;
        }
        self.lay(&entry, f.data);
        self.downloaded += 1;
        if self.pending.is_empty() && self.in_flight.is_empty() {
            info!(files = self.downloaded, "new art and sound received");
        }
    }

    /// The next `RequestAssets`, when the last batch has arrived.
    pub fn request(&mut self) -> Option<ClientMsg> {
        if !self.in_flight.is_empty() || self.pending.is_empty() {
            return None;
        }
        let (hash, _) = self.manifest.as_ref()?;
        let hash = *hash;
        let indexes: Vec<u16> = self.pending.drain(..BATCH.min(self.pending.len())).collect();
        self.in_flight.extend(indexes.iter().copied());
        Some(ClientMsg::RequestAssets { hash, indexes })
    }

    /// The folder this syncs into.
    #[cfg(test)]
    fn dir(&self) -> &std::path::Path {
        &self.dir
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, bytes: &[u8]) -> AssetEntry {
        AssetEntry {
            path: path.into(),
            hash: asset_hash(bytes),
            size: bytes.len() as u32,
        }
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sync-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn asks_for_what_is_missing_checks_it_and_lays_it_over_the_folder() {
        let root = temp("flow");
        let dir = root.join("assets");
        std::fs::create_dir_all(dir.join("icons")).unwrap();
        std::fs::write(dir.join("icons/same.png"), b"same").unwrap();
        std::fs::write(dir.join("icons/old.png"), b"old").unwrap();
        let mut s = AssetSync::with_cache(dir.clone(), Some(root.join("cache")));
        assert!(matches!(s.ask(), Some(ClientMsg::RequestAssetManifest)));
        assert!(s.ask().is_none());
        let files = vec![
            entry("icons/same.png", b"same"),
            entry("icons/old.png", b"new!"),
            entry("sounds/hit.ogg", b"ogg"),
        ];
        s.on_manifest(ReceivedManifest { hash: 5, files });
        let Some(ClientMsg::RequestAssets { hash, indexes }) = s.request() else {
            panic!("no request");
        };
        assert_eq!((hash, indexes.clone()), (5, vec![1, 2]));
        assert!(s.request().is_none(), "waits for the batch");
        // A file that does not match the list is refused.
        s.on_file(ReceivedAsset {
            hash: 5,
            index: 1,
            data: b"evil".to_vec(),
        });
        assert_eq!(std::fs::read(dir.join("icons/old.png")).unwrap(), b"old");
        assert_eq!(client_files::read(s.dir().join("icons/old.png")).unwrap(), b"old");
        for (index, data) in [(1, &b"new!"[..]), (2, b"ogg")] {
            s.on_file(ReceivedAsset {
                hash: 5,
                index,
                data: data.to_vec(),
            });
        }
        assert_eq!(client_files::read(dir.join("icons/old.png")).unwrap(), b"new!");
        assert_eq!(client_files::read(dir.join("sounds/hit.ogg")).unwrap(), b"ogg");
        // The disk is untouched: the files are in the overlay and the cache.
        assert_eq!(std::fs::read(dir.join("icons/old.png")).unwrap(), b"old");
        assert!(
            root.join("cache")
                .join(format!("{:016x}", asset_hash(b"ogg")))
                .exists()
        );
        // Next time: the cache serves it, nothing is asked.
        client_files::overlay::clear(&dir);
        let mut again = AssetSync::with_cache(dir.clone(), Some(root.join("cache")));
        again.on_manifest(ReceivedManifest {
            hash: 6,
            files: vec![entry("icons/old.png", b"new!"), entry("sounds/hit.ogg", b"ogg")],
        });
        assert!(again.request().is_none());
        assert_eq!(client_files::read(dir.join("sounds/hit.ogg")).unwrap(), b"ogg");
        // A file the list drops goes back to what the folder has; the
        // cache forgets it.
        again.on_manifest(ReceivedManifest {
            hash: 7,
            files: vec![entry("icons/old.png", b"new!")],
        });
        assert!(client_files::read(dir.join("sounds/hit.ogg")).is_err());
        assert!(
            !root
                .join("cache")
                .join(format!("{:016x}", asset_hash(b"ogg")))
                .exists()
        );
        client_files::overlay::clear(&dir);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn unsafe_paths_and_old_manifests_are_ignored() {
        let root = temp("safe");
        let dir = root.join("assets");
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = AssetSync::with_cache(dir.clone(), None);
        s.on_manifest(ReceivedManifest {
            hash: 1,
            files: vec![entry("../evil.png", b"x"), entry("icons/ok.png", b"ok")],
        });
        let Some(ClientMsg::RequestAssets { indexes, .. }) = s.request() else {
            panic!("no request");
        };
        assert_eq!(indexes, vec![0], "only the safe path is kept");
        s.on_file(ReceivedAsset {
            hash: 99,
            index: 0,
            data: b"ok".to_vec(),
        });
        assert!(client_files::read(dir.join("icons/ok.png")).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
