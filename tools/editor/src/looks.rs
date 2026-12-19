//! The look files of `assets/` the "Floors and scenery" screen edits
//! ([pipeline de assets]):
//! `tiles.ron` (how each floor number is drawn) and `sprites/sprites.ron`
//! (anchor, animation strip and light of each folder or sprite).
//!
//! Same formats the client reads (`client/client/src/graphics.rs`). The
//! files are written in a fixed layout, one entry per line, so a change by
//! the editor reads well in a diff; comments inside them are not kept.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

/// Largest floor number (13 bits).
pub const MAX_FLOOR: u16 = 0x1fff;

/// A light, as the asset files write it.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LightDef {
    pub radius: f32,
    pub color: (f32, f32, f32),
    #[serde(default = "full")]
    pub strength: f32,
}

fn full() -> f32 {
    1.0
}

/// One floor number of `tiles.ron`.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TileLook {
    #[serde(default)]
    pub sprite: String,
    #[serde(default)]
    pub wall: bool,
    #[serde(default)]
    pub light: Option<LightDef>,
    /// Drawn by day instead of `sprite`, unlit.
    #[serde(default)]
    pub day_sprite: Option<String>,
    /// Drawn instead of `sprite` while it rains.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rain_sprite: Option<String>,
    /// Drawn instead of `sprite` while it snows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snow_sprite: Option<String>,
    /// Other sprites of the same floor, mixed by a hash of the position.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<String>,
    /// The floor drawn under a standing tile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground: Option<String>,
    /// Small decoration over a flat floor, with its chance per tile.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scatter: Vec<Scatter>,
    /// Soft edges toward a neighbouring floor.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blends: Vec<Blend>,
}

/// An edge strip of 16 pieces, drawn where a neighbouring floor meets this one.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Blend {
    pub neighbour: u16,
    pub sprite: String,
}

/// A decoration a floor may carry.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Scatter {
    pub sprite: String,
    pub permille: u16,
}

/// How the images of a folder, or one sprite, are laid out (every field
/// optional: a sprite's own wins over its folder's).
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<(f32, f32)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frames: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directions: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play: Option<Play>,
    /// Where the name over the being goes (`Above` when missing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<NamePlace>,
}

/// Where the name of a being drawn with a sprite is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum NamePlace {
    Above,
    Face,
    Below,
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Play {
    Always,
    Moving,
}

/// `sprites/sprites.ron`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    #[serde(default)]
    pub folders: BTreeMap<String, Layout>,
    #[serde(default)]
    pub sprites: BTreeMap<String, Layout>,
    #[serde(default)]
    pub lights: BTreeMap<String, LightDef>,
    #[serde(default)]
    pub smoke: BTreeMap<String, SmokeDef>,
}

/// Smoke rising from a sprite: a burst of `effects.ron` thrown again and again.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SmokeDef {
    pub effect: String,
    #[serde(default)]
    pub at: (f32, f32),
    #[serde(default)]
    pub lift: f32,
    #[serde(default = "puff_every")]
    pub every_ms: u32,
}

fn puff_every() -> u32 {
    600
}

fn opts() -> ron::Options {
    ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
}

pub fn read_tiles(assets: &Path) -> Result<BTreeMap<u16, TileLook>, String> {
    let text = std::fs::read_to_string(assets.join("tiles.ron")).unwrap_or_else(|_| "{}".into());
    opts().from_str(&text).map_err(|e| format!("tiles.ron: {e}"))
}

pub fn read_manifest(assets: &Path) -> Result<Manifest, String> {
    let path = assets.join("sprites").join("sprites.ron");
    let text = std::fs::read_to_string(path).unwrap_or_else(|_| "()".into());
    opts().from_str(&text).map_err(|e| format!("sprites.ron: {e}"))
}

fn name_ok(n: &str) -> bool {
    crate::art::valid_name(n)
}

fn check_light(at: &str, l: &LightDef, errs: &mut Vec<String>) {
    let unit = |v: f32| (0.0..=1.0).contains(&v);
    if !(l.radius > 0.0 && l.radius <= 32.0) {
        errs.push(format!("{at}: light radius must be above 0 and at most 32"));
    }
    if !(unit(l.color.0) && unit(l.color.1) && unit(l.color.2) && unit(l.strength)) {
        errs.push(format!("{at}: light color and strength go from 0 to 1"));
    }
}

fn check_smoke(at: &str, m: &SmokeDef, errs: &mut Vec<String>) {
    if !name_ok(&m.effect) {
        errs.push(format!("{at}: the effect is the name of a burst in effects.ron"));
    }
    if !(100..=10_000).contains(&m.every_ms) {
        errs.push(format!("{at}: a puff every 100 to 10000 ms"));
    }
    if !(0.0..=200.0).contains(&m.lift) || m.at.0.abs() > 8.0 || m.at.1.abs() > 8.0 {
        errs.push(format!(
            "{at}: height 0 to 200 pixels, place within 8 tiles of the centre"
        ));
    }
}

/// Every problem of a `tiles.ron`; empty when it may be written.
pub fn check_tiles(tiles: &BTreeMap<u16, TileLook>) -> Vec<String> {
    let mut errs = Vec::new();
    for (floor, t) in tiles {
        let at = format!("floor {floor}");
        if *floor == 0 || *floor > MAX_FLOOR {
            errs.push(format!("{at}: floor numbers go from 1 to {MAX_FLOOR}"));
        }
        if !t.sprite.is_empty() && !name_ok(&t.sprite) {
            errs.push(format!("{at}: `{}` is not a sprite name", t.sprite));
        }
        if t.day_sprite.as_deref().is_some_and(|s| !name_ok(s)) {
            errs.push(format!("{at}: the day sprite is not a sprite name"));
        }
        if let Some(l) = &t.light {
            check_light(&at, l, &mut errs);
        }
        for v in &t.variants {
            if !name_ok(v) {
                errs.push(format!("{at}: variant `{v}` is not a sprite name"));
            }
        }
        if t.ground.as_deref().is_some_and(|g| !name_ok(g)) {
            errs.push(format!("{at}: the ground is not a sprite name"));
        }
        if t.blends.len() > 8 {
            errs.push(format!("{at}: at most 8 blends"));
        }
        for b in &t.blends {
            if !name_ok(&b.sprite) {
                errs.push(format!("{at}: blend `{}` is not a sprite name", b.sprite));
            }
            if b.neighbour == 0 || b.neighbour > MAX_FLOOR || !tiles.contains_key(&b.neighbour) {
                errs.push(format!(
                    "{at}: blend toward floor {} that does not exist",
                    b.neighbour
                ));
            }
        }
        if t.scatter.len() > 4 {
            errs.push(format!("{at}: at most 4 decorations"));
        }
        for d in &t.scatter {
            if !name_ok(&d.sprite) {
                errs.push(format!("{at}: decoration `{}` is not a sprite name", d.sprite));
            }
            if !(1..=1000).contains(&d.permille) {
                errs.push(format!("{at}: a decoration's chance goes from 1 to 1000"));
            }
        }
    }
    errs
}

fn check_layout(at: &str, l: &Layout, errs: &mut Vec<String>) {
    if l.anchor
        .is_some_and(|(x, y)| !(x.is_finite() && y.is_finite() && x >= 0.0 && y >= 0.0))
    {
        errs.push(format!("{at}: the anchor is a pixel of the image (0 or more)"));
    }
    if l.frames.is_some_and(|f| !(1..=64).contains(&f)) {
        errs.push(format!("{at}: frames go from 1 to 64"));
    }
    if l.fps.is_some_and(|f| !(f > 0.0 && f <= 60.0)) {
        errs.push(format!("{at}: frames per second go above 0 up to 60"));
    }
    if l.directions.is_some_and(|d| !matches!(d, 1 | 4)) {
        errs.push(format!("{at}: directions are 1 or 4"));
    }
}

/// Every problem of a `sprites.ron`; empty when it may be written.
pub fn check_manifest(m: &Manifest) -> Vec<String> {
    let mut errs = Vec::new();
    for (name, l) in &m.folders {
        if !crate::art::valid_folder(name) || name.is_empty() {
            errs.push(format!("folder `{name}`: not a folder name"));
        }
        check_layout(&format!("folder {name}"), l, &mut errs);
    }
    for (name, l) in &m.sprites {
        if !name_ok(name) {
            errs.push(format!("sprite `{name}`: not a sprite name"));
        }
        check_layout(&format!("sprite {name}"), l, &mut errs);
    }
    for (name, l) in &m.lights {
        if !name_ok(name) {
            errs.push(format!("light `{name}`: not a sprite name"));
        }
        check_light(&format!("light {name}"), l, &mut errs);
    }
    for (name, m) in &m.smoke {
        if !name_ok(name) {
            errs.push(format!("smoke `{name}`: not a sprite name"));
        }
        check_smoke(&format!("smoke {name}"), m, &mut errs);
    }
    errs
}

fn num(v: f32) -> String {
    // `6` reads as an integer and the client wants a float: keep the dot.
    if v.fract() == 0.0 {
        format!("{v:.1}")
    } else {
        format!("{v}")
    }
}

fn light_ron(l: &LightDef) -> String {
    let mut s = format!(
        "(radius: {}, color: ({}, {}, {})",
        num(l.radius),
        num(l.color.0),
        num(l.color.1),
        num(l.color.2)
    );
    if l.strength != 1.0 {
        let _ = write!(s, ", strength: {}", num(l.strength));
    }
    s.push(')');
    s
}

const TILES_HEAD: &str = "\
// How each floor number of the zone maps is drawn
// What blocks walking or sight is a
// game rule and stays in the zone map; this file is only the look. A floor
// with `light` shines at night and is drawn glowing; `day_sprite` replaces
// it by day, unlit. A brazier a player lights or puts out is two floors
// (map legend `switch`). Written by the editor.
";

pub fn tiles_ron(tiles: &BTreeMap<u16, TileLook>) -> String {
    let mut out = String::from(TILES_HEAD);
    out.push_str("{\n");
    for (floor, t) in tiles {
        let mut f = vec![format!("sprite: \"{}\"", t.sprite)];
        if t.wall {
            f.push("wall: true".into());
        }
        if let Some(l) = &t.light {
            f.push(format!("light: Some({})", light_ron(l)));
        }
        if let Some(d) = &t.day_sprite {
            f.push(format!("day_sprite: Some(\"{d}\")"));
        }
        if let Some(d) = &t.rain_sprite {
            f.push(format!("rain_sprite: Some(\"{d}\")"));
        }
        if let Some(d) = &t.snow_sprite {
            f.push(format!("snow_sprite: Some(\"{d}\")"));
        }
        if !t.variants.is_empty() {
            let v: Vec<String> = t.variants.iter().map(|v| format!("\"{v}\"")).collect();
            f.push(format!("variants: [{}]", v.join(", ")));
        }
        if let Some(g) = &t.ground {
            f.push(format!("ground: Some(\"{g}\")"));
        }
        if !t.scatter.is_empty() {
            let v: Vec<String> = t
                .scatter
                .iter()
                .map(|d| format!("(sprite: \"{}\", permille: {})", d.sprite, d.permille))
                .collect();
            f.push(format!("scatter: [{}]", v.join(", ")));
        }
        if !t.blends.is_empty() {
            let v: Vec<String> = t
                .blends
                .iter()
                .map(|b| format!("(neighbour: {}, sprite: \"{}\")", b.neighbour, b.sprite))
                .collect();
            f.push(format!("blends: [{}]", v.join(", ")));
        }
        let _ = writeln!(out, "    {floor}: ({}),", f.join(", "));
    }
    out.push_str("}\n");
    out
}

const MANIFEST_HEAD: &str = "\
// Anchors: the pixel of each image that sits on the center of its tile
// A sprite's name is its file name.
// An image may be a strip: `frames` side by side, and 1 or 4 `directions`
// as rows (S, W, N, E); `fps`, and `play` Always (scenery) or Moving (only
// while walking). A sprite's own fields win over its folder's. `lights`:
// sprites that shine at night. `smoke`: sprites that smoke (a chimney).
// Written by the editor.
";

fn layout_ron(l: &Layout) -> String {
    let mut f = Vec::new();
    if let Some((x, y)) = l.anchor {
        f.push(format!("anchor: ({x}, {y})"));
    }
    if let Some(n) = l.frames {
        f.push(format!("frames: {n}"));
    }
    if let Some(n) = l.fps {
        f.push(format!(
            "fps: {}",
            if n.fract() == 0.0 { format!("{n}") } else { num(n) }
        ));
    }
    if let Some(n) = l.directions {
        f.push(format!("directions: {n}"));
    }
    if let Some(p) = l.play {
        f.push(format!("play: {p:?}"));
    }
    if let Some(n) = l.name {
        f.push(format!("name: {n:?}"));
    }
    format!("({})", f.join(", "))
}

pub fn manifest_ron(m: &Manifest) -> String {
    let mut out = String::from(MANIFEST_HEAD);
    out.push_str("(\n    folders: {\n");
    for (k, l) in &m.folders {
        let _ = writeln!(out, "        \"{k}\": {},", layout_ron(l));
    }
    out.push_str("    },\n    sprites: {\n");
    for (k, l) in m.sprites.iter().filter(|(_, l)| **l != Layout::default()) {
        let _ = writeln!(out, "        \"{k}\": {},", layout_ron(l));
    }
    out.push_str("    },\n    lights: {\n");
    for (k, l) in &m.lights {
        let _ = writeln!(out, "        \"{k}\": {},", light_ron(l));
    }
    out.push_str("    },\n    smoke: {\n");
    for (k, m) in &m.smoke {
        let _ = writeln!(
            out,
            "        \"{k}\": (effect: \"{}\", at: ({}, {}), lift: {}, every_ms: {}),",
            m.effect,
            num(m.at.0),
            num(m.at.1),
            num(m.lift),
            m.every_ms
        );
    }
    out.push_str("    },\n)\n");
    out
}

/// Writes through a temporary file, so the client never reads half a file.
pub fn write(path: &Path, text: &str) -> Result<(), String> {
    let tmp = path.with_extension("ron.tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn assets() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/everyday-system/assets")
    }

    #[test]
    fn every_field_of_a_look_is_written() {
        let mut tiles = BTreeMap::new();
        tiles.insert(
            1,
            TileLook {
                sprite: "grass".into(),
                wall: false,
                light: None,
                day_sprite: Some("d".into()),
                rain_sprite: Some("r".into()),
                snow_sprite: Some("s".into()),
                variants: vec!["grass_b".into(), "grass_c".into()],
                ground: Some("grass".into()),
                scatter: vec![Scatter {
                    sprite: "flowers".into(),
                    permille: 30,
                }],
                blends: vec![Blend {
                    neighbour: 2,
                    sprite: "grass_dirt_edge".into(),
                }],
            },
        );
        let again: BTreeMap<u16, TileLook> = opts().from_str(&tiles_ron(&tiles)).unwrap();
        assert_eq!(again, tiles);
    }

    #[test]
    fn the_real_files_round_trip() {
        let tiles = read_tiles(&assets()).unwrap();
        assert!(tiles.get(&1).is_some_and(|t| t.light.is_none()));
        assert_eq!(check_tiles(&tiles), Vec::<String>::new());
        let again: BTreeMap<u16, TileLook> = opts().from_str(&tiles_ron(&tiles)).unwrap();
        assert_eq!(again, tiles);

        let m = read_manifest(&assets()).unwrap();
        assert_eq!(m.folders.get("creatures").and_then(|l| l.directions), Some(4));
        assert_eq!(check_manifest(&m), Vec::<String>::new());
        let again: Manifest = opts().from_str(&manifest_ron(&m)).unwrap();
        assert_eq!(again, m);
    }

    #[test]
    fn bad_values_are_named() {
        let mut tiles = BTreeMap::new();
        tiles.insert(
            0,
            TileLook {
                sprite: "Bad Name".into(),
                wall: false,
                light: Some(LightDef {
                    radius: 0.0,
                    color: (2.0, 0.0, 0.0),
                    strength: 1.0,
                }),
                day_sprite: None,
                rain_sprite: None,
                snow_sprite: None,
                variants: vec!["Bad One".into()],
                ground: None,
                scatter: vec![Scatter {
                    sprite: "flowers".into(),
                    permille: 0,
                }],
                blends: vec![Blend {
                    neighbour: 9,
                    sprite: "edge".into(),
                }],
            },
        );
        assert_eq!(check_tiles(&tiles).len(), 7);
        let mut m = Manifest::default();
        m.sprites.insert(
            "fire".into(),
            Layout {
                frames: Some(0),
                directions: Some(3),
                ..Layout::default()
            },
        );
        assert_eq!(check_manifest(&m).len(), 2);
    }
}
