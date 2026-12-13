//! Names of the images in the assets folder:
//! every PNG under `sprites/` is a sprite and every PNG under `icons/` an
//! icon, named by file stem. Content calls art by these names; a name with
//! no file is drawn with the flat fallback, so it is a warning, not an error.

use crate::ValidatedCatalog;
use std::collections::BTreeSet;
use std::path::Path;

/// Sprite and icon names found on disk.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct AssetNames {
    pub sprites: BTreeSet<String>,
    pub icons: BTreeSet<String>,
    /// Width and height of each sprite, by name.
    pub sizes: std::collections::BTreeMap<String, (u32, u32)>,
}

impl AssetNames {
    /// Reads `<dir>/sprites/**.png` and `<dir>/icons/**.png`, plus the kit's
    /// default icons; a missing folder is empty.
    pub fn read(dir: &Path) -> AssetNames {
        let mut icons = crate::load::png_names(&dir.join("icons"));
        icons.extend(
            kit::files_in("icons")
                .into_iter()
                .filter_map(|f| f.strip_suffix(".png"))
                .map(str::to_owned),
        );
        AssetNames {
            sprites: crate::load::png_names(&dir.join("sprites")),
            icons,
            sizes: crate::load::png_sizes(&dir.join("sprites")),
        }
    }

    /// One warning per sprite or icon name the content uses without a file.
    pub fn missing(&self, catalog: &ValidatedCatalog) -> Vec<String> {
        let sprites = catalog.sprites().iter().filter(|n| !self.sprites.contains(*n));
        let icons = catalog.icons().iter().filter(|n| !self.icons.contains(*n));
        sprites
            .map(|n| format!("warning: sprite `{n}` has no file in assets/sprites/"))
            .chain(icons.map(|n| format!("warning: icon `{n}` has no file in assets/icons/")))
            .chain(self.object_sizes(catalog))
            .chain(self.erased(catalog))
            .collect()
    }

    /// An object's sprite is `(w + h) * 32` pixels wide, plus up to 32 on
    /// each side for the eaves, and at least as tall as the footprint's
    /// diamond; its `inside` and `night` sprites are the same size. A wrong
    /// size draws the object shifted, so each is a warning in plain words.
    fn object_sizes(&self, catalog: &ValidatedCatalog) -> Vec<String> {
        let mut out = Vec::new();
        for (id, def) in catalog.objects() {
            let (w, h) = (u32::from(def.w), u32::from(def.h));
            let base = (w + h) * 32;
            let diamond = (w + h) * 16;
            let main = self.sizes.get(&def.sprite);
            if let Some(&(pw, ph)) = main {
                if pw < base || pw > base + 64 || (pw - base) % 2 != 0 {
                    out.push(format!(
                        "warning: object `{id}`: `{}` is {pw} px wide; a {w}×{h} footprint needs {base} to {} (the eaves may add up to 32 on each side)",
                        def.sprite,
                        base + 64
                    ));
                }
                if ph < diamond {
                    out.push(format!(
                        "warning: object `{id}`: `{}` is {ph} px tall; the footprint's floor alone takes {diamond}",
                        def.sprite
                    ));
                }
            }
            for (what, name) in [("inside", &def.inside), ("night", &def.night)] {
                if name.is_empty() {
                    continue;
                }
                match (main, self.sizes.get(name)) {
                    (Some(m), Some(s)) if m != s => out.push(format!(
                        "warning: object `{id}`: the {what} sprite `{name}` is {}×{}, the main one is {}×{}: they must be the same size",
                        s.0, s.1, m.0, m.1
                    )),
                    _ => {}
                }
            }
        }
        out
    }

    /// P04: content left with the generic icon while `assets/icons/<id>.png`
    /// exists: the name was probably erased by mistake.
    fn erased(&self, catalog: &ValidatedCatalog) -> Vec<String> {
        catalog
            .without_icon()
            .into_iter()
            .filter(|(_, id)| self.icons.contains(*id))
            .map(|(folder, id)| {
                format!("warning: {folder}/{id}.ron: icon is empty but assets/icons/{id}.png exists")
            })
            .collect()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_real_content_has_all_its_art() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/everyday-system");
        let names = AssetNames::read(&root.join("assets"));
        assert!(names.sprites.contains("wolf") && names.icons.contains("generic_item"));
        // Translations still to be written are not this test's business
        // (`validate content/` checks those).
        let mut raw = crate::load(&root.join("content")).unwrap();
        let _ = raw.fill_missing_text();
        let catalog = raw.validate().unwrap();
        assert_eq!(names.missing(&catalog), Vec::<String>::new());
    }

    #[test]
    fn an_object_sprite_of_the_wrong_size_is_said_so_in_plain_words() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/everyday-system");
        let mut names = AssetNames::read(&root.join("assets"));
        let mut raw = crate::load(&root.join("content")).unwrap();
        let _ = raw.fill_missing_text();
        let catalog = raw.validate().unwrap();
        // A 3x3 house: 192 px of base, up to 256 with the eaves.
        assert_eq!(names.sizes.get("house_stone_small").map(|s| s.0), Some(232));
        names.sizes.insert("house_stone_small".into(), (180, 50));
        names.sizes.insert("house_stone_small_open".into(), (232, 200));
        let said = names.missing(&catalog).join("\n");
        assert!(
            said.contains("`house_stone_small` is 180 px wide; a 3×3 footprint needs 192 to 256"),
            "{said}"
        );
        assert!(
            said.contains("50 px tall; the footprint's floor alone takes 96"),
            "{said}"
        );
        assert!(
            said.contains("the inside sprite `house_stone_small_open` is 232×200"),
            "{said}"
        );
    }
}
