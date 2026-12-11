# Competitors

Who competes with the kit for **creators** (other tools for making MMOs), and with games made with it for **players**. Facts marked ⚠ were not verified; sources at the end (the kit's column checked 2026-12-11 against the code: touch, player homes, the town of objects, damage types, lore, premium currency and the social systems; external facts checked 2026-12-11 where a source is named, the rest still ⚠). Related: [genre references](genre-references.md), [roadmap](roadmap.md).

## Tools (the creator's choice)

| | **This kit** | **Intersect Engine** | **RPG Maker MZ + MMO plugin** | **uMMORPG (Unity)** | **Server emulators** (Canary, ModernUO, rAthena) |
|---|---|---|---|---|---|
| For | Designers who do not program, 2D isometric MMOs | 2D MMOs without programming | RPG Maker users | Unity programmers | A server for an existing game |
| Language | Rust | C# (MonoGame) | JavaScript | C# (Unity) | C++ / C# |
| Licence | MIT, everything | Editor and server GPLv3, client MIT; games may be sold ⚠ | RPG Maker paid; MMO plugins 25 to 45 USD, a free one in development | 80 USD per edition (Remastered and Definitive); add-ons 15 to 180 USD, some deprecated | Open, but client and art belong to another company |
| View | **Isometric** | Top-down tiles ⚠ | Top-down | 2D or 3D | The original game's |
| No-code editor | Forms from the content types, checks as you type, maps, dialogue graphs, themes, sounds | Mature, with events | RPG Maker's; online is an add-on | Unity's, with code | Files and scripts |
| Browser | Yes (WebAssembly) | No ⚠ | Yes | Unity web build | No |
| Server | Authoritative and **deterministic** with replays; zones over processes, seamless world | Single server ⚠ | Depends on the plugin; several in development | Single server (reviews) | Mature, one process |
| Item duplication | Items with identity, never cloned; atomic saves | ⚠ | Weak | ⚠ | Varies |
| Languages | 10, keyed texts, plural rules | ⚠ | Plugins | Your own | Varies |
| Ready mechanics | Skills by use, classes (rare ones opened by a title), titles with bonuses and a last stand, rarity and appraisal, signed crafting, five quest objectives, adventurer rank, groups with loot rules, trade, instances and dungeons, boss phases, rankings, unique items, **taming as a class ability and companions**, bestiary, hidden karma, **server goals**, damage types with resistances, **lore pages and a journal**, gifts at creation, rest, barbers, moderation, **chat channels and friends, mail, one server market, guilds, fame, PvP bounties, mentoring, marriage, player homes** (deed, plots, crops, furniture, visits), **a premium currency as data** (all rules in the editor) | Combat, event quests, crafting, groups, guilds ⚠ | RPG Maker's turn-based combat | Many systems, some as paid add-ons | The original game's, complete |
| World rules | Day, night and weather (per zone, the same for everyone) open dialogues and bring or take monsters, all set in the editor; towns built from objects of several tiles with lit windows at night, blends between terrains |  Day and night ⚠ | Day and night by plugins | Your own code | The original game's |
| Scripting | None, on purpose: closed blocks ([D5](decisions.md)) | Visual events | JavaScript | C# | Lua, C#… |
| Mobile | Browser; touch built: tap to move, a floating stick, on-screen keys and the phone keyboard ([touch](touch.md)) | ⚠ | Web | Unity builds | Original client |
| Maturity | New: no showcase game, no community | Years, forum, published games | Huge community | One developer, many buyers | Decades |

**Where the kit wins:** a server that does not lose or duplicate items and replays any bug; real isometric view; an editor that cannot break the game; genre mechanics built in (unique classes and relics, server firsts, taming, karma, server goals, damage types), social play built in (mail that cannot duplicate items, a market that pays by letter, guilds, bounties, mentoring, player homes), towns built from objects in the editor, each tuned by data instead of code; MIT and the browser with touch.

**Where it loses:** community and maturity; no scripting (a missing mechanic waits for the engine); no showcase game or full default art pack (the new windows still use placeholder icons, and the example's town is not a showcase); no guild bank, guild wars, regional markets or auction; homes have no co-owners, helping, farming or breeding yet; no shop or subscription; changing the engine needs Rust.

**To compete with Intersect, the direct rival:** prebuilt binaries and the web client in releases (roadmap 3 and 11), a showcase game playable from a link, a larger default art pack, and more condition/effect hooks to cover what events give, without scripts.

## Monetization

Decided ([D102](decisions.md)): a premium currency as data, credited by an admin, never real money in the kit. The kit has the currency as data (D102) and no shop or subscription yet. Competing platforms (not verified, from the team's knowledge): uMMORPG ships an item mall with a paid currency and coupons; Canary and rAthena ship the cash shops of the games they emulate, which private servers fund through donations; Intersect and the RPG Maker plugins have none built in ⚠. None of them handles real payments: the owner credits the currency after taking payment on their own site. Most games in the table below are free with a subscription or a shop.

## Games (the player's choice)

| Game | Why it competes | What it has that a kit game lacks |
|---|---|---|
| Old School RuneScape | The reference for long skill progression | Content, community, mobile. 2026 roadmap with a raid due in 2027 |
| RPG MO (mo.ee) | Browser MMO of skills in tiles | Years of content, many gathering skills, player market ⚠ |
| Tibia and private servers | 2D tiles, dangerous world, deaths that cost | Decades of content (30 years on 7 Jan 2027); 2026 summer update with the hardest bosses and a practice mode |
| Ultima Online free shards | Isometric sandbox with skills by use | Houses, player economy, PvP culture. Official New Legacy server: season 2 from 15 Oct 2026 |
| Haven & Hearth | Near-isometric sandbox: build, farm, survive | Building and farming, a world players change ⚠ (no 2026 news found) |
| Albion Online | Modern isometric sandbox on PC and mobile | Studio production, regional markets, territory; 2026 roadmap and the Radiant Wilds visual update |
| Margonem | Big 2D browser MMO in Poland | Years of content, regional base ⚠ (not verified) |
| Rucoy Online and similar | Pocket 2D MMOs | Made for touch screens; one developer, free with purchases ⚠ |
| Brighter Shores | New skills-and-quests game by RuneScape's creator | His name, fresh content ⚠ (no 2026 news found) |
| Ragnarok Online private servers | 2D/2.5D class nostalgia | Known classes, community ⚠ |
| Dofus / Wakfu | Isometric 2D with strong art | Turn-based tactics: another audience. Bellaphones class launched across the games in Nov and Dec 2026 |

None combines an open modern engine, a server that never duplicates items, a seamless world, browser play, many languages and a no-code editor. What every one of them has and a kit game lacks is **content and community**.

## What would win players over

For players of sandbox and skilling MMOs (UO, mo.ee), in order: a guild bank and guild permissions (guilds exist, first step), regional markets and buy orders (the server market exists), farming and more gathering nodes, touch controls, and above all one large game made with the kit. Pets are no longer missing: taming and companions exist, and an army raised from the fallen is [planned](necromancy.md); what pet players still miss is pets that grow. A UO-style spiritual successor (own world and names) fits the kit best: isometric view, skills by use, signed crafting; [player homes](player-homes.md) exist in their first steps (deed, plots, furniture, visits), and it still needs co-owners, a total skill cap, reputation and player vendors.

## Sources

- Intersect: [licence](https://github.com/AscensionGameDev/Intersect-Engine/blob/main/LICENSE.md), [Engines Database](https://enginesdatabase.com/engine/intersect), [ModDB](https://www.moddb.com/engines/intersect-engine/articles)
- uMMORPG: [Definitive Edition](https://assetstore.unity.com/packages/templates/systems/ummorpg-definitive-edition-mmorpg-engine-399784), [reviews](https://assetstore.unity.com/packages/templates/systems/ummorpg-51212/reviews), [2D Remastered](https://assetstore.unity.com/packages/tools/network/ummorpg-2d-remastered-mmorpg-engine-102632)
- RPG Maker MZ: [MMORPG Maker](https://rmalizia44.itch.io/mmorpg-maker), [Falcon MMO MZ](https://decinbr.itch.io/falcon-mmo-mz), [MMORPGMaker MZ](https://github.com/AugustoMegener/MMORPGMaker-MZ), [Online Multiplayer](https://qkingsoftware.itch.io/rpgmakermp)
- uMMORPG prices and add-ons, checked 2026-12-11 on the Asset Store listings ([2D Remastered](https://assetstore.unity.com/packages/tools/network/ummorpg-2d-remastered-mmorpg-engine-102632), [Definitive Edition](https://assetstore.unity.com/packages/templates/systems/ummorpg-definitive-edition-mmorpg-engine-399784), [all add-ons](https://assetstore.unity.com/packages/tools/integration/all-addons-for-ummorpg-remastered-197576)); the listing's date is not shown.
- Albion Online: [2026 roadmap](https://www.droidgamers.com/news/albion-online-2026-roadmap/) and the Radiant Wilds visual update ([press release](https://www.gamespress.com/Albion-Online-launches-the-Radiant-Wilds-update-with-major-visual-over)); dates on these pages are not all clear.
- Intersect: no 2026 licence change found; the search results were about an unrelated oil-and-gas product, so the licence and price rows stay ⚠.
- Brighter Shores, Haven & Hearth: no 2026 news found; check their official sites before relying on any row.
- RPG Maker MZ plugins, checked 2026-12-11 on the listings: [MMORPG Maker](https://rmalizia44.itch.io/mmorpg-maker) ($30+), [Falcon MMO-MZ](https://decinbr.itch.io/falcon-mmo-mz) ($45+), [ED5 MMO Plugin](https://itch.io/c/7631521/ed5) ($24.99), [RPG Maker MZ Online Multiplayer](https://qkingsoftware.itch.io/rpgmakermp) (free, in development), [MMORPGMaker MZ](https://github.com/AugustoMegener/MMORPGMaker-MZ) (needs RPG Maker MV and MZ licences). No 2026 release notes found.
- Old School RuneScape: [2026 wiki](https://oldschool.runescape.wiki/w/2026) and the [Jagex summer 2026 recap](https://www.gamedeveloper.com/press-release/old-school-runescape-summer-2026-campfire-recap-a-blood-moon-rises-over-gielinor-this-june); a raid and new areas are listed for 2027 at RuneFest 2026.
- Tibia: [winter update, 30 Nov 2026](https://massivelyop.com/2026/11/30/tibia-unleashes-a-winter-update-with-new-and-improved-features-and-a-countdown-to-its-30th-anniversary/) and the [summer update, July 2026](https://massivelyop.com/2026/07/13/tibias-summer-update-ramps-up-endgame-difficulty-and-adds-a-new-practice-mode/).
- Ultima Online: [season 2 of New Legacy](https://massivelyop.com/2026/09/05/ultima-online-new-legacy-announces-october-15-release-date-for-season-2/) and the [29th anniversary](https://massivelyop.com/2026/09/25/ultima-online-marks-29-years-of-operation-with-a-livestream-and-new-legacy-season-2-details/).
- Dofus and Wakfu: the Bellaphones class, per [gamewave.fr](https://gamewave.fr/dofus/wakfu-dofus-touch-et-dofus-les-bellaphones-de-la-serie-welsh-shedar-deviennent-jouables-des-cette-semaine/) (French press; release dates across the games vary between sources).
- Not confirmed in 2026: Margonem, Rucoy Online, Brighter Shores, Haven & Hearth, Ragnarok private servers, RPG MO. These rows stay ⚠ until their official sites are checked.
