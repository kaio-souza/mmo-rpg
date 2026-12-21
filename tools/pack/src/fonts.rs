//! Cutting the CJK font: the themes name faces of one big collection for
//! Chinese, Japanese and Korean (`fonts/NotoSansCJK-Regular.ttc#2`). A
//! release keeps, in every face a theme names, only the characters the
//! game's texts use plus a fixed base (ASCII, Latin-1, CJK punctuation,
//! kana, full-width forms, and the common characters players type in chat:
//! `common_<locale>.txt`, for the face's own language), and writes it back as a collection with the
//! same face numbers, so the themes need no change. A face no theme names
//! points at the first cut face.

use allsorts::binary::read::ReadScope;
use allsorts::font::{Font, MatchingPresentation};
use allsorts::font_data::FontData;
use allsorts::subset::{CmapTarget, SubsetProfile, subset};
use allsorts::tables::OpenTypeData;
use client_files::bundle::Files;
use std::collections::{BTreeMap, BTreeSet};

/// The locales whose theme fonts are cut.
const CJK: [&str; 3] = ["zh", "ja", "ko"];

/// Always kept, beyond the texts: what players type most in names and chat.
const BASE: [(u32, u32); 5] = [
    (0x20, 0x7E),     // ASCII
    (0xA0, 0xFF),     // Latin-1
    (0x3000, 0x303F), // CJK punctuation
    (0x3040, 0x30FF), // hiragana and katakana
    (0xFF00, 0xFFEF), // full-width forms
];

/// The characters common enough that chat needs them whatever the game's
/// texts say (D130), kept only in the faces a theme names for that locale:
/// GB2312 level 1 hanzi (3755), JIS X 0208 level 1 kanji (2965) and the
/// KS X 1001 hangul syllables (2350), taken from each standard's EUC table.
const COMMON: [(&str, &str); 3] = [
    ("zh", include_str!("common_zh.txt")),
    ("ja", include_str!("common_ja.txt")),
    ("ko", include_str!("common_ko.txt")),
];

/// The common characters of `locale` (none for a locale outside `CJK`).
fn common(locale: &str) -> impl Iterator<Item = char> + '_ {
    COMMON
        .iter()
        .filter(move |(l, _)| *l == locale)
        .flat_map(|(_, t)| t.chars())
        .filter(|c| !c.is_whitespace())
}

/// One font file cut down.
pub struct Cut {
    /// Its key in the pak (`assets/fonts/...`).
    pub key: String,
    pub bytes: Vec<u8>,
    pub before: usize,
    /// The faces cut (the rest point at the first).
    pub faces: Vec<u32>,
}

/// The fonts of `files` (keys `assets/...`) that the themes use only for
/// Chinese, Japanese or Korean, each cut to the characters of `texts`
/// (every RON text of the game and of the kit).
pub fn cut_all(files: &Files, texts: &[&str]) -> Result<Vec<Cut>, String> {
    let mut keep: BTreeSet<char> = BASE
        .iter()
        .flat_map(|&(a, b)| (a..=b).filter_map(char::from_u32))
        .collect();
    keep.extend(texts.iter().flat_map(|t| t.chars()).filter(|c| !c.is_control()));
    let mut out = Vec::new();
    for (file, faces) in cjk_fonts(files)? {
        let key = format!("assets/{file}");
        let Some(data) = files.get(&key) else {
            continue;
        };
        let bytes = cut(data, &faces, &keep).map_err(|e| format!("{file}: {e}"))?;
        out.push(Cut {
            key,
            bytes,
            before: data.len(),
            faces: faces.into_keys().collect(),
        });
    }
    Ok(out)
}

/// Font file (below `assets/`) to the faces the themes name for a CJK
/// locale. A file also named anywhere else in a theme is left whole.
/// Each face comes with the locales that name it.
fn cjk_fonts(files: &Files) -> Result<BTreeMap<String, Faces>, String> {
    let mut themes: BTreeMap<String, String> = kit::files_in("themes")
        .into_iter()
        .filter_map(|f| Some((f.to_owned(), kit::text(&format!("themes/{f}"))?.to_owned())))
        .collect();
    for (key, bytes) in files.range("assets/themes/".to_owned()..) {
        let Some(name) = key.strip_prefix("assets/themes/") else {
            break;
        };
        themes.insert(name.to_owned(), String::from_utf8_lossy(bytes).into_owned());
    }
    let mut cjk: BTreeMap<String, Faces> = BTreeMap::new();
    let mut elsewhere = BTreeSet::new();
    for (name, text) in &themes {
        let value: ron::Value = ron::from_str(text).map_err(|e| format!("themes/{name}: {e}"))?;
        let mut found = Vec::new();
        strings(&value, None, &mut found);
        for (s, locale) in found {
            if !s.starts_with("fonts/") {
                continue;
            }
            let (file, face) = match s.rsplit_once('#') {
                Some((f, i)) => (f.to_owned(), i.parse().unwrap_or(0)),
                None => (s, 0),
            };
            if let Some(locale) = locale {
                cjk.entry(file)
                    .or_default()
                    .entry(face)
                    .or_default()
                    .insert(locale);
            } else {
                elsewhere.insert(file);
            }
        }
    }
    cjk.retain(|f, _| !elsewhere.contains(f));
    Ok(cjk)
}

/// Face number to the CJK locales that name it.
type Faces = BTreeMap<u32, BTreeSet<&'static str>>;

/// Every string of a theme, and the CJK locale whose key it is under.
fn strings(v: &ron::Value, locale: Option<&'static str>, out: &mut Vec<(String, Option<&'static str>)>) {
    match v {
        ron::Value::String(s) => out.push((s.clone(), locale)),
        ron::Value::Map(m) => {
            for (k, v) in m.iter() {
                let here = match k {
                    ron::Value::String(s) => CJK.iter().copied().find(|l| *l == s),
                    _ => None,
                };
                strings(v, locale.or(here), out);
            }
        }
        ron::Value::Seq(s) => s.iter().for_each(|v| strings(v, locale, out)),
        ron::Value::Option(Some(v)) => strings(v, locale, out),
        _ => {}
    }
}

/// `data` (a font or a collection) with the faces `faces` cut to `keep`
/// plus the common characters of the locales that name each face.
fn cut(data: &[u8], faces: &Faces, keep: &BTreeSet<char>) -> Result<Vec<u8>, String> {
    let count = match ReadScope::new(data)
        .read::<FontData>()
        .map_err(|e| e.to_string())?
    {
        FontData::OpenType(f) => match f.data {
            OpenTypeData::Single(_) => 1,
            OpenTypeData::Collection(h) => h.offset_tables.len(),
        },
        _ => return Err("not an OpenType font or collection".into()),
    };
    let wanted: Vec<usize> = faces.keys().map(|&f| f as usize).filter(|&f| f < count).collect();
    if wanted.len() < faces.len() {
        return Err(format!("a theme names a face past the last one ({count} faces)"));
    }
    let mut cut_faces = Vec::new();
    for (&face, locales) in faces {
        let mut keep = keep.clone();
        keep.extend(locales.iter().flat_map(|l| common(l)));
        cut_faces.push(cut_face(data, face as usize, &keep)?);
    }
    if count == 1 {
        return cut_faces.pop().ok_or_else(|| "no face".into());
    }
    // Each face of the collection points at its cut, or at the first one.
    let slots: Vec<usize> = (0..count)
        .map(|i| wanted.iter().position(|&w| w == i).unwrap_or(0))
        .collect();
    Ok(collection(&cut_faces, &slots))
}

fn cut_face(data: &[u8], face: usize, keep: &BTreeSet<char>) -> Result<Vec<u8>, String> {
    let provider = || -> Result<_, String> {
        let font = ReadScope::new(data)
            .read::<FontData>()
            .map_err(|e| e.to_string())?;
        font.table_provider(face).map_err(|e| e.to_string())
    };
    let mut font = Font::new(provider()?).map_err(|e| e.to_string())?;
    let mut glyphs: BTreeSet<u16> = keep
        .iter()
        .map(|&c| {
            font.lookup_glyph_index(c, MatchingPresentation::NotRequired, None)
                .0
        })
        .collect();
    // Glyph 0 (the missing-glyph box) comes first, as every font needs.
    glyphs.remove(&0);
    let ids: Vec<u16> = std::iter::once(0).chain(glyphs).collect();
    subset(&provider()?, &ids, &SubsetProfile::Minimal, CmapTarget::Unicode)
        .map_err(|e| format!("face {face}: {e}"))
}

/// A font collection (`ttcf` 1.0) of `faces`; slot `i` of the collection is
/// `faces[slots[i]]`. Table offsets in a collection count from the start of
/// the file, so each face's directory is moved by where the face lands.
fn collection(faces: &[Vec<u8>], slots: &[usize]) -> Vec<u8> {
    let head = 12 + 4 * slots.len();
    let mut at = Vec::new();
    let mut body = Vec::new();
    for face in faces {
        while !(head + body.len()).is_multiple_of(4) {
            body.push(0);
        }
        let base = (head + body.len()) as u32;
        at.push(base);
        let mut f = face.clone();
        let tables = f.get(4..6).map_or(0, |n| u16::from_be_bytes([n[0], n[1]])) as usize;
        for t in 0..tables {
            let o = 12 + 16 * t + 8;
            if let Some(field) = f.get_mut(o..o + 4) {
                let moved = u32::from_be_bytes([field[0], field[1], field[2], field[3]]) + base;
                field.copy_from_slice(&moved.to_be_bytes());
            }
        }
        body.extend_from_slice(&f);
    }
    let mut out = b"ttcf".to_vec();
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&(slots.len() as u32).to_be_bytes());
    for &s in slots {
        out.extend_from_slice(&at.get(s).copied().unwrap_or(0).to_be_bytes());
    }
    out.extend_from_slice(&body);
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn load(bytes: &[u8], face: u32) -> fontdue::Font {
        let settings = fontdue::FontSettings {
            collection_index: face,
            ..fontdue::FontSettings::default()
        };
        fontdue::Font::from_bytes(bytes, settings).unwrap()
    }

    #[test]
    fn a_cut_face_keeps_only_the_wanted_characters() {
        let data = kit::file("fonts/Exo2-Regular.ttf").unwrap();
        let keep: BTreeSet<char> = "AB".chars().collect();
        let one = cut(data, &Faces::from([(0, BTreeSet::new())]), &keep).unwrap();
        assert!(one.len() < data.len() / 4, "{} of {}", one.len(), data.len());
        let f = load(&one, 0);
        assert_ne!(f.lookup_glyph_index('A'), 0);
        assert_eq!(f.lookup_glyph_index('Z'), 0);
        assert!(f.rasterize('B', 24.0).1.iter().any(|&p| p > 0));
    }

    #[test]
    fn the_common_sets_hold_each_standard() {
        for (locale, count, has) in [
            ("zh", 3755, ['的', '啊']),
            ("ja", 2965, ['亜', '腕']),
            ("ko", 2350, ['가', '힝']),
        ] {
            let set: BTreeSet<char> = common(locale).collect();
            assert_eq!(set.len(), count, "{locale}");
            assert!(has.iter().all(|c| set.contains(c)), "{locale}");
        }
        assert_eq!(common("en").count(), 0);
    }

    #[test]
    fn a_collection_keeps_its_face_numbers() {
        let data = kit::file("fonts/Exo2-Regular.ttf").unwrap();
        let a = cut_face(data, 0, &"A".chars().collect()).unwrap();
        let b = cut_face(data, 0, &"B".chars().collect()).unwrap();
        let ttc = collection(&[a, b], &[0, 0, 1]);
        for (face, has, lacks) in [(0, 'A', 'B'), (1, 'A', 'B'), (2, 'B', 'A')] {
            let f = load(&ttc, face);
            assert_ne!(f.lookup_glyph_index(has), 0, "face {face}");
            assert_eq!(f.lookup_glyph_index(lacks), 0, "face {face}");
        }
    }

    #[test]
    fn only_fonts_named_for_cjk_locales_are_cut() {
        let mut files = Files::new();
        files.insert(
            "assets/themes/mine.ron".into(),
            br#"Theme(id: "mine", fonts: (title: "fonts/Mine.ttf", text: "fonts/Mine.ttf", numbers: "fonts/Mine.ttf"),
                fonts_by_locale: { "ja": (title: "fonts/Big.ttc#0", text: "fonts/Big.ttc#3", numbers: "fonts/Mine.ttf") })"#
                .to_vec(),
        );
        let found = cjk_fonts(&files).unwrap();
        let ja = BTreeSet::from(["ja"]);
        assert_eq!(
            found.get("fonts/Big.ttc"),
            Some(&Faces::from([(0, ja.clone()), (3, ja)]))
        );
        // The kit's themes name the Noto collection for zh, ja and ko.
        let faces = found.get("fonts/NotoSansCJK-Regular.ttc").unwrap();
        assert_eq!(faces.keys().copied().collect::<Vec<_>>(), [0, 1, 2]);
        assert!(!found.contains_key("fonts/Mine.ttf"));
    }
}
