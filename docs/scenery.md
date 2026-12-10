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

`content/objects/<id>.ron` and `zones/<zone>/objects.ron` (see [world](content/world.md#objects)). The editor has an Objects screen and a stamp tool on the map. The protocol sends them after each chunk (`ChunkObjects`, protocol 44).

## Blends between terrains

A floor names its `terrain`; a blend says which terrain draws an edge strip over which, with 16 pieces chosen by the neighbours' mask. The order of the list decides who is on top.

## Roofs and interiors

An object may have a `roof` sprite that hides while the player stands on a free cell of its footprint. Bigger interiors stay portals and instances.

## Ambient life

`night_sprite` on an object (lit windows), smoke as an `Always` strip, a light per sprite in `sprites.ron`.

## Making a town that reads as one

1. A wall with a gate where the road comes in; towers at the corners.
2. A square in the middle (a well, a statue, benches, a tree), the safe region.
3. Shops along the street, each NPC at its own door.
4. Houses with fenced yards; fields at the edge, where town becomes country.
5. Lamps, signs, crates and carts: ten small props make more town than one more house.
6. Vary the ground: dirt in the street, stone in the square, grass and flowers around.
