//! World quests: offered only while the world asks, paid from a town's
//! escrow, and the signals the zone measures for them. Content lives in the
//! test.

use crate::tests_trade::content_build;
use crate::types::{Command, DialogueOut, TickInput, TickOutput, WorldQuestEvent};
use crate::{CharacterSheet, Content, LoadLevel, Zone};
use base::{CharacterName, EntityId, PlayerId, TilePos, ZoneId};
use std::sync::Arc;

const P1: PlayerId = PlayerId::new(1);

/// A town that holds the zone, a signal on the dummy, a world quest to talk
/// to the smith, and a dialogue that offers it only while it is on offer.
fn content() -> Arc<Content> {
    let texts = "{ \"quest.bounty.name\": \"b\", \"quest.bounty.desc\": \"b\", \"quest.walk.name\": \"w\", \
        \"quest.walk.desc\": \"w\", \"d.hello\": \"h\", \"d.take\": \"t\", \"d.done\": \"d\", \"d.bye\": \"b\", \"d.give\": \"g\", \"d.grumble\": \"m\", \"d.event\": \"e\", \"d.ally\": \"a\", \"d.propose\": \"p\", \"d.vote\": \"v\", \"town.hollow.proposal.p_levy\": \"p\", \"faction.folk.name\": \"f\", \"law.levy.name\": \"l\", \"law.levy.desc\": \"l\", \"law.dry.name\": \"d\", \"law.dry.desc\": \"d\", \"event.fair.name\": \"f\" }";
    content_build(
        "(level: 1, hp: 100000, damage: (0, 0), xp: 1, aggro_radius: 0, leash: 30, respawn_ticks: 5)",
        "(proficiency: \"mining\", cooldown_ticks: 30, loot: \"vein\", xp: 5)",
        &[
            ("text/en/b.ron", texts),
            (
                "towns/hollow.ron",
                "(zones: [\"f\"], treasury: 1000, ceiling: 1000, guards: Some((npc: Some(\"smith\"), wanted: 4, wage: 1, pay_every_secs: 60)), legitimacy: Some((start: 700, unpaid_guard: -10, window_secs: 60)), council: Some((vote_secs: 60, quorum: 2, min_level: 1, proposals: [(id: \"p_levy\", motion: LawOn(\"levy\"))])))",
            ),
            (
                "zones/f/npcs.ron",
                "[(npc: \"smith\", pos: (x: 2, y: 1)), (npc: \"smith\", pos: (x: 3, y: 1)), (npc: \"smith\", pos: (x: 2, y: 2)), (npc: \"smith\", pos: (x: 3, y: 2))]",
            ),
            (
                "signals/crowd.ron",
                "(measure: MonstersAlive(monster: \"dummy\", zone: Some(\"f\")), window_secs: 5, threshold: 1, patience: 2)",
            ),
            (
                "quests/bounty.ron",
                "(objectives: [Talk(npc: \"smith\")], rewards: [Coins(100)], offer: World(signal: \"crowd\", town: \"hollow\", max_takers: 2, expires_secs: 600))",
            ),
            (
                "quests/walk.ron",
                "(objectives: [Patrol(points: [(x: 2, y: 2), (x: 7, y: 3)], radius: 1)], rewards: [Coins(10)])",
            ),
            ("factions/folk.ron", "(start: 0)"),
            ("laws/levy.ron", "(effects: [TaxRate(kind: Shop, permille: 100)])"),
            ("laws/dry.ron", "(effects: [BanItem(\"bread\"), ForbidPvp])"),
            (
                "events/fair.ron",
                "(duration_secs: 600, effects: [Law(town: \"hollow\", law: \"levy\"), Legitimacy(town: \"hollow\", delta: 20)])",
            ),
            ("npcs/smith.ron", "(shop: \"forge\", dialogue: \"talk\")"),
            (
                "npcs/dialogues/talk.ron",
                r#"(start: "g", nodes: { "g": (text: "d.hello", options: [
                    (text: "d.take", when: All([Offered("bounty"), Quest(quest: "bounty", state: NotStarted)]), effects: [StartQuest("bounty")]),
                    (text: "d.done", when: QuestReady("bounty"), effects: [CompleteQuest("bounty")]),
                    (text: "d.grumble", when: LegitimacyBelow(400)),
                    (text: "d.propose", when: All([LegitimacyBelow(1), Not(VoteOpen("p_levy"))]), effects: [Propose("p_levy")]),
                    (text: "d.vote", when: All([LegitimacyBelow(1), VoteOpen("p_levy")]), effects: [Vote(proposal: "p_levy", yes: true)]),
                    (text: "d.event", when: EventActive("fair")),
                    (text: "d.give", when: Coins(50), effects: [Donate(50), FactionChange(faction: "folk", delta: 10)]),
                    (text: "d.ally", when: FactionStanding(faction: "folk", at_least: 10)),
                    (text: "d.bye"),
                ]) })"#,
            ),
        ],
    )
}

struct Run {
    zone: Zone,
    out: TickOutput,
}

impl Run {
    fn new() -> Run {
        Run::with_coins(0)
    }

    fn with_coins(coins: u64) -> Run {
        let mut r = Run {
            zone: Zone::new(content(), ZoneId::new(0), 11).unwrap(),
            out: TickOutput::default(),
        };
        let mut sheet = CharacterSheet::new(CharacterName::try_from("hero").unwrap());
        sheet.coins = coins;
        r.tick(&[
            Command::Enter {
                player: P1,
                sheet: Box::new(sheet),
                pos: Some(TilePos::new(1, 1)),
            },
            Command::ItemIds { start: 1, end: 100 },
        ]);
        r
    }

    fn tick(&mut self, commands: &[Command]) {
        let input = TickInput {
            commands,
            now_unix: 1_000,
            load: LoadLevel::N0,
        };
        self.zone.tick(&input, &mut self.out);
    }

    fn smith(&self) -> EntityId {
        *self
            .zone
            .by_id
            .iter()
            .find(|(_, h)| self.zone.world.get::<&crate::zone::NpcComp>(**h).is_ok())
            .unwrap()
            .0
    }

    /// Opens the smith's dialogue: how many options the player sees.
    fn options(&mut self) -> usize {
        let target = self.smith();
        self.tick(&[Command::Talk { player: P1, target }]);
        match self.out.dialogue.last() {
            Some(DialogueOut::Show { options, .. }) => options.len(),
            other => panic!("no dialogue: {other:?}"),
        }
    }

    fn choose(&mut self, option: u16) {
        self.tick(&[Command::ChooseOption { player: P1, option }]);
    }

    fn coins(&self) -> u64 {
        self.zone
            .players()
            .into_iter()
            .find(|(p, _, _)| *p == P1)
            .unwrap()
            .1
            .coins
    }
}

#[test]
fn a_world_quest_is_started_only_while_the_world_offers_it() {
    let mut r = Run::new();
    // Not offered: the option is hidden, and there is no marker for it.
    assert_eq!(r.options(), 1, "only the goodbye");
    r.tick(&[Command::WorldQuests {
        ids: vec!["bounty".into()],
    }]);
    assert_eq!(r.options(), 2, "the offer and the goodbye");
    r.choose(0);
    assert_eq!(
        r.out.world_quests,
        vec![("bounty".to_owned(), WorldQuestEvent::Taken)]
    );
    // Withdrawn: whoever holds it keeps it, and a new player could not take it.
    r.tick(&[Command::WorldQuests { ids: Vec::new() }]);
    let before = r.coins();
    assert_eq!(r.options(), 2, "the hand-in (the talk is done) and the goodbye");
    r.choose(0);
    assert_eq!(
        r.out.world_quests,
        vec![("bounty".to_owned(), WorldQuestEvent::Paid(100))]
    );
    // The pay comes from the town's escrow: coins that already existed, so
    // no source of the economy.
    assert_eq!(r.coins(), before + 100);
    assert!(r.out.coins.is_empty(), "{:?}", r.out.coins);
}

#[test]
fn a_zone_reports_what_a_signal_measures_when_its_window_ends() {
    let mut r = Run::new();
    // 5 seconds = 100 ticks: the report comes on tick 100 and every 100 after.
    let mut reports = Vec::new();
    for _ in 0..250 {
        r.tick(&[]);
        for (id, v) in &r.out.signals {
            reports.push((r.zone.tick_count().0, id.clone(), *v));
        }
    }
    assert_eq!(
        reports,
        vec![(100, "crowd".to_owned(), 1), (200, "crowd".to_owned(), 1)]
    );
}

#[test]
fn a_patrol_needs_every_point_in_any_order_and_survives_a_save() {
    use crate::player::{Deed, PlayerData};
    let c = content();
    let cat = &c.catalog;
    let (walk, _) = cat.quest_by_name("walk").unwrap();
    let mut p = PlayerData::import(
        &CharacterSheet::new(CharacterName::try_from("hero").unwrap()),
        cat,
    );
    p.start(cat, walk, 0).unwrap();
    assert!(!p.deed(cat, Deed::At(TilePos::new(5, 1))), "no point near");
    // The second point first.
    assert!(p.deed(cat, Deed::At(TilePos::new(7, 3))));
    assert!(!p.ready(cat, walk));
    assert!(!p.deed(cat, Deed::At(TilePos::new(7, 3))), "again counts nothing");
    let mut sheet = CharacterSheet::new(CharacterName::try_from("hero").unwrap());
    p.export(cat, &mut sheet);
    let mut p = PlayerData::import(&sheet, cat);
    assert!(!p.ready(cat, walk), "one of two");
    assert!(p.deed(cat, Deed::At(TilePos::new(2, 2))));
    assert!(p.ready(cat, walk));
}

fn town(legitimacy: u16, guards_paid: u16) -> Command {
    Command::Towns {
        rows: vec![crate::TownNow {
            town: "hollow".to_owned(),
            legitimacy,
            evasion: 0,
            guards_paid,
            laws: Vec::new(),
            votes: Vec::new(),
        }],
        events: Vec::new(),
    }
}

#[test]
fn guards_leave_their_post_when_the_town_cannot_pay_them_and_come_back() {
    let mut r = Run::new();
    let standing = |r: &Run| {
        r.zone
            .by_id
            .values()
            .filter(|h| r.zone.world.get::<&crate::zone::NpcComp>(**h).is_ok())
            .count()
    };
    assert_eq!(standing(&r), 4, "all of them until the town says otherwise");
    r.tick(&[town(500, 2)]);
    assert_eq!(standing(&r), 2);
    assert!(r.zone.index_error().is_none());
    r.tick(&[town(300, 0)]);
    assert_eq!(standing(&r), 0);
    r.tick(&[town(700, 4)]);
    assert_eq!(standing(&r), 4);
    // Three of four paid: the share rounds to the nearest (3 of 4 places).
    r.tick(&[town(600, 3)]);
    assert_eq!(standing(&r), 3);
}

#[test]
fn a_donation_goes_to_the_town_and_the_guard_talks_by_legitimacy() {
    use crate::TaxKind;
    let mut r = Run::with_coins(100);
    r.tick(&[town(700, 4)]);
    assert_eq!(r.options(), 2, "the donation and the goodbye");
    r.tick(&[town(300, 4)]);
    assert_eq!(r.options(), 3, "the grumble, the donation and the goodbye");
    r.choose(1);
    assert_eq!(r.out.taxes, vec![("hollow".to_owned(), TaxKind::Donation, 50)]);
    assert_eq!(r.coins(), 50);
    assert!(r.out.coins.is_empty(), "the coins are the town's, not destroyed");
    // The people remember: standing 10 opens an option, and it is saved.
    let sheet = |r: &Run| r.zone.players().into_iter().find(|(p, _, _)| *p == P1).unwrap().1;
    assert_eq!(sheet(&r).factions, vec![("folk".to_owned(), 10)]);
    assert_eq!(
        r.options(),
        4,
        "the grumble, the donation, the ally option and the goodbye"
    );
    r.choose(1);
    assert_eq!(r.coins(), 0);
    assert_eq!(sheet(&r).factions, vec![("folk".to_owned(), 20)]);
    assert_eq!(
        r.options(),
        3,
        "no coins left: the grumble, the ally option, the goodbye"
    );
    // Without the coins the option is not offered.
    let mut poor = Run::with_coins(10);
    poor.tick(&[town(700, 4)]);
    assert_eq!(poor.options(), 1);
}

fn laws(laws: &[&str], events: &[&str]) -> Command {
    Command::Towns {
        rows: vec![crate::TownNow {
            town: "hollow".to_owned(),
            legitimacy: 700,
            guards_paid: 4,
            laws: laws.iter().map(|l| (*l).to_owned()).collect(),
            ..crate::TownNow::default()
        }],
        events: events.iter().map(|e| (*e).to_owned()).collect(),
    }
}

#[test]
fn laws_set_the_tax_and_ban_items_and_an_event_shows_in_dialogue() {
    use crate::TaxKind;
    use crate::types::Refusal;
    let mut r = Run::with_coins(1_000);
    let smith = r.smith();
    r.tick(&[Command::OpenShop {
        player: P1,
        target: smith,
    }]);
    let buy = |r: &mut Run| {
        r.tick(&[Command::Buy {
            player: P1,
            index: 0,
            qty: 5,
        }])
    };
    // No law: the town's own rate is 0.
    buy(&mut r);
    assert!(r.out.taxes.is_empty(), "{:?}", r.out.taxes);
    // A law sets the shop tax: 10% of 5 breads at 10 = 5.
    r.tick(&[laws(&["levy"], &[])]);
    buy(&mut r);
    assert_eq!(r.out.taxes, vec![("hollow".to_owned(), TaxKind::Shop, 5)]);
    // A law bans the item: the shop neither sells nor buys it.
    r.tick(&[laws(&["dry"], &[])]);
    buy(&mut r);
    assert_eq!(
        r.out.refused.iter().map(|(_, x)| *x).collect::<Vec<_>>(),
        vec![Refusal::NotTraded]
    );
    // Lifted: it sells again.
    r.tick(&[laws(&[], &[])]);
    buy(&mut r);
    assert!(r.out.refused.is_empty());
    // An event running is a condition of dialogues.
    r.tick(&[Command::CloseShop { player: P1 }]);
    assert_eq!(r.options(), 2, "no event: the donation and the goodbye");
    r.tick(&[laws(&[], &["fair"])]);
    assert_eq!(r.options(), 3, "the event option too");
}

#[test]
fn a_player_puts_a_motion_to_a_vote_and_votes_on_it() {
    use crate::{CouncilAct, CouncilKind};
    let mut r = Run::new();
    // No vote open: the dialogue offers to propose (and the grumble, as legitimacy is 0).
    r.tick(&[town(0, 4)]);
    assert_eq!(r.options(), 3, "the grumble, the proposal and the goodbye");
    r.choose(1);
    let act = |kind| CouncilAct {
        player: P1,
        town: "hollow".to_owned(),
        proposal: "p_levy".to_owned(),
        kind,
    };
    assert_eq!(r.out.council, vec![act(CouncilKind::Propose)]);
    // The gateway opened the vote and told the zone: now the dialogue offers to vote.
    r.tick(&[Command::Towns {
        rows: vec![crate::TownNow {
            town: "hollow".to_owned(),
            votes: vec!["p_levy".to_owned()],
            guards_paid: 4,
            ..crate::TownNow::default()
        }],
        events: Vec::new(),
    }]);
    assert_eq!(r.options(), 3, "the grumble, the vote and the goodbye");
    r.choose(1);
    assert_eq!(r.out.council, vec![act(CouncilKind::Vote(true))]);
}

#[test]
fn the_town_window_gives_coins_and_acts_on_the_council_without_a_dialogue() {
    use crate::types::Refusal;
    use crate::{CouncilAct, CouncilKind, TaxKind};
    let mut r = Run::with_coins(100);
    // Coins to the treasury: taken whole, told as a donation.
    r.tick(&[Command::TownDonate {
        player: P1,
        coins: 60,
    }]);
    assert_eq!(r.out.taxes, vec![("hollow".to_owned(), TaxKind::Donation, 60)]);
    assert_eq!(r.coins(), 40);
    // More than the player has is refused and takes nothing.
    r.tick(&[Command::TownDonate {
        player: P1,
        coins: 500,
    }]);
    assert_eq!(
        r.out.refused.iter().map(|(_, x)| *x).collect::<Vec<_>>(),
        vec![Refusal::NotEnoughCoins]
    );
    assert!(r.out.taxes.is_empty());
    assert_eq!(r.coins(), 40);
    r.tick(&[Command::TownDonate { player: P1, coins: 0 }]);
    assert_eq!(r.out.refused.len(), 1, "nothing to give");
    // The council: the first motion of the list, proposed then voted.
    let act = |kind| CouncilAct {
        player: P1,
        town: "hollow".to_owned(),
        proposal: "p_levy".to_owned(),
        kind,
    };
    r.tick(&[Command::TownPropose {
        player: P1,
        motion: 0,
    }]);
    assert_eq!(r.out.council, vec![act(CouncilKind::Propose)]);
    r.tick(&[Command::TownVote {
        player: P1,
        motion: 0,
        yes: false,
    }]);
    assert_eq!(r.out.council, vec![act(CouncilKind::Vote(false))]);
    // A motion the council does not have is refused.
    r.tick(&[Command::TownPropose {
        player: P1,
        motion: 5,
    }]);
    assert!(r.out.council.is_empty());
    assert_eq!(r.out.refused.len(), 1);
}
