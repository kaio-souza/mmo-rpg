# Character parts

Built ([D87](decisions.md)): a character's look is built from **parts**, each a layer with its options and, if tinted, a palette. The format is in [appearance](content/characters.md#appearance); this page keeps the design and what is still to come.

## 1. Parts as content

The game says in `content/appearance/appearance.ron` which parts a character has, in drawing order, and what each part offers:

```ron
parts: [
    (id: "body", palette: "skin", options: [(id: "body_a", sprite: "body_a")]),
    (id: "hair_style", palette: "hair_color", options: [(id: "short", sprite: "hair_short"), (id: "bald")]),
    (id: "top", palette: "cloth", options: [(id: "tunic", sprite: "top_tunic")]),
    (id: "legs", palette: "cloth", options: [(id: "trousers_boots", sprite: "legs_trousers_boots")]),
],
palettes: [
    (id: "skin", colors: [(id: "skin_1", color: "#f6d7c3"), (id: "skin_3", color: "#c99471")]),
    (id: "hair_color", colors: [(id: "black", color: "#1b1b1f"), (id: "blonde", color: "#d9b46a")]),
    (id: "cloth", colors: [(id: "green", color: "#3a8a4a"), (id: "red", color: "#a8371f")]),
],
```

- A part's sprite is drawn tinted by the chosen colour (light grey art, as today); a part without a palette is drawn as it is.
- An option without a sprite draws nothing (bald, no top).
- Parts and options only grow, like every content id; a part may be marked as not offered at creation (e.g. given by a quest later).
- Each part gets its form and validation in the editor before it is ready.

```mermaid
graph LR
    content[appearance.ron<br/>parts + palettes] --> server
    server -- look lists by name --> client
    client --> preview[creation preview]
    client --> world[world view]
    sheet[(saved character<br/>part → option, colour)] --> server
```

## 2. The saved look

A character keeps, for each part, `(part id, option id, colour id)` (sheet v13). On the wire `base::Look` holds a position pair per part, up to eight (protocol 36). Done:

- saved characters migrate when read: the four old fields become the parts `body` (body, skin) and `hair_style` (hair style, hair colour); a part not saved starts on its first option;
- the world view, the creation preview, the character list and the editor's replays draw the same layers (`defs::AppearanceDef::layers`, and the client's `look_layers` over the protocol), as before ([decisions](decisions.md) D28).

## 3. The "Character" screen in the editor

Built: a screen of its own, beside *Floors and scenery*:

- the preview built from the real layers, turning through the 4 directions (or held on one) and walking;
- each part with its name, palette, "chosen at creation", its options (sprite picker and thumbnail; a click tries it) and its colour swatches; each palette with its colours;
- **Random** to try combinations; ↑ ↓ to reorder parts (drawing order). Saved ids cannot be removed.

## 4. Art

Built: the template offers a tintable **top** (`top_tunic`) and **legs** (`legs_trousers_boots`) beside its full outfit `clothes_a`. Both are the MVP layers turned to light grey (`testes-arte/layers-v2/`) so the shared `cloth` palette tints them. Each part starts on `none`, and `clothes` gained a `none` option: pick *none* for clothes and a top and legs show in the colours chosen. Also a vest, a short top, shorts and boots alone, cut from those two offline (`testes-arte/layers-v3/_tools/variants.py`). More shapes follow the same way: a grey sprite, an option, its texts. Art still goes to `testes-arte/` for review first.

## 4b. Changing the look later

A tailor NPC (`wardrobe: true`) opens the **wardrobe** window on a right click: every part offered at creation with its options and colours, the figure turning beside them, and **Save**. Parts not offered (given by a quest or a barber, worn pieces' `head` and `feet`) stay as they are. Creation and the wardrobe offer a part's single option without art (`none`) as a choice, so clothes can be taken off to show a top and legs ([D125](decisions.md)).

## 5. Layers are content, equipment included

There is no fixed rule for armour or any other item. Every layer drawn on a character, a look part or an equipped item, is a **layer** the game defines in the editor: its id, its place in the drawing order and its sprites. An item names the layer it draws on; an item drawn over the clothes is just a layer placed after them ([decisions](decisions.md) D31).

Built for armour ([D123](decisions.md)): `Armor(defense: 5, visual: "armor_leather", part: "top")` draws the sprite, as drawn, in the place of that look part while worn, so the hair and every later part stay over it; without `part` it is drawn over the whole figure as before. The wire carries each piece's sprite and part in `ItemInfo.visual` (protocol 50), and the client finds the part by the worn sprite; the editor's item form picks the part from a list. The off hand takes `part` and `tinted` the same way; weapons stay drawn over the figure, since they animate with the swing. `tinted: true` draws the piece in the colour the wearer chose for that part (a robe in the cloth colour); otherwise it is drawn as it is ([D124](decisions.md)). An armour also names where it is worn, `slot: Body` (default), `Head` or `Feet`, each holding one piece, so a helm and boots are items of their own; the inventory window shows five slots. The template has a leather jerkin (on `top`), an iron cap (`head`), leather boots (`feet`) and a tinted cloth robe (`legs`); its `head` and `feet` parts are not offered at creation. The helm, boots and robe are drawn by `testes-arte/layers-v3/_tools/armor.py` from the cleaned layers. Next: art drawn by hand or generated rather than made from other layers; a part a piece covers while another is worn (a hood over hair).

- The designer adds, splits and reorders layers on the "Character" screen and manages each layer's sprites there.
- The template starts with the parts it already has (body, hair, top, legs); any other layer is added from the editor, not from code.

## Open points

- Decided ([D44](decisions.md)): colours **only from the game's palettes**; a designer may make a palette as large as they like.
