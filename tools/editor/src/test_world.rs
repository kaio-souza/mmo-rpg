//! The test world ([E7](../../../docs/editor-live.md)): the draft running
//! in a server of its own (`server --dev`, its own database in
//! `test-world/`), played in a browser from the editor's own address
//! (`/test/`), so big changes are tried before players see them. On a
//! published game's server the page and the world's WebSocket are on the
//! private network, like the editor.

use std::net::{IpAddr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// The test world's game port (local only) and its browser port.
pub const GAME_PORT: u16 = 7010;
pub const WS_PORT: u16 = 7011;
const WAIT: Duration = Duration::from_secs(30);
/// The kit's browser client, next to the editor.
const WEB_FILES: [&str; 3] = ["index.html", "client.js", "client_bg.wasm"];

#[derive(Default)]
pub struct TestWorld {
    child: Option<Child>,
}

impl TestWorld {
    pub fn running(&mut self) -> bool {
        match self.child.as_mut().map(Child::try_wait) {
            Some(Ok(None)) => true,
            Some(_) => {
                self.child = None;
                false
            }
            None => false,
        }
    }

    /// Starts the draft in a test server and builds its page in
    /// `<dir>/web`: the kit's client and the draft as `game.bundle`.
    pub fn start(&mut self, draft: &Path, assets: &Path, dir: &Path, ws_ip: IpAddr) -> Result<(), String> {
        if self.running() {
            return Ok(());
        }
        let web = dir.join("web");
        std::fs::create_dir_all(&web).map_err(|e| e.to_string())?;
        let kit = kit_web()?;
        for f in WEB_FILES {
            std::fs::copy(kit.join(f), web.join(f)).map_err(|e| format!("{f}: {e}"))?;
        }
        let bundle = Command::new(crate::launch::kit_tool("web-bundle"))
            .arg(draft)
            .arg(assets)
            .arg(web.join("game.bundle"))
            .stdout(Stdio::null())
            .status()
            .map_err(|e| format!("cannot run web-bundle: {e}"))?;
        if !bundle.success() {
            return Err(format!("web-bundle stopped: {bundle}"));
        }
        let mut child = Command::new(crate::launch::kit_tool("server"))
            .args(["--dev", "--watch-content", "true", "--address"])
            .arg(format!("127.0.0.1:{GAME_PORT}"))
            .arg("--ws-address")
            .arg(SocketAddr::new(ws_ip, WS_PORT).to_string())
            .arg("--content")
            .arg(draft)
            .arg("--data-dir")
            .arg(dir.join("data"))
            .arg("--replay-dir")
            .arg(dir.join("replays"))
            .arg("--allow-missing-text")
            .stdin(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot start the test server: {e}"))?;
        let addr = SocketAddr::from(([127, 0, 0, 1], GAME_PORT));
        let started = Instant::now();
        loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                return Err(format!(
                    "the test server stopped: {status} (is port {GAME_PORT} taken?)"
                ));
            }
            if TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_ok() {
                break;
            }
            if started.elapsed() > WAIT {
                let _ = child.kill();
                return Err("the test server did not answer".into());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        self.child = Some(child);
        Ok(())
    }

    pub fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl Drop for TestWorld {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The kit's browser client: `web/` next to the editor, as `mmo` finds it.
fn kit_web() -> Result<PathBuf, String> {
    let dir = std::env::current_exe()
        .ok()
        .and_then(|me| me.parent().map(|d| d.join("web")))
        .unwrap_or_default();
    if WEB_FILES.iter().all(|f| dir.join(f).is_file()) {
        Ok(dir)
    } else {
        Err(format!(
            "the browser client is not in {}: build it once with client/client/web/build-kit.sh",
            dir.display()
        ))
    }
}

/// A file of the test page: only the page's own names.
pub fn page_file(dir: &Path, name: &str) -> Option<(Vec<u8>, &'static str)> {
    let name = if name.is_empty() { "index.html" } else { name };
    let kind = match name {
        "index.html" => "text/html; charset=utf-8",
        "client.js" => "text/javascript",
        "client_bg.wasm" => "application/wasm",
        "game.bundle" => "application/octet-stream",
        _ => return None,
    };
    std::fs::read(dir.join("web").join(name)).ok().map(|b| (b, kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_serves_only_its_files() {
        let d = Path::new("/nonexistent");
        assert!(page_file(d, "../game.db").is_none());
        assert!(page_file(d, "index.html").is_none(), "missing on disk");
    }
}
