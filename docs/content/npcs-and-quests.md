# NPCs, dialogues and quests

Examples to copy: [`examples/everyday-system/content/npcs/`](../../examples/everyday-system/content/npcs) and [`quests/`](../../examples/everyday-system/content/quests).

## NPCs

`npcs/<id>.ron`: `(sprite: "guide", dialogue: "guide")`. Optional `shop: Some("<shop id>")` (right-click opens it) and `wardrobe: true`: a tailor, whose right click opens the **wardrobe** window, where the player changes the look parts offered at creation and saves ([D125](../decisions.md)). The name is the text key `npc.<id>.name`. Place NPCs with a zone's `npcs.ron` ([world](world.md#spawns)).

## Dialogues

`npcs/dialogues/<id>.ron` is a graph of steps; each step is a text and a list of options.

```ron
(
    start: "greeting",
    nodes: {
        "greeting": (
            text: "npc.guide.greeting",
            options: [
                (text: "npc.guide.option.work", next: "offer",
                 when: Quest(quest: "first_steps", state: NotStarted)),
                (text: "npc.guide.option.done", next: "thanks",
                 when: QuestReady("first_steps"),
                 effects: [CompleteQuest("first_steps")]),
                (text: "npc.guide.option.bye"),            // no `next`: ends the talk
            ],
        ),
    },
)
```

An option shows only when its `when` holds; choosing it runs its `effects` in order, then goes to `next`. A step has at most 9 options (keys 1 to 9).

| Conditions (`when`) | Effects |
|---|---|
| `Item(item, qty)` holds at least | `GiveItem(item, qty)`, `TakeItem(item, qty)` |
| `Coins(n)` | `GiveCoins(n)`, `TakeCoins(n)` |
| `Quest(quest, state: NotStarted / Active / Completed)` | `StartQuest(id)`, `CompleteQuest(id)` |
| `QuestReady(id)` objectives done | `TopUpItem(item, qty)` gives only what is missing |
| `Affinity(n)` with this NPC | `Affinity(n)` adds to it |
| `RecipeKnown(id)`, `TechniqueKnown(id)` | `LearnRecipe(id)`, `LearnTechnique(id)` |
| `Moment(Night)`, `Moment(Rain)`... day, night or weather in the NPC's zone ([weather](world.md#weather)) | |
| `Karma(n)` at least (`Not(Karma(n))`: below) | `Karma(n)` adds to it (hidden from the player) |
| | `ReadLore("old_road")`: opens a piece of [lore](lore.md) to read and adds it to the journal (a sage, a sign) |
| | `SetHairStyle("long")`, `SetHairColor("red")`: a barber; `SetPart("clothes", "clothes_a")`, `SetPartColor("body", "skin_2")`: any part (ids of `appearance.ron`) |
| `Offered(quest)` a [world quest](#world-quests) is on offer now | `Donate(coins)`: coins to the treasury of the town that holds the NPC's zone |
| `LegitimacyBelow(n)` the town's legitimacy is below `n` (a guard says other things when the people trust it less) | |
| `EventActive(id)` an [event](items-and-economy.md#laws-and-events) is running | |
| `VoteOpen(motion)` a vote of the town's [council](items-and-economy.md#council) is open | `Propose(motion)` puts a motion to a vote; `Vote(proposal: .., yes: true)` votes |
| `FactionStanding(faction, at_least)` the character's standing with a [faction](world.md#factions) | `FactionChange(faction, delta)` moves it (-1000 to 1000) |
| `GoalDone(id)` a [server goal](characters.md#server-goals) was reached | `Teleport((x: 300, y: 12))`: to a tile of the world; ends the dialogue |
| `All([...])`, `Any([...])`, `Not(...)` | |

**Karma** is a character's hidden morality, -1000 to 1000, starting at 0 ([D67](../decisions.md)). Only dialogue effects move it; it is never shown, so a player learns of it through what opens and closes: an option, a title with a `Karma` trigger, and through that title a class.

The editor shows the dialogue as a map of steps, writes conditions and effects as sentences, and has a preview you click through.

## Quests

```ron
(
    rank: F,                       // F to SSS: the character's adventurer rank must be at least this
    repeatable: false,             // with `cooldown_secs` when true
    objectives: [Talk(npc: "herbalist"), Item(item: "glow_herb", qty: 3)],
    rewards: [Coins(150), Item(item: "travel_bread", qty: 2), Technique("kick")],
)
```

- Objectives: `Talk(npc)` while the quest is active, `Item(item, qty)` held (taken on completion), `Kill(monster, qty)` defeated while active (by everyone who earns its XP), `Reach(pos: (x, y), radius: 2)` stood on (travel; `pos` must be walkable ground of a zone), `Craft(item, qty)` crafted while active, `Patrol(points: [(x, y), ...], radius: 2)` every point visited in any order (2 to 8 points, each walkable). The quest pointer leads to the next one: the NPC, the monsters, the place.
- Rewards: `Item`, `Coins`, `Technique` (taught at level 1), `Xp(n)` (experience, with the level-ups it brings, as a kill's).
- Quests start and complete through dialogue effects. The client shows the quest log, NPC markers and a direction to the next goal on the tracker and minimap.
- Texts: `quest.<id>.name`, `quest.<id>.desc`.

### World quests

`offer: World(...)` hands a quest to the world instead of to whoever stands in front of its NPC ([world quests](../world-quests.md), [D114](../decisions.md)):

```ron
(
    objectives: [Kill(monster: "wolf", qty: 3)],
    rewards: [Coins(120)],
    offer: World(signal: "wolves_unchallenged", town: "meadow_town", max_takers: 5, expires_secs: 3600, withdraw_after: 2),
)
```

- It is on offer while the [signal](world.md#signals) is on and the town's treasury can hold back `Coins × max_takers` (the escrow). It is withdrawn when the signal stays calm for `withdraw_after` windows, after `expires_secs`, or when `max_takers` players took it; what no taker earned goes back to the treasury.
- The dialogue decides where it is offered: `when: Offered("wolf_trail_bounty")` on the option that holds `StartQuest`. `StartQuest` of a world quest that is not on offer is refused, and its marker does not show.
- Whoever took it keeps it when it is withdrawn and is still paid. The coins are the town's, not new: a world quest adds nothing to the economy's sources.
- Needs `repeatable: false`; `Coins × max_takers` must fit under the town's `ceiling`.

## Emotes

`emotes/<id>.ron`: `(cooldown_ticks: 40, icon: "emote_wave")`. Players use `/emote <id>`; the icon shows in a bubble over the character.

## Moderation reasons

`moderation/reasons.ron` lists the reason keys a moderator picks when muting, suspending or banning: `["moderation.reason.cheating", ...]`, each with text in every language.
