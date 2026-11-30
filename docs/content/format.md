# Content format and kit updates

A game keeps working when the kit is updated: its `content/` says which **format** it was written in, and `mmo upgrade` brings it to a newer kit's ([D89](../decisions.md)).

```mermaid
flowchart LR
    G[game content<br/>format.ron: version 1] -->|newer kit loads it| E[error: run mmo upgrade]
    G -->|mmo upgrade| C[copy in content-format1/]
    C --> S[steps 1→2, 2→3 ...]
    S --> N[content<br/>format.ron: version 2]
    N --> V[validate]
```

## `content/format.ron`

```ron
(version: 2)
```

| Case | What happens |
|---|---|
| Same version as the kit | loads |
| Older | refused: "content format 1; this kit reads format 2: run `mmo upgrade`" |
| Newer (an older kit) | refused: the older kit cannot know its files |
| No file | taken as current when loading (and `validate` hints at `mmo upgrade` if it fails); `mmo upgrade` starts from format 1 and adds the file |

The template and the examples carry the current version.

## `mmo upgrade`

From the game folder (`validate content --upgrade` does the same):

1. copies `content/` to `content-format<N>/`, untouched;
2. runs every step from the game's version to the kit's, each a pure text change in `defs::upgrade`;
3. writes the files that changed and `format.ron`, prints notes to read (a text left in English, a look to check);
4. validates the result.

Saved characters migrate on their own when read (sheet versions, [operations](../operations.md)); a step only changes files.

## Steps

| From → to | Change |
|---|---|
| 2 → 3 | statuses by name ([D93](../decisions.md)): `statuses/poison|stun|slow.ron` with their names and `system.status_applied` in `text/<language>/statuses.ron`; every `status: Some((kind: Poison, ...))` names its status instead |
| 1 → 2 | the look by parts ([D87](../decisions.md)): `bodies`, `skins`, `hair_styles`, `hair_colors` become the parts `body`, `clothes` (one option per body's clothes) and `hair_style` with the palettes `skin` and `hair_color`; their names go to `text/<language>/appearance_parts.ron` in the kit's languages (English, with a note, for any other) |

## Rules for the kit

- A change that makes an older game fail to load bumps `CONTENT_FORMAT` and adds its step in the same change, with a test that the template of before loads after the step.
- A step finds what is old by itself and leaves the rest (a game may have no `format.ron`), never needs the network and never removes a content id ([decisions](../decisions.md)).
- A new optional field or file needs no step: content only grows.
