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

## Next

- ⚠ Open: an options switch to turn shake and flashes off, for players sensitive to motion or flashing (the switch exists in code, not on the options screen yet).
- Numbers coloured by [damage type](damage-types.md): needs the type in the combat event (a protocol change).
- Effects as data (named presets in `assets/`), particles, impact pause and camera easing.
