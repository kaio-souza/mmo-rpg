# Game feel

Built ([D84](decisions.md)): short visual answers to what happens in a fight, so a blow is felt and not only read. All of it lives in the client (`client/client/src/juice.rs`): nothing reaches the simulation or the server, and it only reads what the server already sends.

```mermaid
flowchart LR
    S[Server: combat event] --> C[Client]
    C --> SH[Camera shake: blow on me]
    C --> FL[Hit flash: the being hit]
    C --> HP[Health bar glides]
    C --> N[Damage number rises]
```

| Effect | When | How |
|---|---|---|
| **Camera shake** | a blow lands on the player | about 0.2 s, fading; a critical blow shakes harder |
| **Hit flash** | any blow lands on a being in view | its sprite is tinted red for about 0.1 s |
| **Health bar glide** | a being's health changes | the bar over its head slides to the new value instead of jumping |
| **Damage numbers** | a blow by or on the player | already built: the number rises over the target, bigger on a critical, "miss" on a miss |
| **Particle bursts** | a hit, critical, miss, death, heal, revive or buff; a technique's cast, bolt and impact | bursts named in `assets/effects.ron` ([D86](decisions.md)) |

Camera shake and hit flashes can be turned off in the **Options** window ("Shake and flashes"), for players sensitive to motion or flashing. The choice is kept on the device (`interface.ron`, `motion`), like the interface size.

## Effects as data

`assets/effects.ron` names **bursts** (count, colours, size, spread, rise, gravity, life, glow) and binds them to the client's **events** (`hit`, `crit`, `miss`, `death`, `heal`, `revive`, `buff`) and to **techniques** by id: `cast` at the user, `bolt` thrown along a flight of `travel` ms, `impact` where it lands. An event with no line shows nothing. The editor's **Effects** screen edits it with a moving preview of each burst; `validate` checks it (`defs::EffectConfig`); the client reads it again a second after a save. The template ships the events; the example adds its techniques.

```ron
bursts: { "spark": (count: 7, colors: ["#fff3c4", "#ffd27a"], size: 2, speed: 220, rise: 90, gravity: 420, life: 320, glow: true) },
events: { "hit": "spark" },
techniques: { "fireball": (cast: "embers", bolt: "embers", impact: "fire_burst", travel: 320) },
```

## Next

- Numbers coloured by [damage type](damage-types.md): needs the type in the combat event (a protocol change).
- Impact pause and camera easing; burst sprites (an image per particle) beside the squares.
