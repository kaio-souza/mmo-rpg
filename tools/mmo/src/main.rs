//! `mmo`: one command for a game. It runs the kit's other tools (`server`,
//! `client`, `editor`, `validate`) that sit next to it in the same folder,
//! so a game is made, checked, played and packaged without their flags.
//!
//! ```text
//! mmo new <folder> [--kit DIR]   copy the new-game template to <folder>
//! mmo edit                       the editor on this game
//! mmo check                      validate this game's content and assets
//! mmo play [--name NAME]         server (--dev) and client; --name skips the login
//! mmo play --web [--port P]      server (--dev) and the browser client at http://127.0.0.1:P/
//! mmo fonts                      download the CJK font (zh, ja, ko) into assets/fonts/
//! mmo upgrade                    bring this game's content to this kit's format (a copy first)
//! mmo publish [--out DIR]        check, then copy content, assets, the binaries and web/ to DIR
//! ```
//!
//! Every command but `new` runs from the game folder.

mod fonts;
mod web;

use clap::{Parser, Subcommand};
use std::fmt::Display;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode};
use std::time::{Duration, Instant};

/// The address `mmo play` uses: the server's default in `--dev`.
const PLAY_ADDR: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 7000);
/// The server's WebSocket port for browsers in `mmo play --web`.
const WEB_WS_ADDR: &str = "127.0.0.1:7001";
/// The kit's browser client: these files, made by
/// `client/client/web/build-kit.sh` into `web/` next to `mmo`.
const WEB_FILES: [&str; 3] = ["index.html", "client.js", "client_bg.wasm"];
/// How long `mmo play` waits for the server to answer.
const SERVER_WAIT: Duration = Duration::from_secs(20);

type Outcome<T = ()> = Result<T, String>;

#[derive(Parser)]
#[command(version, about = "One command for a game: new, edit, check, play, publish")]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Copy the new-game template to a new folder.
    New {
        /// The folder to create (it must not exist, or be empty).
        folder: PathBuf,
        /// The kit's folder, when `mmo` does not run from inside it.
        #[arg(long)]
        kit: Option<PathBuf>,
    },
    /// Open the editor on this game.
    Edit,
    /// Validate this game's content and assets.
    Check,
    /// Download the CJK font (Chinese, Japanese, Korean) into `assets/fonts/`.
    Fonts,
    /// Bring this game's content to this kit's format; the old content is
    /// kept in `content-format<N>/`.
    Upgrade,
    /// Run the server (dev mode) and the client on this game.
    Play {
        /// Skip the screens and enter as this character (3 to 16 letters,
        /// digits or `_`); without it the login screen opens.
        #[arg(long)]
        name: Option<String>,
        /// Play in the browser instead: the page is served on `--port`.
        #[arg(long)]
        web: bool,
        /// The page's port with `--web`.
        #[arg(long, default_value_t = 8080)]
        port: u16,
    },
    /// Check, then copy content, assets and the server and client binaries to a folder.
    Publish {
        /// Where the package goes; it must not exist yet.
        #[arg(long, default_value = "dist")]
        out: PathBuf,
        /// Leave out the browser client (`web/`).
        #[arg(long)]
        no_web: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Cmd::New { folder, kit } => new_game(&folder, kit.as_deref()),
        Cmd::Edit => game_here().and_then(|()| run("editor", &[])),
        Cmd::Check => check(),
        Cmd::Fonts => fonts::run(),
        Cmd::Upgrade => game_here().and_then(|()| run("validate", &["content", "--upgrade"])),
        Cmd::Play { name, web: false, .. } => play(name.as_deref()),
        Cmd::Play {
            name,
            web: true,
            port,
        } => play_web(name.as_deref(), port),
        Cmd::Publish { out, no_web } => publish(&out, !no_web),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("mmo: {msg}");
            ExitCode::FAILURE
        }
    }
}

fn new_game(folder: &Path, kit: Option<&Path>) -> Outcome {
    let template = template_dir(kit)?;
    if folder.exists() && !is_empty_dir(folder)? {
        return Err(format!(
            "{} already exists and is not an empty folder",
            folder.display()
        ));
    }
    copy_dir(&template, folder)?;
    println!("created {}", folder.display());
    println!("next: cd {} && mmo play", folder.display());
    Ok(())
}

fn check() -> Outcome {
    game_here()?;
    run("validate", &["content", "--assets", "assets"])
}

fn play(name: Option<&str>) -> Outcome {
    game_here()?;
    if TcpStream::connect_timeout(&PLAY_ADDR, Duration::from_millis(200)).is_ok() {
        return Err(format!("something already listens on {PLAY_ADDR}: stop it first"));
    }
    let mut server = Command::new(tool("server"))
        .arg("--dev")
        .spawn()
        .map_err(|e| format!("cannot start the server: {e}"))?;
    let addr = PLAY_ADDR.to_string();
    let mut client_args = vec!["--dev", "--server", addr.as_str()];
    if let Some(name) = name {
        client_args.extend(["--name", name]);
    }
    let result = wait_for_server(&mut server).and_then(|()| run("client", &client_args));
    // The server runs for the client only: it stops when the client does.
    let _ = server.kill();
    let _ = server.wait();
    result
}

fn publish(out: &Path, web: bool) -> Outcome {
    game_here()?;
    run("validate", &["content", "--assets", "assets"])?;
    let mut binaries = Vec::new();
    for name in ["server", "client"] {
        let path = sibling(name).ok_or_else(|| {
            format!("the {name} binary is not next to mmo: build the kit with `cargo build --release`")
        })?;
        binaries.push((path, format!("{name}{}", std::env::consts::EXE_SUFFIX)));
    }
    if out.exists() {
        return Err(format!(
            "{} already exists: remove it or pass --out",
            out.display()
        ));
    }
    // The art checked against the grid, with the CJK font cut: what a
    // player's client needs in place of assets/ (the server keeps the
    // folder). Made first, so a failed check leaves no half package.
    let packed = std::env::temp_dir().join(format!("mmo-publish-{}.pak", std::process::id()));
    run("pack", &[".", "--out", &packed.to_string_lossy()])?;
    let result = write_package(out, &binaries, &packed, web);
    let _ = std::fs::remove_file(&packed);
    result?;
    let web_note = if web {
        "; web/ (serve it as static files; the server takes browsers with --ws-address)"
    } else {
        ""
    };
    println!(
        "package in {}: server, content/, assets/ (the server); client/ with client, content/, assets.pak (players){web_note}",
        out.display()
    );
    Ok(())
}

/// The server's part at the top (it serves live art from `assets/`); the
/// players' part in `client/`, with the art as the one checked file.
fn write_package(out: &Path, binaries: &[(PathBuf, String)], packed: &Path, web: bool) -> Outcome {
    let player = out.join("client");
    at(std::fs::create_dir_all(&player), &player)?;
    for dir in ["content", "assets"] {
        copy_dir(Path::new(dir), &out.join(dir))?;
    }
    copy_dir(Path::new("content"), &player.join("content"))?;
    for (from, file) in binaries {
        let to = if file.starts_with("client") { &player } else { out };
        at(std::fs::copy(from, to.join(file)), from)?;
    }
    let pak = player.join("assets.pak");
    at(std::fs::copy(packed, &pak), packed)?;
    if web {
        write_web(&out.join("web"), &pak)?;
    }
    Ok(())
}

/// The kit's browser client: `web/` next to `mmo`; from the kit's source,
/// built on first use.
fn kit_web() -> Outcome<PathBuf> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = me.parent().map(|d| d.join("web")).unwrap_or_default();
    let ready = |d: &Path| WEB_FILES.iter().all(|f| d.join(f).is_file());
    if ready(&dir) {
        return Ok(dir);
    }
    let script = me
        .ancestors()
        .map(|a| a.join("client/client/web/build-kit.sh"))
        .find(|s| s.is_file())
        .ok_or_else(|| {
            format!(
                "the browser client is not in {}: use a kit release, or build it with client/client/web/build-kit.sh (or pass --no-web)",
                dir.display()
            )
        })?;
    println!("building the browser client (once)...");
    let status = Command::new("sh")
        .arg(&script)
        .arg(&dir)
        .status()
        .map_err(|e| format!("cannot run {}: {e}", script.display()))?;
    if status.success() && ready(&dir) {
        Ok(dir)
    } else {
        Err(format!("{} stopped: {status}", script.display()))
    }
}

/// The browser client of this game in `to`: the kit's page and code, and
/// the game's `content/` and `assets` (the folder, or a pak made by `pack`)
/// as `game.bundle`.
fn write_web(to: &Path, assets: &Path) -> Outcome {
    let kit = kit_web()?;
    at(std::fs::create_dir_all(to), to)?;
    for f in WEB_FILES {
        at(std::fs::copy(kit.join(f), to.join(f)), &kit.join(f))?;
    }
    let bundle = to.join("game.bundle");
    run(
        "web-bundle",
        &["content", &assets.to_string_lossy(), &bundle.to_string_lossy()],
    )
}

/// The server and the browser client: the page on `port`, the server's
/// WebSocket on 7001; stops with Ctrl+C.
fn play_web(name: Option<&str>, port: u16) -> Outcome {
    game_here()?;
    if TcpStream::connect_timeout(&PLAY_ADDR, Duration::from_millis(200)).is_ok() {
        return Err(format!("something already listens on {PLAY_ADDR}: stop it first"));
    }
    let page = std::env::temp_dir().join(format!("mmo-web-{}", std::process::id()));
    write_web(&page, Path::new("assets"))?;
    let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .map_err(|e| format!("cannot serve the page on port {port}: {e}"))?;
    let mut server = Command::new(tool("server"))
        .args(["--dev", "--ws-address", WEB_WS_ADDR])
        .spawn()
        .map_err(|e| format!("cannot start the server: {e}"))?;
    if let Err(e) = wait_for_server(&mut server) {
        let _ = server.kill();
        return Err(e);
    }
    let mut link = format!("http://127.0.0.1:{port}/?server={WEB_WS_ADDR}&dev");
    if let Some(n) = name {
        link.push_str(&format!("&name={n}"));
    }
    println!("open: {link}");
    println!("a second player: the same link in another window (with &name=...). Ctrl+C stops.");
    let served = web::serve(listener, &page);
    let _ = server.kill();
    let _ = server.wait();
    let _ = std::fs::remove_dir_all(&page);
    served
}

/// A kit tool: next to `mmo` (both are in `target/release`), else on PATH.
fn tool(name: &str) -> PathBuf {
    sibling(name).unwrap_or_else(|| PathBuf::from(name))
}

fn sibling(name: &str) -> Option<PathBuf> {
    let me = std::env::current_exe().ok()?;
    let path = me
        .parent()?
        .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    path.is_file().then_some(path)
}

/// Runs a kit tool in the current folder and waits; a failure is an error.
fn run(name: &str, args: &[&str]) -> Outcome {
    let status = Command::new(tool(name))
        .args(args)
        .status()
        .map_err(|e| format!("cannot run {name}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{name} stopped: {status}"))
    }
}

/// The current folder must be a game: it has `content/` and `assets/`.
fn game_here() -> Outcome {
    for dir in ["content", "assets"] {
        if !Path::new(dir).is_dir() {
            return Err(format!(
                "no `{dir}/` folder here: run this from a game folder (see `mmo new`)"
            ));
        }
    }
    Ok(())
}

fn template_dir(kit: Option<&Path>) -> Outcome<PathBuf> {
    let found = match kit {
        Some(kit) => Some(kit.join("templates").join("new-game")),
        None => std::env::current_exe().ok().and_then(|me| {
            me.ancestors()
                .map(|a| a.join("templates").join("new-game"))
                .find(|t| t.is_dir())
        }),
    };
    found.filter(|t| t.is_dir()).ok_or_else(|| {
        "the new-game template was not found: run mmo from the kit (target/release), or pass --kit <kit folder>"
            .to_owned()
    })
}

/// Waits until the server accepts connections; fails if it stops first.
fn wait_for_server(server: &mut Child) -> Outcome {
    let started = Instant::now();
    loop {
        if let Some(status) = server.try_wait().map_err(|e| e.to_string())? {
            return Err(format!("the server stopped: {status}"));
        }
        if TcpStream::connect_timeout(&PLAY_ADDR, Duration::from_millis(200)).is_ok() {
            return Ok(());
        }
        if started.elapsed() > SERVER_WAIT {
            return Err(format!(
                "the server did not answer on {PLAY_ADDR} within {SERVER_WAIT:?}"
            ));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn is_empty_dir(path: &Path) -> Outcome<bool> {
    if !path.is_dir() {
        return Ok(false);
    }
    let mut entries = at(std::fs::read_dir(path), path)?;
    Ok(entries.next().is_none())
}

fn copy_dir(from: &Path, to: &Path) -> Outcome {
    at(std::fs::create_dir_all(to), to)?;
    for entry in at(std::fs::read_dir(from), from)? {
        let entry = at(entry, from)?;
        let target = to.join(entry.file_name());
        let source = entry.path();
        if at(entry.file_type(), &source)?.is_dir() {
            copy_dir(&source, &target)?;
        } else {
            at(std::fs::copy(&source, &target), &source)?;
        }
    }
    Ok(())
}

/// Adds the path to an I/O error's message.
fn at<T, E: Display>(result: Result<T, E>, path: &Path) -> Outcome<T> {
    result.map_err(|e| format!("{}: {e}", path.display()))
}
