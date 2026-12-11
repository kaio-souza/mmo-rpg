# Genre references

Stories about game worlds (Korean web novels and manhwa, Japanese light novels) that people ask the kit to make. For each one: what defines its game and what the engine still lacks. Who competes for the same players and creators: [competitors](competitors.md). Works checked for this page on 2026-12-11 are dated where a source is named. They are **references for mechanics only**: an example inspired by one has its own world, names and characters, and copies nothing (see [contributing](contributing.md)).

Distance: 🟢 close (mostly content), 🟡 one or two large mechanics, 🔴 far (several roadmap items), ⚫ does not fit.

## Close

| Work | What defines it | Missing |
|---|---|---|
| The Gamer | attributes and skills grow by use, titles, a "system window"; not an MMO, but works as one where every player is a gamer | nothing missing: proficiencies by use, techniques unlocked by proficiency and titles exist; the status window and the System window exist in the client, and the blue look is the `isekai` theme; the instant dungeon is an instance (`examples/everyday-system/`) |
| Hardcore Leveling Warrior | ranked MMO, death costs a level, classes and titles | content only now (rankings and announcements exist) |
| Tomb Raider King | unique relics with powers, each with one owner | content only now (relics exist once) |
| Taming Master | a tamer, pets that grow and evolve | taming is a class ability (D94) and companions exist; missing: growth and evolution ([companions](mounts-and-companions.md)) |
| Bofuri | extreme builds the game rewards, skills earned by deeds | content only now (titles teach techniques; statuses exist) |
| The Player That Can't Level Up | growth by items and skill, not levels | content only now (dungeons exist) |

## Medium

| Work | Missing |
|---|---|
| Shangri-La Frontier | quests unique per server; bosses with phases and server firsts exist. Season 2 streams on Netflix from June 2026 and Season 3 premieres in January 2027 ([Anime News Network](https://www.animenewsnetwork.com/news/2026-09-16/shangri-la-frontier-season-3-announces-january-10-debut-half-year-run/.241849)) |
| Legendary Moonlight Sculptor | objects players place that buff an area (player homes place furniture, with no buffs yet), ranked quests, kingdoms |
| Sword Art Online | raid bosses, optional permanent death; houses exist in their first steps ([player homes](player-homes.md)) |
| Second Life Ranker, Tower of God | floors as [instances](dungeons-and-raids.md) exist; trials per floor (stages) are next |
| Omniscient Reader | server goals exist (`/goals`); missing: timed scenarios with rewards and penalties (W2, W4) |

## Far

| Work | Missing |
|---|---|
| Overgeared | recipes designed by players, [crafting with skill](crafting-minigames.md), a guild bank and kingdoms (guilds exist, first step: [social](social.md)) |
| Log Horizon | [living NPCs](living-npcs.md), [town politics](towns-and-politics.md), large raids |
| Ark | quests with several outcomes that change the world, territory |
| Solo Leveling | gates that open in the world (dungeons as instances exist), a shadow army raised from the fallen ([planned](necromancy.md) on top of companions) |

## What repeats

```mermaid
flowchart LR
  A[Global announcements and server firsts] --> R[Shangri-La, Leveling Warrior, Tomb Raider King, Overgeared]
  U[Hidden class or item unique per server] --> R2[Tomb Raider King, Overgeared, Moonlight Sculptor, Taming Master]
  S[Status effects, areas, boss phases] --> R3[Shangri-La, Bofuri, Sword Art Online]
  C[Companions W10, taming as a class] --> R4[Taming Master, Solo Leveling]
  D[Instances W9] --> R5[Towers, Sword Art Online, Solo Leveling]
```

These five are the engine work that opens the most references at once. Announcements, unique titles, classes and items, statuses, boss phases, dungeon instances and taming with companions are done; growth for companions (W10) and the shadow army ([necromancy](necromancy.md)) come next ([roadmap](roadmap.md#genre-mechanics)).

## The first example

`examples/everyday-system/` is a small game in the style of The Gamer, made only of content: skills by use, titles for deeds, a unique title, an instant dungeon and rankings.
