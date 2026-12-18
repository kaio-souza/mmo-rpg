//! The content format version (`content/format.ron`) and the migrations
//! that bring a game's content from an older kit to this one
//! ([updating the kit](../../../docs/content/format.md)).
//!
//! Every change to a content file that an older game would fail to load
//! bumps [`CONTENT_FORMAT`] and adds a step to [`upgrade`]. The steps are
//! pure: text in, text out, so `validate --upgrade` (and `mmo upgrade`)
//! can show and write the result. Older content is never read as if it
//! were current: loading it reports which `mmo upgrade` brings it here.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The format this kit reads and writes.
pub const CONTENT_FORMAT: u32 = 3;
/// `content/format.ron`. Without it, [`upgrade`] starts from format 1 (a
/// game made before the file existed) and loading takes the content as
/// current; so every step finds what is old by itself and leaves the rest.
pub const FORMAT_FILE: &str = "format.ron";

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct FormatFile {
    version: u32,
}

/// The text of `format.ron` for `version`.
pub fn format_text(version: u32) -> String {
    format!(
        "// Content format of this game: `mmo upgrade` brings it to a newer kit's.\n(version: {version})\n"
    )
}

/// The format of these files (`(path under content/, text)`): 1 without
/// `format.ron`.
pub fn format_of(files: &[(String, String)]) -> Result<u32, String> {
    match files.iter().find(|(p, _)| p == FORMAT_FILE) {
        None => Ok(1),
        Some((_, text)) => ron::from_str::<FormatFile>(text)
            .map(|f| f.version)
            .map_err(|e| format!("{FORMAT_FILE}: {e}")),
    }
}

/// What one upgrade did: the files it rewrote or added, and notes a
/// person should read (a translation to check, art to look at).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Upgraded {
    pub from: u32,
    pub changed: Vec<String>,
    pub notes: Vec<String>,
}

/// Brings `files` to [`CONTENT_FORMAT`], one step per version. A game from
/// a newer kit is refused: an older kit cannot know its files.
pub fn upgrade(files: &mut Vec<(String, String)>) -> Result<Upgraded, String> {
    let from = format_of(files)?;
    if from > CONTENT_FORMAT {
        return Err(format!(
            "this content is format {from}, made by a newer kit; this kit reads format {CONTENT_FORMAT}"
        ));
    }
    let mut out = Upgraded {
        from,
        ..Upgraded::default()
    };
    for version in from..CONTENT_FORMAT {
        match version {
            1 => v1_parts(files, &mut out)?,
            2 => v2_statuses(files, &mut out),
            v => return Err(format!("no migration from format {v}")),
        }
    }
    if from < CONTENT_FORMAT {
        set(files, FORMAT_FILE, format_text(CONTENT_FORMAT), &mut out);
    }
    Ok(out)
}

fn set(files: &mut Vec<(String, String)>, path: &str, text: String, out: &mut Upgraded) {
    match files.iter_mut().find(|(p, _)| p == path) {
        Some((_, t)) => *t = text,
        None => files.push((path.to_owned(), text)),
    }
    if !out.changed.iter().any(|c| c == path) {
        out.changed.push(path.to_owned());
    }
}

// ---------- 1 → 2: the look by parts (D87) ----------

#[derive(Deserialize)]
struct OldOption {
    id: String,
    #[serde(default)]
    color: String,
    #[serde(default)]
    sprite: String,
    #[serde(default)]
    clothes: String,
}

#[derive(Deserialize)]
struct OldAppearance {
    bodies: Vec<OldOption>,
    skins: Vec<OldOption>,
    hair_styles: Vec<OldOption>,
    hair_colors: Vec<OldOption>,
}

/// Names of the new parts and palettes in the kit's languages; another
/// language gets the English one and a note.
const PART_NAMES: [(&str, [&str; 5]); 10] = [
    ("en", ["Body", "Hair", "Skin", "Hair color", "Clothes"]),
    ("pt-BR", ["Porte", "Cabelo", "Pele", "Cor do cabelo", "Roupa"]),
    ("es", ["Complexión", "Peinado", "Piel", "Color de pelo", "Ropa"]),
    ("de", ["Statur", "Frisur", "Hautton", "Haarfarbe", "Kleidung"]),
    (
        "it",
        ["Corporatura", "Capelli", "Pelle", "Colore capelli", "Abiti"],
    ),
    (
        "id",
        ["Postur", "Rambut", "Warna kulit", "Warna rambut", "Pakaian"],
    ),
    ("ru", ["Телосложение", "Причёска", "Кожа", "Цвет волос", "Одежда"]),
    ("ja", ["体型", "髪型", "肌色", "髪色", "服"]),
    ("ko", ["체형", "머리 모양", "피부", "머리 색", "옷"]),
    ("zh", ["体型", "发型", "肤色", "发色", "服装"]),
];

/// The four lists of `appearance.ron` become the parts `body` (palette
/// `skin`), `clothes` (one option per clothes a body had) and
/// `hair_style` (palette `hair_color`); their names go to a new text file
/// in every language. Saved characters keep their ids (sheet v13 reads
/// them as these parts).
fn v1_parts(files: &mut Vec<(String, String)>, out: &mut Upgraded) -> Result<(), String> {
    let path = "appearance/appearance.ron";
    let Some((_, text)) = files.iter().find(|(p, _)| p == path) else {
        return Ok(());
    };
    // Already parts (written by hand): nothing to do.
    let Ok(old) = ron::from_str::<OldAppearance>(text) else {
        return Ok(());
    };
    let q = |s: &str| format!("{s:?}");
    let mut clothes: Vec<String> = Vec::new();
    for b in &old.bodies {
        if !b.clothes.is_empty() && !clothes.contains(&b.clothes) {
            clothes.push(b.clothes.clone());
        }
    }
    let option = |o: &OldOption| match o.sprite.as_str() {
        "" => format!("(id: {})", q(&o.id)),
        s => format!("(id: {}, sprite: {})", q(&o.id), q(s)),
    };
    let list = |opts: &[OldOption]| {
        opts.iter()
            .map(|o| format!("            {},\n", option(o)))
            .collect::<String>()
    };
    let colors = |opts: &[OldOption]| {
        opts.iter()
            .map(|o| {
                let c = if o.color.is_empty() {
                    "#808080"
                } else {
                    o.color.as_str()
                };
                format!("            (id: {}, color: {}),\n", q(&o.id), q(c))
            })
            .collect::<String>()
    };
    let mut new = String::from(
        "// A character's look: parts drawn in order, bottom first (upgraded from format 1).\n(\n    parts: [\n",
    );
    let _ = write!(
        new,
        "        (id: \"body\", palette: \"skin\", options: [\n{}        ]),\n",
        list(&old.bodies)
    );
    if !clothes.is_empty() {
        let opts: String = clothes
            .iter()
            .map(|c| format!("            (id: {}, sprite: {}),\n", q(c), q(c)))
            .collect();
        let _ = write!(new, "        (id: \"clothes\", options: [\n{opts}        ]),\n");
    }
    let _ = write!(
        new,
        "        (id: \"hair_style\", palette: \"hair_color\", options: [\n{}        ]),\n    ],\n    palettes: [\n",
        list(&old.hair_styles)
    );
    let _ = write!(
        new,
        "        (id: \"skin\", colors: [\n{}        ]),\n        (id: \"hair_color\", colors: [\n{}        ]),\n    ],\n)\n",
        colors(&old.skins),
        colors(&old.hair_colors)
    );
    set(files, path, new, out);
    if !clothes.is_empty() && old.bodies.iter().any(|b| b.clothes.is_empty()) {
        out.notes.push(
            "appearance: clothes are now a part of their own; a body that had none now wears the first clothes"
                .into(),
        );
    }
    // Names of the new parts, in every language of the game.
    let locales: Vec<String> = {
        let mut l: Vec<String> = files
            .iter()
            .filter_map(|(p, _)| {
                let mut it = p.split('/');
                (it.next() == Some("text") && it.clone().count() == 2)
                    .then(|| it.next().map(str::to_owned))
                    .flatten()
            })
            .collect();
        l.sort();
        l.dedup();
        l
    };
    for locale in locales {
        let names = PART_NAMES
            .iter()
            .find(|(l, _)| *l == locale)
            .map(|(_, n)| *n)
            .unwrap_or_else(|| {
                out.notes.push(format!(
                    "text/{locale}/appearance_parts.ron: written in English, translate it"
                ));
                PART_NAMES[0].1
            });
        let mut keys: BTreeMap<String, String> = BTreeMap::new();
        keys.insert("appearance.part.body".into(), names[0].into());
        keys.insert("appearance.part.hair_style".into(), names[1].into());
        keys.insert("appearance.palette.skin".into(), names[2].into());
        keys.insert("appearance.palette.hair_color".into(), names[3].into());
        if !clothes.is_empty() {
            keys.insert("appearance.part.clothes".into(), names[4].into());
            for (i, c) in clothes.iter().enumerate() {
                keys.insert(
                    format!("appearance.clothes.{c}"),
                    format!("{} {}", names[4], i + 1),
                );
            }
        }
        let mut text = String::from("// Names of the look's parts (format 2).\n{\n");
        for (k, v) in &keys {
            if locale == "en" {
                let _ = writeln!(
                    text,
                    "    {}: (text: {}, note: \"Character creation: a part, palette or option of the look.\", max_chars: 20),",
                    q(k),
                    q(v)
                );
            } else {
                let _ = writeln!(text, "    {}: {},", q(k), q(v));
            }
        }
        text.push_str("}\n");
        set(files, &format!("text/{locale}/appearance_parts.ron"), text, out);
    }
    Ok(())
}

// ---------- 2 → 3: statuses by name ----------

/// The three statuses a game had as fixed kinds, with their names and
/// descriptions in the kit's languages.
const STATUSES: [(&str, &str); 3] = [("poison", "Poison"), ("stun", "Stun"), ("slow", "Slow")];
/// A language, the name and description of each status, and the message.
type StatusTexts = (&'static str, [(&'static str, &'static str); 3], &'static str);
const STATUS_TEXTS: [StatusTexts; 10] = [
    (
        "en",
        [
            ("Poisoned", "Loses health every second."),
            ("Stunned", "Cannot act or move."),
            ("Slowed", "Strikes come slower."),
        ],
        "{status} for {seconds} s.",
    ),
    (
        "pt-BR",
        [
            ("Envenenado", "Perde vida a cada segundo."),
            ("Atordoado", "Não pode agir nem andar."),
            ("Lento", "Os golpes saem mais devagar."),
        ],
        "{status} por {seconds} s.",
    ),
    (
        "es",
        [
            ("Envenenado", "Pierde vida cada segundo."),
            ("Aturdido", "No puede actuar ni moverse."),
            ("Ralentizado", "Los golpes salen más despacio."),
        ],
        "{status} durante {seconds} s.",
    ),
    (
        "de",
        [
            ("Vergiftet", "Verliert jede Sekunde Leben."),
            ("Betäubt", "Kann weder handeln noch gehen."),
            ("Verlangsamt", "Schläge kommen langsamer."),
        ],
        "{status} für {seconds} s.",
    ),
    (
        "it",
        [
            ("Avvelenato", "Perde vita ogni secondo."),
            ("Stordito", "Non può agire né muoversi."),
            ("Rallentato", "I colpi arrivano più lenti."),
        ],
        "{status} per {seconds} s.",
    ),
    (
        "id",
        [
            ("Teracuni", "Kehilangan nyawa setiap detik."),
            ("Pingsan", "Tidak bisa bertindak atau bergerak."),
            ("Melambat", "Serangan datang lebih lambat."),
        ],
        "{status} selama {seconds} dtk.",
    ),
    (
        "ru",
        [
            ("Отравление", "Теряет здоровье каждую секунду."),
            ("Оглушение", "Не может действовать и двигаться."),
            ("Замедление", "Удары наносятся медленнее."),
        ],
        "{status}: {seconds} с.",
    ),
    (
        "ja",
        [
            ("毒", "毎秒体力を失う。"),
            ("気絶", "行動も移動もできない。"),
            ("鈍足", "攻撃が遅くなる。"),
        ],
        "{status}（{seconds}秒）",
    ),
    (
        "ko",
        [
            ("중독", "매초 체력을 잃습니다."),
            ("기절", "행동하거나 움직일 수 없습니다."),
            ("둔화", "공격이 느려집니다."),
        ],
        "{status} ({seconds}초)",
    ),
    (
        "zh",
        [
            ("中毒", "每秒失去生命。"),
            ("眩晕", "无法行动或移动。"),
            ("减速", "攻击变慢。"),
        ],
        "{status}，持续 {seconds} 秒。",
    ),
];

/// Statuses become content: `statuses/poison|stun|slow.ron` (with names
/// and the new message in every language), and every `kind: Poison` of a
/// technique or a monster phase names its status instead.
fn v2_statuses(files: &mut Vec<(String, String)>, out: &mut Upgraded) {
    let mut changed = Vec::new();
    for (path, text) in files.iter_mut() {
        if !(path.starts_with("techniques/") || path.starts_with("monsters/")) {
            continue;
        }
        let mut new = text.clone();
        for (id, kind) in STATUSES {
            new = new.replace(&format!("Some((kind: {kind}"), &format!("Some((status: \"{id}\""));
        }
        if new != *text {
            *text = new;
            changed.push(path.clone());
        }
    }
    for p in changed {
        if !out.changed.contains(&p) {
            out.changed.push(p);
        }
    }
    for (id, kind) in STATUSES {
        let path = format!("statuses/{id}.ron");
        if !files.iter().any(|(p, _)| *p == path) {
            set(
                files,
                &path,
                format!("// A status blows may leave (format 3).\n(effect: {kind})\n"),
                out,
            );
        }
    }
    let locales: Vec<String> = {
        let mut l: Vec<String> = files
            .iter()
            .filter_map(|(p, _)| {
                let rest = p.strip_prefix("text/")?;
                let (loc, file) = rest.split_once('/')?;
                (!file.contains('/')).then(|| loc.to_owned())
            })
            .collect();
        l.sort();
        l.dedup();
        l
    };
    for locale in locales {
        let row = STATUS_TEXTS
            .iter()
            .find(|(l, _, _)| *l == locale)
            .unwrap_or_else(|| {
                out.notes.push(format!(
                    "text/{locale}/statuses.ron: written in English, translate it"
                ));
                &STATUS_TEXTS[0]
            });
        let q = |s: &str| format!("{s:?}");
        let mut text = String::from("// Statuses by name (format 3).\n{\n");
        let mut line = |k: String, v: &str, note: &str| {
            if locale == "en" {
                let _ = writeln!(
                    text,
                    "    {}: (text: {}, note: {}, max_chars: 60),",
                    q(&k),
                    q(v),
                    q(note)
                );
            } else {
                let _ = writeln!(text, "    {}: {},", q(&k), q(v));
            }
        };
        for ((id, _), (name, desc)) in STATUSES.iter().zip(row.1.iter()) {
            line(
                format!("status.{id}.name"),
                name,
                "Name of a status a blow leaves on its target.",
            );
            line(
                format!("status.{id}.desc"),
                desc,
                "What the status does, one short sentence.",
            );
        }
        line(
            "system.status_applied".into(),
            row.2,
            "The character got a status. {status}: its name; {seconds}: how long.",
        );
        text.push_str("}\n");
        set(files, &format!("text/{locale}/statuses.ron"), text, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v1() -> Vec<(String, String)> {
        let appearance = r##"(
            bodies: [(id: "body_a", color: "#5b6b8c", sprite: "body_a", clothes: "clothes_a"), (id: "body_b")],
            skins: [(id: "skin_1", color: "#f6d7c3")],
            hair_styles: [(id: "short", sprite: "hair_short"), (id: "bald")],
            hair_colors: [(id: "black", color: "#1b1b1f")],
        )"##;
        vec![
            ("appearance/appearance.ron".into(), appearance.into()),
            ("text/en/kit.ron".into(), "{}".into()),
            ("text/pt-BR/kit.ron".into(), "{}".into()),
            ("text/eo/kit.ron".into(), "{}".into()),
        ]
    }

    #[test]
    fn format_1_becomes_parts_with_names_in_every_language() {
        let mut files = v1();
        assert_eq!(format_of(&files), Ok(1));
        let up = upgrade(&mut files).unwrap();
        assert_eq!(up.from, 1);
        assert_eq!(format_of(&files), Ok(CONTENT_FORMAT));
        let text = |p: &str| {
            files
                .iter()
                .find(|(f, _)| f == p)
                .map(|(_, t)| t.clone())
                .unwrap()
        };
        let a = text("appearance/appearance.ron");
        assert!(
            a.contains("(id: \"clothes\", options: [") && a.contains("palette: \"hair_color\""),
            "{a}"
        );
        assert!(text("text/pt-BR/appearance_parts.ron").contains("\"Cabelo\""));
        assert!(text("text/en/appearance_parts.ron").contains("max_chars"));
        // A language the kit does not know: English, and a note to translate.
        assert!(text("text/eo/appearance_parts.ron").contains("\"Hair\""));
        assert!(up.notes.iter().any(|n| n.contains("text/eo")));
        // Again: nothing to do.
        let again = upgrade(&mut files).unwrap();
        assert!(again.changed.is_empty());
    }

    #[test]
    fn a_newer_format_is_refused() {
        let mut files = vec![(FORMAT_FILE.to_owned(), format_text(CONTENT_FORMAT + 1))];
        assert!(upgrade(&mut files).unwrap_err().contains("newer kit"));
    }

    #[test]
    fn the_upgraded_example_loads() {
        // The template as it was before format 2, upgraded, is valid content.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates/new-game/content");
        let cat = crate::load(&root).unwrap();
        let mut files: Vec<(String, String)> = cat
            .files
            .iter()
            .filter(|(p, _)| p != FORMAT_FILE && !p.ends_with("appearance_parts.ron"))
            .cloned()
            .collect();
        let old = v1().remove(0);
        for f in files.iter_mut().filter(|(p, _)| *p == old.0) {
            f.1 = r##"(
                bodies: [(id: "body_a", color: "#5b6b8c", sprite: "body_a", clothes: "clothes_a"), (id: "body_b", color: "#6b5b8c")],
                skins: [(id: "skin_1", color: "#f6d7c3"), (id: "skin_2", color: "#e8b996"), (id: "skin_3", color: "#c99471"),
                        (id: "skin_4", color: "#a8724f"), (id: "skin_5", color: "#7d5038"), (id: "skin_6", color: "#4f3224")],
                hair_styles: [(id: "short", sprite: "hair_short"), (id: "long"), (id: "ponytail", sprite: "hair_ponytail"),
                              (id: "braid"), (id: "curly"), (id: "spiky"), (id: "topknot"), (id: "bald")],
                hair_colors: [(id: "black", color: "#1b1b1f"), (id: "dark_brown", color: "#3b2619"), (id: "chestnut", color: "#6e3f22"),
                              (id: "blonde", color: "#d9b46a"), (id: "red", color: "#a8371f"), (id: "auburn", color: "#7c2f24"),
                              (id: "gray", color: "#8d8d8d"), (id: "white", color: "#e9e9e9"), (id: "blue", color: "#2f5fb8"),
                              (id: "green", color: "#3a8a4a")],
            )"##
            .into();
        }
        // Format 1 also had none of the part names.
        for f in files
            .iter_mut()
            .filter(|(p, _)| p.starts_with("text/") && p.ends_with("/kit.ron"))
        {
            f.1 =
                f.1.lines()
                    .filter(|l| {
                        !l.contains("appearance.part.")
                            && !l.contains("appearance.palette.")
                            && !l.contains("appearance.clothes.")
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
        }
        // Armour on a part came later: format 1 had none of these parts to wear it on.
        let on_parts =
            ["leather_armor", "iron_cap", "leather_boots", "cloth_robe"].map(|i| format!("items/{i}.ron"));
        for f in files.iter_mut().filter(|(p, _)| on_parts.contains(p)) {
            f.1 = "(kind: Armor, weight: 1000, value: 100, durability: 50, equip: Some(Armor(defense: 1)))"
                .into();
        }
        upgrade(&mut files).unwrap();
        let refs: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
        let cat = crate::from_text(&refs).unwrap();
        if let Err(p) = cat.validate() {
            panic!("{p:?}");
        }
    }
}
