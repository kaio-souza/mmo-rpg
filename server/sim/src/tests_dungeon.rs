//! Dungeons: the door checks level and group size; the boss's death clears
//! the run, counts `clears` for everyone inside and earns its titles.

use crate::*;
use base::{CharacterName, PlayerId, TilePos};
use std::sync::Arc;

fn content() -> Arc<Content> {
    content_with("(zone: \"crypt\", party: (1, 1), level: (1, 5), boss: \"rat\", lockout: Daily)")
}

fn content_with(dungeon: &str) -> Arc<Content> {
    let keys = [
        "monster.bat.name",
        "system.dungeon_stage",
        "system.finder_leader",
        "dungeon.crypt.name",
        "monster.rat.name",
        "proficiency.unarmed.name",
        "title.delver.name",
        "title.delver.desc",
        "system.dungeon_requirements",
        "system.dungeon_cleared",
        "system.title",
        "system.xp",
        "system.level_up",
        "system.points",
        "system.proficiency_up",
        "loot.coins",
        "loot.item",
        "item.relic.name",
        "item.relic.desc",
        "system.unique_lost",
        "quest.hunt.name",
        "quest.hunt.desc",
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
            "(origin: (x: 0, y: 0), view_radius: 20, spawn: (x: 1, y: 1), starting: true, \
             portals: [(min: (x: 5, y: 1), max: (x: 5, y: 1), to: (x: 101, y: 1))])"
                .into(),
        ),
        ("zones/field/map.ron".into(), map(10, 5)),
        (
            "zones/crypt/zone.ron".into(),
            "(origin: (x: 100, y: 0), view_radius: 20, spawn: (x: 100, y: 3), \
             regions: [(kind: Safe, min: (x: 100, y: 3), max: (x: 100, y: 3))], \
             instance: Some((exit: (x: 2, y: 2))))"
                .into(),
        ),
        ("zones/crypt/map.ron".into(), map(6, 4)),
        (
            "zones/crypt/monsters.ron".into(),
            "[(monster: \"rat\", pos: (x: 102, y: 1)), (monster: \"bat\", pos: (x: 104, y: 2))]".into(),
        ),
        (
            "monsters/bat.ron".into(),
            "(level: 1, hp: 1, damage: (0, 0), xp: 1, aggro_radius: 0, leash: 10, coins: (5, 5))".into(),
        ),
        (
            "monsters/rat.ron".into(),
            "(level: 1, hp: 1, damage: (0, 0), xp: 1, aggro_radius: 0, leash: 10, loot: [(item: \"relic\", chance: 1000)])".into(),
        ),
        (
            "items/relic.ron".into(),
            "(kind: Armor, equip: Some(Armor(defense: 1)), unique: true)".into(),
        ),
        ("proficiencies/unarmed.ron".into(), "(kind: Weapon)".into()),
        ("counters.ron".into(), "[\"clears\"]".into()),
        (
            "titles/delver.ron".into(),
            "(trigger: Counter(family: \"clears\", key: \"crypt\", at: 1))".into(),
        ),
        (
            "quests/hunt.ron".into(),
            "(rank: F, objectives: [Kill(monster: \"rat\", qty: 2), Reach(pos: (x: 2, y: 2), radius: 1), Craft(item: \"relic\", qty: 1)])".into(),
        ),
        ("dungeons/crypt.ron".into(), dungeon.to_owned()),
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
fn the_door_checks_the_level_and_the_boss_clears_the_run() {
    let c = content();
    let (field, _) = c.catalog.zone_by_name("field").unwrap();
    let (crypt, _) = c.catalog.zone_by_name("crypt").unwrap();
    let mut f = Zone::new(c.clone(), field, 1).unwrap();
    let mut out = TickOutput::default();
    let p1 = PlayerId::new(1);
    let mut strong = CharacterSheet::new(CharacterName::try_from("strong").unwrap());
    strong.progress.level = 9;
    let enter = |p: u32, sheet: CharacterSheet| Command::Enter {
        player: PlayerId::new(p),
        sheet: Box::new(sheet),
        pos: Some(TilePos::new(4, 1)),
    };
    // Level 9 is too high: told why, still in the field.
    tick(&mut f, &mut out, &[enter(1, strong)]);
    let mut told = false;
    for i in 0..20 {
        let walk = [Command::Move {
            player: p1,
            destination: TilePos::new(5, 1),
        }];
        tick(&mut f, &mut out, if i == 0 { &walk } else { &[] });
        told |= !out.system.is_empty();
        assert!(out.handoffs.is_empty());
    }
    assert!(told);
    tick(&mut f, &mut out, &[Command::Leave { player: p1 }]);

    // Level 1 goes in, to the crypt.
    let hero = CharacterSheet::new(CharacterName::try_from("hero").unwrap());
    tick(&mut f, &mut out, &[enter(2, hero)]);
    let p2 = PlayerId::new(2);
    let mut arrival = None;
    for i in 0..20 {
        let walk = [Command::Move {
            player: p2,
            destination: TilePos::new(5, 1),
        }];
        tick(&mut f, &mut out, if i == 0 { &walk } else { &[] });
        if let Some((p, to, a)) = out.handoffs.pop() {
            assert_eq!((p, to), (p2, crypt));
            arrival = Some(a);
            break;
        }
    }
    let arrival = arrival.expect("handed to the crypt");
    let mut k = Zone::new(c.clone(), crypt, 2).unwrap();
    let mut kout = TickOutput::default();
    tick(
        &mut k,
        &mut kout,
        &[
            Command::Arrive { player: p2, arrival },
            Command::ItemIds { start: 10, end: 100 },
        ],
    );
    let (rat, _) = c.catalog.monster_by_name("rat").unwrap();
    let target = k.monster_ids(rat)[0];
    let mut clear = None;
    let mut claims = Vec::new();
    for i in 0..200 {
        let attack = [Command::Attack { player: p2, target }];
        tick(&mut k, &mut kout, if i == 0 { &attack } else { &[] });
        claims.append(&mut kout.claims);
        if let Some(c) = kout.clears.pop() {
            clear = Some(c);
            break;
        }
    }
    let clear = clear.expect("the boss died");
    assert_eq!(
        (clear.dungeon.as_str(), clear.players.as_slice()),
        ("crypt", &[p2][..])
    );
    let (_, sheet, _) = k.players().into_iter().find(|(p, _, _)| *p == p2).unwrap();
    assert!(
        sheet
            .progress
            .counters
            .contains(&("clears".into(), "crypt".into(), 1))
    );
    assert_eq!(sheet.progress.titles, vec!["delver".to_owned()]);
    // The relic dropped and is claimed for the server.
    assert_eq!(claims, vec![(p2, "item:relic".to_owned())]);
    assert!(sheet.items.iter().any(|i| i.item == "relic"));
    // Someone else's piece came first: this one goes.
    tick(
        &mut k,
        &mut kout,
        &[Command::Revoke {
            player: p2,
            key: "item:relic".into(),
        }],
    );
    let (_, sheet, _) = k.players().into_iter().find(|(p, _, _)| *p == p2).unwrap();
    assert!(!sheet.items.iter().any(|i| i.item == "relic"));
    // Falling inside (a newbie) comes back outside, at the exit.
    let h = k.by_player[&p2];
    k.world.get::<&mut fight::Fighter>(h).unwrap().hp = 0;
    fight::die(&mut k, h, &mut kout);
    let (who, to, a) = kout.handoffs.pop().expect("sent out");
    assert_eq!(
        (who, to, a.pos),
        (p2, c.catalog.zone_by_name("field").unwrap().0, TilePos::new(2, 2))
    );
}

#[test]
fn kill_travel_and_craft_objectives_count_while_active() {
    use crate::player::{Deed, PlayerData};
    let c = content();
    let cat = &c.catalog;
    let (hunt, _) = cat.quest_by_name("hunt").unwrap();
    let (rat, _) = cat.monster_by_name("rat").unwrap();
    let (relic, _) = cat.item_by_name("relic").unwrap();
    let mut p = PlayerData::import(
        &CharacterSheet::new(CharacterName::try_from("hero").unwrap()),
        cat,
    );
    // Nothing counts before the quest starts.
    assert!(!p.deed(cat, Deed::Killed(rat)));
    p.start(cat, hunt, 0).unwrap();
    assert!(p.deed(cat, Deed::Killed(rat)));
    assert!(p.deed(cat, Deed::Killed(rat)));
    assert!(!p.deed(cat, Deed::Killed(rat)), "two is enough");
    assert!(!p.deed(cat, Deed::At(TilePos::new(9, 9))), "too far");
    assert!(!p.ready(cat, hunt));
    assert!(p.deed(cat, Deed::At(TilePos::new(3, 3))));
    assert!(p.deed(cat, Deed::Crafted(relic, 1)));
    assert!(p.ready(cat, hunt));
    // The count survives a save.
    let mut sheet = CharacterSheet::new(CharacterName::try_from("hero").unwrap());
    p.export(cat, &mut sheet);
    assert_eq!(sheet.quests[0].progress, vec![2, 1, 1]);
    assert!(PlayerData::import(&sheet, cat).ready(cat, hunt));
}

/// Kills `target` in `k`, a few ticks at most.
fn kill(k: &mut Zone, out: &mut TickOutput, player: PlayerId, target: base::EntityId) {
    for i in 0..200 {
        let attack = [Command::Attack { player, target }];
        tick(k, out, if i == 0 { &attack } else { &[] });
        if !k.by_id.contains_key(&target) {
            return;
        }
    }
    panic!("the monster did not die");
}

#[test]
fn stages_go_in_order_and_the_last_clears_the_run() {
    let c = content_with(
        "(zone: \"crypt\", boss: \"rat\", stages: [Kill(monster: \"bat\", count: 1)], \
         lockout: None)",
    );
    let (crypt, _) = c.catalog.zone_by_name("crypt").unwrap();
    let (rat, _) = c.catalog.monster_by_name("rat").unwrap();
    let (bat, _) = c.catalog.monster_by_name("bat").unwrap();
    assert_eq!(c.catalog.dungeon_of_zone(crypt).unwrap().stages.len(), 2);
    let mut k = Zone::new(c.clone(), crypt, 2).unwrap();
    let mut out = TickOutput::default();
    let p = PlayerId::new(3);
    let hero = CharacterSheet::new(CharacterName::try_from("hero").unwrap());
    tick(
        &mut k,
        &mut out,
        &[
            Command::Enter {
                player: p,
                sheet: Box::new(hero),
                pos: Some(TilePos::new(103, 1)),
            },
            Command::ItemIds { start: 10, end: 100 },
        ],
    );
    let (who, view) = out.runs.last().cloned().expect("told the run");
    let view = view.expect("a dungeon");
    assert_eq!((who, view.stage, view.kills, view.stages.len()), (p, 0, 0, 2));
    // The boss first does not count: the run is on the bat.
    let r = k.monster_ids(rat)[0];
    kill(&mut k, &mut out, p, r);
    assert!(out.clears.is_empty());
    assert_eq!(k.run.stage, 0);
    let b = k.monster_ids(bat)[0];
    kill(&mut k, &mut out, p, b);
    assert_eq!(k.run.stage, 1, "on to the boss");
    // The rat comes back after its respawn; killing it now clears.
    let mut cleared = false;
    for _ in 0..2_000 {
        if let Some(&r) = k.monster_ids(rat).first() {
            let attack = [Command::Attack { player: p, target: r }];
            tick(&mut k, &mut out, &attack);
        } else {
            tick(&mut k, &mut out, &[]);
        }
        if !out.clears.is_empty() {
            cleared = true;
            break;
        }
    }
    assert!(cleared, "the boss as the last stage cleared the run");
    let (_, view) = out.runs.iter().find(|(q, _)| *q == p).cloned().unwrap();
    assert_eq!(view.unwrap().stage, 2);
}

#[test]
fn the_window_s_leave_button_sends_a_player_to_the_exit() {
    let c = content();
    let (crypt, _) = c.catalog.zone_by_name("crypt").unwrap();
    let (field, _) = c.catalog.zone_by_name("field").unwrap();
    let mut k = Zone::new(c.clone(), crypt, 2).unwrap();
    let mut out = TickOutput::default();
    let p = PlayerId::new(4);
    let hero = CharacterSheet::new(CharacterName::try_from("hero").unwrap());
    tick(
        &mut k,
        &mut out,
        &[Command::Enter {
            player: p,
            sheet: Box::new(hero),
            pos: Some(TilePos::new(103, 1)),
        }],
    );
    tick(&mut k, &mut out, &[Command::DungeonLeave { player: p }]);
    let (who, to, a) = out.handoffs.pop().expect("sent out");
    assert_eq!((who, to, a.pos), (p, field, TilePos::new(2, 2)));
    // Outside a dungeon the button refuses.
    let mut f = Zone::new(c.clone(), field, 1).unwrap();
    let mut fout = TickOutput::default();
    let q = PlayerId::new(5);
    let other = CharacterSheet::new(CharacterName::try_from("other").unwrap());
    tick(
        &mut f,
        &mut fout,
        &[Command::Enter {
            player: q,
            sheet: Box::new(other),
            pos: Some(TilePos::new(1, 1)),
        }],
    );
    assert_eq!(fout.runs, vec![(q, None)]);
    tick(&mut f, &mut fout, &[Command::DungeonLeave { player: q }]);
    assert!(!fout.refused.is_empty());
}

#[test]
fn in_a_raid_everyone_inside_rolls_their_own_loot_and_roles_are_counted() {
    let c = content_with(
        "(zone: \"crypt\", party: (1, 40), raid: true, finder: true, \
         roles: [(role: Tank, count: 1)])",
    );
    let (crypt, _) = c.catalog.zone_by_name("crypt").unwrap();
    let (bat, _) = c.catalog.monster_by_name("bat").unwrap();
    let mut k = Zone::new(c.clone(), crypt, 2).unwrap();
    let mut out = TickOutput::default();
    let (a, b) = (PlayerId::new(6), PlayerId::new(7));
    let enter = |p: PlayerId, name: &str, x: i32| Command::Enter {
        player: p,
        sheet: Box::new(CharacterSheet::new(CharacterName::try_from(name).unwrap())),
        pos: Some(TilePos::new(x, 1)),
    };
    tick(
        &mut k,
        &mut out,
        &[
            enter(a, "ash", 103),
            enter(b, "birch", 101),
            Command::ItemIds { start: 10, end: 100 },
        ],
    );
    let view = out
        .runs
        .iter()
        .rev()
        .find(|(q, _)| *q == b)
        .cloned()
        .unwrap()
        .1
        .unwrap();
    assert!(view.raid);
    assert_eq!(view.players, 2);
    // Nobody knows a technique tagged `Tank`: none of the one wanted.
    assert_eq!(view.roles, vec![(defs::Role::Tank.index(), 0, 1)]);
    let t = k.monster_ids(bat)[0];
    kill(&mut k, &mut out, a, t);
    for (p, sheet, _) in k.players() {
        assert_eq!(sheet.coins, 5, "{p:?} got its own drop");
    }
}

#[test]
fn a_group_queues_in_the_finder_by_its_leader_only() {
    let c = content_with("(zone: \"crypt\", party: (1, 6), level: (1, 5), finder: true)");
    let (field, _) = c.catalog.zone_by_name("field").unwrap();
    let mut f = Zone::new(c.clone(), field, 1).unwrap();
    let mut out = TickOutput::default();
    let (a, b, solo) = (PlayerId::new(8), PlayerId::new(9), PlayerId::new(10));
    let enter = |p: PlayerId, name: &str, x: i32| Command::Enter {
        player: p,
        sheet: Box::new(CharacterSheet::new(CharacterName::try_from(name).unwrap())),
        pos: Some(TilePos::new(x, 3)),
    };
    tick(
        &mut f,
        &mut out,
        &[enter(a, "ash", 1), enter(b, "birch", 2), enter(solo, "cedar", 3)],
    );
    let target = f.world.get::<&crate::zone::Body>(f.by_player[&b]).unwrap().id;
    tick(&mut f, &mut out, &[Command::PartyInvite { player: a, target }]);
    tick(
        &mut f,
        &mut out,
        &[Command::AnswerInvite {
            player: b,
            accept: true,
        }],
    );
    let join = |p: PlayerId| Command::FinderJoin {
        player: p,
        dungeon: "crypt".into(),
    };
    // A member is told to ask the leader.
    tick(&mut f, &mut out, &[join(b)]);
    assert!(out.finder_joins.is_empty());
    assert!(!out.system.is_empty());
    // The leader queues the whole group; a player alone, just itself.
    tick(&mut f, &mut out, &[join(a), join(solo)]);
    assert_eq!(
        out.finder_joins,
        vec![(vec![a, b], "crypt".to_owned()), (vec![solo], "crypt".to_owned())]
    );
}
