# Getting started

## 1. Get the kit

**Prebuilt (no Rust):** download `mmo-kit-<version>-linux-x86_64.tar.gz` or `-windows-x86_64.zip` from the project's GitHub releases page, check it against `SHA256SUMS`, unpack it and put its folder on your `PATH`. It holds every program, the browser client (`web/`), the new-game template, the example game and `ops/`; `mmo` finds them beside itself.

**From source:** Rust only: the version is pinned in `rust-toolchain.toml`, plus the default C compiler that Rust uses (SQLite and `ring` are compiled with `cc`). No system libraries.

```sh
git clone <kit repository> ~/mmo-kit
cd ~/mmo-kit && cargo build --release
export PATH="$HOME/mmo-kit/target/release:$PATH"   # mmo, server, client, editor, validate, admin, bots, replay
```

The client needs a video driver (Vulkan, DirectX 12 or OpenGL) and a desktop session. Sound uses PulseAudio or PipeWire on Linux.

## 2. Make your game

```sh
mmo new ~/mygame
cd ~/mygame
```

`mmo new` copies the template (`templates/new-game` in the kit). The template is already playable: one area with a safe plaza, wolves and potions. Every command below runs **from inside the game folder** (except `mmo new`); `content/`, `assets/`, `data/` (database, certificate) and `replays/` are the game's.

## 3. Try it on your machine

A game is two programs that talk over the network: the **server** (one per world, run by you) and the **client** (one per player, handed out). `mmo play` is a shortcut for trying a game while you make it, and nothing more: it starts `server --dev` and the client on its login screen, and stops the server when the client closes. `--dev` means no TLS, login by name and localhost only, so never use it on a public server.

```sh
mmo play                      # the server and the client, on this machine
mmo play --name Ana           # skips the screens and enters as Ana
mmo play --web                # the browser client at http://127.0.0.1:8080/
```

The two programs apart, as they run in a real game:

```sh
server --dev                                      # one terminal: the world
client --dev --server 127.0.0.1:7000 --name Ana   # another: a player (repeat for more players)
```

To run it for other people, the server runs alone on a machine (step 6, [operations](operations.md)) and players get only the client, or a link to the browser version: step 8 makes both. The editor does the same with its **Package** button.

```mermaid
flowchart LR
  G[game folder] -->|mmo play| L[server --dev + client<br/>your machine only]
  G -->|mmo publish, or Package in the editor| D[dist/NAME]
  D --> S[server + content<br/>on your machine]
  D --> C[client + assets<br/>for players]
  D --> W[web/<br/>a link to the browser version]
  C -->|TLS, accounts| S
  W -->|WebSocket| S
```

Click a tile to walk, scroll to zoom, `Tab` targets the nearest monster, `I` `C` `K` `L` `M` `O` `G` open inventory, sheet, techniques, quests, map, social and crafting, `Enter` opens chat, `F1` is help.

## 4. Change it

```sh
mmo edit          # the editor at http://127.0.0.1:7878 (local only)
```

Create maps (a new map creates a whole zone), items, NPCs, dialogues, quests, monsters, shops, recipes, techniques, classes and titles; upload images; set texts per language. With the server running (`mmo play`), it reloads `content/` every 2 s, so a change saved in the editor shows up in the game within seconds. Content with errors is refused and the server keeps the previous version.

Check without a server:

```sh
mmo check
```

## 5. Name your game

The title on the login screen is `ui.game.title` in `assets/text/<language>/ui.ron`. The client reads the interface texts from the game folder when it starts, so editing the file needs no build: start the client again. The file holds only what the game words its own way; every other interface text is the kit's default ([assets](assets.md#kit-defaults)).

## 6. Accounts and TLS

Without `--dev` the server only accepts TLS with accounts. The first run creates a self-signed certificate in `data/tls/` and the database `data/game.db`.

```sh
server
GAME_PASSWORD='a long password' client --server localhost:7000 --trust-cert data/tls/cert.pem \
    --account kai --register --character Kai     # later: drop --register and --character
```

## 7. Bigger worlds

A world can split into processes: one gateway (connections, login, database) and zone processes.

```sh
server --mode gateway --link-listen 127.0.0.1:7100
server --mode zone --zones meadow --gateway 127.0.0.1:7100
```

See [runtime](runtime.md).

## 8. Package it

```sh
mmo publish --out dist/release   # checks the game, then writes the folder to hand out
```

Or press **Package** in the editor's left bar: it asks a name, then writes `dist/<name>/` in the game folder with a checkbox for the browser version. Each package holds:

| Part | For |
|---|---|
| `server`, `content/`, `assets/` | the machine that runs the world (it sends new art to players from `assets/`) |
| `client/` (`client`, `content/`, `assets.pak`) | players on the same system: hand out this folder; the art is one checked file, the CJK font cut ([`pack`](tools.md#pack)) |
| `web/` | a link: serve it as static files; the server takes browsers on `--ws-address` ([web](web.md)) |

The programs are the kit's own, built for the system the editor or `mmo` runs on: a Windows client comes from the Windows kit release (or a kit built on Windows). A package is a folder; uploading it is the next step of the [roadmap](roadmap.md).

## Run the example

```sh
cd ~/mmo-kit/examples/everyday-system
server --dev --allow-missing-text
client --dev --server 127.0.0.1:7000 --name Ana   # in another terminal
```

A game's title and interface texts come from its folder, like any game's.
