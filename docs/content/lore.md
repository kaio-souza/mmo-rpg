# Lore

Written pieces of the world: a book, a notice, a page of a chronicle. A piece is told in pages.

```ron
// content/lore/old_road.ron
(pages: 2)
```

| Field | Meaning |
|---|---|
| `pages` | how many pages the text has, 1 to 64 |

Texts, in English and every active language ([text](text.md)):

- `lore.<id>.title`: the title.
- `lore.<id>.page.<n>`: page `n`, from 1 to `pages`.

Validation refuses a piece with no pages, too many, or a missing title or page text. The editor has a form for it (the **lore** kind).

## How players read it

Every way in ends in the same thing: the piece opens in a **reading window** (title, one page at a time, page buttons) and its first reading adds it to the character's **journal** ([D98](../decisions.md)).

```mermaid
graph LR
    D[Dialogue effect ReadLore] --> O[Piece opens to read]
    B[Book: item with lore] --> O
    S[Sign or lectern: an NPC whose dialogue reads it] --> D
    O --> J[Journal, saved in the sheet]
    J -->|click a title| O
```

| Where | How |
|---|---|
| A dialogue | the effect `ReadLore("old_road")` on an option: a sage telling a story |
| A sign, a lectern, a grave | an NPC with that sprite whose dialogue has a `ReadLore` option; no new map object |
| A book or a letter | an item with `lore: "old_road"` (not equipment, furniture or `use`): using it opens the piece; the item is kept |

The **journal** (window B, its menu button shows after the first piece) lists the titles in reading order; a click reads one again without asking the server. It is kept in the sheet (v17) and sent on entering and whenever it grows (protocol 41: `Lore`, `Journal`). A piece removed from the content stays in the sheet and is not shown. Validation refuses an effect or an item that names a piece that does not exist.

The example's elder of Fenwick tells `fenwick_boardwalks`.
