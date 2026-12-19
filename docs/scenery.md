# Scenery: towns that look like towns

How the world is made to look rich: variants, objects of several tiles, blends between terrains, roofs and ambient life. Decisions: [D106](decisions.md), [D107](decisions.md). Related: [assets](assets.md), [world](content/world.md).

## The problem

A map tile is a floor or a wall, never both, and a wall is one cube. A "house" was a row of cubes. The fix has two halves:

```mermaid
graph LR
    A[assets/tiles.ron] -->|look only| R[client renderer]
    O[content/objects + zones/objects.ron] -->|footprint blocks| D[defs: merged into the tile grid]
    D --> S[sim and world unchanged]
    O -->|sprite and cell| P[protocol chunk objects]
    P --> R
```

## Look only (in `assets/tiles.ron`)

Everything here is picked by a hash of the tile position. Nothing is stored, nothing is a rule.

| Field | Does |
|---|---|
| `variants: ["grass_b", "grass_c"]` | other sprites of the same floor, mixed with `sprite` |
| `ground: Some("grass")` | the floor drawn under a standing tile; without it, the commonest flat floor around |
| `scatter: [(sprite: "flowers", permille: 30)]` | small decoration over the floor, never blocking |
| `terrain` and `blends` | edges between two terrains (see below) |

## Objects of several tiles

`content/objects/<id>.ron` and `zones/<zone>/objects.ron` (see [world](content/world.md#objects)). The editor has an Objects screen with a **builder** and a stamp tool on the map ([objects](content/objects.md)). The protocol sends them after each chunk (`ChunkObjects`, protocol 44).

## Blends between terrains

`blends: [(neighbour: 2, sprite: "grass_dirt_edge")]` on a floor ([assets](assets.md#floors-tilesron)): where a neighbour is floor 2, one of 16 edge pieces, chosen by which of the four neighbours it is, is drawn over the tile. Several blends stack in list order. The editor's Looks screen has the card.

## Roofs and interiors

An object may name `inside`: a sprite of the same size drawn instead while the local player stands inside its footprint (the house with its roof and front wall cut away). The footprint's `solid` leaves a hall free (`["xxx", "x.x", "x.x"]`), its door cell on the front row. The client decides by the player's own tile; no server rule. Bigger interiors stay portals and instances.

## Ambient life

`night` on an object: a sprite drawn instead at night (lit windows), with the same light and size. A `lights` entry in `sprites.ron` makes a lamp post shine. `smoke` in `sprites.ron` makes a sprite smoke: `smoke: { "house_stone_small": (effect: "chimney_smoke", at: (-0.6, -0.6), lift: 86.0, every_ms: 700) }` throws a burst of `effects.ron` every `every_ms` from `at` (tiles from the footprint's centre) and `lift` pixels up, never while the player is inside. The editor's sprite dialog has the card. Picture only. A zone's `sounds.ron` entry may also name an `ambience`: a looping bed on the Ambience channel with its own volume and the zone's fade, set on the editor's Sounds screen ([assets](assets.md#sounds-and-music)). `areas: [(min: (x: 2, y: 2), max: (x: 36, y: 27), ambience: "town_murmur", volume: 800, fade: 4)]` gives a rectangle of the zone a bed of its own ([D127](decisions.md)). The template and the example ship wind, a town murmur and (example) a marsh, synthesised by `testes-arte/ambience-v1/make_ambience.py`. *Not done:* beds by hour or weather.

## The kit's art

The example's houses, walls, gate, tower, well, stalls and props were drawn by a script from boxes and roofs in the palette of the approved walls, at no generation cost; the editor's **builder** draws the same pieces in Rust, with nothing to install. A game may replace any file with its own art of the same size; the object page checks the size ([objects](content/objects.md)).

## Making a town that reads as one

1. A wall with a gate where the road comes in; towers at the corners.
2. A square in the middle (a well, a statue, benches, a tree), the safe region.
3. Shops along the street, each NPC at its own door.
4. Houses with fenced yards; fields at the edge, where town becomes country.
5. Lamps, signs, crates and carts: ten small props make more town than one more house.
6. Vary the ground: dirt in the street, stone in the square, grass and flowers around.
