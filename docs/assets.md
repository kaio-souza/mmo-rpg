# Assets

Everything the client shows or plays is in the game's `assets/` folder and is called **by name**, never by number or colour in code. Replacing art is replacing a file with the same name; nothing is compiled. Anything without art falls back to a generic shape, so missing art never hides the game.

## Layout

```text
assets/
├── tiles.ron                  floor number → sprite (and light)
├── light.ron                  colour of the day by hour, and the light each player carries
├── theme.ron                  which theme players see (the kit's default when absent)
├── sprites/
│   ├── sprites.ron            anchors and animation strips, per folder or per sprite
│   ├── tiles/<name>.png       floors, 64×32
│   ├── walls/<name>.png       walls and tall objects, 64×72
│   ├── objects/<name>.png     buildings and props of several tiles, (w + h) × 32 px wide ([scenery](scenery.md))
│   ├── creatures/<name>.png   player, NPCs, monsters (64×64 frames)
│   └── equipment/<name>.png   layers drawn over the body: weapon, armour, off-hand
├── icons/<name>.png           items, techniques, classes, titles, monsters, emotes, interface (32×32)
├── themes/<id>.ron            colours, fonts and widget style of the interface
├── fonts/                     font files and their licences
├── text/<code>/ui.ron         interface texts: only the ones this game words its own way
├── sounds/, music/            .ogg files; sounds/sounds.ron binds them to events
├── ui/login_background.png    optional login screen background (16:9, 640×360 or more)
├── ui/game_icon.png          optional game icon: window and browser tab (square, 32 to 512)
└── CREDITS.md                 author and licence of every file that needs one
```

Several of these files are optional because the kit has its own ([kit defaults](#kit-defaults)). A name is the file name without `.png`, in `[a-z0-9_]`, unique in its folder. Content refers to these names: `icon` (items, techniques, classes, titles, monsters, special attributes, emotes), `sprite` (monsters, NPCs, nodes), `visual` (equipment layer).

## Floors: `tiles.ron`

```ron
{
    1: (sprite: "grass"),
    3: (sprite: "stone_wall", wall: true),      // stands up: sorted with creatures
    6: (sprite: "brazier", wall: true,
        light: Some((radius: 6.0, color: (1.0, 0.62, 0.28), strength: 0.75)),
        day_sprite: Some("brazier_unlit")),     // drawn instead by day
    1: (sprite: "grass", rain_sprite: Some("grass_wet"), snow_sprite: Some("grass_snow")),  // by weather
}
```

```ron
    1: (sprite: "grass", variants: ["grass_b", "grass_c"],      // mixed by a hash of the tile
        scatter: [(sprite: "flowers", permille: 30)]),          // decoration, never blocks
    7: (sprite: "tree", wall: true, ground: Some("grass")),     // the floor under a standing tile
```

`blends: [(neighbour: 2, sprite: "grass_dirt_edge")]` draws soft edges where a neighbouring floor meets this one: the sprite is a strip of **16 frames** (64×32 each, side by side; declare `frames: 16` in `sprites.ron`), one per mask of the four grid neighbours that are that floor (bit 1: y-1, 2: x+1, 4: y+1, 8: x-1). The strip holds the neighbour's texture in a ragged band along the sides that face it; the example's strips are cut by `testes-arte/terrain-v1/edges.py`.

`variants`, `ground` (a floor's sprite name; without it the commonest flat floor among the four neighbours) and `scatter` (up to 4, chance per tile in thousandths) are picture only: chosen by the tile's position, never stored, never a rule ([scenery](scenery.md), [D107](decisions.md)).

The zone map stores the number ([world](content/world.md#mapron)); this file is only the look.

## Sprites and animation: `sprites.ron`

```ron
(
    folders: {
        "creatures": (anchor: (32, 58), frames: 4, fps: 8, directions: 4, play: Moving),
        "tiles": (anchor: (32, 16)),
        "walls": (anchor: (32, 56)),
    },
    sprites: { "brazier": (frames: 4, fps: 6) },   // a sprite's fields win over its folder's
    lights: { "iron_vein": (radius: 2.0, color: (0.55, 0.75, 1.0), strength: 0.5) },
    smoke: { "house_stone_small": (effect: "chimney_smoke", at: (-0.6, -0.6), lift: 86.0, every_ms: 700) },   // a chimney ([scenery](scenery.md#ambient-life))
)
```

- **Anchor:** the pixel of one frame that sits on the centre of its tile.
- **Strips:** an animated image is one PNG with frames side by side and, with 4 directions, one row per direction in the order south, west, north, east. `frames` 1 to 64, `fps` (default 8), `directions` 1 or 4, `play`: `Always` (scenery) or `Moving` (only while walking; standing shows frame 1). An edge strip of `blends` (16 frames, one per mask) with `directions: 4` and `play: Always` plays its 4 rows in turn at its `fps`: an animated edge, such as shore water moving with the water.
- **Name:** `name: Above` (default), `Face`, `Below` or `Hidden`: where the name over an NPC, node or monster drawn with this sprite is written ([D126](decisions.md)). `Above` is over the top of the picture (the anchor's distance from the top), clear of the face; `Face` is the older fixed height just over the head; `Below` is under the feet; `Hidden` writes no name (bar and markers stay). The editor's sprite layout dialog has the field. Players are drawn in layers and keep the fixed height.
- Equipment layers follow the body's frame and direction when they are strips too.
- Character layers (body, clothes, hair; [appearance](content/characters.md#appearance)) are strips of the same size and anchor as `player`. A layer tinted by a colour (body, hair) is painted in light greys: the game multiplies it by the skin or hair colour, so white becomes that colour and the shading stays.
- A strip that does not divide into its frames and rows is drawn whole, with a warning in the client log and the editor.

## Kit defaults

The kit carries what every game starts with, built into the client, the editor and `validate` (`shared/kit/defaults/`, laid out like `assets/`): the themes `isekai` and `ember`, `theme.ron`, `light.ron`, `effects.ron`, the Latin fonts with their licences, the interface icons (`ui_*`, `emote_*`, `generic_*`) and the interface texts in every language of the kit. **A game's own file always wins**; the default only fills what the game lacks, so a game folder holds just what is its own and a new kit version improves every game that did not override the file ([D111](decisions.md)).

- A theme or `light.ron` or `effects.ron` in the game replaces the kit's whole file. The editor's Theme screen lists both and saves an edited kit theme into the game's `themes/`.
- An icon in the game with the same name replaces the kit's icon.
- `text/<code>/ui.ron` in a game is laid **over** the kit's, key by key: a game lists only what it changes (its `ui.game.title` at least). A new language is a folder with its own `ui.ron`.
- The CJK font (`zh`, `ja`, `ko`) is too big to embed: `mmo fonts`, run in the game folder, downloads it into `assets/fonts/` (the same on Linux and Windows; it needs `curl`, which Windows 10 and later have). A release cuts it to the characters the game uses ([`pack`](tools.md#pack)).
- Interface sounds are planned here too (CC0, with credits; [D49](decisions.md)); the kit has none yet.

## Releases: `assets.pak`

`pack` checks every image against the grid and writes `assets/` as one file, `assets.pak`, with the CJK font cut; the desktop client reads it when there is no `assets/` folder beside it ([tools](tools.md#pack)). `mmo publish` runs it and puts it in the players' `client/` folder and in the browser's `game.bundle`.

## Live art and sound

A client does not need a new package for new art. After login the server sends the list of its `assets/` files (PNG, Ogg and RON, but not `text/` or `fonts/`) with a hash of each; the client keeps what already matches (its own folder or its cache), asks for the rest in small batches, checks every file against the list and lays it over its folder. The usual hot reload of sprites, icons, sounds, effects and the theme then shows it, within a second; until a file arrives the game draws what it had, or the generic shape ([D112](decisions.md)).

```mermaid
sequenceDiagram
    participant E as editor (live)
    participant S as server
    participant C as client
    E->>S: writes assets/sprites/creatures/boar.png
    S->>S: watcher (2 s): new list and hash
    S->>C: AssetManifest (to everyone logged in)
    C->>C: compares with its folder and cache
    C->>S: RequestAssets (the files it lacks)
    S->>C: AssetFile (parts, checked by hash)
    C->>C: lays them over assets/, caches them, reloads
```

- The server reads the folder named by `--assets` (default `assets`; a missing folder offers nothing). On a published server it is `/var/lib/game/assets`, the same folder the live editor writes to ([editor live](editor-live.md)).
- The client keeps downloads in its cache folder, one file per hash, and forgets the ones no list names; the browser keeps them in memory only. Nothing is written over the game's own `assets/`.
- Limits: a file up to 16 MiB, 8192 files per list, 128 files per request, 512 MiB per connection. A path is relative, with no `..`, hidden file or `\`, and a hash that does not match drops the file.
- The kit's [defaults](#kit-defaults) are built into the client and are not sent.

## Light

`light.ron` holds the ambient colour across one world day and the light around every player. Tiles (`light` in `tiles.ron`), sprites (`lights` in `sprites.ron`) and equipped items (`light` on the item) add their own. Light is only picture: no rule reads it.

## Themes and fonts

`theme.ron` names the theme everyone sees (`GameTheme(theme: "isekai")`); `themes/<id>.ron` holds colours, fonts and widget style. The editor's **Theme** screen edits it, and the running client follows. Languages with their own scripts (Cyrillic, Chinese, Japanese, Korean) have their own font set.

## Sounds and music

`sounds/sounds.ron` lists every sound file with its licence (`CC0`, `CC-BY-3.0`, `CC-BY-4.0` or `commissioned`) and credit, then binds them to events (hits, clicks, errors, System notices), techniques, zone music and a zone's ambient bed (`ambience`: wind, birds, a town's murmur; both fade in from the zone's edge, the bed on the Ambience volume; `areas` give a rectangle of the zone a bed of its own) and screen music (`login`). Files are Ogg Vorbis at 44 100 Hz; an event picks among up to 8 variations. Edit it on the editor's **Sounds** screen.

## Where art comes from

Draw it in any tool (Aseprite, LibreSprite), generate it, or both; the kit only reads PNG files. The editor's **Graphics** screen lists sprites and icons with previews and accepts uploads; copying a file into `assets/` works too. In development the client re-reads `assets/` within a second of a change. The template's art was made with PixelLab and adjusted by hand ([credits](../templates/new-game/assets/CREDITS.md)).
