//! Home visits through the real binary: the template's meadow, a cottage
//! (an instance zone) opened by a deed. A guest is told no while the host
//! is away or keeps the home private; with the rule on friends and the
//! guest a friend, the guest lands in the host's copy; when the host
//! leaves the game, the guest goes to the exit.
#![allow(clippy::unwrap_used, clippy::expect_used)] // test helpers

use base::{CharacterName, EntityId, Locale, TilePos};
use persistence::{Repository, SavedProgress, SavedSheet, SavedStack};
use protocol::{ClientMsg, HomeVisits, MAX_SERVER_FRAME, PROTOCOL_VERSION, ServerMsg, SocialMsg};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// The cottage's exit, on the plaza.
const EXIT: TilePos = TilePos::new(18, 15);

struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let path = e.path();
        if path.is_dir() {
            copy_dir(&path, &to.join(e.file_name()));
        } else {
            std::fs::copy(&path, to.join(e.file_name())).unwrap();
        }
    }
}

/// The template's content, a cottage zone, its deed and its home.
fn content(dir: &Path) {
    let template = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates/new-game/content");
    copy_dir(&template, dir);
    let cottage = dir.join("zones/cottage");
    std::fs::create_dir_all(&cottage).unwrap();
    std::fs::write(
        cottage.join("zone.ron"),
        "(origin: (x: 1000, y: 0), view_radius: 20, spawn: (x: 1002, y: 2), \
         instance: Some((exit: (x: 18, y: 15), close_after_secs: 2)))",
    )
    .unwrap();
    let row = "\"......\"";
    std::fs::write(
        cottage.join("map.ron"),
        format!("(legend: {{ '.': (floor: 1) }}, rows: [{}])", [row; 5].join(", ")),
    )
    .unwrap();
    std::fs::write(
        dir.join("items/cottage_deed.ron"),
        "(kind: Quest, binding: Character)",
    )
    .unwrap();
    std::fs::write(
        dir.join("text/en/cottage.ron"),
        "{ \"item.cottage_deed.name\": \"Deed\", \"item.cottage_deed.desc\": \"A home.\", \
         \"home.cottage.plot\": \"Plot\" }",
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("homes")).unwrap();
    std::fs::write(
        dir.join("homes/cottage.ron"),
        "(zone: \"cottage\", deed: \"cottage_deed\", plot_sprite: \"plot\")",
    )
    .unwrap();
}

fn name(s: &str) -> CharacterName {
    CharacterName::try_from(s).unwrap()
}

fn sheet(deed: bool) -> SavedSheet {
    SavedSheet {
        backpack: if deed {
            vec![Some(SavedStack {
                item: "cottage_deed".into(),
                qty: 1,
            })]
        } else {
            Vec::new()
        },
        progress: SavedProgress {
            level: 5,
            ..SavedProgress::default()
        },
        ..SavedSheet::default()
    }
}

struct Client {
    s: TcpStream,
    buf: Vec<u8>,
    me: EntityId,
    pos: TilePos,
    /// System lines read so far.
    lines: u32,
    social: Option<HomeVisits>,
}

impl Client {
    async fn connect(port: u16, who: &str) -> Client {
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
            me: EntityId::new(0),
            pos: TilePos::new(0, 0),
            lines: 0,
            social: None,
        };
        c.send(&ClientMsg::Hello {
            version: PROTOCOL_VERSION,
            locale: Locale::SOURCE,
        })
        .await;
        c.send(&ClientMsg::DevLogin { name: name(who) }).await;
        c.until("entered", |c| c.social.is_some()).await;
        c
    }

    async fn send(&mut self, m: &ClientMsg) {
        let mut b = Vec::new();
        protocol::encode(m, &mut b).unwrap();
        self.s.write_all(&b).await.unwrap();
    }

    async fn social(&mut self, m: SocialMsg) {
        self.send(&ClientMsg::Social(m)).await;
    }

    async fn until(&mut self, what: &str, mut done: impl FnMut(&Client) -> bool) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
        loop {
            while let Some((m, used)) =
                protocol::decode_frame::<ServerMsg>(&self.buf, MAX_SERVER_FRAME).unwrap()
            {
                self.buf.drain(..used);
                match m {
                    ServerMsg::Welcome { your_id, pos, .. } => {
                        self.me = your_id;
                        self.pos = pos;
                    }
                    ServerMsg::Snapshot { entities } => {
                        if let Some(e) = entities.iter().find(|e| e.id == self.me) {
                            self.pos = e.pos;
                        }
                    }
                    ServerMsg::Diff(d) => {
                        for (id, pos, _) in d.moved {
                            if id == self.me {
                                self.pos = pos;
                            }
                        }
                    }
                    ServerMsg::System { .. } => self.lines += 1,
                    ServerMsg::Social(v) => self.social = v.home_visits,
                    _ => {}
                }
                if done(self) {
                    return;
                }
            }
            let mut chunk = vec![0u8; 256 * 1024];
            let n = tokio::time::timeout_at(deadline, self.s.read(&mut chunk))
                .await
                .unwrap_or_else(|_| panic!("no answer in time: {what} at {:?}", self.pos))
                .unwrap();
            assert!(n > 0, "server closed the connection");
            self.buf.extend_from_slice(&chunk[..n]);
        }
    }

    /// Asks to visit `host` and waits for the System line that says no.
    async fn refused(&mut self, host: &str) {
        let before = self.lines;
        self.social(SocialMsg::VisitHome { name: name(host) }).await;
        self.until("told no", |c| c.lines > before).await;
        assert!(self.pos.x < 1000, "still outside: {:?}", self.pos);
    }
}

#[tokio::test]
async fn a_friend_visits_while_the_host_is_home_and_leaves_with_them() {
    let root: PathBuf = std::env::temp_dir().join(format!("server-home-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (dir, data) = (root.join("content"), root.join("data"));
    content(&dir);
    std::fs::create_dir_all(&data).unwrap();
    let db = format!("sqlite:{}", data.join("game.db").display());
    {
        let repo = Repository::open(&db).unwrap();
        repo.dev_character(&name("Host"), &sheet(true), 1).await.unwrap();
        repo.dev_character(&name("Guest"), &sheet(false), 1)
            .await
            .unwrap();
    }
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let _server = Process(
        Command::new(env!("CARGO_BIN_EXE_server"))
            .args([
                "--dev",
                "--address",
                &format!("127.0.0.1:{port}"),
                "--threads",
                "2",
            ])
            .arg("--data-dir")
            .arg(&data)
            .arg("--content")
            .arg(&dir)
            .arg("--allow-missing-text")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let mut host = Client::connect(port, "Host").await;
    let mut guest = Client::connect(port, "Guest").await;
    assert_eq!(
        host.social,
        Some(HomeVisits::Private),
        "a game with homes shows the rule"
    );

    // The host is not home yet.
    guest.refused("Host").await;

    // The deed takes the host home; the home is private.
    host.send(&ClientMsg::UseItem { slot: 0 }).await;
    host.until("home", |c| c.pos.x >= 1000).await;
    guest.refused("host").await;

    // Friends may come: the guest is a friend.
    host.social(SocialMsg::AddFriend { name: name("Guest") }).await;
    host.social(SocialMsg::HomeVisits {
        rule: HomeVisits::Friends,
    })
    .await;
    host.until("rule kept", |c| c.social == Some(HomeVisits::Friends))
        .await;
    guest.social(SocialMsg::VisitHome { name: name("host") }).await;
    guest.until("visiting", |c| c.pos.x >= 1000).await;

    // The host leaves the game: the guest goes to the exit.
    drop(host);
    guest.until("sent out", |c| c.pos.x < 1000).await;
    assert!(guest.pos.distance(EXIT) <= 2, "at the exit: {:?}", guest.pos);
    let _ = std::fs::remove_dir_all(&root);
}
