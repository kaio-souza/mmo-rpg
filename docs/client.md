# The client

What players get with every game made with the kit.

## Screens

1. **Login:** the game's title large over the account and password, register; the language list in the top right corner (each language in its own name), the client's version in the bottom left. The server field shows only when the player has one to choose (no `--server`, and not exactly one server in `login.ron`). A background image comes from `assets/ui/login_background.png`; music from `sounds.ron` (`screens: { "login": ... }`).
2. **Queue:** when the world is full, position and estimated wait.
3. **Characters:** choose, create (name and appearance from `appearance.ron`, with a preview drawn as the game draws the character), delete (typing the name again; the name becomes free).
4. **Game:** the world with the HUD over it.

`client --dev --name <name>` skips the first three in development. The same client runs in a browser ([web](web.md)).

## Controls

| Default key | Action |
|---|---|
| Click, or `W` `A` `S` `D` | walk; `Space` stops |
| Mouse wheel | zoom (limited to the terrain received) |
| `Tab` / `Esc` | target the nearest monster / clear target, close windows |
| `F` | talk to the nearest NPC |
| `1`–`0` | hotbar: techniques and consumables, arranged by dragging |
| `I` `C` `K` `L` `M` `O` `G` `P` `J` | inventory, sheet, techniques, quests, map, social (friends, guild, relations, bounties), crafting, companions, bestiary |
| `N` / `H` | mail / market ([social](social.md)) |
| `T` | the town window: the people's mood, guards, laws, events, the council (propose and vote), giving coins to the treasury, becoming a citizen ([D121](decisions.md)), and your reputation with factions ([D120](decisions.md)) |
| `Y` | the dungeon window, open by itself inside a run: its stages in order with the kills made, the time left, and a **Leave** button to the exit ([D135](decisions.md)); outside a run, the **group finder**: join or leave a dungeon's queue, then accept or decline the group found ([D136](decisions.md)) |
| `X` | rest: sit down or stand up (the figure sits; on touch, a button in the status strip) |
| `Enter` | chat |
| `F1` | help: keys and tips |
| `F9` / `F10` | mute all sound / options (volume per channel, test sound, interface size, log out to the character selection, quit) |
| `V` | show or hide the names over beings (also a button in the options window, F10; kept on the device) |
| `F12` | screenshot, saved as PNG in the user folder's `screenshots/` |

Clicking a creature's body or its feet picks it: left click attacks a monster or talks to an NPC, right click opens an NPC's shop, a player's menu (whisper, trade, invite, revive, add friend, invite to guild, mentor, propose; for a group member, visit home) or a monster's menu (attack, tame). The button left of the chat field picks the channel (Near, Group, World, Trade, Guild); the group panel shows the loot rule, which the leader changes with a click. `Tab` only selects a target; techniques on the hotbar act on it. Every key can be changed in `keybinds.ron` in the user folder (`~/.config/<game>/` on Linux, `%APPDATA%\<game>\` on Windows); a missing file means the defaults. `<game>` is the game's English title (`ui.game.title`) in lower case, with anything but letters, digits, `-` and `_` turned into `_`, so two games on one computer keep separate settings.

## Chat commands

Chat commands are shortcuts only: **everything a player does has a window, button or menu** ([D99](decisions.md)). A new action gets its window path in the same change.

| Command | Who | Does | Without chat |
|---|---|---|---|
| `/w NAME TEXT` | everyone | whisper | "Whisper" in the player menu or the friends tab starts it |
| `/report NAME` | everyone | report a player's recent chat to moderators | player menu |
| `/ranking [ID]`, `/firsts`, `/goals` | everyone | the game's rankings; the server firsts so far; the server goals and how far the server got | social window, Server tab |
| `/emote NAME` or `/e NAME`; `/emote` lists them | everyone | play an emote | emote menu |
| `/invite NAME`, `/accept`, `/decline`, `/leave`, `/partykick NAME`, `/lead NAME` | everyone | groups (up to 6) | player menu, invite question, group panel |
| `/trade NAME`, `/offer SLOT QTY ... [coins N]`, `/confirm`, `/cancel` | everyone | direct trade | player menu and trade window |
| `/mute NAME 1h REASON`, `/suspend NAME 3d REASON`, `/ban NAME REASON` | admins | moderation | editor, Moderation screen |
| `/kick NAME`, `/who NAME` | admins | moderation | also **Live moderation** in the editor's moderation screen (buttons; the server answers `who` in the log) |
| `/maintenance 10m` or `cancel` | admins | announced restart | editor, live screen |
| `/replay` | admins | every zone writes its recording to `replays/` | also a button in the editor's **Live moderation** (admins only) |

Whatever comes into the backpack (gathered, crafted, bought or looted) rises over the player as its icon and `+N`, besides the line in the chat; moving a piece between the backpack and the hands is not a gain.

## What the client keeps

- `login.ron` (mode `0600`): servers, last account, and this device's token per server and account. Never a password.
- `keybinds.ron`, sound options, language, and `interface.ron` (interface size and the thumb stick, [touch](touch.md)).
- Text packs cached by content hash in `<cache>/<game>/text/`, so they download only when content changes.

## Command line

`client --server HOST:PORT --account NAME [--register --character NAME] [--trust-cert FILE] [--change-password] [--locale CODE] [--assets DIR] [--theme ID] [--screenshot-after SECS] [--record SECS]`, or `client --dev --server HOST:PORT --name NAME`. The password comes from `GAME_PASSWORD` or a prompt. `--screenshot-after SECS` takes one screenshot that many seconds after start, as F12 would (for documentation and bug reports); `--record SECS` then saves every frame for SECS seconds in `screenshots/record-<time>/`, each PNG named by its milliseconds, to be made into a GIF for the docs; `--open social,mail,market` opens windows on entering (a tab after a dash: `social-guild`, `social-relations`, `social-bounties`, `social-server`, `market-sell`, `mail-new`).
