# Tools

Every tool runs from the game folder and takes `--help`. `mmo` runs the others for you.

## `mmo`

One command for a game. It runs the kit's other tools, which must sit in the same folder (`target/release` after `cargo build --release`), so it needs no flags to remember.

| Command | Does |
|---|---|
| `mmo new <folder> [--kit DIR]` | copies the new-game template to a new folder (`--kit` when `mmo` does not run from the kit) |
| `mmo edit` | the editor on this game |
| `mmo check` | `validate content --assets assets` |
| `mmo play [--name NAME]` | **a shortcut for development**: `server --dev`, then `client --dev` on it (the login screen; `--name` enters directly as that character); the server stops with the client |
| `mmo fonts` | downloads the CJK font (zh, ja, ko) into `assets/fonts/`, checked by SHA-256; the same on Linux and Windows, it needs `curl` ([assets](assets.md#kit-defaults)) |
| `mmo upgrade` | brings this game's content to the kit's [format](content/format.md); the old content is kept in `content-format<N>/` |
| `mmo play --web [--name NAME] [--port P]` | `server --dev` with browsers on `127.0.0.1:7001`, and the browser client served at `http://127.0.0.1:P/` (8080) by `mmo` itself; it prints the link; Ctrl+C stops both |
| `mmo publish [--out DIR] [--no-web]` | checks the game (`validate`, then `pack`), then writes `dist/` (or `DIR`): `server`, `content/` and `assets/` for the server; `client/` with `client`, `content/` and `assets.pak` for players; and `web/` (page, `client.js`, `client_bg.wasm`, `game.bundle` made from the pak) to serve as static files; it refuses to overwrite a folder |

## `editor`

A local web page (`http://127.0.0.1:7878`, local only; the version for a published game is planned in the [roadmap](roadmap.md#the-editor-on-a-published-game)) where a designer or artist makes the whole game without opening a file. `--content`, `--assets` and `--port` change the defaults.

| Screen | Does |
|---|---|
| Categories | items, NPCs, monsters, quests, dialogues, techniques, classes, titles, shops, recipes, nodes, maps; **Game rules** for the formulas, counters and social rules ([social](social.md#rules)); **Advanced** for appearance, moderation reasons and other files |
| Create | starts from a **name** (the id comes from it), empty or as a copy of an existing one |
| Form | generated from the content type; references are pick lists, never typed ids; errors show on the field half a second later |
| Map | painted from above with each tile's own picture laid flat; brush (sizes, scatter density), bucket (Shift: every such tile), rectangle (filled or outline), line, eyedropper (Alt + click), tiles on 1–9; NPCs, monsters, nodes, regions, spawn; undo; space or middle button pans; a live isometric preview by the cursor and a full **As in the game** view (Tab) drawn like the replays; a world view to place zones side by side, with the seam band |
| Dialogue | a map of steps, conditions and effects written as sentences, a clickable preview |
| Texts | key × language table with "missing" marks; **Languages** manages `locales.ron` |
| Graphics, Floors and scenery, Character | sprites and icons with previews, PNG upload, `tiles.ron` and `sprites.ron`; the parts and palettes of a look (`appearance.ron`) with a layered preview |
| Theme, Sounds, Effects, Game | interface theme; sound files and bindings; particle bursts for events and techniques, with a preview; game name, icon and login background |
| Play, New game, Package | buttons at the top of the left bar: **Play** runs `mmo play` on this game (off while its window is open; a failed start shows its last lines); **New game** asks a folder name, runs `mmo new` beside this game's folder and opens an editor on the new game in a new tab; **Package** asks a name and runs `mmo publish` into `dist/<name>/` of this game (server, client, content, assets and, if ticked, the browser version), showing the check's errors when it refuses |
| Economy, Moderation, Replays | the `admin` reports and actions with buttons; a recorded zone seen from above with a timeline |

Save in the editor with a `--dev` server running and the change is in the game within seconds.

## `validate`

```sh
validate content --assets assets      # content of a game
validate content --allow-missing-text  # English only is enough
validate arch                         # crate dependencies against arch.ron
```

Prints `content ok: N text keys in M locales, ...` or the list of problems, then warnings. CI validates the template and the example.

## `admin`

Needs access to the database (`--db sqlite:data/game.db`, `--content`). Moderation: `show`, `promote`, `demote`, `mute`, `suspend`, `ban`, `ip-ban`, `revoke`, `log`, `reset-password`, `rename`, `restore` (a deleted character). Operation: `maintenance <time|cancel>`, `verify-backup <file>`. Reports: `report economy`, `suspects`, `reports` (chat reports), `failed-logins`.

## `bots`

Load tests: N connections with a behaviour, then a report (round trip, drops, crossings).

```sh
bots --count 1000 --behavior walk --seconds 60
bots --count 20 --behavior trade --seconds 600   # hunt, sell loot, repair, buy
bots --count 200 --behavior seam --seconds 300   # cross between two zones
bots --count 200 --behavior combat --seconds 300 # fight the nearest monster, or roam to find one; counts blows, kills, falls
```

Behaviours: `idle`, `walk`, `trade`, `seam`, `combat`.

## `replay`

Re-runs a zone recording and compares the state hash of every tick ([runtime](runtime.md#crashes-and-replays)).

## `web-bundle`

`web-bundle CONTENT ASSETS OUT` writes a game's files as the one `game.bundle` the browser client fetches; `ASSETS` is the folder or an `assets.pak` (what `mmo publish` passes). `client/client/web/build.sh` runs it ([web](web.md)).

## `pack`

`pack [GAME] [--out FILE] [--whole-fonts]` makes the one checked file a release ships for the art ([D128](decisions.md)). Nothing is written when a check fails.

1. **Grid**: every PNG of `assets/` against the size the game draws it at, each problem in plain words ("a floor frame is 64×32 px; this one is 32×32"): a strip splits into whole frames and 1 or 4 rows (`sprites.ron`); floors 64×32 per frame; walls 64 wide; creature and equipment strips 64×64 per frame, a still creature picture at most 64 wide; icons 32×32; an anchor inside its frame; the login background 16:9 from 640×360; the game icon square, 32 to 512. Object sizes against their footprint stay in `validate`.
2. **CJK font**: the faces the themes name for `zh`, `ja` and `ko` (`fonts/NotoSansCJK-Regular.ttc#0..2`) keep only the characters of the game's texts and the kit's interface texts in every language, plus ASCII, Latin-1, CJK punctuation, kana and full-width forms, and each face's language's common characters for chat ([D130](decisions.md)); the collection keeps its face numbers, so the themes are unchanged (the example: 19 MB to 3.0 MB). `--whole-fonts` keeps it whole. A font a theme also names for another language is never cut.
3. **`assets.pak`** (default `GAME/assets.pak`; never inside `assets/`): `assets/` in the bundle format of the browser's `game.bundle`. The desktop client reads it when its `assets/` folder is missing; the folder always wins. `web-bundle` takes it in place of the folder, so the browser gets the cut font too.

There is no palette check: the kit imposes no palette ([D131](decisions.md)).
