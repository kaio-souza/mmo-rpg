# The editor on a published game

A designer who does not program runs the live game from the editor: content, moderation, maintenance. No terminal, no SSH, no files ([D90](decisions.md)).

```mermaid
flowchart LR
    D[designer's browser] -- WireGuard VPN --> E[editor --live<br/>10.77.0.1:7878]
    E -- login: game account + role --> DB[(game.db)]
    E -- edits --> DR[content-draft/]
    E -- art and sound upload --> A[assets/]
    A -- --assets, by hash --> P[players: new art in seconds]
    DR -- Publish --> C[content/]
    C -- --watch-content --> S[server: reloads in seconds]
    DR -- each publish --> H[content-history/n/]
    DR -- Test world --> T[test server<br/>own database]
```

| Step | Built |
|---|---|
| E1 Private network | `ops/vpn.sh setup` installs WireGuard and makes `wg0` (10.77.0.1); `ops/vpn.sh add <name>` writes a config (and a QR code) for the WireGuard app; `remove` ends it. The editor refuses any address that is not loopback or private ([operations](operations.md#private-network)) |
| E2 Login and roles | the game's accounts; `admin role <account> designer\|moderator\|admin`. Anyone logged in reads; designers change content, moderators moderate, admins everything (the economy too). Wrong passwords wait like the game's; logins, refusals and publishes are rows in `admin_log` |
| E3 Draft and publish | edits go to `content-draft/`, checked as typed; **Publish** lists the changes in plain words ("changed item `herb`") and writes them over the running content, which the server reloads |
| E4 History and restore | every publish is `content-history/<n>/` (who, when, note, the changes); version 0 is what ran before the first. **Restore** makes a version the draft; publishing runs it |
| E5 Guards | published content is never removed (ids are forever): a draft without a file cannot be published. A map of another size or a new zone asks to **schedule a restart** (maintenance with a countdown) |
| E6 Live art and sound | the server offers `--assets` (`/var/lib/game/assets`, the folder the editor writes) to clients by file hash; a new image or sound reaches players logged in within seconds, and the next login downloads only what changed ([assets](assets.md#live-art-and-sound), [D112](decisions.md)) |
| E7 Test world | the draft in a server of its own (`test-world/`, own database), played in the browser from the editor's address (`/test/`); **Start over** gives a fresh world |

## Running it

```sh
# on the server, once
ops/install.sh v0.2.0              # content moves to /var/lib/game/content
ops/vpn.sh setup
ops/vpn.sh add ana                 # a file and a QR code for Ana's WireGuard app
admin role ana designer
systemctl enable --now game-editor # editor --live --login --address 10.77.0.1
```

Ana turns on the VPN and opens `http://10.77.0.1:7878`. On a designer's own computer nothing changes: `mmo edit` (or `editor`) listens on 127.0.0.1 with no login and edits `content/` in place.

## The editor's flags

`--address` (127.0.0.1), `--login` (on by itself off loopback), `--live`, `--draft` (`content-draft/`), `--history` (`content-history/`), `--db`. A kit update upgrades the published content's format first ([format](content/format.md)); `deploy.sh` does it.
