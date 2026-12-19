//! `pack`: a game's art as the one checked file a release ships.
//!
//! ```text
//! pack [GAME] [--out FILE] [--whole-fonts]
//! ```
//!
//! Checks every PNG of `GAME/assets/` against the grid ([`grid`]), cuts the
//! CJK font to the characters the game uses ([`fonts`]) and writes
//! `assets/` as `assets.pak` (default `GAME/assets.pak`), in the bundle
//! format the browser client also reads. The desktop client reads the pak
//! when its `assets/` folder is missing. Nothing is written when a check
//! fails.

mod fonts;
mod grid;

use client_files::bundle::{self, Files};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage: pack [GAME] [--out FILE] [--whole-fonts]
  GAME           the game folder, with content/ and assets/ (default: here)
  --out FILE     where the pak goes (default: GAME/assets.pak)
  --whole-fonts  keep the CJK font whole (every character, about 20 MB)";

struct Args {
    game: PathBuf,
    out: Option<PathBuf>,
    whole_fonts: bool,
}

fn parse(words: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut args = Args {
        game: PathBuf::from("."),
        out: None,
        whole_fonts: false,
    };
    let mut game = None;
    let mut it = words.into_iter();
    while let Some(w) = it.next() {
        match w.as_str() {
            "--out" => args.out = Some(it.next().ok_or("--out needs a file")?.into()),
            "--whole-fonts" => args.whole_fonts = true,
            "--help" | "-h" => return Err(String::new()),
            f if f.starts_with('-') => return Err(format!("unknown option {f}")),
            _ if game.is_some() => return Err(format!("one game folder only, got {w} too")),
            _ => game = Some(PathBuf::from(w)),
        }
    }
    if let Some(g) = game {
        args.game = g;
    }
    Ok(args)
}

fn main() -> ExitCode {
    let args = match parse(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) if e.is_empty() => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &Args) -> Result<(), String> {
    let assets = args.game.join("assets");
    let content = args.game.join("content");
    if !assets.is_dir() || !content.is_dir() {
        return Err(format!(
            "{} is not a game folder: it needs content/ and assets/",
            args.game.display()
        ));
    }
    let out = args.out.clone().unwrap_or_else(|| args.game.join("assets.pak"));
    // Compared whole: `./game/assets/x.pak` is inside `game/assets` too.
    let absolute = |p: &Path| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    let inside = |p: &Path| {
        let (p, a) = (absolute(p), absolute(&assets));
        let plain = |p: PathBuf| {
            p.components()
                .filter(|c| *c != std::path::Component::CurDir)
                .collect::<PathBuf>()
        };
        plain(p).starts_with(plain(a))
    };
    if inside(&out) {
        return Err(format!("{}: the pak cannot go inside assets/", out.display()));
    }
    let mut files = read_dir(&assets, "assets")?;
    // A download left half way (`mmo fonts`) is not part of the game.
    files.retain(|k, _| !k.ends_with(".part"));

    let problems = grid::check(&files);
    if !problems.is_empty() {
        for p in &problems {
            eprintln!("assets/{p}");
        }
        return Err(format!(
            "pack: {} problem(s) with the art; nothing written",
            problems.len()
        ));
    }
    println!(
        "grid: {} images fit",
        files.keys().filter(|k| k.ends_with(".png")).count()
    );

    if args.whole_fonts {
        println!("fonts: kept whole (--whole-fonts)");
    } else {
        let game_texts = read_dir(&content, "content")?;
        let texts = texts(&game_texts, &files);
        let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
        let cuts = fonts::cut_all(&files, &refs)?;
        if cuts.is_empty() {
            println!("fonts: no CJK font in assets/fonts/ (`mmo fonts` downloads it)");
        }
        for c in cuts {
            println!(
                "fonts: {} cut from {} KiB to {} KiB (faces {:?})",
                c.key.trim_start_matches("assets/"),
                c.before / 1024,
                c.bytes.len() / 1024,
                c.faces
            );
            files.insert(c.key, c.bytes);
        }
    }

    let bytes = bundle::encode(&files);
    std::fs::write(&out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
    println!(
        "{}: {} files, {} KiB",
        out.display(),
        files.len(),
        bytes.len() / 1024
    );
    Ok(())
}

fn read_dir(dir: &Path, prefix: &str) -> Result<Files, String> {
    let mut files = Files::new();
    bundle::add_dir(&mut files, dir, prefix).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(files)
}

/// Every text a player may read: the game's RON files (content and
/// interface texts) and the kit's interface texts in every language.
fn texts(content: &Files, assets: &Files) -> Vec<String> {
    let game = content
        .iter()
        .chain(
            assets
                .range("assets/text/".to_owned()..)
                .take_while(|(k, _)| k.starts_with("assets/text/")),
        )
        .filter(|(k, _)| k.ends_with(".ron"))
        .map(|(_, v)| String::from_utf8_lossy(v).into_owned());
    let kit = kit::dirs_in("text").into_iter().flat_map(|code| {
        kit::files_in(&format!("text/{code}"))
            .into_iter()
            .filter_map(move |f| kit::text(&format!("text/{code}/{f}")).map(str::to_owned))
    });
    game.chain(kit).collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn the_template_and_the_example_fit_the_grid() {
        for game in ["templates/new-game", "examples/everyday-system"] {
            let files = read_dir(&root().join(game).join("assets"), "assets").unwrap();
            assert_eq!(grid::check(&files), Vec::<String>::new(), "{game}");
        }
    }

    #[test]
    fn a_pak_holds_the_assets_folder() {
        let out = std::env::temp_dir().join(format!("pack-test-{}.pak", std::process::id()));
        let args = Args {
            game: root().join("templates/new-game"),
            out: Some(out.clone()),
            whole_fonts: false,
        };
        run(&args).unwrap();
        let files = bundle::decode(&std::fs::read(&out).unwrap()).unwrap();
        let _ = std::fs::remove_file(&out);
        assert!(files.contains_key("assets/tiles.ron"));
        assert!(files.contains_key("assets/sprites/tiles/grass.png"));
        assert!(files.keys().all(|k| k.starts_with("assets/")));
    }

    #[test]
    fn texts_include_the_kit_in_every_language() {
        let t = texts(&Files::new(), &Files::new()).concat();
        // Japanese and Korean interface texts of the kit.
        assert!(t.chars().any(|c| ('\u{3040}'..='\u{30FF}').contains(&c)));
        assert!(t.chars().any(|c| ('\u{AC00}'..='\u{D7A3}').contains(&c)));
    }

    #[test]
    fn the_pak_never_goes_inside_assets() {
        let game = root().join("templates/new-game");
        for out in [game.join("assets/x.pak"), game.join("./assets/./x.pak")] {
            let args = Args {
                game: game.clone(),
                out: Some(out),
                whole_fonts: true,
            };
            assert!(run(&args).unwrap_err().contains("inside assets/"));
        }
    }

    #[test]
    fn the_command_line() {
        let a = parse(["game".into(), "--out".into(), "x.pak".into()]).unwrap();
        assert_eq!(
            (a.game, a.out),
            (PathBuf::from("game"), Some(PathBuf::from("x.pak")))
        );
        assert!(parse(["--nope".into()]).is_err());
        assert!(parse(["a".into(), "b".into()]).is_err());
    }
}
