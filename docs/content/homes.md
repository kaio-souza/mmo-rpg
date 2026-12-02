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

## Kept in the sheet

What grows is part of the owner's character sheet (v14): plot, crop and the day planted. A crop removed from the content stays saved and its plot shows empty.

## System texts

`system.crop_planted` ({crop}), `system.crop_growing` ({crop}, {days}) and `system.plot_no_seed`, in the kit's `kit.ron`.

## Editor

The **Homes** and **Crops** screens (section World) edit both files; validation checks the zone, the deed's binding, the plots, the seeds, the loot tables and the pictures.
