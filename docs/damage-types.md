# Damage types

Built. What a blow is made of (fire, frost, cutting, holy...) and who resists it. A game names its own types as content; the engine only knows "a blow may have a type, and a target may resist it" ([D81](decisions.md)).

## Content

| Where | Field | Meaning |
|---|---|---|
| `damage_types/<id>.ron` | `(icon: "")` | one type; its name is the text `damage_type.<id>.name` |
| technique | `damage_type: "fire"` | the blow's type; empty: the type of the weapon in hand |
| weapon item | `damage_type: "fire"` | type of its blows (basic attack and techniques without a type) |
| monster | `damage_type: "frost"` | type of its blows (a companion keeps its monster's) |
| monster | `resist: [("fire", -500), ("frost", 300)]` | thousandths taken off blows of each type |
| equipment item | `resist: [("frost", 100)]` | added while worn |
| title | `Resist("fire", 150)` bonus | added while owned |
| `combat/formulas.ron` | `resist_cap_permille: 750` | highest total a character reaches per type |
| `combat/formulas.ron` | `bestiary_resist_kills: 10` | defeats or tamings before the bestiary shows a monster's type and resistances (0: at once) |

A game with no file in `damage_types/` plays as before: every blow is untyped. A type never named by a blow is only a name.

## The rule

```mermaid
flowchart LR
  T[technique type] -->|empty| W[weapon or monster type]
  T --> B[blow type]
  W --> B
  B -->|none| D[damage as before]
  B --> R["target resistance to that type"]
  R --> M["multiplier × (1000 − resistance) / 1000"]
  M --> D2[hit, crit, level, defense as before]
```

- **Resistance** is in thousandths: 250 takes a quarter off, 1000 is immunity (the blow lands for 0), -500 is a weakness that takes half more, -1000 doubles the blow.
- **A character** sums its equipment and its titles for that type, kept between -1000 and `resist_cap_permille` (750 by default), so gear never makes a player immune.
- **A monster** uses its own line, up to immunity. Each `resist` line is -1000 to 1000, never 0, each type once.
- The factor scales the technique multiplier before the hit roll's damage, so crit, level gap, PvP factor and defense apply after it, all in integers ([determinism](runtime.md)).
- Area hits ride on the same blow and keep its type. A **status** left by a typed blow lasts as the blow hurts: its duration is scaled by the same factor (half resisted: half as long; a weakness: longer; immune: no status). Poison's damage per second stays; its total follows the duration ([D82](decisions.md)).

## What players see

- A weapon's tooltip says "Deals fire damage"; equipment and titles list "25% resistance to fire" (negative: a weakness). Texts `ui.item.damage_type` and `ui.bonus.resist` (protocol 34).
- The bestiary (window J) shows a monster's damage type and resistances once the character has defeated or tamed it `bestiary_resist_kills` times: players learn them by fighting.

## Editor

The **Damage types** page (Progress section) makes and names types. Techniques, weapons and monsters have a **Damage type** list; monsters, equipment and titles a **Resistances** list. Validation refuses an unknown type, a type twice, a value out of range or 0, a type on a technique without damage, and a type on an item that is not a weapon.

## Example

Riftara: `fire` and `frost`; Fireball and Frost Nova carry them; the fen wisp burns and half resists fire, the marsh slime fears fire and shrugs off frost; the wool robe and the Sorcerer Lord title resist a little.

## Next

- A status with a type of its own, apart from the blow's (a frost blade that leaves a burn), if a game asks for it.
