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

## ⚠ Open: how players read it

The content type is built ([D83](../decisions.md)); the client does not show it yet. Still to decide and build: where a piece is found (a book item, a sign or lectern on the map, a dialogue effect), a reading window, and a journal of the pieces a character has read. Until then, lore is written and checked, but no player sees it. Listed in the [roadmap](../roadmap.md#open-questions).
