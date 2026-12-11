//! What players do together, through the real binary: friends, the
//! server-wide channel, a letter with copper, the market and a guild with
//! its own channel. Two clients play side by side.
#![allow(clippy::unwrap_used, clippy::expect_used)] // test helpers

use base::{CharacterName, ChatText, Locale};
use persistence::{Repository, SavedProgress, SavedSheet, SavedStack};
use protocol::{AskKind, ChatChannel, ClientMsg, MAX_SERVER_FRAME, PROTOCOL_VERSION, ServerMsg, SocialMsg};
use std::path::{Path, PathBuf};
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

    async fn social(&mut self, m: SocialMsg) {
        self.send(&ClientMsg::Social(m)).await;
    }

    /// Reads until `keep` says yes, or fails after 20 s.
    async fn until<T>(&mut self, what: &str, mut keep: impl FnMut(&ServerMsg) -> Option<T>) -> T {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        loop {
            while let Some((m, used)) =
                protocol::decode_frame::<ServerMsg>(&self.buf, MAX_SERVER_FRAME).unwrap()
            {
                self.buf.drain(..used);
                if let ServerMsg::Error { code, .. } = &m {
                    eprintln!("({what}) error: {code:?}");
                }
                if let Some(v) = keep(&m) {
                    return v;
                }
            }
            let mut chunk = vec![0u8; 256 * 1024];
            let n = tokio::time::timeout_at(deadline, self.s.read(&mut chunk))
                .await
                .unwrap_or_else(|_| panic!("no answer in time: {what}"))
                .unwrap();
            assert!(n > 0, "server closed the connection");
            self.buf.extend_from_slice(&chunk[..n]);
        }
    }
}

fn name(s: &str) -> CharacterName {
    CharacterName::try_from(s).unwrap()
}

fn sheet(coins: u64, ore: u32) -> SavedSheet {
    SavedSheet {
        coins,
        backpack: if ore > 0 {
            vec![Some(SavedStack {
                item: "iron_ore".into(),
                qty: ore,
            })]
        } else {
            Vec::new()
        },
        progress: SavedProgress {
            level: 20,
            ..SavedProgress::default()
        },
        ..SavedSheet::default()
    }
}

async fn join(port: u16, who: &str) -> Client {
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
    c.send(&ClientMsg::DevLogin { name: name(who) }).await;
    c
}

fn coins_of(m: &ServerMsg) -> Option<u64> {
    match m {
        ServerMsg::Inventory { coins, .. } => Some(*coins),
        _ => None,
    }
}

#[tokio::test]
async fn friends_mail_market_and_guilds() {
    let root: PathBuf = std::env::temp_dir().join(format!("server-social-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let db = format!("sqlite:{}", data.join("game.db").display());
    {
        let repo = Repository::open(&db).unwrap();
        repo.dev_character(&name("Alfa"), &sheet(50_000, 3), 1)
            .await
            .unwrap();
        repo.dev_character(&name("Bravo"), &sheet(1_000, 0), 1)
            .await
            .unwrap();
    }
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/everyday-system/content");
    let _server = Server(
        Command::new(env!("CARGO_BIN_EXE_server"))
            .args(["--dev", "--address", &format!("127.0.0.1:{port}")])
            .arg("--data-dir")
            .arg(&data)
            .arg("--content")
            .arg(&content)
            .args(["--zone", "meadow", "--threads", "2"])
            .arg("--allow-missing-text")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let mut a = join(port, "Alfa").await;
    let mut b = join(port, "Bravo").await;
    // The social window comes on entering.
    a.until("social on entering", |m| {
        matches!(m, ServerMsg::Social(_)).then_some(())
    })
    .await;
    b.until("social on entering", |m| {
        matches!(m, ServerMsg::Social(_)).then_some(())
    })
    .await;

    // Friends: Bravo is online in Alfa's list.
    a.social(SocialMsg::AddFriend { name: name("bravo") }).await;
    let online = a
        .until("friend listed", |m| match m {
            ServerMsg::Social(v) => v
                .friends
                .iter()
                .find(|f| f.name.as_str() == "Bravo")
                .map(|f| f.online),
            _ => None,
        })
        .await;
    assert!(online);

    // The world channel reaches everyone.
    a.send(&ClientMsg::Chat {
        channel: ChatChannel::Global,
        text: ChatText::try_from("hello world").unwrap(),
    })
    .await;
    b.until("world line", |m| match m {
        ServerMsg::ChatMessage {
            channel: ChatChannel::Global,
            text,
            ..
        } => (text.as_str() == "hello world").then_some(()),
        _ => None,
    })
    .await;

    // A letter with copper: postage destroyed, the copper waits in the mail.
    a.social(SocialMsg::SendMail {
        to: name("Bravo"),
        subject: protocol::MailSubject::try_from("hi").unwrap(),
        body: ChatText::try_from("for the road").unwrap(),
        items: Vec::new(),
        coins: 300,
    })
    .await;
    let unread = b
        .until("letter arrives", |m| match m {
            ServerMsg::Social(v) if v.unread_mail > 0 => Some(v.unread_mail),
            _ => None,
        })
        .await;
    assert_eq!(unread, 1);
    b.social(SocialMsg::MailList).await;
    let (id, coins) = b
        .until("mail list", |m| match m {
            ServerMsg::Mail(list) => list.first().map(|l| (l.id, l.coins)),
            _ => None,
        })
        .await;
    assert_eq!(coins, 300);
    b.social(SocialMsg::MailTake { id }).await;
    b.until("copper taken", |m| coins_of(m).filter(|c| *c == 1_300))
        .await;

    // The market: Alfa lists the ore, Bravo buys it and both get letters.
    a.social(SocialMsg::MarketList {
        slot: 0,
        qty: 3,
        price: 200,
    })
    .await;
    a.until("listed", |m| coins_of(m).filter(|c| *c < 50_000)).await;
    let mut listing = None;
    for _ in 0..50 {
        b.social(SocialMsg::MarketSearch {
            item: None,
            mine: false,
            page: 0,
        })
        .await;
        let found = b
            .until("market page", |m| match m {
                ServerMsg::Market(v) => Some(v.listings.first().map(|l| (l.id, l.price))),
                _ => None,
            })
            .await;
        if found.is_some() {
            listing = found;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let (listing, price) = listing.expect("the listing shows on the market");
    assert_eq!(price, 200);
    b.social(SocialMsg::MarketBuy { listing, price }).await;
    b.until("paid", |m| coins_of(m).filter(|c| *c == 1_100)).await;
    b.social(SocialMsg::MailList).await;
    let bought = b
        .until("bought letter", |m| match m {
            ServerMsg::Mail(list) => list
                .iter()
                .find(|l| l.kind == protocol::MailKind::Bought)
                .map(|l| (l.id, l.stacks.clone())),
            _ => None,
        })
        .await;
    assert_eq!(bought.1.first().map(|(_, q)| *q), Some(3));
    a.social(SocialMsg::MailList).await;
    let paid = a
        .until("sold letter", |m| match m {
            ServerMsg::Mail(list) => list
                .iter()
                .find(|l| l.kind == protocol::MailKind::Sold)
                .map(|l| l.coins),
            _ => None,
        })
        .await;
    // The example has no `social/rules.ron`: the market keeps the default 5 %.
    assert_eq!(paid, 200 - 200 * 50 / 1000, "the price less the market's share");

    // A guild: Alfa founds it, invites Bravo, and they share a channel.
    a.social(SocialMsg::FoundGuild {
        name: protocol::GuildName::try_from("Iron Wolves").unwrap(),
        tag: protocol::GuildTag::try_from("IW").unwrap(),
    })
    .await;
    a.until("guild founded", |m| match m {
        ServerMsg::Social(v) => v.guild.as_ref().map(|g| assert_eq!(g.rank, 0)),
        _ => None,
    })
    .await;
    a.social(SocialMsg::GuildInvite { name: name("Bravo") }).await;
    let (kind, what) = b
        .until("guild question", |m| match m {
            ServerMsg::SocialAsk { kind, what, .. } => Some((*kind, what.clone())),
            _ => None,
        })
        .await;
    assert_eq!((kind, what.as_str()), (AskKind::Guild, "Iron Wolves"));
    b.social(SocialMsg::Answer { accept: true }).await;
    b.until("in the guild", |m| match m {
        ServerMsg::Social(v) => v.guild.as_ref().map(|g| assert_eq!(g.members.len(), 2)),
        _ => None,
    })
    .await;
    b.send(&ClientMsg::Chat {
        channel: ChatChannel::Guild,
        text: ChatText::try_from("for the guild").unwrap(),
    })
    .await;
    a.until("guild line", |m| match m {
        ServerMsg::ChatMessage {
            channel: ChatChannel::Guild,
            from,
            ..
        } => (from.as_str() == "Bravo").then_some(()),
        _ => None,
    })
    .await;
    let _ = std::fs::remove_dir_all(&root);
}
