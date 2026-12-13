//! New art and sound reach a connected client without a new client package
//! (D112): after login the server lists its `assets/` files with a hash of
//! each, serves the ones asked for, and sends a new list when a file is
//! added to the folder while it runs.
#![allow(clippy::unwrap_used, clippy::expect_used)] // test helpers

use base::{CharacterName, Locale};
use protocol::{AssetEntry, ClientMsg, MAX_SERVER_FRAME, PROTOCOL_VERSION, ServerMsg, asset_hash};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let target = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &target);
        } else {
            std::fs::copy(e.path(), target).unwrap();
        }
    }
}

struct Client {
    s: TcpStream,
    buf: Vec<u8>,
}

impl Client {
    async fn send(&mut self, m: &ClientMsg) {
        let mut b = Vec::new();
        protocol::encode(m, &mut b).unwrap();
        self.s.write_all(&b).await.unwrap();
    }

    /// The next message, whatever it is.
    async fn next(&mut self, wait: Duration) -> ServerMsg {
        let deadline = tokio::time::Instant::now() + wait;
        loop {
            if let Some((m, used)) = protocol::decode_frame::<ServerMsg>(&self.buf, MAX_SERVER_FRAME).unwrap()
            {
                self.buf.drain(..used);
                return m;
            }
            let mut chunk = vec![0u8; 256 * 1024];
            let n = tokio::time::timeout_at(deadline, self.s.read(&mut chunk))
                .await
                .expect("server answer")
                .unwrap();
            assert!(n > 0, "server closed the connection");
            self.buf.extend_from_slice(&chunk[..n]);
        }
    }

    /// A whole manifest (all its parts), skipping other messages.
    async fn manifest(&mut self, wait: Duration) -> (u64, Vec<AssetEntry>) {
        let mut files = Vec::new();
        loop {
            if let ServerMsg::AssetManifest {
                hash,
                part,
                parts,
                files: f,
            } = self.next(wait).await
            {
                files.extend(f);
                if part + 1 >= parts {
                    return (hash, files);
                }
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn art_is_listed_served_and_announced_when_it_changes() {
    let root = std::env::temp_dir().join(format!("assets-flow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates/new-game");
    copy_dir(&game.join("content"), &root.join("content"));
    copy_dir(&game.join("assets"), &root.join("assets"));
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let _server = Server(
        Command::new(env!("CARGO_BIN_EXE_server"))
            .args(["--dev", "--address", &format!("127.0.0.1:{port}")])
            .arg("--data-dir")
            .arg(root.join("data"))
            .arg("--content")
            .arg(root.join("content"))
            .arg("--assets")
            .arg(root.join("assets"))
            .args(["--zone", "meadow", "--threads", "2"])
            .arg("--allow-missing-text")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let mut s = None;
    for _ in 0..300 {
        if let Ok(c) = TcpStream::connect(("127.0.0.1", port)).await {
            s = Some(c);
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let mut c = Client {
        s: s.expect("server did not start"),
        buf: Vec::new(),
    };
    c.send(&ClientMsg::Hello {
        version: PROTOCOL_VERSION,
        locale: Locale::EN,
    })
    .await;
    c.send(&ClientMsg::DevLogin {
        name: CharacterName::try_from("Painter").unwrap(),
    })
    .await;
    loop {
        if matches!(c.next(Duration::from_secs(20)).await, ServerMsg::Welcome { .. }) {
            break;
        }
    }
    c.send(&ClientMsg::RequestAssetManifest).await;
    let (hash, files) = c.manifest(Duration::from_secs(20)).await;
    let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    assert!(paths.contains(&"icons/wolf.png"), "{paths:?}");
    assert!(paths.contains(&"tiles.ron"));
    assert!(
        paths
            .iter()
            .all(|p| !p.starts_with("text/") && !p.starts_with("fonts/")),
        "{paths:?}"
    );

    // A file asked for arrives whole and is the file on disk.
    let index = u16::try_from(paths.iter().position(|p| *p == "icons/wolf.png").unwrap()).unwrap();
    c.send(&ClientMsg::RequestAssets {
        hash,
        indexes: vec![index],
    })
    .await;
    let mut data = Vec::new();
    loop {
        if let ServerMsg::AssetFile {
            hash: h,
            index: i,
            part,
            parts,
            data: d,
        } = c.next(Duration::from_secs(20)).await
        {
            assert_eq!((h, i), (hash, index));
            data.extend(d);
            if part + 1 >= parts {
                break;
            }
        }
    }
    let on_disk = std::fs::read(root.join("assets/icons/wolf.png")).unwrap();
    assert_eq!(data, on_disk);
    assert_eq!(asset_hash(&data), files[usize::from(index)].hash);

    // A hash that is not the current one gets nothing.
    c.send(&ClientMsg::RequestAssets {
        hash: hash ^ 1,
        indexes: vec![index],
    })
    .await;

    // New art dropped in the folder while the server runs: a new list.
    std::fs::write(root.join("assets/icons/brand_new.png"), &on_disk).unwrap();
    let (new_hash, files) = c.manifest(Duration::from_secs(20)).await;
    assert_ne!(new_hash, hash);
    assert!(files.iter().any(|f| f.path == "icons/brand_new.png"));
    let _ = std::fs::remove_dir_all(&root);
}
