//! The client's files, the same calls on every platform.
//!
//! On a desktop they are the disk (`std::fs`). In a browser the game's
//! `content/` and `assets/` come from one bundle fetched before the client
//! starts ([`bundle`], mounted with `mount`), and what the client writes (the
//! user folder, the text-pack cache) is kept in the page's `localStorage`.
//! Paths are the ones the desktop client uses: `assets/fonts/x.ttf`.

pub mod bundle;
#[cfg(not(target_arch = "wasm32"))]
mod native;
pub mod overlay;
#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(not(target_arch = "wasm32"))]
use native as platform;
#[cfg(target_arch = "wasm32")]
use web as platform;

pub use platform::{cache_base, config_base, create_dir_all, remove_dir_all, write, write_private};
#[cfg(target_arch = "wasm32")]
pub use platform::{fetch, mount};

use std::path::PathBuf;

/// One entry of a folder.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Entry {
    pub path: PathBuf,
    pub is_dir: bool,
}

/// A file: what the server sent over the game's folder ([`overlay`]), else
/// the platform's file.
pub fn read(path: impl AsRef<std::path::Path>) -> std::io::Result<Vec<u8>> {
    match overlay::get(path.as_ref()) {
        Some(bytes) => Ok(bytes),
        None => platform::read(path),
    }
}

/// The entries of a folder, unsorted: the platform's and the overlay's.
pub fn list(dir: impl AsRef<std::path::Path>) -> std::io::Result<Vec<Entry>> {
    let extra = overlay::list(dir.as_ref());
    let mut entries = match platform::list(dir) {
        Ok(e) => e,
        Err(_) if !extra.is_empty() => Vec::new(),
        Err(e) => return Err(e),
    };
    for e in extra {
        if !entries.contains(&e) {
            entries.push(e);
        }
    }
    Ok(entries)
}

/// Last change, for reloading files while the game runs. A file from the
/// overlay changes with each new version of it.
pub fn modified(path: impl AsRef<std::path::Path>) -> Option<std::time::SystemTime> {
    overlay::modified(path.as_ref()).or_else(|| platform::modified(path))
}

/// A file read as UTF-8.
pub fn read_to_string(path: impl AsRef<std::path::Path>) -> std::io::Result<String> {
    String::from_utf8(read(path)?).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}
