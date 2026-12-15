//! Citizenship (D121): a character joins a town from the town window, the
//! fee is destroyed, and those who are not citizens pay the foreign rates.

use crate::tests_trade::content_build;
use crate::types::{CoinFlow, Command, Refusal, TaxKind, TickInput, TickOutput};
use crate::{CharacterSheet, LoadLevel, Zone};
use base::{CharacterName, EntityId, PlayerId, TilePos, ZoneId};

const P1: PlayerId = PlayerId::new(1);
const P2: PlayerId = PlayerId::new(2);

/// A town with no tax of its own: a foreigner pays 10% on top of a shop
/// price and 20% of the coins they receive in a trade. Joining costs 100,
/// needs level 2 and waits an hour before the next change.
fn content() -> std::sync::Arc<crate::Content> {
    content_with("")
}

/// The same, with `relations` of the town (D122): `harbor` is a second
/// town that takes citizens, in a zone of its own.
fn content_with(relations: &str) -> std::sync::Arc<crate::Content> {
    content_laws(relations, "")
}

/// The same, with the laws in force in `hollow` (`embargo` makes an
/// embargo on `harbor`, `allied` an alliance).
fn content_laws(relations: &str, laws: &str) -> std::sync::Arc<crate::Content> {
    let hollow = format!(
        "(zones: [\"f\"], ceiling: 100000, citizenship: Some((fee: 100, min_level: 2, cooldown_secs: 3600)), foreign: (shop_permille: 100, trade_permille: 200), relations: [{relations}], laws: [{laws}])"
    );
    let hollow: &'static str = Box::leak(hollow.into_boxed_str());
    content_build(
        "(level: 1, hp: 100000, damage: (0, 0), xp: 1000, aggro_radius: 0, leash: 30, respawn_ticks: 5)",
        "(proficiency: \"mining\", cooldown_ticks: 30, loot: \"vein\", xp: 5)",
        &[
            ("towns/hollow.ron", hollow),
            // Two zones: one starts the game, with a safe place at its spawn.
            (
                "zones/f/zone.ron",
                "(origin: (x: 0, y: 0), view_radius: 20, spawn: (x: 1, y: 1), starting: true, regions: [(kind: Workshop, min: (x: 1, y: 3), max: (x: 3, y: 3)), (kind: Safe, min: (x: 0, y: 0), max: (x: 2, y: 2))])",
            ),
            (
                "zones/g/zone.ron",
                "(origin: (x: 1000, y: 0), view_radius: 20, spawn: (x: 1001, y: 1))",
            ),
            (
                "text/en/b.ron",
                "{\"town.harbor.name\": \"x\", \"law.embargo.name\": \"x\", \"law.embargo.desc\": \"x\", \"law.allied.name\": \"x\", \"law.allied.desc\": \"x\"}",
            ),
            (
                "laws/embargo.ron",
                "(effects: [Relate(town: \"harbor\", stance: Embargo)])",
            ),
            (
                "laws/allied.ron",
                "(effects: [Relate(town: \"harbor\", stance: Allied)])",
            ),
            ("zones/g/map.ron", crate::tests_trade::MAP),
            (
                "towns/harbor.ron",
                "(zones: [\"g\"], ceiling: 100000, citizenship: Some((fee: 100)))",
            ),
        ],
    )
}

struct Run {
    zone: Zone,
    out: TickOutput,
    now: u64,
}

impl Run {
    fn new() -> Run {
        Run::with(content())
    }

    fn with(content: std::sync::Arc<crate::Content>) -> Run {
        Run {
            zone: Zone::new(content, ZoneId::new(0), 11).unwrap(),
            out: TickOutput::default(),
            now: 10_000,
        }
    }

    fn tick(&mut self, commands: &[Command]) {
        let input = TickInput {
            commands,
            now_unix: self.now,
            load: LoadLevel::N0,
        };
        self.zone.tick(&input, &mut self.out);
    }

    fn enter(&mut self, player: PlayerId, at: (i32, i32), coins: u64, home: Option<(&str, u64)>) {
        let mut sheet =
            CharacterSheet::new(CharacterName::try_from(if player == P1 { "ann" } else { "bob" }).unwrap());
        sheet.coins = coins;
        sheet.progress.level = 2;
        sheet.home_town = home.map(|(t, at)| (t.to_owned(), at));
        self.tick(&[Command::Enter {
            player,
            sheet: Box::new(sheet),
            pos: Some(TilePos::new(at.0, at.1)),
        }]);
    }

    fn sheet(&self, player: PlayerId) -> CharacterSheet {
        self.zone
            .players()
            .into_iter()
            .find(|(p, _, _)| *p == player)
            .unwrap()
            .1
    }

    fn refusals(&self) -> Vec<Refusal> {
        self.out.refused.iter().map(|(_, r)| *r).collect()
    }

    fn join(&mut self, player: PlayerId) {
        self.tick(&[Command::TownJoin { player }]);
    }

    fn id_of(&self, player: PlayerId) -> EntityId {
        self.zone
            .by_player
            .get(&player)
            .and_then(|h| self.zone.world.get::<&crate::zone::Body>(*h).ok().map(|b| b.id))
            .unwrap()
    }

    fn buy_five_breads(&mut self) {
        let smith = *self
            .zone
            .by_id
            .iter()
            .find(|(_, h)| self.zone.world.get::<&crate::zone::NpcComp>(**h).is_ok())
            .unwrap()
            .0;
        self.tick(&[Command::OpenShop {
            player: P1,
            target: smith,
        }]);
        self.tick(&[Command::Buy {
            player: P1,
            index: 0,
            qty: 5,
        }]);
    }
}

#[test]
fn a_foreigner_pays_more_in_a_shop_until_they_join_the_town() {
    let mut r = Run::new();
    r.enter(P1, (1, 1), 1_000, None);
    assert_eq!(
        r.out.citizens,
        vec![(P1, None)],
        "the gateway learns the home town"
    );
    // Five breads at 10: a foreigner pays 1 more for each, and it goes to the treasury.
    r.buy_five_breads();
    assert_eq!(r.refusals(), vec![]);
    assert_eq!(r.sheet(P1).coins, 1_000 - 55);
    assert_eq!(r.out.coins, vec![(CoinFlow::ShopPurchase, 50)]);
    assert_eq!(r.out.taxes, vec![("hollow".to_owned(), TaxKind::ForeignShop, 5)]);
    // Joining costs 100, destroyed, and the zone tells the gateway.
    r.join(P1);
    assert_eq!(r.refusals(), vec![]);
    assert_eq!(r.sheet(P1).coins, 945 - 100);
    assert_eq!(r.out.coins, vec![(CoinFlow::CitizenFee, 100)]);
    assert_eq!(r.out.citizens, vec![(P1, Some(("hollow".to_owned(), 10_000)))]);
    assert_eq!(r.sheet(P1).home_town, Some(("hollow".to_owned(), 10_000)));
    // A citizen pays the price.
    r.buy_five_breads();
    assert_eq!(r.sheet(P1).coins, 845 - 50);
    assert!(r.out.taxes.is_empty(), "{:?}", r.out.taxes);
    // Joining again changes nothing and is refused.
    r.join(P1);
    assert_eq!(r.refusals(), vec![Refusal::RequirementsNotMet]);
    assert_eq!(r.sheet(P1).coins, 795);
}

#[test]
fn joining_needs_the_level_the_coins_and_the_end_of_the_cooldown() {
    let mut r = Run::new();
    // Joined another town 10 minutes ago: an hour must pass.
    r.enter(P1, (1, 1), 1_000, Some(("elsewhere", 9_400)));
    r.join(P1);
    assert_eq!(r.refusals(), vec![Refusal::RequirementsNotMet]);
    r.now = 9_400 + 3_600;
    r.join(P1);
    assert_eq!(r.refusals(), vec![]);
    assert_eq!(r.sheet(P1).home_town, Some(("hollow".to_owned(), 13_000)));
    // Short of the fee: refused, nothing taken.
    r.enter(P2, (2, 2), 99, None);
    r.join(P2);
    assert_eq!(r.refusals(), vec![Refusal::NotEnoughCoins]);
    assert_eq!((r.sheet(P2).coins, r.sheet(P2).home_town.clone()), (99, None));
}

#[test]
fn a_foreigner_gives_a_share_of_the_coins_they_receive_in_a_trade() {
    let mut r = Run::new();
    r.enter(P1, (1, 1), 500, Some(("hollow", 1)));
    r.enter(P2, (2, 2), 500, None);
    let (a, b) = (r.id_of(P1), r.id_of(P2));
    r.tick(&[Command::TradeRequest {
        player: P1,
        target: b,
    }]);
    r.tick(&[Command::TradeRequest {
        player: P2,
        target: a,
    }]);
    r.tick(&[
        Command::TradeOffer {
            player: P1,
            items: vec![],
            coins: 200,
        },
        Command::TradeOffer {
            player: P2,
            items: vec![],
            coins: 100,
        },
    ]);
    r.tick(&[Command::TradeConfirm { player: P1 }]);
    r.tick(&[Command::TradeConfirm { player: P2 }]);
    assert_eq!(r.refusals(), vec![]);
    // The citizen receives all 100; the foreigner receives 200 less 20%.
    assert_eq!(r.sheet(P1).coins, 500 - 200 + 100);
    assert_eq!(r.sheet(P2).coins, 500 - 100 + 160);
    assert_eq!(
        r.out.taxes,
        vec![("hollow".to_owned(), TaxKind::ForeignTrade, 40)]
    );
}

#[test]
fn a_town_treats_the_citizens_of_another_by_its_relation() {
    let stance = |relation: &str| Run::with(content_with(relation));
    // No relation: a harbor citizen is a foreigner here.
    let mut r = stance("");
    r.enter(P1, (1, 1), 1_000, Some(("harbor", 1)));
    r.buy_five_breads();
    assert_eq!(r.sheet(P1).coins, 1_000 - 55);
    // Allied: they are treated as citizens.
    let mut r = stance("(town: \"harbor\", stance: Allied)");
    r.enter(P1, (1, 1), 1_000, Some(("harbor", 1)));
    r.buy_five_breads();
    assert_eq!(r.sheet(P1).coins, 1_000 - 50);
    assert!(r.out.taxes.is_empty(), "{:?}", r.out.taxes);
    // A tariff of its own replaces the foreign rate: 30% here.
    let mut r = stance("(town: \"harbor\", stance: Tariff((shop_permille: 300)))");
    r.enter(P1, (1, 1), 1_000, Some(("harbor", 1)));
    r.buy_five_breads();
    assert_eq!(r.sheet(P1).coins, 1_000 - 65);
    assert_eq!(r.out.taxes, vec![("hollow".to_owned(), TaxKind::ForeignShop, 15)]);
    // An embargo closes the shop; the others still buy.
    let mut r = stance("(town: \"harbor\", stance: Embargo)");
    r.enter(P1, (1, 1), 1_000, Some(("harbor", 1)));
    r.buy_five_breads();
    assert_eq!(r.refusals(), vec![Refusal::NotTraded]);
    assert_eq!(r.sheet(P1).coins, 1_000);
}

#[test]
fn an_embargo_stops_a_trade_and_nothing_moves() {
    let mut r = Run::with(content_with("(town: \"harbor\", stance: Embargo)"));
    r.enter(P1, (1, 1), 500, Some(("hollow", 1)));
    r.enter(P2, (2, 2), 500, Some(("harbor", 1)));
    let (a, b) = (r.id_of(P1), r.id_of(P2));
    r.tick(&[Command::TradeRequest {
        player: P1,
        target: b,
    }]);
    r.tick(&[Command::TradeRequest {
        player: P2,
        target: a,
    }]);
    r.tick(&[
        Command::TradeOffer {
            player: P1,
            items: vec![],
            coins: 200,
        },
        Command::TradeOffer {
            player: P2,
            items: vec![],
            coins: 100,
        },
    ]);
    r.tick(&[Command::TradeConfirm { player: P1 }]);
    r.tick(&[Command::TradeConfirm { player: P2 }]);
    assert_eq!(r.refusals(), vec![Refusal::NotTraded]);
    assert_eq!((r.sheet(P1).coins, r.sheet(P2).coins), (500, 500));
}

#[test]
fn a_law_changes_the_relation_over_the_file() {
    // The file says embargo, a law in force says allied: the law wins.
    let mut r = Run::with(content_laws("(town: \"harbor\", stance: Embargo)", "\"allied\""));
    r.enter(P1, (1, 1), 1_000, Some(("harbor", 1)));
    r.buy_five_breads();
    assert_eq!(r.refusals(), vec![]);
    assert_eq!(r.sheet(P1).coins, 1_000 - 50);
    // No relation in the file; a law makes the embargo.
    let mut r = Run::with(content_laws("", "\"embargo\""));
    r.enter(P1, (1, 1), 1_000, Some(("harbor", 1)));
    r.buy_five_breads();
    assert_eq!(r.refusals(), vec![Refusal::NotTraded]);
}
