# Roadmap

## Where it stands

The engine runs two games: the example (Everyday System: zones, combat, titles, a dungeon, rankings, ten languages) and the template, which is small and playable. The work now is making it easy for others to build their own.

## Next

| # | Deliverable | Done when |
|---|---|---|
| 1 | ✅ **Done: `mmo` command**: `mmo new <folder>`, `mmo edit`, `mmo play` (server and client together), `mmo check`, `mmo publish` | a new game is one command away and runs with one more |
| 2 | ✅ **Done: one client for any game**: interface texts and game title loaded from the game's `assets/` at runtime | no rebuild per game; `MMO_GAME_DIR` gone |
| 3 | ✅ **Done: prebuilt kit** for Linux and Windows in releases (`.github/workflows/release.yml`): every program, `web/`, the template, the example and `ops/` in one folder, with SHA-256 sums and a smoke test (`mmo new`, `check`, `publish`) ([D110](decisions.md)) | users need no Rust |
| 4 | ✅ **Done: generic release workflow**: `mmo publish` packages any game folder (checks it, then copies `content/`, `assets/`, the server, the client and, unless `--no-web`, the browser client); the editor's Package button runs it ([tools](tools.md), [D109](decisions.md), [D110](decisions.md)) | publishing a game is one command |
| 5 | ✅ **Done: content format version** and a migration path between kit versions: `content/format.ron`, `mmo upgrade` ([format](content/format.md), [D89](decisions.md)) | updating the kit never silently breaks a game |
| 6 | ✅ **Done: editor buttons** for "New game" and "Play" (they run `mmo`; [tools](tools.md#editor)) | a designer never opens a terminal |
| 7 | ✅ **Done: kit defaults as one package** (`shared/kit/`: themes, fonts, interface icons, interface texts; [D111](decisions.md)) that the template and the example share, the game's file always winning. *Next: the CC0 interface sounds ([D49](decisions.md))* | defaults live in one place |
| 8 | **Full world measured**: sim only (`world_bench`) and, since 2026-12-19, through the gateway with 2000 `combat` bots over the seven zones ([performance](performance.md#full-world-through-the-gateway-2026-12-19)): no drop; after profiling and cutting the combat tick (about 2× in the sim), zone means 4–19 ms, over 10 ms only in the two most crowded zones, and worst ticks to 110 ms on a 4-core laptop. *N1 and N2 measured: they save almost nothing ([D132](decisions.md)). Far moves merged at N2 (−9% moves); line of sight per pair tried and dropped, slower ([D133](decisions.md)). Worst ticks found: zones waiting on each other in the shared pool, fixed with short parallel pieces; balanced, means 2–4 ms and worst 26 ms ([D134](decisions.md)). Next: a run on the reference laptop with bots on another machine* | the targets in [performance](performance.md) are met and measured |
| 9 | ✅ **Done: `pack`**: grid checks, the CJK font cut to the characters in use, `assets.pak` read by the desktop client; `mmo publish` runs it ([tools](tools.md#pack), [D128](decisions.md)). *No palette check ([D131](decisions.md)); common CJK characters kept for chat ([D130](decisions.md))* | releases ship one checked file |
| 10 | ✅ **Done: layered characters** ([character parts](character-parts.md), [D87](decisions.md)): a look built from parts and palettes, sheets and protocol by part, the editor's Character screen. *Tintable top and legs in the template (`cloth` palette), with a vest, a short top, shorts and boots. Armour drawn on a look part ([D123](decisions.md)), with head and feet slots, tinted armour and the off hand on a part ([D124](decisions.md)); the template has a jerkin, a cap, boots and a robe. Next: art drawn by hand or generated rather than made from other layers, pieces that hide a part* | a character's look is combinations, not one sprite each |
| 11 | ✅ **Done: browser client in releases**: `mmo publish` writes `web/` (page, `.wasm`, `game.bundle`) beside the desktop package, and `mmo play --web` plays it locally ([web](web.md)). The prebuilt kit carries `web/` | a game is playable from a link |
| 12 | ✅ **Done: touch and phones** ([touch](touch.md), [D88](decisions.md)): gestures, the floating stick, touch sizes in the theme, on-screen keys, the phone's keyboard in the browser, one window at a time, interface size. *Next: windows that fill a phone's screen, minimap and log for small screens* | the template is playable on a phone in the browser |
### The editor on a published game

A designer who does not program manages the live game from the editor: content (quests, items, NPCs, maps), moderation, economy, maintenance. No terminal, no SSH, no files.

| # | Deliverable | Done when |
|---|---|---|
| E1 | ✅ **Done ([editor live](editor-live.md)): editor on the server's private network only**: it listens on the VPN address (WireGuard), never on the public IP; the firewall keeps only the game port open to the internet. `ops/install.sh` sets up the VPN and the editor service, and `admin vpn-add <name>` makes a config file (or QR code) for a team member's WireGuard app ([private network](operations.md#private-network-planned)) | the designer installs one app once, then opens a link |
| E2 | ✅ **Done: login with the game's accounts and roles** (a second layer behind the VPN): `admin` (everything), `designer` (content), `moderator` (moderation and reports); the same brute-force defence as the game; every action in `admin_log` | each person sees only their screens |
| E3 | ✅ **Done: draft and publish**: edits go to a draft that is checked as you type; **Publish** applies it to the running game in seconds (hot reload); a plain-language list of what changes | changing a quest never needs a restart or a file |
| E4 | ✅ **Done: history and restore**: every publish is a version with who, when and what; **Restore** puts an older one back | a mistake is undone with one click |
| E5 | ✅ **Done: plain-language guards** (removal refused; retiring content is next): content in use cannot be deleted (it is retired instead); a map that grows asks to **schedule a restart** (maintenance with countdown) | the designer never breaks the live game |
| E6 | ✅ **Done: live art and sound** ([assets](assets.md#live-art-and-sound), [D112](decisions.md)): images and sounds uploaded in the editor reach players' clients without a new client release. *Next: a draft for art, so a batch of art goes live together with the content that uses it* | a new monster sprite shows up for everyone |
| E7 | ✅ **Done: test before publishing**: a test world (same content draft, separate database) the designer can enter from the editor | big changes are tried before players see them |

After these, mechanics from the [possible list](mechanics.md#possible-mechanics-not-in-the-engine) enter one at a time, each as a generic engine type plus its editor form.

### A living world

Quests and money that answer the state of the world, all edited in the editor ([world quests](world-quests.md), [towns and politics](towns-and-politics.md)).

| # | Deliverable | Done when |
|---|---|---|
| W1 | ✅ **Done: towns, treasury and taxes** in the gateway, with coin telemetry per flow ([D113](decisions.md), [content](content/items-and-economy.md#towns)): `towns/<id>.ron`, shop and trade taxes, ceiling that destroys the excess, the Economy screen and `admin report economy`. *Next: a teleport fee, regions named inside a zone* | taxes reach a treasury the designer sees live |
| W2 | ✅ **Done: signals and world quests** ([D114](decisions.md), [content](content/npcs-and-quests.md#world-quests)): `signals/<id>.ron`, `offer: World(...)` with escrow from a town, withdrawal and refund, the `Patrol` objective, the `Offered` condition, `admin report economy` and the Economy screen list the escrows. *Next: regions inside a zone for signals, the other conditions for an offer, a world board in the editor* | the wolf quest appears when wolves crowd the trail and leaves when they are gone |
| W3 | ✅ **Done: guards and legitimacy with tax evasion** ([D115](decisions.md), [content](content/items-and-economy.md#towns)): wages, legitimacy, evasion bands, `TownStat` signals and a world quest that lifts legitimacy. guard NPCs that follow the pay, donations and a dialogue that tells how the people feel. *Next: tribute and fines* | an empty treasury pulls the town into the spiral and players can pull it out |
| W4 | ✅ **Done: laws, factions and events** ([D116](decisions.md), [D117](decisions.md), [content](content/items-and-economy.md#laws-and-events)): laws (tax rates, item bans, no PvP) and timed events switched live from the editor; factions as a standing per character, moved and read by dialogues. *Next: price bands by standing, spawn boosts, events by schedule or signal, curfew and the other laws* | a designer turns a law or an event on live |
| W5 | **Policy table (P2) and council (P3) done** ([D118](decisions.md), [D119](decisions.md), [content](content/items-and-economy.md#policy-table)): towns react on their own, and players put motions on laws to a vote within the designer's list, from the town window ([D120](decisions.md)) or a dialogue. **Between towns (P4):** citizenship done ([D121](decisions.md)): a home town joined from the town window, non-citizens pay more; relations between towns (P4b, [D122](decisions.md)) done in a first step: `Allied`, `Tariff` and `Embargo` per pair, in the town file or by a law a vote can switch. *Next: votes weighted by standing, a term and a leader, motions that change a tax by a step* | towns react on their own, then players govern within limits |
| W6 | **Crafting minigames** and masterworks ([crafting](crafting-minigames.md)) | a skilled player makes better pieces than a click, and the server proves it |
| W7 | **Server projects**, armouries and the chronicle ([projects](server-projects.md)) | guards wear swords players made, with their names |
| W8 | **Guilds** with ranks, bank and wars ([guilds](guilds.md)) | two guilds can fight a war with a score and a stake |
| W9 | ✅ **Done: instances, dungeons and lockouts** ([dungeons](dungeons-and-raids.md); G5 to G7, [D63](decisions.md), [D64](decisions.md)): a party clears its own copy, clears are kept and ranked as fastest. *Stages, the finder and raids done ([D135](decisions.md), [D136](decisions.md), [D137](decisions.md)). Next: raid frames, other stage kinds* | a party clears its own copy of a dungeon and the record is kept |
| W10 | **Mounts and companions** ([mounts](mounts-and-companions.md)) | a player rides and keeps a named pet that grows |
| W11 | **NPC memory, ambition and roles** ([living NPCs](living-npcs.md)) | an NPC remembers what a player did and chases its own goal |
| W12 | **Claimable towns, sieges, kingdoms** ([kingdoms](kingdoms-and-nations.md)) | a guild takes a town in a siege and rules it within limits |
| W13 | **Player homes** with farming, breeding and carpentry ([homes](player-homes.md)); after G6 and W10. *Done: deed, own copy, plots and crops ([D95](decisions.md)); furniture placed and taken back ([D96](decisions.md)); storage furniture ([D97](decisions.md)); visits with a rule per owner ([D99](decisions.md)). Next: co-owners, helping, breeding* | a player plants, breeds and furnishes a home friends can visit |

### Genre mechanics

The engine work that opens the most [genre references](genre-references.md) at once.

Order by how many references each opens ([genre references](genre-references.md#what-repeats)): G2, G3, G4, then instances.

| # | Deliverable | Done when |
|---|---|---|
| G2 | ✅ **Done: announcements, server firsts, rankings** (`announce` on titles, `rankings/`, `/ranking`, `/firsts`) | the whole server sees "first to earn X" once |
| G3 | ✅ **Done: titles and classes unique per server**, with an heir ([D60](decisions.md)); items in G8 | only one player can hold it |
| G4 | ✅ **Done: statuses, area techniques, boss phases** ([D62](decisions.md)) | a boss changes pattern at half HP |
| G5 | ✅ **Done: instances, step 1: moving between zones without a seam** ([portals](content/world.md#zoneron)) (a portal tile or an NPC sends a player to a tile of another zone: leave, save, enter, client reset) | a portal in one zone takes a player to another and back |
| G6 | ✅ **Done: instances, step 2: zones made at runtime** ([instance](content/world.md#zoneron), [D63](decisions.md)) from a map marked `instance: true`, own seed, closed when empty; death and timeout send players back outside | a party enters its own copy of a crypt |
| G7 | ✅ **Done: instances, step 3: `dungeons/` content and its editor form** (party size, level, time limit, entrance, rewards) ([dungeons](content/world.md#dungeons), [D64](decisions.md)). *Lockouts and fastest-clear rankings are done ([D64](decisions.md)). Stages of kills and the dungeon window (Y) with Leave are done ([D135](decisions.md)), the group finder ([D136](decisions.md)) and raids with personal loot and roles ([D137](decisions.md)). Next for dungeons: raid frames, `Master` loot, matching by role ([dungeons](dungeons-and-raids.md))* | a designer makes a dungeon in the editor and a party clears it |
| G8 | ✅ **Done: items unique per server** ([items](content/items-and-economy.md#items), [D65](decisions.md)) | a relic exists once |
| G9 | ✅ **Done: example in the style of The Gamer** (`examples/everyday-system/`), content only, with an instant dungeon | a player grows every attribute and skill by use and earns titles for it |
| G11 | ✅ **Done: karma** ([D67](decisions.md)): hidden, moved by dialogues, read by dialogue conditions and title triggers | an NPC refuses the cruel and a title greets the kind |
| G12 | ✅ **Done: server goals, first step** ([D68](decisions.md)): `goals/` over a counter, announced by quarters, `/goals`, `GoalDone` in dialogues. *Next: rewards, timers and repeats ([world quests](world-quests.md))* | the whole server hunts 500 wolves together |
| G13 | ✅ **Done: taming and companions, first step** ([D69](decisions.md)): `tame` on monsters with open requirements, companions that follow and fight, window P. *Players name their companions (sheet v12). Next: growth, behaviours, mounts ([companions](mounts-and-companions.md))* | a player weakens a wolf, tames it and hunts beside it |
| G15 | ✅ **Done: damage types** ([damage types](damage-types.md), [D81](decisions.md)): `damage_types/`, a type on techniques, weapons and monsters, resistances on monsters, equipment and titles, tooltips. weaknesses in the bestiary after enough kills, typed statuses shortened by resistance | a fireball burns the slime and barely warms the wisp |
| G14 | **Raising the dead** (decided: [D101](decisions.md)) ([necromancy](necromancy.md)): corpses, `raise` on monsters, a `Raise` technique effect, many companions at once, temporary ones and a saved army called in groups | a player raises a wolf for two minutes, or keeps a boss in an army for good |
| G10 | Then the rest of W10 companions (Taming Master, Solo Leveling), W6 crafting minigames and W8/W12 guilds and kingdoms (Overgeared, Moonlight Sculptor) | each reference named here is playable in the game |

### Social

Players together beyond one screen, all from windows ([social](social.md)).

| # | Deliverable | Done when |
|---|---|---|
| S1 | ✅ **Done: chat channels and friends** (Near, Group, World, Trade, Guild; friends with online notices) | a player talks to the server and sees which friends are online |
| S2 | ✅ **Done: group loot rules and shared kills** ([D77](decisions.md)) | a group takes turns with the loot and every member's quest counts the kill |
| S3 | ✅ **Done: mail** with items and copper ([D75](decisions.md)) | a player sends a sword to an offline friend |
| S4 | ✅ **Done: the market** for the whole server ([D76](decisions.md)). *Next: regional markets, buy orders, an auction* | a player sells ore while offline and is paid by letter |
| S5 | ✅ **Done: guilds, first step** ([D78](decisions.md)). *Next: bank, permissions, tags, wars ([guilds](guilds.md))* | a guild has ranks and its own channel |
| S6 | ✅ **Done: fame, bounties, mentoring, marriage** ([D79](decisions.md), [D80](decisions.md)). *Next: a shared vault for spouses* | a bounty is paid in PvP ground and a mentor is paid per level |

### Scenery

Towns that look like towns ([scenery](scenery.md), [D106](decisions.md), [D107](decisions.md)).

| # | Step | Success looks like |
|---|---|---|
| V1 | ✅ **Done:** Floor variants, ground under standing tiles, scattered decoration | grass is not one repeated square |
| V2 | ✅ **Done:** **Objects of several tiles** with footprint, editor stamp, protocol 44 | a house is one sprite, a well and a stall too |
| V3 | ✅ **Done:** Town art kit, drawn by a script (`testes-arte/town-v1/`) and used in the example; replace any file with better art | houses, wall, gate, well, stalls, lamps, fences |
| V4 | ✅ **Done:** The example's meadow rebuilt as a town | walls, square, shops at their doors, yards |
| V5 | ✅ **Done:** Blends between terrains | dirt meets grass with a soft edge |
| V6 | ✅ **Done:** Roofs that hide when entered | a player walks into a house |
| V7 | ✅ **Done: lit windows at night and chimney smoke** (`smoke` in `sprites.ron`). with an ambient bed per zone and per rectangle inside it, and three beds in the kit ([D127](decisions.md)). *Next: beds by hour or weather* | a town breathes |
| V8 | ✅ **Done: the builder in the editor** ([D108](decisions.md)): a house, wall, gate, tower or prop drawn from options, a clickable grid of cells, a preview over the footprint and a size check in plain words ([objects](content/objects.md)) | a designer makes a house without drawing or code |

### Ideas (not scheduled)

Ideas to make a creator's life easier: sprites baked from voxel and 3D models, a sound generator, one-click translation with review, wizards, balance and map helpers ([creator tools](creator-tools.md)). Each becomes a numbered item when picked.

## Open questions

| Question | Blocks |
|---|---|
| ⚠ Open: whether a town may hold named regions of a zone, not only whole zones (sound already has rectangles, [D127](decisions.md)), and which town a zone shared by two would pay (W1, [towns](towns-and-politics.md)) | W1 follow-up |
| ⚠ Open: whether home furniture moves to the objects layer, and objects a player can toggle (an open gate) ([scenery](scenery.md)) | V2 follow-up |
