//! The client's files, the same calls on every platform.
//!
//! On a desktop they are the disk (`std::fs`). In a browser the game's
//! `content/` and `assets/` come from one bundle fetched before the client
//! starts ([`bundle`], mounted with `mount`), and what the client writes (the
//! user folder, the text-pack cache) is kept in the page's `localStorage`.
//! A desktop release may ship the game's art as one `assets.pak` (made by
//! `pack`) in place of the `assets/` folder: [`mount_pak`] lays it under the
//! disk. Paths are the ones the desktop client uses: `assets/fonts/x.ttf`.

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

#[cfg(target_arch = "wasm32")]
pub use platform::fetch;
pub use platform::{cache_base, config_base, create_dir_all, mount, remove_dir_all, write, write_private};

use std::path::PathBuf;

/// When the folder `assets` is missing and `<assets>.pak` is there (a
/// release made with `pack`), its files become readable as `assets/...`.
/// Returns how many files were mounted; `Ok(0)` when there is no pak or the
/// folder exists (the folder always wins, so an artist's copy is never hidden).
#[cfg(not(target_arch = "wasm32"))]
pub fn mount_pak(assets: &std::path::Path) -> Result<usize, String> {
    let mut pak = assets.as_os_str().to_owned();
    pak.push(".pak");
    let pak = std::path::PathBuf::from(pak);
    if assets.is_dir() || !pak.is_file() {
        return Ok(0);
    }
    let bytes = std::fs::read(&pak).map_err(|e| format!("{}: {e}", pak.display()))?;
    let files = bundle::decode(&bytes).map_err(|e| format!("{}: {e}", pak.display()))?;
    let files = bundle::rekey(files, "assets", &bundle::key(assets));
    let n = files.len();
    mount(files);
    Ok(n)
}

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

#[cfg(all(test, not(target_arch = "wasm32")))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_pak_stands_in_for_a_missing_assets_folder() {
        let dir = std::env::temp_dir().join(format!("client-files-pak-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut files = bundle::Files::new();
        files.insert("assets/sprites/tiles/grass.png".into(), vec![7, 8]);
        std::fs::write(dir.join("art.pak"), bundle::encode(&files)).unwrap();
        let art = dir.join("art");
        assert_eq!(mount_pak(&art), Ok(1));
        assert_eq!(read(art.join("sprites/tiles/grass.png")).unwrap(), [7, 8]);
        let listed = list(art.join("sprites")).unwrap();
        assert_eq!(
            listed,
            [Entry {
                path: art.join("sprites/tiles"),
                is_dir: true
            }]
        );
        // A folder beside the pak wins: nothing more is mounted.
        std::fs::create_dir_all(dir.join("other")).unwrap();
        std::fs::write(dir.join("other.pak"), bundle::encode(&files)).unwrap();
        assert_eq!(mount_pak(&dir.join("other")), Ok(0));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
