# Homes and crops

A **home** is a private copy of an instance zone that its owner enters with a **deed**; its **plots** grow **crops** by world days. The design and what comes later are in [player homes](../player-homes.md).

```mermaid
flowchart LR
    D[Use the deed] --> C[The owner's own copy of the home zone]
    C --> P{Click a plot}
    P -- empty --> S[the first seed of the backpack is planted]
    P -- growing --> G[system.crop_growing: days left]
    P -- ripe --> H[harvest: loot, proficiency XP, plot empty]
```

## `homes/<id>.ron`

```ron
(
    zone: "cottage",               // a zone with `instance`, used by no dungeon
    deed: "cottage_deed",          // an item with `binding: Character`
    plot_sprite: "plot",           // picture of an empty plot
    plots: [(x: 503, y: 4), (x: 504, y: 4)],   // global tiles of the zone
    max_furniture: 40,             // furniture standing at once (default 40)
    max_visitors: 8,               // others inside at once (default 8, 0: no visits)
)
```

- **Entering:** using the deed sends its holder to the zone's `spawn`, in a copy only they enter (the copy is keyed by the owner, [D95](../decisions.md)). Nothing else leads in: a portal or a dialogue `Teleport` into a home zone is a content error. Leaving is a portal inside the home, the `exit` of its `instance`, or logging out.
- **Plots** are walkable tiles of the zone; up to 64, and the list is only appended to: what grows is saved by position in it.
- The deed needs a source like any item (a shop, a quest reward).
- Text: `home.<id>.plot`, the name of an empty plot.

## `crops/<id>.ron`

```ron
(
    seed: "wheat_seed",                                  // the item planted (one is spent)
    stages: ["wheat_sprout", "wheat_green", "wheat_ripe"], // a picture per stage; the last is ripe
    days_per_stage: 1,                                   // world days in each stage
    loot: "wheat_harvest",                               // a loot table, rolled at harvest
    proficiency: "farming",                              // raised by the harvest
    min_points: 0,                                       // points of it to plant
    xp: 20,                                              // base XP of a harvest
)
```

- A crop moves one stage every `days_per_stage` **world days** (`day_secs` in `progression/formulas.ron`), counted from the day it was planted. It never dies and stays ripe until harvested.
- One crop per seed item. Text: `crop.<id>.name`.

## Furniture

An item with a `furniture` part is placed instead of used:

```ron
// items/oak_chair.ron
(kind: Material, furniture: Some((sprite: "oak_chair")))
```

- **Using** it in the owner's home puts it on the tile the player faces, or the first free one around; never on a plot, a portal or the zone's `spawn`. Up to the home's `max_furniture` (`system.furniture_limit`); no free tile: `system.furniture_no_room`.
- **Clicking** it takes it back to the backpack.
- Not for equipment or items with `use`. Other functions (a crafting station, a bed) come later ([D96](../decisions.md)).

## Storage

`storage: N` on the furniture part (0 to 100) adds N slots to the home's storage once placed ([D97](../decisions.md)):

```ron
// items/oak_chest.ron
(kind: Material, furniture: Some((sprite: "oak_chest", storage: 10)))
```

- The slots of every such piece are **one shared storage**; each slot holds one stack (up to the item's `max_stack`).
- **Clicking** the piece opens the storage beside the backpack; walking away closes it. A click on a backpack stack stores it (Shift: one piece); a click on a stored line takes it back (Shift: one). Items with identity (equipment) stay in the bag.
- The piece is taken back with the window's last line; while its slots are in use it stays (`system.storage_not_empty`).

## Visits

`max_visitors: 8` (0 to 32, default 8) caps the others inside at once; 0 turns visits off for that home ([D99](../decisions.md)).

```mermaid
flowchart LR
    V[Visit beside a name] --> G{Gateway}
    G -- owner not in their home --> A[social.visit_away]
    G -- rule says no --> C[social.visit_closed]
    G -- max_visitors reached --> F[social.visit_full]
    G -- yes --> I[into the owner's copy, as a guest]
    I -- owner leaves --> E[everyone to the exit]
```

- **Who may come** is the owner's choice in the social window (Friends tab): nobody (the default), friends (those the owner lists), the owner's group, guild, or everyone. Kept per character in the database.
- **Visit** is a button beside an online friend or guild member, and an option in a group member's menu. Visits happen only while the owner stands in the home (D70).
- A **guest** sees the plots, the furniture and the owner, and tends nothing: planting, harvesting, placing, taking back and the storage stay the owner's.
- When the owner leaves the home (a portal, logging out), everyone else goes to the instance's `exit`.
- Texts: `social.visit_away`, `social.visit_closed`, `social.visit_full` ({name}: the host) and `social.visitor` ({name}: the guest, told to the owner).

## Kept in the sheet

What grows (v14: plot, crop, day planted), the furniture placed (v15: item and tile) and the storage (v16: item and quantity per slot) are part of the owner's character sheet; a stored item removed from the content keeps its slot. A crop removed from the content stays saved and its plot shows empty; furniture whose tile is taken when the home opens waits in the sheet.

## System texts

`system.crop_planted` ({crop}), `system.crop_growing` ({crop}, {days}), `system.plot_no_seed`, `system.furniture_limit` ({max}), `system.furniture_no_room` and `system.storage_not_empty`, in the kit's `kit.ron`.

## Editor

The **Homes** and **Crops** screens (section World) edit both files; validation checks the zone, the deed's binding, the plots, the seeds, the loot tables and the pictures.
