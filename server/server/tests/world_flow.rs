//! W2: a signal measured by a zone switches world quests on. The example's
//! wolves are all alive on their trail, so after a window or two the gateway
//! has summed the zone's reports, followed the streak and held the pay of
//! each world quest out of the town's treasury, in the database.
#![allow(clippy::unwrap_used, clippy::expect_used)] // test helpers

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// The council the example's dialogues name: a test that writes its own town
/// file keeps it, or the content would not load.
const COUNCIL: &str = r#"council: Some((vote_secs: 600, quorum: 3, proposals: [
    (id: "holiday", motion: LawOn("tax_holiday")), (id: "end_holiday", motion: LawOff("tax_holiday")),
    (id: "levy", motion: LawOn("levy")), (id: "end_levy", motion: LawOff("levy"))]))"#;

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

#[tokio::test(flavor = "multi_thread")]
async fn wolves_left_alone_open_the_towns_bounties() {
    let root = std::env::temp_dir().join(format!("world-flow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/everyday-system");
    copy_dir(&game.join("content"), &root.join("content"));
    // The shortest window and no patience, so the test waits seconds, not minutes.
    std::fs::write(
        root.join("content/signals/wolves_unchallenged.ron"),
        r#"(measure: MonstersAlive(monster: "wolf", zone: Some("wolf_trail")), window_secs: 5, threshold: 6, patience: 1)"#,
    )
    .unwrap();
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
            .args(["--zone", "wolf_trail", "--threads", "2"])
            .arg("--allow-missing-text")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    // The database is the server's: look at it once the server is up.
    for _ in 0..300 {
        if tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let repo = {
        let url = format!("sqlite:{}", root.join("data/game.db").display());
        let mut repo = None;
        for _ in 0..100 {
            if let Ok(r) = persistence::Repository::open(&url) {
                repo = Some(r);
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        repo.expect("the server made its database")
    };
    let mut rows = Vec::new();
    for _ in 0..80 {
        rows = repo.world_quests().await.unwrap_or_default();
        if rows.len() == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    let got: Vec<(&str, u64, bool)> = rows
        .iter()
        .map(|r| (r.quest.as_str(), r.escrow, r.open))
        .collect();
    // The bounty pays 120 to up to 5 players, the patrol 60.
    assert_eq!(
        got,
        vec![("trail_patrol", 300, true), ("wolf_trail_bounty", 600, true)]
    );
    // The last value of the signal is kept for the editor: 6 wolves alive.
    let signals = repo.signals().await.unwrap();
    assert!(
        signals
            .iter()
            .any(|(id, v, high, _, _)| id == "wolves_unchallenged" && *v == 6 && *high >= 1),
        "{signals:?}"
    );
    // 900 of the town's 2000 are held out of its treasury.
    let treasuries = repo.town_treasuries().await.unwrap();
    assert!(
        treasuries.contains(&("meadow_town".to_owned(), 1100)),
        "{treasuries:?}"
    );
}

/// A town with guards and an empty treasury cannot pay them: its legitimacy
/// falls at each pay.
#[tokio::test(flavor = "multi_thread")]
async fn a_town_that_cannot_pay_its_guards_loses_legitimacy() {
    let root = std::env::temp_dir().join(format!("town-flow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/everyday-system");
    copy_dir(&game.join("content"), &root.join("content"));
    std::fs::write(
        root.join("content/towns/meadow_town.ron"),
        format!(
            r#"(zones: ["meadow"], treasury: 0, ceiling: 100000,
            guards: Some((wanted: 4, wage: 20, pay_every_secs: 10)),
            legitimacy: Some((start: 700, unpaid_guard: -60, window_secs: 600)),
            evasion: [(below: 400, permille: 300)], {COUNCIL})"#
        ),
    )
    .unwrap();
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
            .args(["--zone", "meadow", "--threads", "2"])
            .arg("--allow-missing-text")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    for _ in 0..300 {
        if tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let repo =
        persistence::Repository::open(&format!("sqlite:{}", root.join("data/game.db").display())).unwrap();
    // 700 -> 460 at the first pay (four guards unpaid), 220 at the second.
    let mut legitimacy = Vec::new();
    for _ in 0..80 {
        legitimacy = repo.town_states().await.unwrap_or_default();
        if legitimacy.first().is_some_and(|t| t.legitimacy <= 220) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    assert_eq!(
        legitimacy.first().map(|t| (t.town.as_str(), t.legitimacy)),
        Some(("meadow_town", 220))
    );
}

/// W4: a law switched and an event started from the editor (rows of the admin
/// log) reach the running server, which keeps them in the database; the
/// event moves the legitimacy of its town once.
#[tokio::test(flavor = "multi_thread")]
async fn a_law_and_an_event_switched_live_are_kept() {
    let root = std::env::temp_dir().join(format!("law-flow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/everyday-system");
    copy_dir(&game.join("content"), &root.join("content"));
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
            .args(["--zone", "meadow", "--threads", "2"])
            .arg("--allow-missing-text")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    for _ in 0..300 {
        if tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let repo =
        persistence::Repository::open(&format!("sqlite:{}", root.join("data/game.db").display())).unwrap();
    let row = |action: &str, target: &str, args: &str| persistence::AdminLogRow {
        id: 0,
        actor: "test".to_owned(),
        action: action.to_owned(),
        target: target.to_owned(),
        args: args.to_owned(),
        note: String::new(),
        created_at: 4_000_000_000,
    };
    repo.log_admin(row("live_law", "meadow_town", "tax_holiday|on"))
        .await
        .unwrap();
    repo.log_admin(row("live_event", "harvest_fair", "start"))
        .await
        .unwrap();
    // The server reads the log every 30 seconds at most.
    let mut seen = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..140 {
        seen = (
            repo.town_laws().await.unwrap_or_default(),
            repo.live_events().await.unwrap_or_default(),
            repo.town_states().await.unwrap_or_default(),
        );
        if !seen.0.is_empty() && !seen.1.is_empty() && seen.2.iter().any(|t| t.legitimacy == 730) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    assert_eq!(
        seen.0,
        vec![("meadow_town".to_owned(), "tax_holiday".to_owned(), true)]
    );
    assert_eq!(seen.1.first().map(|e| e.0.as_str()), Some("harvest_fair"));
    assert!(
        seen.2
            .iter()
            .any(|t| t.town == "meadow_town" && t.legitimacy == 730),
        "{:?}",
        seen.2
    );
}

/// W5: a town's policy table reacts on its own. An empty treasury turns the
/// levy on; guards left unpaid take the legitimacy under 250 and the town
/// holds its fair.
#[tokio::test(flavor = "multi_thread")]
async fn a_town_reacts_on_its_own_by_its_policy_table() {
    let root = std::env::temp_dir().join(format!("policy-flow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/everyday-system");
    copy_dir(&game.join("content"), &root.join("content"));
    std::fs::write(
        root.join("content/towns/meadow_town.ron"),
        format!(
            r#"(zones: ["meadow"], treasury: 0, ceiling: 100000,
            guards: Some((wanted: 4, wage: 20, pay_every_secs: 10)),
            legitimacy: Some((start: 700, unpaid_guard: -60, window_secs: 600)),
            policy: [
                (on: TreasuryBelow(100), off: Some(TreasuryAbove(800)), then: Law("levy")),
                (on: LegitimacyBelow(250), then: Event("harvest_fair")),
            ], {COUNCIL})"#
        ),
    )
    .unwrap();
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
            .args(["--zone", "meadow", "--threads", "2"])
            .arg("--allow-missing-text")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    for _ in 0..300 {
        if tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let repo =
        persistence::Repository::open(&format!("sqlite:{}", root.join("data/game.db").display())).unwrap();
    let mut seen = (Vec::new(), Vec::new());
    for _ in 0..160 {
        seen = (
            repo.town_policy().await.unwrap_or_default(),
            repo.live_events().await.unwrap_or_default(),
        );
        if seen.0.iter().any(|r| r.1 == 1) && !seen.1.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    // Row 1 (the levy) holds while the treasury is empty; row 2 started the fair.
    assert!(
        seen.0.contains(&("meadow_town".to_owned(), 0, true)),
        "{:?}",
        seen.0
    );
    assert_eq!(
        seen.1.first().map(|e| e.0.as_str()),
        Some("harvest_fair"),
        "{:?}",
        seen
    );
}
