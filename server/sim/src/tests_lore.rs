//! Lore read in game: a dialogue effect and a book open a piece, the first
//! reading adds it to the journal, which is saved with the sheet.

use crate::*;
use base::{CharacterName, PlayerId, TilePos};
use std::sync::Arc;

const P1: PlayerId = PlayerId::new(1);

fn content() -> Arc<Content> {
    let keys = [
        "npc.sage.name",
        "npc.sage.greeting",
        "npc.sage.option.story",
        "item.book.name",
        "item.book.desc",
        "lore.road.title",
        "lore.road.page.1",
        "lore.road.page.2",
        "lore.well.title",
        "lore.well.page.1",
    ];
    let text = format!(
        "{{ {} }}",
        keys.iter()
            .map(|k| format!("\"{k}\": \"x\""))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let files: Vec<(String, String)> = vec![
        ("text/en/a.ron".into(), text),
        (
            "zones/field/zone.ron".into(),
            "(origin: (x: 0, y: 0), view_radius: 20, spawn: (x: 1, y: 1), starting: true)".into(),
        ),
        (
            "zones/field/map.ron".into(),
            "(legend: { '.': (floor: 1) }, rows: [\".....\", \".....\", \".....\"])".into(),
        ),
        (
            "zones/field/npcs.ron".into(),
            "[(npc: \"sage\", pos: (x: 2, y: 1))]".into(),
        ),
        (
            "npcs/sage.ron".into(),
            "(sprite: \"sage\", dialogue: \"sage\")".into(),
        ),
        (
            "npcs/dialogues/sage.ron".into(),
            "(start: \"greeting\", nodes: { \"greeting\": (text: \"npc.sage.greeting\", options: [\
             (text: \"npc.sage.option.story\", effects: [ReadLore(\"road\")])]) })"
                .into(),
        ),
        ("lore/road.ron".into(), "(pages: 2)".into()),
        ("lore/well.ron".into(), "(pages: 1)".into()),
        ("items/book.ron".into(), "(kind: Quest, lore: \"well\")".into()),
    ];
    let refs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    Arc::new(Content::new(defs::from_text(&refs).unwrap().validate().unwrap()))
}

fn tick(z: &mut Zone, out: &mut TickOutput, commands: &[Command]) {
    let input = TickInput {
        commands,
        now_unix: 1_000,
        load: LoadLevel::N0,
    };
    z.tick(&input, out);
}

#[test]
fn a_sage_and_a_book_open_lore_and_the_journal_keeps_each_once() {
    let c = content();
    let (field, _) = c.catalog.zone_by_name("field").unwrap();
    let mut z = Zone::new(c.clone(), field, 1).unwrap();
    let mut out = TickOutput::default();
    let mut hero = CharacterSheet::new(CharacterName::try_from("hero").unwrap());
    hero.backpack = vec![Some(SavedStack {
        item: "book".into(),
        qty: 1,
    })];
    tick(
        &mut z,
        &mut out,
        &[Command::Enter {
            player: P1,
            sheet: Box::new(hero),
            pos: Some(TilePos::new(1, 1)),
        }],
    );
    // Entering sends the (empty) journal.
    assert_eq!(out.journals, vec![(P1, Vec::new())]);
    let sage = out
        .entities
        .iter()
        .find(|e| e.kind == EntityKind::Npc)
        .map(|e| e.id)
        .unwrap();
    tick(
        &mut z,
        &mut out,
        &[Command::Talk {
            player: P1,
            target: sage,
        }],
    );
    tick(
        &mut z,
        &mut out,
        &[Command::ChooseOption {
            player: P1,
            option: 0,
        }],
    );
    assert_eq!(out.lore, vec![(P1, "road".to_owned())]);
    assert_eq!(out.journals, vec![(P1, vec!["road".to_owned()])]);

    // The book opens its piece and is kept.
    tick(&mut z, &mut out, &[Command::UseItem { player: P1, slot: 0 }]);
    assert_eq!(out.lore, vec![(P1, "well".to_owned())]);
    assert_eq!(
        out.journals,
        vec![(P1, vec!["road".to_owned(), "well".to_owned()])]
    );
    // Read again: it opens, the journal does not grow.
    tick(&mut z, &mut out, &[Command::UseItem { player: P1, slot: 0 }]);
    assert_eq!(out.lore, vec![(P1, "well".to_owned())]);
    assert!(out.journals.is_empty());

    let sheet = z.players().into_iter().find(|(q, _, _)| *q == P1).unwrap().1;
    assert_eq!(sheet.lore_read, vec!["road".to_owned(), "well".to_owned()]);
    assert_eq!(sheet.backpack.first().cloned().flatten().map(|s| s.qty), Some(1));
}

#[test]
fn a_book_or_effect_naming_missing_lore_is_refused() {
    let item = defs::from_text(&[
        (
            "text/en/a.ron",
            "{ \"item.book.name\": \"x\", \"item.book.desc\": \"x\" }",
        ),
        ("items/book.ron", "(kind: Quest, lore: \"nothing\")"),
    ])
    .unwrap()
    .validate();
    assert!(item.is_err());
    let bad = defs::from_text(&[("items/book.ron", "(kind: Weapon, lore: \"x\")")]);
    assert!(bad.map(|c| c.validate().is_err()).unwrap_or(true));
}
