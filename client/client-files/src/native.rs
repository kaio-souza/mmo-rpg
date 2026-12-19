//! Desktop: the disk, and under it the game's art from `assets.pak` when a
//! release ships that file in place of the folder ([`mount`]).

use crate::Entry;
use crate::bundle::{Files, key};
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::SystemTime;

static MOUNTED: RwLock<Files> = RwLock::new(Files::new());

/// Makes files readable where the disk has none (an `assets.pak`).
pub fn mount(files: Files) {
    if let Ok(mut m) = MOUNTED.write() {
        m.extend(files);
    }
}

pub fn read(path: impl AsRef<Path>) -> std::io::Result<Vec<u8>> {
    match std::fs::read(path.as_ref()) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => MOUNTED
            .read()
            .ok()
            .and_then(|m| m.get(&key(path.as_ref())).cloned())
            .ok_or(e),
        other => other,
    }
}

pub fn write(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    std::fs::write(path, bytes)
}

/// A file only its owner can read on Unix (it holds device tokens).
pub fn write_private(path: impl AsRef<Path>, text: &str) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        // An older file keeps its mode on open: set it again.
        f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        f.write_all(text.as_bytes())
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, text)
    }
}

pub fn create_dir_all(path: impl AsRef<Path>) -> std::io::Result<()> {
    std::fs::create_dir_all(path)
}

pub fn remove_dir_all(path: impl AsRef<Path>) -> std::io::Result<()> {
    std::fs::remove_dir_all(path)
}

/// The entries of a folder, unsorted: the disk's, then the mounted ones
/// the disk lacks.
pub fn list(dir: impl AsRef<Path>) -> std::io::Result<Vec<Entry>> {
    let dir = dir.as_ref();
    let mounted = MOUNTED
        .read()
        .map(|m| crate::bundle::list(&m, dir))
        .unwrap_or_default();
    let mut out: Vec<Entry> = match std::fs::read_dir(dir) {
        Ok(rd) => rd
            .flatten()
            .map(|e| {
                let path = e.path();
                Entry {
                    is_dir: path.is_dir(),
                    path,
                }
            })
            .collect(),
        Err(_) if !mounted.is_empty() => Vec::new(),
        Err(e) => return Err(e),
    };
    for e in mounted {
        if !out.iter().any(|o| o.path == e.path) {
            out.push(e);
        }
    }
    Ok(out)
}

/// Last change, for reloading files while the game runs (never in a browser).
pub fn modified(path: impl AsRef<Path>) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Where the user's settings go: `$XDG_CONFIG_HOME` or `~/.config` on
/// Linux, `%APPDATA%` on Windows (the game adds its own folder).
pub fn config_base() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".config")))
    }
}

/// Where caches go: `$XDG_CACHE_HOME` or `~/.cache` on Linux,
/// `%LOCALAPPDATA%` on Windows.
pub fn cache_base() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
    }
}
