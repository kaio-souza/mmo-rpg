//! Grid checks: every PNG of a game's `assets/` against the size the
//! renderer draws it at. A strip must split into whole frames and rows, a
//! floor frame is a 64×32 diamond, a wall frame 64 wide, a creature strip's
//! frames 64×64 and an icon 32×32. Each problem is one sentence in plain
//! words with the file and both sizes.

use client_files::bundle::Files;
use serde::Deserialize;
use std::collections::BTreeMap;

/// What `sprites.ron` says of one folder or sprite (the rest of the file is
/// picture only and not checked here).
#[derive(Clone, Copy, Debug, Default, Deserialize)]
struct Layout {
    #[serde(default)]
    anchor: Option<(f32, f32)>,
    #[serde(default)]
    frames: Option<u32>,
    #[serde(default)]
    directions: Option<u32>,
}

impl Layout {
    fn over(self, base: Layout) -> Layout {
        Layout {
            anchor: self.anchor.or(base.anchor),
            frames: self.frames.or(base.frames),
            directions: self.directions.or(base.directions),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct Manifest {
    #[serde(default)]
    folders: BTreeMap<String, Layout>,
    #[serde(default)]
    sprites: BTreeMap<String, Layout>,
}

const MANIFEST: &str = "assets/sprites/sprites.ron";

/// The problems of every PNG in `files` (keys `assets/...`); empty when all
/// fit the grid.
pub fn check(files: &Files) -> Vec<String> {
    let manifest = match files.get(MANIFEST) {
        None => Manifest::default(),
        Some(bytes) => {
            let opts =
                ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME);
            match std::str::from_utf8(bytes)
                .map_err(|e| e.to_string())
                .and_then(|t| opts.from_str::<Manifest>(t).map_err(|e| e.to_string()))
            {
                Ok(m) => m,
                Err(e) => return vec![format!("{MANIFEST}: {e}")],
            }
        }
    };
    let mut out = Vec::new();
    for (key, bytes) in files {
        let Some(rel) = key.strip_prefix("assets/").filter(|r| r.ends_with(".png")) else {
            continue;
        };
        let (w, h) = match size(bytes) {
            Ok(s) => s,
            Err(e) => {
                out.push(format!("{rel}: not a readable PNG ({e})"));
                continue;
            }
        };
        out.extend(
            one(rel, w, h, &manifest)
                .into_iter()
                .map(|p| format!("{rel}: {p}")),
        );
    }
    out
}

fn size(bytes: &[u8]) -> Result<(u32, u32), png::DecodingError> {
    let reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info()?;
    let info = reader.info();
    Ok((info.width, info.height))
}

/// The problems of one image at `rel` (below `assets/`), `w`×`h` pixels.
fn one(rel: &str, w: u32, h: u32, manifest: &Manifest) -> Vec<String> {
    let mut parts = rel.split('/');
    match (parts.next(), parts.next()) {
        (Some("icons"), _) if (w, h) != (32, 32) => vec![format!("an icon is 32×32 px; this one is {w}×{h}")],
        (Some("sprites"), Some(folder)) if rel.matches('/').count() >= 2 => {
            let name = rel
                .rsplit('/')
                .next()
                .and_then(|f| f.strip_suffix(".png"))
                .unwrap_or_default();
            let base = manifest.folders.get(folder).copied().unwrap_or_default();
            let layout = manifest.sprites.get(name).copied().unwrap_or_default().over(base);
            sprite(folder, w, h, layout)
        }
        (Some("ui"), Some("login_background.png"))
            if w < 640 || h < 360 || u64::from(w) * 9 != u64::from(h) * 16 =>
        {
            vec![format!(
                "the login background is 16:9 and at least 640×360 px; this one is {w}×{h}"
            )]
        }
        (Some("ui"), Some("game_icon.png")) if w != h || !(32..=512).contains(&w) => vec![format!(
            "the game icon is square, 32 to 512 px; this one is {w}×{h}"
        )],
        _ => Vec::new(),
    }
}

fn sprite(folder: &str, w: u32, h: u32, l: Layout) -> Vec<String> {
    let frames = l.frames.unwrap_or(1).max(1);
    let directions = l.directions.unwrap_or(1).max(1);
    if !matches!(directions, 1 | 4) {
        return vec![format!("directions is {directions}; it is 1 or 4 (sprites.ron)")];
    }
    if !w.is_multiple_of(frames) || !h.is_multiple_of(directions) {
        return vec![format!(
            "{w}×{h} px does not split into {frames} frames by {directions} rows (sprites.ron): the game would draw it whole"
        )];
    }
    let (fw, fh) = (w / frames, h / directions);
    let strip = frames > 1 || directions > 1;
    let mut out = Vec::new();
    match folder {
        "tiles" if (fw, fh) != (64, 32) => out.push(frame("a floor frame is 64×32 px", fw, fh, strip)),
        "walls" if fw != 64 || fh < 32 => {
            out.push(frame(
                "a wall frame is 64 px wide and at least 32 tall",
                fw,
                fh,
                strip,
            ));
        }
        "creatures" | "equipment" if strip && (fw, fh) != (64, 64) => {
            out.push(frame("a frame of a creature strip is 64×64 px", fw, fh, strip));
        }
        "creatures" | "equipment" if !strip && fw > 64 => {
            out.push(frame(
                "a still creature picture is at most 64 px wide",
                fw,
                fh,
                strip,
            ));
        }
        _ => {}
    }
    if let Some((x, y)) = l.anchor
        && out.is_empty()
        && (x < 0.0 || y < 0.0 || x >= fw as f32 || y >= fh as f32)
    {
        out.push(format!(
            "the anchor ({x}, {y}) is outside its {fw}×{fh} px frame (sprites.ron)"
        ));
    }
    out
}

fn frame(rule: &str, fw: u32, fh: u32, strip: bool) -> String {
    let which = if strip {
        "each frame of this strip"
    } else {
        "this one"
    };
    format!("{rule}; {which} is {fw}×{fh}")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn manifest(text: &str) -> Manifest {
        let opts = ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME);
        opts.from_str(text).unwrap()
    }

    #[test]
    fn floors_walls_creatures_and_icons_keep_their_sizes() {
        let m = manifest(
            r#"(folders: { "creatures": (anchor: (32, 58), frames: 4, directions: 4, play: Moving) },
                sprites: { "water": (frames: 8, fps: 5, play: Always), "barrel": (anchor: (20, 36), frames: 1, directions: 1) })"#,
        );
        assert!(one("sprites/tiles/grass.png", 64, 32, &m).is_empty());
        assert!(one("sprites/tiles/water.png", 512, 32, &m).is_empty());
        assert_eq!(
            one("sprites/tiles/snow.png", 32, 32, &m),
            ["a floor frame is 64×32 px; this one is 32×32"]
        );
        assert!(one("sprites/walls/door.png", 64, 112, &m).is_empty());
        assert!(one("sprites/creatures/wolf.png", 256, 256, &m).is_empty());
        assert!(one("sprites/creatures/barrel.png", 40, 40, &m).is_empty());
        assert_eq!(
            one("sprites/creatures/ogre.png", 384, 384, &m),
            ["a frame of a creature strip is 64×64 px; each frame of this strip is 96×96"]
        );
        assert_eq!(
            one("sprites/creatures/odd.png", 250, 256, &m)[0],
            "250×256 px does not split into 4 frames by 4 rows (sprites.ron): the game would draw it whole"
        );
        assert_eq!(
            one("icons/herb.png", 32, 33, &m),
            ["an icon is 32×32 px; this one is 32×33"]
        );
        assert!(one("sprites/objects/house.png", 232, 224, &m).is_empty());
        assert!(one("ui/login_background.png", 640, 360, &m).is_empty());
        assert_eq!(one("ui/game_icon.png", 600, 600, &m).len(), 1);
    }

    #[test]
    fn an_anchor_stays_inside_its_frame() {
        let m = manifest(r#"(sprites: { "rock": (anchor: (70, 10), frames: 1, directions: 1) })"#);
        assert_eq!(
            one("sprites/creatures/rock.png", 48, 48, &m),
            ["the anchor (70, 10) is outside its 48×48 px frame (sprites.ron)"]
        );
    }
}
