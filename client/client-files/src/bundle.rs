//! A game's files in one blob: `MMOBNDL1`, then for each file a `u32` path
//! length, the path (UTF-8, `/`-separated), a `u32` data length and the
//! data, all little-endian. The browser client fetches one (`game.bundle`);
//! a desktop release ships the game's art as one (`assets.pak`, by `pack`).

use std::collections::BTreeMap;
use std::path::Path;

const MAGIC: &[u8; 8] = b"MMOBNDL1";

/// Path (`/`-separated) to bytes.
pub type Files = BTreeMap<String, Vec<u8>>;

pub fn encode(files: &Files) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    for (path, data) in files {
        out.extend_from_slice(&(path.len() as u32).to_le_bytes());
        out.extend_from_slice(path.as_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
    }
    out
}

pub fn decode(bytes: &[u8]) -> Result<Files, String> {
    let mut rest = bytes.strip_prefix(MAGIC.as_slice()).ok_or("not a game bundle")?;
    let mut files = Files::new();
    let take = |rest: &mut &[u8]| -> Result<Vec<u8>, String> {
        let (len, tail) = rest.split_first_chunk::<4>().ok_or("bundle cut short")?;
        let len = u32::from_le_bytes(*len) as usize;
        let data = tail.get(..len).ok_or("bundle cut short")?.to_vec();
        *rest = tail.get(len..).unwrap_or_default();
        Ok(data)
    };
    while !rest.is_empty() {
        let path = String::from_utf8(take(&mut rest)?).map_err(|_| "bundle path is not UTF-8")?;
        let data = take(&mut rest)?;
        files.insert(path, data);
    }
    Ok(files)
}

/// Every file under `dir`, stored as `<prefix>/<path below dir>`.
pub fn add_dir(files: &mut Files, dir: &Path, prefix: &str) -> std::io::Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)?.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name.starts_with('.') {
            continue;
        }
        let key = format!("{prefix}/{name}");
        if p.is_dir() {
            add_dir(files, &p, &key)?;
        } else {
            files.insert(key, std::fs::read(&p)?);
        }
    }
    Ok(())
}

/// A path as a bundle key: `/`-separated, without `./` or a leading `/`.
pub fn key(path: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    for c in path.components() {
        match c {
            std::path::Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
            std::path::Component::ParentDir => {
                parts.pop();
            }
            _ => {}
        }
    }
    parts.join("/")
}

/// The entries of folder `dir` among the bundle's files, sorted.
pub fn list(files: &Files, dir: &Path) -> Vec<crate::Entry> {
    let k = key(dir);
    let prefix = if k.is_empty() {
        String::new()
    } else {
        format!("{k}/")
    };
    let mut out: Vec<crate::Entry> = files
        .keys()
        .filter_map(|p| p.strip_prefix(&prefix))
        .map(|rest| match rest.split_once('/') {
            Some((d, _)) => crate::Entry {
                path: dir.join(d),
                is_dir: true,
            },
            None => crate::Entry {
                path: dir.join(rest),
                is_dir: false,
            },
        })
        .collect();
    out.dedup();
    out
}

/// The files under `from/` moved under `to/` (`assets/x.png` to
/// `game/assets/x.png`); the others are dropped.
pub fn rekey(files: Files, from: &str, to: &str) -> Files {
    let from = format!("{from}/");
    let to = if to.is_empty() {
        String::new()
    } else {
        format!("{to}/")
    };
    files
        .into_iter()
        .filter_map(|(k, v)| k.strip_prefix(&from).map(|rest| (format!("{to}{rest}"), v)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut f = Files::new();
        f.insert("assets/a.png".into(), vec![1, 2, 3]);
        f.insert("content/text/en/ui.ron".into(), b"{}".to_vec());
        f.insert("empty".into(), Vec::new());
        assert_eq!(decode(&encode(&f)).unwrap(), f);
        assert!(decode(b"nope").is_err());
        let mut cut = encode(&f);
        cut.pop();
        assert!(decode(&cut).is_err());
    }

    #[test]
    fn lists_and_moves_a_folder() {
        let mut f = Files::new();
        f.insert("assets/a.png".into(), vec![1]);
        f.insert("assets/sprites/tiles/grass.png".into(), vec![2]);
        f.insert("content/x.ron".into(), vec![3]);
        let names: Vec<_> = list(&f, Path::new("assets"))
            .into_iter()
            // As bundle keys: the path is native (`\\` on Windows).
            .map(|e| (key(&e.path), e.is_dir))
            .collect();
        assert_eq!(
            names,
            [
                ("assets/a.png".to_owned(), false),
                ("assets/sprites".to_owned(), true)
            ]
        );
        let moved = rekey(f, "assets", "game/art");
        assert_eq!(
            moved.keys().collect::<Vec<_>>(),
            ["game/art/a.png", "game/art/sprites/tiles/grass.png"]
        );
    }

    #[test]
    fn keys_are_plain() {
        assert_eq!(key(Path::new("./assets/x/../y.png")), "assets/y.png");
        assert_eq!(key(Path::new("/config/game/login.ron")), "config/game/login.ron");
    }
}
