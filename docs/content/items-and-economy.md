# Items and economy

Examples to copy: [`templates/new-game/content/items/`](../../templates/new-game/content/items), [`examples/everyday-system/content/`](../../examples/everyday-system/content) (`items/`, `shops/`, `recipes/`, `nodes/`, `loot/`).

## Items

```ron
// a consumable
(kind: Consumable, max_stack: 15, weight: 120, rarity: Common, value: 300, durability: 0,
 use: Some((hp: 100, cooldown_ticks: 400)), icon: "health_potion")

// a weapon
(kind: Weapon, weight: 2500, rarity: Common, value: 400, durability: 80,
 equip: Some(Weapon(damage: (3, 7), attack_ticks: 30, attribute: Str,
                    proficiency: "sword", visual: "rusty_sword", vigor: 3)),
 hidden: [(attribute: Str, min: 0, max: 3)], icon: "rusty_sword")
```

| Field | Meaning |
|---|---|
| `kind` | `Material`, `Consumable`, `Quest`, `Weapon`, `Armor`, `Offhand` |
| `max_stack`, `weight`, `value` | stack size, weight, base price in copper |
| `binding` | `Free` (default), `Character`, `Account`: a bound item never changes hands: trade, mail, market and selling to a shop refuse it (`error.item_bound`, [D92](../decisions.md)); `Account` is treated like `Character` for now |
| `rarity` | `Common`, `Rare`, `Epic`, `Unique`, `Legendary`, `Mythic`; crafted pieces roll it |
| `durability` | 0 for items that do not wear; equipment loses it with use and breaks at zero |
| `use` | `hp`, `vigor`, `mp`, `revive_permille` (revives a fallen ally), `cooldown_ticks` |
| `equip` | `Weapon(damage, attack_ticks, attribute, proficiency, range, visual, vigor)`, `Armor(defense, visual, part, tinted, slot)`, `Offhand(defense, visual)` |
| `hidden` | attribute bonuses rolled on each piece, revealed by appraisal |
| `damage_type`, `resist` | weapons: the type of their blows; equipment: `[("frost", 100)]` resistance while worn ([damage types](../damage-types.md)) |
| `light` | `Some((radius: 4))`: equipped, it lights the wearer (picture only); `burn` wears it per minute equipped |
| `unique` | `true`: a relic, one piece on the whole server ([D65](../decisions.md)). While it exists it never drops and cannot be crafted (the player is told why); once it breaks or is sold it may appear again. Equipment only; never in a shop |
| `lore` | a book or a letter: using it opens that piece of [lore](lore.md) to read and adds it to the journal; the item is kept. Not with `equip`, `use` or `furniture` |
| `icon` | icon name; `visual` names the layer drawn over the body. An armour's `part` (an id from `appearance.ron`, e.g. `"top"`) draws it, as it is, in that part's place in the stack instead of over the whole figure, so the hair and anything above stay on top ([character parts](../character-parts.md#5-layers-are-content-equipment-included)). `part` needs a `visual`, must exist, and one sprite serves one part. `tinted: true` draws it in the wearer's colour for that part. `slot` is `Body` (default), `Head` or `Feet`: one piece in each, with the weapon and the off hand five places in all. `Offhand(defense, visual, part, tinted)` takes `part` and `tinted` too; weapons never do |

Every non-stackable item has its own identity, stored with exactly one owner; items can never be copied ([security](../security.md)).

## Loot

Monsters list their own drops (`loot: [(item, chance, qty)]`). A shared table, `loot/<id>.ron`, holds what several monsters or nodes drop: `(coins: (1, 4), entries: [(item: "iron_ore", chance: 800)])`.

## Shops

```ron
(
    repairs: false, appraises: false,
    purse: Some((coins: 4000, refill_secs: 3600)),   // what the shop pays each player per period
    stock: [
        (item: "travel_bread", qty: 0),                       // 0: unlimited
        (item: "sunroot", qty: 15, restock_ticks: 1200),
    ],
)
```

`price_permille` changes this shop's prices. An NPC opens a shop with `shop: Some("<id>")`. Shops buy from players only up to `npc_buy_max` rarity.

## Gathering and crafting

```ron
// nodes/iron_vein.ron: a resource node; it empties for one player, not for all
(sprite: "iron_vein", proficiency: "mining", cooldown_ticks: 600, loot: "iron_vein", xp: 12)

// nodes/silver_vein.ron: only with one of these tools equipped
(sprite: "silver_vein", proficiency: "mining", cooldown_ticks: 900, loot: "silver_vein", xp: 20,
 tools: ["stone_hammer", "iron_hammer"])

// recipes/cloth_tunic.ron
(proficiency: "smithing", min_points: 1, materials: [(item: "wolf_pelt", qty: 6)],
 result: "cloth_tunic", xp: 30)
```

A node's optional `tools` lists equipment items (weapon, armour or off-hand) of which one must be equipped to gather it: a fishing rod for a fishing spot, a pickaxe for a vein. Empty or missing: bare hands are enough. A listed item that is not equipment is a validation error; without the tool the player sees `error.needs_tool` (protocol 35).

Recipes are taught by NPC dialogue (`LearnRecipe`). Crafted equipment is signed with its maker and rolls rarity up to the maker's class `quality_cap`. Players without a production class craft only inside a `Workshop` region and earn almost no crafting XP.

## Towns

`towns/<id>.ron` makes part of the money circulate instead of vanishing ([towns](../towns-and-politics.md), [D113](../decisions.md)). A town holds whole zones; a tax is a share of what already changes hands there.

```ron
(
    zones: ["meadow"],                                  // zones whose shops and trades pay this town
    treasury: 2000,                                     // coins it starts with
    ceiling: 100000,                                    // above it, the excess is destroyed
    taxes: (shop_permille: 50, trade_permille: 20),     // thousandths, 0 to 1000
)
```

- **Shop:** of each NPC purchase, `shop_permille` goes to the treasury and the rest is destroyed as before. **The price does not change.** Selling to a shop is not taxed.
- **Trade:** of the coins each side gives, `trade_permille` goes to the treasury before the other side receives the rest.
- Shares round down; a tax that rounds to nothing is not taken.
- **Guards and legitimacy** ([D115](../decisions.md)), all optional:

```ron
    guards: Some((wanted: 4, wage: 20, pay_every_secs: 3600)),          // paid out of the treasury, destroyed (a sink)
    legitimacy: Some((start: 700, unpaid_guard: -60, quest_completed: 15, recover_per_window: 1, window_secs: 600)),
    evasion: [(below: 200, permille: 700), (below: 400, permille: 300)], // taxes not collected: ascending `below`
```

  Each guard the treasury cannot pay at a pay costs `unpaid_guard`; legitimacy (0 to 1000) drifts back to `start` and rises by `quest_completed` for each world quest the town funded that a player completes. Under a band's `below`, that share of every tax is not collected: it is destroyed as before towns (the price never changes). A [signal](world.md#signals) can read it with `TownStat(town: "meadow_town", stat: Legitimacy)` to post a quest that restores order. Guards are paid for, not placed: no NPC changes with the count yet.
- Text: `town.<id>.name`. A zone belongs to one town at most; `ceiling` is at least 1 and not below `treasury`.
- The editor's **Economy** screen lists each town's treasury and what it collected in the last week; `admin report economy` prints the same.

### Laws and events

`laws/<id>.ron` is a list of closed effects ([D116](../decisions.md)); a town lists the ones it starts with (`laws: ["tax_holiday"]`), and the designer switches them live on the editor's **Economy** screen (the change reaches the zones within seconds, everyone hears of it, and it survives a restart).

```ron
// laws/tax_holiday.ron
(effects: [TaxRate(kind: Shop, permille: 0), TaxRate(kind: Trade, permille: 0)])   // also BanItem("poison"), ForbidPvp, Relate(town: "harbor", stance: Embargo)
```

`events/<id>.ron` lasts a while and is started and stopped on the same screen:

```ron
(duration_secs: 3600, effects: [Law(town: "meadow_town", law: "tax_holiday"), Legitimacy(town: "meadow_town", delta: 30)])
```

- While it runs its `Law` effects are on in their towns; its `Legitimacy` effects move a town's legitimacy once, when it starts. Dialogues ask `EventActive("harvest_fair")`.
- `BanItem`: the town's shops refuse to sell or buy the item. `ForbidPvp`: players cannot attack players in the town's zones. A `TaxRate` replaces the rate of the town's file (the last law in force that names the tax wins). `Relate(town, stance)` sets how the town treats the citizens of another ([relations](#relations-between-towns)) and wins over the file, so a council motion, a policy row or an event can make an alliance, a tariff or an embargo; the town must exist.
- Texts: `law.<id>.name`, `law.<id>.desc`, `event.<id>.name`; the game's `system.law_on`, `system.law_off`, `system.event_on` and `system.event_off` are what everyone hears.

### Policy table

A town reacts on its own with `policy` in its file ([D118](../decisions.md)): rows of `(on, off, then)`.

```ron
policy: [
    (on: TreasuryBelow(300), off: Some(TreasuryAbove(800)), then: Law("levy")),   // poor: the levy is on, until it recovers
    (on: LegitimacyBelow(250), then: Event("harvest_fair")),                       // the people lost trust: a fair
],
```

- `on` / `off`: `TreasuryBelow(n)`, `TreasuryAbove(n)`, `LegitimacyBelow(n)`, `LegitimacyAbove(n)` (the town needs `legitimacy`), `SignalOn(id)`, `SignalCalm(id)`. A row begins to hold when `on` does and stops when `off` does; without `off`, when `on` stops. The gap between them keeps it from flipping at every coin.
- `then: Law(id)`: the law is on while the row holds. `then: Event(id)`: the event starts when the row begins to hold, and may start again only after it stopped holding.
- It uses only the laws, events and signals the designer wrote (a missing one is a validation error), and the designer's live switches win over a row. Everyone hears of a law that turns on or off, as for a live switch. At most 16 rows. The Economy screen shows which rows hold.

### Council

`council` in a town's file lets its players govern it within limits ([D119](../decisions.md)). A player does it from the **town window** (T): Propose, Yes and No buttons, with the open votes ([D120](../decisions.md)); a dialogue can offer the same as a second way:

```ron
council: Some((vote_secs: 600, quorum: 3, min_level: 3, cooldown_secs: 3600, proposals: [
    (id: "holiday", motion: LawOn("tax_holiday")),
    (id: "end_holiday", motion: LawOff("tax_holiday")),
])),
```

- A motion is only `LawOn(law)` or `LawOff(law)` of a law the designer wrote; a town has 1 to 8. Its sentence is the text `town.<town>.proposal.<id>`.
- Optionally, an NPC of the town offers `Propose("holiday")` and `Vote(proposal: "holiday", yes: true)` as effects, and `VoteOpen("holiday")` as the condition that tells which to show ([dialogues](npcs-and-quests.md#dialogues)). A motion named in a dialogue must be in some town's council.
- The proposer's yes is the first vote; each account votes once. When `vote_secs` pass, more yes than no with at least `quorum` votes carries it: the law is switched like a live switch and everyone hears the result. The motion waits `cooldown_secs` before it can come back. A motion that would change nothing is refused.
- Needs the character to be `min_level`. The vote is kept across a restart.

### Citizenship

A character is a citizen of one town at most, its home town ([D121](../decisions.md)). It joins from the **town window** (T) with the **Join** button, which is off with the reason when the level, the coins or the wait are missing:

```ron
citizenship: Some((fee: 500, min_level: 3, cooldown_secs: 604800)), // fee destroyed; a week before the next change
foreign: (shop_permille: 50, trade_permille: 30),                   // what a non-citizen pays on top
```

- **Shop:** a non-citizen pays `shop_permille` more of the price (the shop window shows that price); it goes to the treasury. Citizens pay the price.
- **Trade:** a non-citizen gives `trade_permille` of the coins they **receive** to the treasury, on top of the trade tax.
- Evasion applies to both, as to every tax. A law may set them with `TaxRate(kind: ForeignShop | ForeignTrade, permille)`, so a vote or a policy row can too.
- `foreign` needs `citizenship` (else no one could avoid it); `fee` is at least 1. Joining another town needs the cooldown since the last join; there is no leaving without joining another.

### Relations between towns

A town says how it treats the citizens of another town, one row per town ([D122](../decisions.md)). Without a row, the `foreign` rates apply:

```ron
relations: [
    (town: "harbor", stance: Allied),                                              // they count as citizens here
    (town: "ridge", stance: Tariff((shop_permille: 150, trade_permille: 80))),     // their own rates, in place of `foreign`
    (town: "ashfall", stance: Embargo),                                            // no shop, no trade
],
```

- A row looks one way: how **this** town treats the other's citizens. For both ways, both towns list each other.
- **Embargo:** the shops of the town's zones refuse them, and a trade in its zones is cancelled when either side is under embargo.
- A law with `Relate` changes a relation live (the last law in force wins over the file).
- Each town named must exist and take citizens; a town does not list itself; at most 16 rows. The town window tells the player which stance holds for their home town.

## Economy numbers

`economy/formulas.ron` (all optional): selling and buying price (`sell_permille`, `buy_permille`), repair (`repair_permille`, `repair_max_loss_permille`), `appraise_permille`, durability loss (`durability_per_hit`, `death_durability_permille`, `warn_durability_permille`), crafting (`craft_xp_permille`, `craft_quality_*`), `gather_cooldown_ticks`, per-rarity tables (`rarity_power_permille`, `rarity_durability_permille`, `rarity_value_permille`, `power_chance_permille`, `hidden_chance_permille`), `npc_buy_max`, and the maker's mastery (`mastery_divisor`, `mastery_max`).

Money leaves the world on purchases and repairs; the server records coins created and destroyed per source, and `admin report economy` shows the balance.
