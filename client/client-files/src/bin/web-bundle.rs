//! `web-bundle CONTENT_DIR ASSETS OUT`: a game's `content/` and `assets/`
//! in one file, the one the browser client fetches at start. `ASSETS` is the
//! folder, or an `assets.pak` made by `pack` (art checked, CJK font cut).

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [content, assets, out] = args.as_slice() else {
        eprintln!("usage: web-bundle CONTENT_DIR ASSETS_DIR|ASSETS.pak OUT");
        return std::process::ExitCode::from(2);
    };
    let mut files = client_files::bundle::Files::new();
    if let Err(e) = client_files::bundle::add_dir(&mut files, std::path::Path::new(content), "content") {
        eprintln!("{content}: {e}");
        return std::process::ExitCode::FAILURE;
    }
    let art = if std::path::Path::new(assets).is_file() {
        std::fs::read(assets)
            .map_err(|e| e.to_string())
            .and_then(|b| client_files::bundle::decode(&b))
            .map(|pak| files.extend(client_files::bundle::rekey(pak, "assets", "assets")))
    } else {
        client_files::bundle::add_dir(&mut files, std::path::Path::new(assets), "assets")
            .map_err(|e| e.to_string())
    };
    if let Err(e) = art {
        eprintln!("{assets}: {e}");
        return std::process::ExitCode::FAILURE;
    }
    let bytes = client_files::bundle::encode(&files);
    if let Err(e) = std::fs::write(out, &bytes) {
        eprintln!("{out}: {e}");
        return std::process::ExitCode::FAILURE;
    }
    println!("{out}: {} files, {} KiB", files.len(), bytes.len() / 1024);
    std::process::ExitCode::SUCCESS
}

#[cfg(target_arch = "wasm32")]
fn main() {}
