# Social

What players do together beyond one screen: chat channels, friends, group loot, letters, the market, guilds, fame, bounties, mentoring and marriage. Everything is done from windows with the mouse; no chat command is needed. The designer sets the rules in the editor (**Game rules > Social rules**, `content/social/rules.ron`); the players' own state lives in the server's database.

## Built

| Part | What players get | Where |
|---|---|---|
| Chat channels | **Near**, **Group**, **World**, **Trade** and **Guild**, picked with the button beside the chat field; World and Trade have a level and a pace | gateway |
| Friends | a list (window **O**) with who is online, whisper and remove; a line when a friend comes or goes | gateway, `friends` |
| Group loot | the leader picks **free for all**, **in turns** or **leader** in the group panel; a kill counts for the quests of every member near it | zone |
| Mail | letters (window **N**) with copper and up to `max_attachments` items, paid postage; **Take all** puts them in the backpack | custody, `mail` |
| Market | one market for the server (window **H**): browse and search, sell from the backpack, take back; the seller is paid by letter less the fee | custody, `market` |
| Guilds | found (cost and level), invite, ranks leader/officer/member, promote, remove, hand the lead over, leave; a guild channel | gateway, `guilds` |
| Fame | a number on the status window: titles, quests done and counters, by the rules | worked out from the sheet |
| Bounties | copper on a character's head; whoever defeats them in PvP ground takes it by letter; the server hears of it | custody, `bounties` |
| Mentoring | a veteran takes a newcomer; the mentor is paid by letter for each level the apprentice gains, until graduation | `mentors` |
| Marriage | propose, accept, divorce; the proposer pays; the server hears of the wedding | custody, `spouses` |

The player menu (right click on a player) also offers **Add friend**, **Invite to guild**, **Be their mentor** and **Propose** when they apply.

## How coins and items move

Anything that moves coins or items is a **custody deposit with a tag** ([D14](decisions.md), [D75](decisions.md)): nothing is ever copied, and a refusal gives everything back.

```mermaid
sequenceDiagram
    participant C as Client
    participant G as Gateway
    participant Z as Zone
    participant DB as Database
    C->>G: Social(SendMail / MarketList / MarketBuy / FoundGuild / PlaceBounty)
    G->>Z: EscrowDeposit(items, coins, fee, tag)
    Z->>Z: take them out of the sheet
    Z->>G: EscrowOut(sheet, parcel, tag)
    G->>DB: commit_post: sheet + post in one transaction
    DB-->>G: ok / refused
    G->>Z: EscrowDone(ok)
    Note over Z: refused: parcel and fee back to the backpack
    G->>C: Social / System line / letter for the other side
```

- A **letter**'s parcel is held in custody (`held`) until its recipient clicks **Take all**; no room in the backpack puts it back into a letter.
- A **listing** is a held parcel; buying moves it into a letter for the buyer and the price (less the fee) into a letter for the seller, in one transaction. Two buyers cannot both win: the second finds it gone.
- **Fees** (postage, listing cost, guild founding, wedding, the market's and the bounty's share) are coin sinks; mentors' pay is a coin source. Both show in the economy telemetry (`social`, `market_fee`, `mentor`).

## Rules

`content/social/rules.ron`; every field has a default, so a game may leave the file out.

```ron
(
    chat: (global: true, global_level: 3, global_cooldown_secs: 10, trade: true, trade_level: 3, trade_cooldown_secs: 20, link_level: 5, repeat_window_secs: 30),
    friends: (max: 50, online_notice: true),
    groups: (loot: FreeForAll, share_kills: true),   // FreeForAll | RoundRobin | Leader
    mail: (on: true, postage: 10, per_attachment: 5, max_attachments: 6, min_level: 3),
    market: (on: true, listing_cost: 10, fee_permille: 50, listing_hours: 48, max_listings: 20, min_level: 5),
    guilds: (on: true, found_cost: 10000, found_level: 10, max_members: 50),
    fame: (per_title: 10, per_quest: 5, counters: [(family: "kills", per: 100, points: 1)]),
    bounties: (on: true, min: 100, fee_permille: 100),
    mentoring: (on: true, mentor_level: 20, level_gap: 10, graduate_level: 15, reward_per_level: 50),
    marriage: (on: true, min_level: 5, cost: 1000, tell_server: true),
)
```

On World and Trade, a line the same as the player's last one within `repeat_window_secs` is refused (`error.repeated_chat`, 0 turns it off), and a web link needs `link_level` (`error.link_in_chat`). Both are checked after the level and the pace.

Checked on load: `friends.max` 1 to 200, `max_attachments` up to 12, fees up to 1000, a market with hours and listings, guilds of at least 2, fame counters declared in `counters.ron`. A part with `on: false` disappears from the windows and the server refuses it (`error.social_off`). `min_level` (mail, market; 0 by default) is the level to send letters and to list or buy; below it the server answers `error.level_too_low` and the button stays hidden (Mail also shows with the first letter: reading is always open).

## Where the code is

| Layer | File |
|---|---|
| Rules | `shared/defs/src/social.rs` |
| Database | `server/persistence/src/social.rs` (tables `friends`, `mail`, `market`, `guilds`, `guild_members`, `bounties`, `mentors`, `spouses`) |
| Gateway | `server/server/src/gateway/social.rs`; chat channels in `gateway/chat.rs` |
| Zone | group loot and shared kills in `server/sim/src/social.rs` and `fight.rs`; deposits with a fee in `escrow.rs` |
| Protocol | `shared/protocol/src/social.rs` (protocol 33) |
| Client | windows in `client/client-ui/src/hud/community.rs`; models in `client/client/src/social.rs` |

Tested end to end in `server/server/tests/social_flow.rs` (two clients: friends, world channel, a letter, a sale, a guild and its channel).

## Next

- Guilds beyond the first step: bank, permissions per rank, tag over names, wars and alliances ([guilds](guilds.md)).
- A shared vault for spouses; titles for mentors whose apprentices graduate.
- Regional markets, buy orders and an auction; a market NPC some games may require.
- Letters that expire and go back to their sender.
- Guild names are unique ignoring case only; look-alike letters (I and l, Cyrillic) are not folded yet.
- Live moderation of guilds and the market in the editor (see [guilds](guilds.md)).
- Own icons for the Social, Mail and Market buttons (they use the generic one); new art goes through `testes-arte/` first.
