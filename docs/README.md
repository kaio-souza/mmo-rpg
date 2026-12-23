# Documentation

This is a **kit for building 2D isometric MMOs**: a server, a client, an editor and tools. A game made with the kit is a folder of data (`content/` and `assets/`); nobody writes code to make one.

Start here, then read only the page you need.

| Page | What it answers |
|---|---|
| [Overview](overview.md) | What the kit is, who it is for, its principles, and what it is not |
| [Getting started](getting-started.md) | Make a game from the template, run it, edit it |
| [Concepts](concepts.md) | Game folder, content as data, the isometric world, ticks, zones, regions |
| [Content](content/README.md) | Every content file type, with its fields and an example to copy |
| [Characters](content/characters.md) | Classes, proficiencies, techniques, titles, statuses, formulas, gifts at creation |
| [World](content/world.md) | Zones, maps, spawns, regions, portals, instances and dungeons |
| [Items and economy](content/items-and-economy.md) | Items, loot, shops, recipes, nodes and the economy numbers |
| [NPCs and quests](content/npcs-and-quests.md) | NPCs, dialogues, quests, emotes and moderation reasons |
| [Premium currency](content/premium.md) | An optional premium currency, off by default, credited by an admin |
| [Texts](content/text.md) | Every text in `text/`: keys, languages and the editor's Texts screen |
| [Editor on a published game](editor-live.md) | VPN, login and roles, draft and publish, history, test world |
| [Content format](content/format.md) | `format.ron` and `mmo upgrade`: a game keeps working when the kit is updated |
| [Homes and crops](content/homes.md) | Built: a home entered with a deed, plots and crops that grow by world days |
| [Lore](content/lore.md) | Written pieces of the world in pages, read from dialogues, signs and books; the journal |
| [Assets](assets.md) | Images, animation strips, tiles, icons, themes, fonts, sounds |
| [Objects](content/objects.md) | Make a house, a gate or a well in the editor: the builder, your own pictures, the cells |
| [Scenery](scenery.md) | Variants, multi-tile objects (buildings, wells, stalls), blends between terrains, roofs, how to build a town |
| [Client](client.md) | Screens, controls, chat commands, what the client keeps |
| [Browser client](web.md) | Build the client for the browser, serve it, and the server's WebSocket port |
| [Touch and phones](touch.md) | Built: gestures, the thumb stick, touch sizes, on-screen keys, the phone keyboard, one window at a time |
| [Character parts](character-parts.md) | Built: a look built from parts and palettes, and the editor's Character screen |
| [Mechanics](mechanics.md) | What the engine does today, and the mechanics a game could add later |
| [Game feel](game-feel.md) | Built: camera shake, hit flash, gliding health bars, damage numbers, particle effects as data |
| [Damage types](damage-types.md) | Built: blow types named by content, resistances and weaknesses on monsters, equipment and titles |
| [World quests](world-quests.md) | Quests the world switches on and off: signals, escrow from a town, withdrawal (first step built; events, conditions and the live board planned) |
| [Towns and politics](towns-and-politics.md) | Planned: town treasury, taxes, guards, legitimacy, laws, factions, councils |
| [Crafting with skill](crafting-minigames.md) | Planned: optional crafting minigames judged by the server, masterworks |
| [Server projects](server-projects.md) | Planned: collective works; delivered items live on in armouries, buildings and the chronicle |
| [Living NPCs](living-npcs.md) | Sketch: NPC memory, ambitions and roles |
| [Raising the dead](necromancy.md) | Planned: necromancy and a shadow army, raised from corpses on top of companions |
| [Mounts and companions](mounts-and-companions.md) | Built: taming and tamed companions. Planned: growth, mounts, mercenaries, workers |
| [Dungeons and raids](dungeons-and-raids.md) | Built: instances, dungeons with lockouts and fastest clears, boss phases, stages, the dungeon window, the group finder, raids and roles. Planned: raid frames, Master loot |
| [Player homes](player-homes.md) | Planned: homes as persistent instances, farming, breeding, carpentry, visits |
| [Social](social.md) | Built: chat channels, friends, group loot, mail, the market, guilds (first step), fame, bounties, mentoring, marriage |
| [Guilds](guilds.md) | Built: founding, ranks, invites, a channel. Planned: bank, hall, guild wars, alliances |
| [Kingdoms and nations](kingdoms-and-nations.md) | Planned: towns held by guilds, sieges, kingdoms, vassals, diplomacy |
| [Genre references](genre-references.md) | Stories about game worlds, and what the engine lacks to make an example of each |
| [Competitors](competitors.md) | Other MMO-making tools and the games a kit game competes with |
| [Creator tools](creator-tools.md) | Ideas: sprites baked from voxel and 3D, sound generator, one-click translation, wizards and helpers |
| [Translation](translation.md) | How texts are translated: rules, glossary, tone per language |
| [Tools](tools.md) | Editor, `validate`, `admin`, `bots`, `replay`, `pack` |
| [Architecture](architecture.md) | Crates, who may depend on whom, and where new code goes |
| [Runtime](runtime.md) | Server modes, the zone tick, overload, interest, seams, saving |
| [Security](security.md) | Threats and answers, accounts, TLS, moderation |
| [Performance](performance.md) | Targets, measured benchmarks, how to measure |
| [Operations](operations.md) | Release, deploy, backup, updates |
| [Contributing](contributing.md) | Rules for code, content and translations; `./ci.sh` |
| [Decisions](decisions.md) | The decisions in force and why |
| [Roadmap](roadmap.md) | What is next and what is still open |
| [Glossary](glossary.md) | Short definitions |

## Repository layout

```text
server/  client/  shared/  tools/   the kit (Rust crates)
templates/new-game/                  the game you copy to start
examples/everyday-system/            an example game in the style of The Gamer (not part of the kit)
docs/                                this documentation
ops/                                 systemd units and scripts for a public server
arch.ron                             allowed crate dependencies, checked by `validate arch`
```

Paths such as `content/items/` in these pages are relative to a **game folder**: in the template, `templates/new-game/content/items/`.
