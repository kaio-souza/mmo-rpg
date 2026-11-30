//! A character's look (`content/appearance/appearance.ron`): **parts**
//! drawn in order, bottom first, each with its **options** and, if it is
//! tinted, a **palette** of colours ([character parts](../../../docs/character-parts.md)).
//!
//! ```ron
//! (
//!     parts: [
//!         (id: "body", palette: "skin", options: [(id: "body_a", sprite: "body_a")]),
//!         (id: "hair_style", palette: "hair_color", options: [(id: "short", sprite: "hair_short"), (id: "bald")]),
//!     ],
//!     palettes: [
//!         (id: "skin", colors: [(id: "skin_1", color: "#f6d7c3")]),
//!         (id: "hair_color", colors: [(id: "black", color: "#1b1b1f")]),
//!     ],
//! )
//! ```
//!
//! A part's sprite is drawn tinted by the chosen colour (light grey art);
//! a part without a palette is drawn as it is; an option without a sprite
//! draws nothing (bald). Parts, options and colours only grow, so the
//! text ids saved in sheets keep meaning the same thing. Names are text
//! keys: `appearance.part.<part>`, `appearance.<part>.<option>`,
//! `appearance.palette.<palette>` and `appearance.<palette>.<colour>`.

use crate::npc::valid_id;
use base::{Look, LookPart, MAX_LOOK_PARTS, TextId};
use i18n::KeyTable;
use serde::{Deserialize, Serialize};

/// Most options per part and colours per palette: positions travel as `u8`.
pub const MAX_LOOK_OPTIONS: usize = 64;

/// One option of a part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartOption {
    pub id: String,
    /// `appearance.<part>.<id>`.
    pub name: TextId,
    /// The layer's sprite; empty: draws nothing.
    pub sprite: String,
}

/// One colour of a palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteColor {
    pub id: String,
    /// `appearance.<palette>.<id>`.
    pub name: TextId,
    /// `0xRRGGBB`.
    pub color: u32,
}

/// A palette: the colours a tinted part may take ([D44](../../../docs/decisions.md)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    pub id: String,
    /// `appearance.palette.<id>`.
    pub name: TextId,
    pub colors: Vec<PaletteColor>,
}

/// One part of a look, a layer drawn over the parts before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookPartDef {
    pub id: String,
    /// `appearance.part.<id>`.
    pub name: TextId,
    pub options: Vec<PartOption>,
    /// Position in [`AppearanceDef::palettes`]; `None`: drawn as it is.
    pub palette: Option<usize>,
    /// Chosen at creation; `false`: stays on its first option until the
    /// game changes it (a barber, a quest).
    pub offered: bool,
}

/// Parts in drawing order; a `Look` holds positions in them. Empty when
/// the content has no `appearance/appearance.ron`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppearanceDef {
    pub parts: Vec<LookPartDef>,
    pub palettes: Vec<Palette>,
}

/// A look as saved: `(part id, option id, colour id)`; the colour is
/// empty for a part without a palette.
pub type SavedLook = Vec<(String, String, String)>;

impl AppearanceDef {
    pub fn part_index(&self, id: &str) -> Option<usize> {
        self.parts.iter().position(|p| p.id == id)
    }

    /// The palette of the part at `i`; empty when it has none.
    pub fn colors(&self, i: usize) -> &[PaletteColor] {
        self.parts
            .get(i)
            .and_then(|p| p.palette)
            .and_then(|k| self.palettes.get(k))
            .map_or(&[], |p| p.colors.as_slice())
    }

    /// Positions of the saved text ids; unknown or missing ids become the
    /// first option or colour.
    pub fn look_of(&self, saved: &[(String, String, String)]) -> Look {
        let mut look = Look::default();
        for (i, (part, slot)) in self.parts.iter().zip(look.parts.iter_mut()).enumerate() {
            let Some((_, option, color)) = saved.iter().find(|(p, _, _)| *p == part.id) else {
                continue;
            };
            let pos = |at: Option<usize>| at.and_then(|p| u8::try_from(p).ok()).unwrap_or(0);
            *slot = LookPart {
                option: pos(part.options.iter().position(|o| o.id == *option)),
                color: pos(self.colors(i).iter().position(|c| c.id == *color)),
            };
        }
        look
    }

    /// Text ids of a look chosen on the client; `None` if a position is
    /// past the end of its list, or a part not offered is not on its first.
    pub fn ids_of(&self, look: Look) -> Option<SavedLook> {
        let mut out = Vec::with_capacity(self.parts.len());
        for (i, part) in self.parts.iter().enumerate() {
            let p = look.part(i);
            if !part.offered && p != LookPart::default() {
                return None;
            }
            let option = part.options.get(usize::from(p.option))?.id.clone();
            let colors = self.colors(i);
            let color = if colors.is_empty() {
                (p.color == 0).then(String::new)?
            } else {
                colors.get(usize::from(p.color))?.id.clone()
            };
            out.push((part.id.clone(), option, color));
        }
        // Past the game's parts, nothing.
        look.parts
            .get(self.parts.len()..)
            .is_none_or(|rest| rest.iter().all(|p| *p == LookPart::default()))
            .then_some(out)
    }

    /// Changes one part of a saved look: its option, its colour or both
    /// (a barber, a tailor); a part not saved yet starts from its first
    /// option and colour. Unknown parts are left alone.
    pub fn set(&self, saved: &mut SavedLook, part: &str, option: Option<&str>, color: Option<&str>) {
        let Some(i) = self.part_index(part) else {
            return;
        };
        let at = match saved.iter().position(|(p, _, _)| p == part) {
            Some(at) => at,
            None => {
                let first = |id: Option<&String>| id.cloned().unwrap_or_default();
                let def = self.parts.get(i);
                saved.push((
                    part.to_owned(),
                    first(def.and_then(|d| d.options.first()).map(|o| &o.id)),
                    first(self.colors(i).first().map(|c| &c.id)),
                ));
                saved.len() - 1
            }
        };
        if let Some(entry) = saved.get_mut(at) {
            if let Some(o) = option {
                entry.1 = o.to_owned();
            }
            if let Some(c) = color {
                entry.2 = c.to_owned();
            }
        }
    }

    /// The sprites of a look, bottom first, each with the colour that
    /// tints it (`None`: as drawn), as the client draws them: every part's
    /// option in its colour; when the first part's option has no sprite,
    /// `player` stands in, tinted only when no option of that part has art.
    pub fn layers(&self, look: Look) -> Vec<(&str, Option<u32>)> {
        let mut out = Vec::with_capacity(self.parts.len());
        for (i, part) in self.parts.iter().enumerate() {
            let p = look.part(i);
            let sprite = part
                .options
                .get(usize::from(p.option))
                .or(part.options.first())
                .map_or("", |o| o.sprite.as_str());
            let colors = self.colors(i);
            let tone = colors
                .get(usize::from(p.color))
                .or(colors.first())
                .map(|c| c.color);
            if !sprite.is_empty() {
                out.push((sprite, tone));
            } else if i == 0 {
                let layered = part.options.iter().any(|o| !o.sprite.is_empty());
                out.push(("player", tone.filter(|_| !layered)));
            }
        }
        if out.is_empty() {
            out.push(("player", None));
        }
        out
    }

    /// Whether the option `option` of part `part` exists.
    pub fn has_option(&self, part: &str, option: &str) -> bool {
        self.parts
            .iter()
            .any(|p| p.id == part && p.options.iter().any(|o| o.id == option))
    }

    /// Whether the colour `color` is in the palette of part `part`.
    pub fn has_color(&self, part: &str, color: &str) -> bool {
        self.part_index(part)
            .is_some_and(|i| self.colors(i).iter().any(|c| c.id == color))
    }
}

/// Text key of an option's name (`list`: a part or a palette id).
pub fn look_name_key(list: &str, id: &str) -> String {
    format!("appearance.{list}.{id}")
}

/// Text key of a part's name.
pub fn look_part_key(part: &str) -> String {
    format!("appearance.part.{part}")
}

/// Text key of a palette's name.
pub fn look_palette_key(palette: &str) -> String {
    format!("appearance.palette.{palette}")
}

#[derive(Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct OptionFile {
    id: String,
    /// The sprite of this layer; empty: draws nothing.
    #[serde(default)]
    #[cfg_attr(feature = "editor", schemars(with = "crate::editor::SpriteRef"))]
    sprite: String,
}

#[derive(Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct PartFile {
    id: String,
    /// A palette id; empty: drawn as it is.
    #[serde(default)]
    palette: String,
    options: Vec<OptionFile>,
    /// Chosen at creation (default: yes).
    #[serde(default = "yes")]
    offered: bool,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct ColorFile {
    id: String,
    /// `#rrggbb`.
    color: String,
}

#[derive(Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct PaletteFile {
    id: String,
    colors: Vec<ColorFile>,
}

#[derive(Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct AppearanceFile {
    parts: Vec<PartFile>,
    #[serde(default)]
    palettes: Vec<PaletteFile>,
}

/// Parses and checks the file: 1 to [`MAX_LOOK_PARTS`] parts, each with 1
/// to [`MAX_LOOK_OPTIONS`] options; palettes of 1 to [`MAX_LOOK_OPTIONS`]
/// `#rrggbb` colours; unique ids; every name a text key.
pub(crate) fn parse_appearance(text: &str, keys: &KeyTable) -> Result<AppearanceDef, Vec<String>> {
    let file: AppearanceFile = ron::from_str(text).map_err(|e| vec![e.to_string()])?;
    let mut problems = Vec::new();
    let mut def = AppearanceDef::default();
    let key = |problems: &mut Vec<String>, k: String| {
        let id = keys.id(&k);
        if id.is_none() {
            problems.push(format!("no text key `{k}`"));
        }
        id
    };
    for p in file.palettes {
        if !valid_id(&p.id) || def.palettes.iter().any(|x| x.id == p.id) {
            problems.push(format!("palette `{}`: invalid or repeated id", p.id));
            continue;
        }
        if p.colors.is_empty() || p.colors.len() > MAX_LOOK_OPTIONS {
            problems.push(format!("palette `{}`: 1 to {MAX_LOOK_OPTIONS} colours", p.id));
        }
        let name = key(&mut problems, look_palette_key(&p.id));
        let mut colors: Vec<PaletteColor> = Vec::new();
        for c in p.colors {
            if !valid_id(&c.id) || colors.iter().any(|x| x.id == c.id) {
                problems.push(format!(
                    "palette `{}`: invalid or repeated colour `{}`",
                    p.id, c.id
                ));
                continue;
            }
            let Some(color) = crate::parse_hex_color(&c.color) else {
                problems.push(format!(
                    "palette `{}`.{}: `{}` is not #rrggbb",
                    p.id, c.id, c.color
                ));
                continue;
            };
            if let Some(name) = key(&mut problems, look_name_key(&p.id, &c.id)) {
                colors.push(PaletteColor {
                    id: c.id,
                    name,
                    color,
                });
            }
        }
        if let Some(name) = name {
            def.palettes.push(Palette {
                id: p.id,
                name,
                colors,
            });
        }
    }
    if file.parts.is_empty() || file.parts.len() > MAX_LOOK_PARTS {
        problems.push(format!("1 to {MAX_LOOK_PARTS} parts"));
    }
    for p in file.parts {
        if !valid_id(&p.id) || p.id == "part" || p.id == "palette" || def.parts.iter().any(|x| x.id == p.id) {
            problems.push(format!("part `{}`: invalid or repeated id", p.id));
            continue;
        }
        if def.palettes.iter().any(|x| x.id == p.id) {
            problems.push(format!("part `{}`: a palette has the same id", p.id));
        }
        let palette = match p.palette.as_str() {
            "" => None,
            id => match def.palettes.iter().position(|x| x.id == id) {
                Some(k) => Some(k),
                None => {
                    problems.push(format!("part `{}`: no palette `{id}`", p.id));
                    None
                }
            },
        };
        if p.options.is_empty() || p.options.len() > MAX_LOOK_OPTIONS {
            problems.push(format!("part `{}`: 1 to {MAX_LOOK_OPTIONS} options", p.id));
        }
        let name = key(&mut problems, look_part_key(&p.id));
        let mut options: Vec<PartOption> = Vec::new();
        for o in p.options {
            if !valid_id(&o.id) || options.iter().any(|x| x.id == o.id) {
                problems.push(format!("part `{}`: invalid or repeated option `{}`", p.id, o.id));
                continue;
            }
            if let Some(name) = key(&mut problems, look_name_key(&p.id, &o.id)) {
                options.push(PartOption {
                    id: o.id,
                    name,
                    sprite: o.sprite,
                });
            }
        }
        if let Some(name) = name {
            def.parts.push(LookPartDef {
                id: p.id,
                name,
                options,
                palette,
                offered: p.offered,
            });
        }
    }
    if problems.is_empty() {
        Ok(def)
    } else {
        Err(problems)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys() -> KeyTable {
        let text = r#"{
            "appearance.part.body": "B", "appearance.part.hair_style": "H", "appearance.part.cape": "C",
            "appearance.palette.skin": "S", "appearance.palette.hair_color": "HC",
            "appearance.body.a": "A", "appearance.skin.s": "S", "appearance.skin.t": "T",
            "appearance.hair_style.h": "H", "appearance.hair_style.bald": "B",
            "appearance.hair_color.c": "C", "appearance.cape.red": "R",
        }"#;
        KeyTable::from_source(&[("appearance.ron", text)]).unwrap()
    }

    const GOOD: &str = r##"(
        parts: [
            (id: "body", palette: "skin", options: [(id: "a", sprite: "body_a")]),
            (id: "hair_style", palette: "hair_color", options: [(id: "h", sprite: "hair_short"), (id: "bald")]),
            (id: "cape", options: [(id: "red", sprite: "cape_red")], offered: false),
        ],
        palettes: [
            (id: "skin", colors: [(id: "s", color: "#c08060"), (id: "t", color: "#402010")]),
            (id: "hair_color", colors: [(id: "c", color: "#101010")]),
        ],
    )"##;

    fn saved(v: &[(&str, &str, &str)]) -> SavedLook {
        v.iter()
            .map(|(a, b, c)| ((*a).to_owned(), (*b).to_owned(), (*c).to_owned()))
            .collect()
    }

    #[test]
    fn parses_and_maps_ids() {
        let def = parse_appearance(GOOD, &keys()).unwrap();
        assert_eq!(def.parts.len(), 3);
        assert_eq!(def.colors(0)[1].color, 0x402010);
        assert!(def.colors(2).is_empty());
        let look = def.look_of(&saved(&[("body", "a", "t"), ("hair_style", "bald", "c")]));
        assert_eq!(look.part(0), LookPart { option: 0, color: 1 });
        assert_eq!(look.part(1), LookPart { option: 1, color: 0 });
        assert_eq!(def.look_of(&[]), Look::default());
        let ids = def.ids_of(look).unwrap();
        assert_eq!(ids[1], ("hair_style".into(), "bald".into(), "c".into()));
        assert_eq!(ids[2], ("cape".into(), "red".into(), String::new()));
        // Past a list, a part past the game's, a part not offered: refused.
        let mut bad = look;
        bad.parts[1].option = 2;
        assert!(def.ids_of(bad).is_none());
        let mut bad = look;
        bad.parts[5].option = 1;
        assert!(def.ids_of(bad).is_none());
        let mut bad = look;
        bad.parts[2].color = 1;
        assert!(def.ids_of(bad).is_none());
        assert!(def.has_option("cape", "red") && !def.has_option("cape", "a"));
        assert_eq!(
            def.layers(look),
            vec![("body_a", Some(0x402010)), ("cape_red", None)],
            "bald draws no hair"
        );
        let mut look = saved(&[("body", "a", "s")]);
        def.set(&mut look, "hair_style", None, Some("c"));
        def.set(&mut look, "body", None, Some("t"));
        def.set(&mut look, "nothing", Some("x"), None);
        assert_eq!(look, saved(&[("body", "a", "t"), ("hair_style", "h", "c")]));
        assert!(def.has_color("body", "t") && !def.has_color("cape", "t"));
    }

    #[test]
    fn reports_problems() {
        let text = r##"(
            parts: [
                (id: "body", palette: "none", options: []),
                (id: "skin", options: [(id: "s")]),
                (id: "hair_style", options: [(id: "h"), (id: "h")]),
            ],
            palettes: [(id: "skin", colors: [(id: "s", color: "red")])],
        )"##;
        let p = parse_appearance(text, &keys()).unwrap_err();
        // colour; no palette, no options; same id as a palette, no key
        // `appearance.part.skin`; repeated option.
        assert_eq!(p.len(), 6, "{p:?}");
    }
}
