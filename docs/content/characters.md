# Characters: attributes, classes, proficiencies, techniques, titles

Examples to copy: [`examples/everyday-system/content/`](../../examples/everyday-system/content) (`classes/`, `proficiencies/`, `techniques/`, `titles/`).

## Attributes and resources

Six attributes: `str`, `vit`, `agi`, `dex`, `int`, `spi`. Three resources: HP, vigor (spent by blows and techniques) and MP (maximum from INT, regeneration from SPI). Characters start with `start_attribute` in each and get `free_points` per level (`free_points_without_class` before choosing a class).

## Classes

```ron
(
    tier: 1, level: 5,                 // offered from level 5
    parent: None,                      // tier 2+: the class it grows from
    requires: [Any([Proficiency("sword", 5), Attribute(Str, 15)])],   // all must hold; Any = one of; also Title("id")
    auto_points: (str: 2, vit: 1),     // attribute points given per level
    growth: [("sword", 1200)],         // proficiencies that grow faster (thousandths)
)
```

Optional: `specials` (special attributes the class grows per level: `(special: "faith", base: 5, per_level_permille: 500)`), `techniques` (taught when the class is chosen), `craft_xp_permille` and `quality_cap` (production classes), `icon`. Choosing a class is permanent. Tiers 1 to 4 work; the level of each tier is content. A class is offered only once every requirement holds, so it stays unseen until then: a **rare class** is one whose door is `Title("<id>")`, a deed instead of numbers ([D66](../decisions.md)).

## Proficiencies

`(kind: Weapon)` — kinds: `Weapon`, `Defense`, `Magic`, `Production`. A proficiency goes from 0 to 100 points and grows by use, with less gain for repeating the same thing. Weapons and nodes name the proficiency they train.

## Techniques

```ron
(proficiency: "bow", unlock_at: 10, cooldown_ticks: 80, vigor: 12,
 damage_permille: 1600, growth_permille: 70, icon: "")
```

Unlocked when the proficiency reaches `unlock_at`; levels 1 to 10 by use; usable only with a weapon of that proficiency in hand (support magic such as healing needs no weapon). Optional: `mp` (cost), `range`, `heal_permille`, `revive_permille`, `buff: Some((stat: Defense, permille: 250, flat: 3, duration_ticks: 600))`, `requires_special: [("faith", 5)]`, `taught_only: true` (only an NPC, a quest or a class teaches it), `damage_type: "fire"` (a blow's [damage type](../damage-types.md); empty: the weapon's), `role: Some(Tank)` (or `Heal`, `Damage`: what it lets its user do for a group; the dungeon window counts it, [D137](../decisions.md)).

A blow (`damage_permille` above 0) may also carry `area: 2` (every monster within 2 tiles of the target takes the same blow, up to 8) and `status: Some((status: "poison", duration_ticks: 100, power: 3))`, left on whoever it hits: one of the [statuses](#statuses), for how long and how strong.

## Statuses

`statuses/<id>.ron` names what a blow may leave ([D93](../decisions.md)): `(effect: Poison)`, with the texts `status.<id>.name` and `status.<id>.desc`. The effect is the engine's: `Poison` (loses `power` HP a second), `Stun` (no blows, techniques or steps) or `Slow` (blows wait `power` thousandths longer). So "Burning" and "Poisoned" can both be `Poison`, each with its own name. Techniques and monster phases pick a status from the list and set `duration_ticks` and `power`. A status replaces another of the same effect on a target; the player hears "{status} for {seconds} s." (`system.status_applied`). Edit them on the editor's *Statuses* screen.

## Titles

```ron
(
    trigger: Level(1),                         // what earns it
    bonuses: [PercentUntilLevel(Xp, 5, 10)],   // +5% XP until level 10
    techniques: [],                            // taught when earned
    replaces: [],                              // titles it takes away
    icon: "",
    announce: First,                           // optional: Quiet, First, Everyone
    unique: Some((heir_after_days: 30)),       // optional: one holder on the server
)
```

| Triggers | Bonuses (every owned title counts, always) |
|---|---|
| `Level(n)` | `Attribute(Str, n)` (on the attribute in use, never the base) |
| `Counter(family: "kills", key: "wolf", at: 100)` (empty key: family total) | `MaxHp(n)`, `MaxVigor(n)` |
| `Proficiency("sword", 50)` | `Percent(Damage | Xp | MaxMp, n)` |
| `Attribute(Str, 30)` (base value) | `PercentUntilLevel(Xp, 5, 10)` |
| `Karma(300)` at least; `Karma(-300)` at most (the cruel) | `LastStand(60)`: a fatal blow leaves 1 HP, once every 60 s |
| | `Special("faith", n)` |
| | `Resist("fire", 150)`: thousandths off blows of a [damage type](../damage-types.md) |

A title that `replaces` others removes them when earned, and they are never earned again while it is owned. Titles also serve as class requirements and show identity.

`announce` says who hears of it: only the character (`Quiet`, the default), the whole server the first time anyone earns it, kept as a **server first** (`First`, listed by `/firsts`), or the whole server every time (`Everyone`).

`unique` makes it **one per server** ([D60](../decisions.md)): the first character to earn it holds it and nobody else can earn it. When the holder has not played for `heir_after_days` days (0: never), it passes on: the next character to earn it is the **heir**, and the old holder loses it on their next visit. A class takes the same `unique` field (a legendary class); a holder who loses it goes back to the class it specialized.

## Rankings

`rankings/<id>.ron` is a public ranking players read with `/ranking <id>` (`/ranking` lists them); its name is `ranking.<id>.name`.

```ron
(by: Counter(family: "kills", key: ""), size: 10)   // or Level, Proficiency("sword"), Titles, FastestClear("crypt")
```

The gateway builds them from the saved characters at most every 5 minutes; characters at zero are left out.

## Server goals

`goals/<id>.ron` is one shared quest for the whole server ([D68](../decisions.md)): every count of a declared [counter](#counters) by any player adds to it. Texts: `goal.<id>.name` and `goal.<id>.desc`.

```ron
(family: "kills", key: "wolf", target: 500)   // empty key: the whole family
```

The whole server hears at 25, 50 and 75 % and when it is reached; then it is done for good and stops counting. Players read them with `/goals`. A reached goal opens dialogue options with `GoalDone("<id>")`. Counting starts when the goal enters the content (earlier kills do not count). Rewards, time limits and goals that come back are [world quests](../world-quests.md) work.

## Special attributes

`special_attributes/<id>.ron` declares an attribute from 0 to 100 earned by titles or grown by a class (faith, light). What it does is engine work, added the first time a game needs it; today it can gate techniques and add to a proficiency in use.

## Counters

`counters.ron` lists the event families counted per character, for titles: `["kills", "deaths"]`. `kills`, `quests`, `clears` and `tames` are keyed by monster, quest, dungeon and monster id.

## Appearance

`appearance/appearance.ron` lists the **parts** of a look in drawing order, bottom first, and the **palettes** that tint them ([character parts](../character-parts.md), [D87](../decisions.md)). Edit it on the editor's **Character** screen. Append only: saved characters name these ids.

```ron
parts: [
    (id: "body", palette: "skin", options: [(id: "body_a", sprite: "body_a"), (id: "body_b")]),
    (id: "clothes", options: [(id: "clothes_a", sprite: "clothes_a")]),
    (id: "hair_style", palette: "hair_color", options: [(id: "short", sprite: "hair_short"), (id: "bald")]),
],
palettes: [
    (id: "skin", colors: [(id: "skin_1", color: "#f6d7c3")]),
    (id: "hair_color", colors: [(id: "black", color: "#1b1b1f")]),
],
```

| Field | Means |
|---|---|
| `parts` | 1 to 8 layers; each has an `id`, `options` (1 to 64, each an `id` and a `sprite` from `assets/sprites/creatures/`), an optional `palette` and `offered` (default `true`; `false` keeps the first option until a dialogue changes it) |
| `palettes` | colours a part may take, each an `id` and a `#rrggbb` ([D44](../decisions.md)) |
| names | text keys `appearance.part.<part>`, `appearance.<part>.<option>`, `appearance.palette.<palette>`, `appearance.<palette>.<colour>`; a palette and a part may not share an id |

A tinted part is drawn in light greys, so the colour shows true ([assets](../assets.md)); a part without a palette is drawn as it is. An option without a `sprite` draws nothing (bald). When the first part's option has no sprite, the `player` sprite stands in: in the part's colour when no option of that part has art (a placeholder figure), else as drawn. The creation screen previews exactly these layers and offers only what changes them: a part's options when one has a sprite, its palette when the part is drawn (or is the first). Dialogues change a look with `SetPart("<part>", "<option>")` and `SetPartColor("<part>", "<colour>")`; `SetHairStyle` and `SetHairColor` change the part `hair_style`.

## Gifts at creation

`creation/gifts.ron` (optional) adds a **gift** to character creation, beside the look: the player picks one from a list, a starting technique or item ([D91](../decisions.md)). Turn it on and off in the editor (*Game rules → Gifts at creation*).

```ron
(
    enabled: true,
    choices: [
        (id: "war_blessing", gift: Technique("cleave")),
        (id: "old_blade", gift: Item(item: "iron_sword", qty: 1)),
    ],
)
```

A technique is learned at level 1; an item lands in the first backpack slot (1 up to its stack; never an item unique per server). A gift item must be **bound** (`binding: Character` or `Account`): otherwise one player with many accounts could mail every gift to one character. Up to 16 choices; names and descriptions are `gift.<id>.name` and `gift.<id>.desc`. Without the file, or with `enabled: false`, creation shows no gift; with it on, the server refuses a character without one. Ids only grow: a character's gift is never taken back.

## Formulas

`progression/formulas.ron` (all optional): `max_level`, `level_xp_base`, `level_xp_exponent`, `start_attribute`, `free_points`, `free_points_without_class`, `fallen_ticks` (time down before death), `newbie_level` (no death penalty up to it), `death_lock_secs` (character locked after dying), `day_secs`.

`combat/formulas.ron`: `hit_min_permille`, `hit_max_permille`, `crit_damage_permille`, `pvp_damage_permille`, `global_cooldown_ticks`, `resist_cap_permille` (a character's highest resistance to one [damage type](../damage-types.md)), `bestiary_resist_kills` (defeats before the bestiary shows a monster's resistances).
