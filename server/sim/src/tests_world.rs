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
        \"quest.walk.desc\": \"w\", \"d.hello\": \"h\", \"d.take\": \"t\", \"d.done\": \"d\", \"d.bye\": \"b\" }";
    content_build(
        "(level: 1, hp: 100000, damage: (0, 0), xp: 1, aggro_radius: 0, leash: 30, respawn_ticks: 5)",
        "(proficiency: \"mining\", cooldown_ticks: 30, loot: \"vein\", xp: 5)",
        &[
            ("text/en/b.ron", texts),
            (
                "towns/hollow.ron",
                "(zones: [\"f\"], treasury: 1000, ceiling: 1000)",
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
            ("npcs/smith.ron", "(shop: \"forge\", dialogue: \"talk\")"),
            (
                "npcs/dialogues/talk.ron",
                r#"(start: "g", nodes: { "g": (text: "d.hello", options: [
                    (text: "d.take", when: All([Offered("bounty"), Quest(quest: "bounty", state: NotStarted)]), effects: [StartQuest("bounty")]),
                    (text: "d.done", when: QuestReady("bounty"), effects: [CompleteQuest("bounty")]),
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
        let mut r = Run {
            zone: Zone::new(content(), ZoneId::new(0), 11).unwrap(),
            out: TickOutput::default(),
        };
        let sheet = CharacterSheet::new(CharacterName::try_from("hero").unwrap());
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
