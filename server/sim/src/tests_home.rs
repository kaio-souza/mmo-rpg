//! Homes: the deed takes its holder to their own copy; a seed planted on a
//! plot grows by world days, kept in the sheet, and is harvested ripe.

use crate::*;
use base::{CharacterName, PlayerId, TilePos};
use std::sync::Arc;

fn content() -> Arc<Content> {
    let keys = [
        "home.cottage.plot",
        "crop.wheat.name",
        "item.deed.name",
        "item.deed.desc",
        "item.seed.name",
        "item.seed.desc",
        "item.grain.name",
        "item.grain.desc",
        "proficiency.farming.name",
        "proficiency.unarmed.name",
        "system.crop_planted",
        "system.crop_growing",
        "system.plot_no_seed",
        "system.furniture_limit",
        "system.furniture_no_room",
        "item.chair.name",
        "item.chair.desc",
        "item.chest.name",
        "item.chest.desc",
        "system.storage_not_empty",
        "system.xp",
        "system.level_up",
        "system.points",
        "system.proficiency_up",
        "loot.coins",
        "loot.item",
    ];
    let text = format!(
        "{{ {} }}",
        keys.iter()
            .map(|k| format!("\"{k}\": \"x\""))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let row = |n: usize| format!("\"{}\"", ".".repeat(n));
    let map = |w: usize, h: usize| {
        format!(
            "(legend: {{ '.': (floor: 1) }}, rows: [{}])",
            vec![row(w); h].join(",")
        )
    };
    let files: Vec<(String, String)> = vec![
        ("text/en/a.ron".into(), text),
        (
            "zones/field/zone.ron".into(),
            "(origin: (x: 0, y: 0), view_radius: 20, spawn: (x: 1, y: 1), starting: true)".into(),
        ),
        ("zones/field/map.ron".into(), map(10, 5)),
        (
            "zones/cottage/zone.ron".into(),
            "(origin: (x: 100, y: 0), view_radius: 20, spawn: (x: 100, y: 3), \
             instance: Some((exit: (x: 2, y: 2))))"
                .into(),
        ),
        ("zones/cottage/map.ron".into(), map(6, 4)),
        (
            "items/deed.ron".into(),
            "(kind: Quest, binding: Character)".into(),
        ),
        ("items/seed.ron".into(), "(kind: Material, max_stack: 20)".into()),
        ("items/grain.ron".into(), "(kind: Material, max_stack: 20)".into()),
        (
            "items/chair.ron".into(),
            "(kind: Material, furniture: Some((sprite: \"chair\")))".into(),
        ),
        (
            "items/chest.ron".into(),
            "(kind: Material, furniture: Some((sprite: \"chest\", storage: 1)))".into(),
        ),
        (
            "loot/wheat.ron".into(),
            "(entries: [(item: \"grain\", chance: 1000, qty: (3, 3))])".into(),
        ),
        ("proficiencies/farming.ron".into(), "(kind: Production)".into()),
        ("proficiencies/unarmed.ron".into(), "(kind: Weapon)".into()),
        (
            "homes/cottage.ron".into(),
            "(zone: \"cottage\", deed: \"deed\", plot_sprite: \"plot\", \
             plots: [(x: 101, y: 1), (x: 102, y: 1)])"
                .into(),
        ),
        (
            "crops/wheat.ron".into(),
            "(seed: \"seed\", stages: [\"wheat_1\", \"wheat_2\", \"wheat_ripe\"], days_per_stage: 1, \
             loot: \"wheat\", proficiency: \"farming\", xp: 20)"
                .into(),
        ),
    ];
    let refs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    Arc::new(Content::new(defs::from_text(&refs).unwrap().validate().unwrap()))
}

fn tick(z: &mut Zone, out: &mut TickOutput, commands: &[Command], now_unix: u64) {
    let input = TickInput {
        commands,
        now_unix,
        load: LoadLevel::N0,
    };
    z.tick(&input, out);
}

fn sheet_of(z: &Zone, p: PlayerId) -> CharacterSheet {
    z.players().into_iter().find(|(q, _, _)| *q == p).unwrap().1
}

fn plots(z: &Zone) -> Vec<EntityState> {
    let mut v: Vec<EntityState> = z
        .entity_states()
        .into_iter()
        .filter(|e| e.kind == EntityKind::Node)
        .collect();
    v.sort_by_key(|e| e.pos.x);
    v
}

#[test]
fn the_deed_leads_home_where_a_seed_grows_by_days_and_is_harvested() {
    let c = content();
    let cat = &c.catalog;
    let (field, _) = cat.zone_by_name("field").unwrap();
    let (cottage, _) = cat.zone_by_name("cottage").unwrap();
    let day = u64::from(cat.formulas().progression.day_secs);
    let t0 = 1_000 * day;
    let p1 = PlayerId::new(1);
    let mut f = Zone::new(c.clone(), field, 1).unwrap();
    let mut out = TickOutput::default();
    let mut hero = CharacterSheet::new(CharacterName::try_from("hero").unwrap());
    hero.backpack = vec![
        Some(SavedStack {
            item: "deed".into(),
            qty: 1,
        }),
        Some(SavedStack {
            item: "seed".into(),
            qty: 2,
        }),
    ];
    tick(
        &mut f,
        &mut out,
        &[Command::Enter {
            player: p1,
            sheet: Box::new(hero),
            pos: Some(TilePos::new(4, 1)),
        }],
        t0,
    );
    // The deed: a hand-off to the cottage, keyed by its owner alone.
    tick(&mut f, &mut out, &[Command::UseItem { player: p1, slot: 0 }], t0);
    let (who, to, arrival) = out.handoffs.pop().expect("sent home");
    assert_eq!((who, to, arrival.party), (p1, cottage, Some(p1)));

    let mut k = Zone::new(c.clone(), cottage, 2).unwrap();
    let mut kout = TickOutput::default();
    tick(&mut k, &mut kout, &[Command::Arrive { player: p1, arrival }], t0);
    tick(&mut k, &mut kout, &[], t0);
    let ps = plots(&k);
    assert_eq!(ps.len(), 2, "the plots appear with their owner");
    let plot_sprite = cat.sprite_index("plot");
    assert!(ps.iter().all(|p| p.appearance == plot_sprite));

    // Walk next to the first plot and plant: a seed is spent.
    let first = ps[0].id;
    tick(
        &mut k,
        &mut kout,
        &[Command::Move {
            player: p1,
            destination: TilePos::new(101, 2),
        }],
        t0,
    );
    for _ in 0..40 {
        tick(&mut k, &mut kout, &[], t0);
    }
    tick(
        &mut k,
        &mut kout,
        &[Command::Gather {
            player: p1,
            target: first,
        }],
        t0,
    );
    let s = sheet_of(&k, p1);
    assert_eq!(
        s.home_plots,
        vec![SavedPlot {
            plot: 0,
            crop: "wheat".into(),
            planted_day: t0 / day,
        }]
    );
    assert!(
        s.backpack
            .iter()
            .flatten()
            .any(|b| b.item == "seed" && b.qty == 1)
    );
    assert_eq!(plots(&k)[0].appearance, cat.sprite_index("wheat_1"));

    // Not ripe yet: nothing harvested, the player hears how long.
    tick(
        &mut k,
        &mut kout,
        &[Command::Gather {
            player: p1,
            target: first,
        }],
        t0 + day,
    );
    assert!(kout.system.iter().any(|(p, _)| *p == p1));
    assert!(
        !sheet_of(&k, p1)
            .backpack
            .iter()
            .flatten()
            .any(|b| b.item == "grain")
    );

    // The owner leaves and comes back two days later: it kept growing.
    tick(&mut k, &mut kout, &[Command::Leave { player: p1 }], t0 + day);
    let (_, saved, _) = kout.left.pop().unwrap();
    let mut k = Zone::new(c.clone(), cottage, 3).unwrap();
    let mut kout = TickOutput::default();
    tick(
        &mut k,
        &mut kout,
        &[Command::Enter {
            player: p1,
            sheet: Box::new(saved),
            pos: Some(TilePos::new(101, 2)),
        }],
        t0 + 2 * day,
    );
    for _ in 0..100 {
        tick(&mut k, &mut kout, &[], t0 + 2 * day);
    }
    let ps = plots(&k);
    assert_eq!(ps[0].appearance, cat.sprite_index("wheat_ripe"));
    tick(
        &mut k,
        &mut kout,
        &[Command::Gather {
            player: p1,
            target: ps[0].id,
        }],
        t0 + 2 * day,
    );
    let s = sheet_of(&k, p1);
    assert!(s.home_plots.is_empty(), "harvested: the plot is empty again");
    assert!(
        s.backpack
            .iter()
            .flatten()
            .any(|b| b.item == "grain" && b.qty == 3)
    );
    assert!(s.progress.proficiencies.iter().any(|(p, _, _)| p == "farming"));
}

#[test]
fn a_home_needs_a_bound_deed_and_no_portal_leads_in() {
    let base = |extra: &str, deed: &str| {
        let files: Vec<(String, String)> = vec![
            (
                "text/en/a.ron".into(),
                "{ \"home.cottage.plot\": \"x\", \"item.deed.name\": \"x\", \"item.deed.desc\": \"x\" }"
                    .into(),
            ),
            (
                "zones/field/zone.ron".into(),
                format!(
                    "(origin: (x: 0, y: 0), view_radius: 20, spawn: (x: 1, y: 1), starting: true{extra})"
                ),
            ),
            (
                "zones/field/map.ron".into(),
                "(legend: { '.': (floor: 1) }, rows: [\"....\", \"....\"])".into(),
            ),
            (
                "zones/cottage/zone.ron".into(),
                "(origin: (x: 100, y: 0), view_radius: 20, spawn: (x: 100, y: 1), \
                 instance: Some((exit: (x: 2, y: 1))))"
                    .into(),
            ),
            (
                "zones/cottage/map.ron".into(),
                "(legend: { '.': (floor: 1) }, rows: [\"....\", \"....\"])".into(),
            ),
            ("items/deed.ron".into(), format!("(kind: Quest{deed})")),
            (
                "homes/cottage.ron".into(),
                "(zone: \"cottage\", deed: \"deed\", plot_sprite: \"plot\")".into(),
            ),
        ];
        let refs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        defs::from_text(&refs).unwrap().validate().map(|_| ())
    };
    assert!(base("", ", binding: Character").is_ok());
    assert!(base("", "").is_err(), "a deed that can change hands");
    assert!(
        base(
            ", portals: [(min: (x: 3, y: 0), max: (x: 3, y: 0), to: (x: 101, y: 1))]",
            ", binding: Character"
        )
        .is_err(),
        "a portal into the home"
    );
}

#[test]
fn furniture_stands_where_it_was_placed_and_comes_back_to_the_bag() {
    let c = content();
    let cat = &c.catalog;
    let (cottage, _) = cat.zone_by_name("cottage").unwrap();
    let t0 = 1_000 * u64::from(cat.formulas().progression.day_secs);
    let p1 = PlayerId::new(1);
    let mut hero = CharacterSheet::new(CharacterName::try_from("hero").unwrap());
    hero.backpack = vec![Some(SavedStack {
        item: "chair".into(),
        qty: 1,
    })];
    let mut k = Zone::new(c.clone(), cottage, 2).unwrap();
    let mut out = TickOutput::default();
    let enter = |sheet: CharacterSheet| Command::Enter {
        player: p1,
        sheet: Box::new(sheet),
        pos: Some(TilePos::new(103, 3)),
    };
    tick(&mut k, &mut out, &[enter(hero)], t0);
    tick(&mut k, &mut out, &[Command::UseItem { player: p1, slot: 0 }], t0);
    let chair = cat.sprite_index("chair");
    let placed: Vec<EntityState> = k
        .entity_states()
        .into_iter()
        .filter(|e| e.appearance == chair)
        .collect();
    assert_eq!(placed.len(), 1, "the chair stands in the home");
    let s = sheet_of(&k, p1);
    assert!(s.backpack.iter().flatten().all(|b| b.item != "chair"));
    assert_eq!(
        s.home_furniture,
        vec![SavedFurniture {
            item: "chair".into(),
            pos: placed[0].pos,
        }]
    );
    // Gone and back: it is still there, where it was.
    tick(&mut k, &mut out, &[Command::Leave { player: p1 }], t0);
    let (_, saved, _) = out.left.pop().unwrap();
    let mut k = Zone::new(c.clone(), cottage, 3).unwrap();
    tick(&mut k, &mut out, &[enter(saved)], t0);
    tick(&mut k, &mut out, &[], t0);
    let again: Vec<EntityState> = k
        .entity_states()
        .into_iter()
        .filter(|e| e.appearance == chair)
        .collect();
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].pos, placed[0].pos);
    // Picked up: back in the bag, gone from the sheet.
    tick(
        &mut k,
        &mut out,
        &[Command::Gather {
            player: p1,
            target: again[0].id,
        }],
        t0,
    );
    let s = sheet_of(&k, p1);
    assert!(s.home_furniture.is_empty());
    assert!(s.backpack.iter().flatten().any(|b| b.item == "chair"));
    assert!(!k.entity_states().iter().any(|e| e.appearance == chair));
}

#[test]
fn a_chest_keeps_stacks_in_the_sheet_and_stays_while_it_holds_them() {
    let c = content();
    let cat = &c.catalog;
    let (cottage, _) = cat.zone_by_name("cottage").unwrap();
    let t0 = 1_000 * u64::from(cat.formulas().progression.day_secs);
    let p1 = PlayerId::new(1);
    let mut hero = CharacterSheet::new(CharacterName::try_from("hero").unwrap());
    hero.backpack = vec![
        Some(SavedStack {
            item: "chest".into(),
            qty: 1,
        }),
        Some(SavedStack {
            item: "grain".into(),
            qty: 30,
        }),
    ];
    let mut k = Zone::new(c.clone(), cottage, 2).unwrap();
    let mut out = TickOutput::default();
    let enter = Command::Enter {
        player: p1,
        sheet: Box::new(hero),
        pos: Some(TilePos::new(103, 3)),
    };
    tick(&mut k, &mut out, &[enter], t0);
    tick(&mut k, &mut out, &[Command::UseItem { player: p1, slot: 0 }], t0);
    let chest_sprite = cat.sprite_index("chest");
    let chest = k
        .entity_states()
        .into_iter()
        .find(|e| e.appearance == chest_sprite)
        .unwrap()
        .id;
    // A click opens it: one slot, empty.
    tick(
        &mut k,
        &mut out,
        &[Command::Gather {
            player: p1,
            target: chest,
        }],
        t0,
    );
    let (_, view) = out.storages.last().cloned().unwrap();
    let view = view.unwrap();
    assert_eq!((view.slots, view.items.len()), (1, 0));
    // One slot holds one stack: 20 of the 30 go in, 10 stay in the bag.
    tick(
        &mut k,
        &mut out,
        &[Command::StoreItem {
            player: p1,
            slot: 1,
            qty: 30,
        }],
        t0,
    );
    let s = sheet_of(&k, p1);
    assert_eq!(
        s.home_storage,
        vec![SavedStack {
            item: "grain".into(),
            qty: 20,
        }]
    );
    assert_eq!(
        s.backpack
            .iter()
            .flatten()
            .find(|b| b.item == "grain")
            .unwrap()
            .qty,
        10
    );
    // A chest in use stays; emptied, it goes back to the bag.
    tick(
        &mut k,
        &mut out,
        &[Command::PickUp {
            player: p1,
            target: chest,
        }],
        t0,
    );
    assert!(k.entity_states().iter().any(|e| e.id == chest));
    tick(
        &mut k,
        &mut out,
        &[Command::TakeStored {
            player: p1,
            index: 0,
            qty: 5,
        }],
        t0,
    );
    assert_eq!(sheet_of(&k, p1).home_storage[0].qty, 15);
    tick(
        &mut k,
        &mut out,
        &[Command::TakeStored {
            player: p1,
            index: 0,
            qty: 15,
        }],
        t0,
    );
    assert!(sheet_of(&k, p1).home_storage.is_empty());
    tick(
        &mut k,
        &mut out,
        &[Command::PickUp {
            player: p1,
            target: chest,
        }],
        t0,
    );
    assert!(!k.entity_states().iter().any(|e| e.id == chest));
    assert!(
        out.storages.iter().any(|(p, v)| *p == p1 && v.is_none()),
        "the storage closed with it"
    );
    let s = sheet_of(&k, p1);
    assert!(s.backpack.iter().flatten().any(|b| b.item == "chest"));
    assert_eq!(
        s.backpack
            .iter()
            .flatten()
            .filter(|b| b.item == "grain")
            .map(|b| b.qty)
            .sum::<u32>(),
        30
    );
}

#[test]
fn a_visitor_goes_to_the_owners_copy_and_tends_nothing() {
    let c = content();
    let cat = &c.catalog;
    let (field, _) = cat.zone_by_name("field").unwrap();
    let (cottage, _) = cat.zone_by_name("cottage").unwrap();
    let t0 = 1_000 * u64::from(cat.formulas().progression.day_secs);
    // The visitor's id sorts first: the plots must still be the owner's.
    let (guest, owner) = (PlayerId::new(2), PlayerId::new(5));
    let bag = |items: &[&str]| {
        items
            .iter()
            .map(|i| {
                Some(SavedStack {
                    item: (*i).into(),
                    qty: 1,
                })
            })
            .collect::<Vec<_>>()
    };
    let mut visitor = CharacterSheet::new(CharacterName::try_from("guest").unwrap());
    visitor.backpack = bag(&["chair", "seed"]);
    let mut host = CharacterSheet::new(CharacterName::try_from("host").unwrap());
    host.backpack = bag(&["seed"]);

    // The gateway's `Visit`: a hand-off keyed by the owner.
    let mut f = Zone::new(c.clone(), field, 1).unwrap();
    let mut out = TickOutput::default();
    let spawn = cat.zone(cottage).unwrap().spawn;
    tick(
        &mut f,
        &mut out,
        &[Command::Enter {
            player: guest,
            sheet: Box::new(visitor),
            pos: Some(TilePos::new(4, 1)),
        }],
        t0,
    );
    tick(
        &mut f,
        &mut out,
        &[Command::Visit {
            player: guest,
            owner,
            to: spawn,
        }],
        t0,
    );
    let (who, to, arrival) = out.handoffs.pop().expect("sent to the home");
    assert_eq!((who, to, arrival.party), (guest, cottage, Some(owner)));

    let mut k = Zone::new(c.clone(), cottage, 2).unwrap();
    let mut kout = TickOutput::default();
    tick(
        &mut k,
        &mut kout,
        &[
            Command::Enter {
                player: owner,
                sheet: Box::new(host),
                pos: Some(TilePos::new(101, 2)),
            },
            Command::Arrive {
                player: guest,
                arrival,
            },
        ],
        t0,
    );
    tick(&mut k, &mut kout, &[], t0);
    let first = plots(&k)[0].id;
    kout.refused.clear();
    tick(
        &mut k,
        &mut kout,
        &[
            Command::Gather {
                player: guest,
                target: first,
            },
            Command::UseItem {
                player: guest,
                slot: 0,
            },
        ],
        t0,
    );
    assert!(
        sheet_of(&k, guest).home_plots.is_empty(),
        "nothing planted by the guest"
    );
    let chair = cat.sprite_index("chair");
    assert!(
        !k.entity_states().iter().any(|e| e.appearance == chair),
        "no furniture placed by the guest"
    );
    assert!(sheet_of(&k, guest).home_furniture.is_empty());
    // The owner tends their own plot.
    tick(
        &mut k,
        &mut kout,
        &[Command::Gather {
            player: owner,
            target: first,
        }],
        t0,
    );
    assert_eq!(sheet_of(&k, owner).home_plots.len(), 1);
}
