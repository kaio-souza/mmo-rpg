# Objects: houses, walls, wells and stalls

An **object** is something of several tiles drawn as one picture: a house, a gate, a well. The rules are in [world](world.md#objects) and the idea in [scenery](../scenery.md); this page is how to make one **in the editor, without code**.

## Build one (no art needed)

On the **Objects** screen press **Build**. Pick a kind and its options; the pictures and the footprint are drawn for you while you choose.

| Kind | Options |
|---|---|
| House | width and depth (3 to 8 tiles), floors (1 to 3), walls (stone or timber frame), roof (slate or terracotta), the door's column |
| Wall, gate, fence | length (1 to 8; a gate is odd, from 3) and the way it runs |
| Tower, well, lamp post, crates, cart, bench, signpost, flower bed | none |
| Market stall | the awning colour |

A house gets **three pictures**: outside, inside (the roof and front wall cut away, shown when a player walks in) and lit windows for night. A lamp post also gets its light. Press **Save** and the pictures, the object and its cells are written; place it with the stamp on the map (key `U`).

## Use your own pictures

1. **Graphics** screen: upload the PNG into the folder `objects`. Pictures there may be of any size.
2. **Objects** screen: **New**, choose the picture, set `w` and `h` and click the cells.
3. Optional: a picture for `inside` and one for `night`, of the same size as the main one.

### The size of a picture

A picture is as wide as `(w + h) × 32` pixels, and the eaves may add up to 32 on each side. Its bottom edge sits on the footprint's front corner, and it is at least as tall as the floor diamond, `(w + h) × 16`. A 3×3 house is 192 to 256 wide. The object page draws the picture over its cells and says in plain words what is wrong ("the picture is 180 px wide; a 3×3 footprint needs 192 to 256"). `validate` gives the same warnings.

## The cells

The grid shows the footprint: **red blocks** walking, **green is free**. The bottom row is the front, where the door goes. Players can enter only through free cells. **Hall behind a door** sets walls around a free hall with the door in the middle of the front row; **All blocking** makes it solid, which is right for a well or a wall. **Hides** lets the blocking cells block sight too.

## Under the hood

The generator is Rust code in the editor (`tools/editor/src/buildings/`), so nothing is installed. It draws bricks, plaster, roofs, windows and doors from boxes and polygons in the palette of the example's walls. The routes `/api/building` (a picture) and `/api/building/info` (the footprint and cells) serve the page; nothing is written until **Save**. Decision: [D108](../decisions.md).
