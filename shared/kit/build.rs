//! Lists every file under `defaults/` so `lib.rs` can embed them. It runs at
//! build time, so the no-IO rule of `shared/` does not apply to it.
#![allow(clippy::disallowed_methods)]
use std::fmt::Write as _;
use std::path::Path;

fn walk(dir: &Path, rel: &str, out: &mut Vec<(String, String)>) -> Result<(), Box<dyn std::error::Error>> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        let key = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        if e.path().is_dir() {
            walk(&e.path(), &key, out)?;
        } else {
            out.push((key, e.path().to_string_lossy().replace('\\', "/")));
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = Path::new(&std::env::var("CARGO_MANIFEST_DIR")?).join("defaults");
    println!("cargo:rerun-if-changed=defaults");
    let mut files = Vec::new();
    walk(&root, "", &mut files)?;
    let mut src = String::from("pub(crate) static FILES: &[(&str, &[u8])] = &[\n");
    for (key, path) in &files {
        writeln!(src, "    ({key:?}, include_bytes!({path:?})),")?;
    }
    src.push_str("];\n");
    let out = std::env::var("OUT_DIR")?;
    std::fs::write(Path::new(&out).join("files.rs"), src)?;
    Ok(())
}
