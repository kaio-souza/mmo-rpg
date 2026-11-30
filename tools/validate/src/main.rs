//! `validate`: checks content and architecture. Exit code 1 on any error.
//!
//! ```text
//! validate content/        texts in the ten locales and definitions
//! validate content/ --assets assets/   also warns on sprite or icon names without a file
//! and checks assets/sounds/sounds.ron
//! validate content/ --allow-missing-text   a key missing in a locale is a warning, not an error
//! validate content/ --upgrade   brings content of an older kit to this kit's format
//! validate arch            crate dependencies against arch.ron
//! ```
//!
//!

mod arch;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage:\n  validate <content-folder> [--assets <assets-folder>] [--allow-missing-text]\n  validate <content-folder> --upgrade\n  validate arch [--root <workspace-folder>]";

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // Development only, same meaning as the server's flag: a text still to
    // be translated shows in English instead of failing the check
    let allow_missing = args.iter().any(|a| a == "--allow-missing-text");
    args.retain(|a| a != "--allow-missing-text");
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["arch"] => arch::run(Path::new(".")),
        [folder, "--upgrade"] if !folder.starts_with('-') => upgrade(Path::new(folder)),
        ["arch", "--root", root] => arch::run(Path::new(root)),
        [folder] if !folder.starts_with('-') => content(&PathBuf::from(folder), None, allow_missing),
        [folder, "--assets", assets] if !folder.starts_with('-') => {
            content(&PathBuf::from(folder), Some(Path::new(assets)), allow_missing)
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("{msg}");
            ExitCode::FAILURE
        }
    }
}

/// Brings `folder` to this kit's content format: a copy of it first in
/// `<folder>-format<N>`, then the files the steps change, then the check.
fn upgrade(folder: &Path) -> Result<(), String> {
    let mut files = defs::read_files(folder).map_err(|e| format!("error: {e}"))?;
    let up = defs::upgrade(&mut files).map_err(|e| format!("error: {e}"))?;
    if up.changed.is_empty() {
        println!("content is format {}: nothing to upgrade", defs::CONTENT_FORMAT);
        return content(folder, None, false);
    }
    let name = folder
        .file_name()
        .map_or_else(|| "content".into(), |n| n.to_string_lossy().into_owned());
    let backup = folder.with_file_name(format!("{name}-format{}", up.from));
    if backup.exists() {
        return Err(format!(
            "error: {} already exists: move it away first",
            backup.display()
        ));
    }
    copy_dir(folder, &backup)?;
    println!("copy of the old content: {}", backup.display());
    for path in &up.changed {
        let Some((_, text)) = files.iter().find(|(p, _)| p == path) else {
            continue;
        };
        let to = folder.join(path);
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("error: {}: {e}", dir.display()))?;
        }
        std::fs::write(&to, text).map_err(|e| format!("error: {}: {e}", to.display()))?;
        println!("upgraded {path}");
    }
    for n in &up.notes {
        println!("note: {n}");
    }
    println!("format {} -> {}", up.from, defs::CONTENT_FORMAT);
    content(folder, None, false)
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    let err = |p: &Path, e: std::io::Error| format!("error: {}: {e}", p.display());
    std::fs::create_dir_all(to).map_err(|e| err(to, e))?;
    for entry in std::fs::read_dir(from).map_err(|e| err(from, e))? {
        let entry = entry.map_err(|e| err(from, e))?;
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        if src.is_dir() {
            copy_dir(&src, &dst)?;
        } else {
            std::fs::copy(&src, &dst).map_err(|e| err(&src, e))?;
        }
    }
    Ok(())
}

fn content(folder: &Path, assets: Option<&Path>, allow_missing: bool) -> Result<(), String> {
    let mut catalog = defs::load(folder).map_err(|e| format!("error: {e}"))?;
    let mut filled = Vec::new();
    if allow_missing {
        filled = catalog.fill_missing_text();
    }
    match catalog.validate() {
        Ok(c) => {
            for w in c.warnings() {
                println!("{w}");
            }
            for (locale, key) in &filled {
                println!("warning: [{locale}] `{key}`: missing translation, shown in English");
            }
            for w in assets
                .map(|a| defs::AssetNames::read(a).missing(&c))
                .unwrap_or_default()
            {
                println!("{w}");
            }
            if let Some(a) = assets {
                sounds(a, &c)?;
                effects(a, &c)?;
            }
            println!(
                "content ok: {} text keys in {} locales, {} NPCs, {} items, {} quests, hash {:016x}",
                c.keys().len(),
                c.locales().len(),
                c.npcs().count(),
                c.items().len(),
                c.quests().len(),
                c.content_hash()
            );
            if !filled.is_empty() {
                println!(
                    "{} text(s) still to translate (--allow-missing-text)",
                    filled.len()
                );
            }
            Ok(())
        }
        Err(problems) => {
            for p in &problems {
                println!("{p}");
            }
            // A game from before `format.ron` fails on what changed since.
            if !folder.join(defs::FORMAT_FILE).is_file() {
                println!("hint: no format.ron: a game made with an older kit needs `mmo upgrade`");
            }
            Err(format!("content has {} problem(s)", problems.len()))
        }
    }
}

/// `assets/effects.ron`: every error fails; techniques must exist.
fn effects(assets: &Path, catalog: &defs::ValidatedCatalog) -> Result<(), String> {
    let config = defs::read_effects(assets).map_err(|e| format!("error: {e}"))?;
    let mut errs = config.check();
    errs.extend(config.check_refs(catalog.techniques().map(|(_, t)| t.id.as_str())));
    if errs.is_empty() {
        return Ok(());
    }
    for e in &errs {
        println!("error: {e}");
    }
    Err(format!("effects.ron has {} problem(s)", errs.len()))
}

/// `assets/sounds/sounds.ron`: errors fail, missing files warn;
/// techniques and zones must exist in the content.
fn sounds(assets: &Path, catalog: &defs::ValidatedCatalog) -> Result<(), String> {
    let (config, files) = defs::read_sounds(assets).map_err(|e| format!("error: {e}"))?;
    let mut errs = config.check();
    errs.extend(config.check_refs(
        catalog.techniques().map(|(_, t)| t.id.as_str()),
        catalog.zones().map(|(_, z)| z.name.as_str()),
    ));
    if !errs.is_empty() {
        for e in &errs {
            println!("error: {e}");
        }
        return Err(format!("sounds.ron has {} problem(s)", errs.len()));
    }
    for w in config.missing_files(&files) {
        println!("{w}");
    }
    Ok(())
}
