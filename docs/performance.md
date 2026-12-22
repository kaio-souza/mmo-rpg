# Performance

A performance regression is a bug.

## Targets

| Metric | Target | Status |
|---|---|---|
| Players per world | 2000 (ceiling 3000; above that, a queue and more worlds) | 2000 fighting bots over seven zones held with no drop; ticks over target (next row) |
| Full world, 2000 players with combat | mean tick < 10 ms and every tick < 41.7 ms (Astonia's tick) | **mean met in five zones of seven** through the gateway on a 4-core i5-10210U after the [cuts](#combat-tick-profiled-and-cut-2026-12-19): zone means **4.0–18.9 ms** (were 11–31), worst **44–110 ms**, 41 of 329 windows over 41.7 ms (were 153) ([below](#full-world-through-the-gateway-2026-12-19)); sim only on the i7-1355U: slowest zone mean 5.7–6.5 ms before the cuts |
| One zone, 1000 walking players | tick < 10 ms | **4.0 ms** |
| Worst case, 2000 in one zone | every tick < 41.7 ms | worst **19.4 ms** |
| Memory per connected player | < 32 KB | **~24 KB** |
| Gateway round trip, full world | p99 < 50 ms | **22 ms** |
| Bandwidth per player | < 4 KB/s average | counters exist; no per-player budget in code yet |
| Client | 60 FPS on an integrated GPU (Intel Iris Xe) | |

## Load on one zone (2026-11-16)

Every bot in the same zone (`load_test`, one thread), `bots --behavior walk`, a fresh `--dev` server per step, 60 s steady after everyone joined. i7-1355U laptop (12 threads) running server and bots together. The budget is 50 ms per tick (20/s); Astonia runs 24/s, so **41.7 ms**.

| Bots | Mean tick (sim only) | Worst tick (median of 5 s windows) | Windows with a spike > 41.7 ms | Load level | Memory | RTT p99 | Failures |
|---|---|---|---|---|---|---|---|
| 200 | 0.7 ms (0.6) | 1.3 ms | 0 of 14 | N0 | 35 MB | 20.2 ms | 0 |
| 500 | 1.6 ms (1.5) | 2.6 ms | 0 of 14 | N0 | 34 MB | 20.4 ms | 0 |
| 1000 | 4.0 ms (3.5) | 6.9 ms | 0 of 14 | N0 | 43 MB | 20.5 ms | 0 |
| 2000 | 10.5 ms (9.1) | 19.4 ms | 0 of 14 | N0 | 68 MB | 22.0 ms | 0 |
| 2500 | 15.5 ms (13.4) | 28.5 ms | 2 of 14 | N0 | 83 MB | 22.5 ms | 0 |
| 3000 | 22.2 ms (19.0) | 39.5 ms | 5 of 14 | N0 | 97 MB | 22.7 ms | 0 |
| 3500 | 30.5 ms (26.1) | 56.1 ms | 12 of 13 | N0, N1 | 106 MB | 22.6 ms | 0 |
| 4000 | 42.8 ms (37.0) | 64.4 ms | 12 of 12 | up to N2 | 120 MB | 40.1 ms | 0 |
| 5000 | 56.8 ms (48.2) | 84.9 ms | 8 of 8 | up to N3 | 150 MB | 40.5 ms | 0 |
| 7500 | — | — | — | N3 | 205 MB | 42.8 ms | 962 refused (zone closed to entries; back to the queue) |
| 10000 | — | — | — | N3 | 224 MB | 43.5 ms | 3276 refused |

One zone holds **~2000** players with every tick under 41.7 ms, **~3800** with the mean under it, and **~1900** under the 10 ms mean target. Cost grows faster than players (2× players, 2.6× time from 1000 to 2000) because each sees more neighbours. Above ~4000 the overload levels hold: nobody drops, the zone stops taking entries. Zones run on different threads, so a server holds more when players spread out.

## Tick with 2000 players (2026-11-18)

`cargo run --release -p sim --example tick_bench -- 2000 <content> load_test` (sim only, 400 ticks, same machine), 4 runs each: mean tick from 5.4–6.7 ms down to **4.0–4.3 ms** (−33%), worst from 9.8–18.8 ms to 7.2–9.3 ms, after caching line of sight for players who did not move and a cheaper state hash. A replay recorded with 2000 bots gives the same hashes before and after.

## Full world with combat (2026-12-14)

`cargo run --release -p sim --example world_bench -- 2000 examples/everyday-system/content` (sim only, 600 ticks): 2000 level 10 players split evenly over the example's seven open zones, each looking for the nearest monster twice a second, walking to it and attacking; the fallen give up at once and come back. Three runs, same machine as above, zones ticked one after the other:

| Players | All zones in turn (mean / worst) | Slowest zone (mean / worst) |
|---|---|---|
| 1000 | 14.2 ms / 40.1 ms | 2.7 ms / 12.1 ms |
| 2000 | 31–34 ms / 92–108 ms | 5.7–6.5 ms / 24.8–42.3 ms |

Zones run on a pool of threads, so a tick of the world costs about the slowest zone, not the sum: the mean target (10 ms) holds with room; the worst tick sat near the limit in one run of three (42.3 ms). **The 42 ms peak** came from the bench itself: every player got its orders in the same tick, every 10 ticks, so the biggest zone paid for hundreds of paths and targets at once (spikes of 13–21 ms on ticks 0, 10, 20…, and a worse spread with `--sync`). With each player acting at its own tick (the default now; `--sync` is the worst case) the slowest zone's worst tick was 12–32 ms over six runs and its mean 4.5–6 ms, against 13–14 ms mean and 27–36 ms worst with `--sync`. The machine also ran other work, so the spread between runs is wide; a quiet machine and more ticks are needed to call the every-tick target met. A real crowd that all acts at once (an event starting, a boss) would look like `--sync`: finding paths and targets for many players in one tick is the cost to cut (spread the work over ticks, or cache paths).

## Full world through the gateway (2026-12-19)

2000 `bots --behavior combat` (level 1, new characters) against one `server --dev` (mode `all`) with the example: sockets, the gateway, the zones and saving, 300 s, measured from 60 s. Each bot walks to the nearest monster in sight and attacks, or roams; the fallen give up and rise at their zone's spawn. Placement: seven groups (286 each, 284 for the last) created one zone at a time with `--start-zone`, so each enters the zone it was made in ([how](#how-to-measure)). Machine: **i5-10210U, 4 cores / 8 threads, 10 GB**, slower than the laptop above (`world_bench` here: slowest zone mean **13.1 ms**, worst 46 ms, against 5.7–6.5 ms).

| Run | Zone means (5 s windows) | Worst tick | Windows over 41.7 ms | Server CPU / memory |
|---|---|---|---|---|
| Server and bots sharing all 8 threads | 8.5–31.7 ms | 97–205 ms | 96 of 315 | 344% / 325 MB |
| Server on 3 cores (`--threads 6`), bots on the 4th | 11.1–31.1 ms | 59–161 ms | 153 of 329 | 351% / 339 MB |
| The same after the [cuts](#combat-tick-profiled-and-cut-2026-12-19) | **4.0–18.9 ms** | 44–110 ms | **41 of 329** | 303% / 365 MB |

| Zone (pinned run) | Players | Mean before → after the cuts | Worst before → after |
|---|---|---|---|
| frost_pass | 330–431 | 31.1 → 16.1 ms | 102 → 102 ms |
| flame_ruins | 273–346 | 29.6 → 9.4 ms | 98 → 81 ms |
| wolf_trail | 359–470 | 21.2 → 18.9 ms | 161 → 110 ms |
| meadow | 196–332 | 20.2 → 7.4 ms | 106 → 52 ms |
| mud_marsh | 197–286 | 18.7 → 8.3 ms | 59 → 110 ms |
| stone_quarry | 103–209 | 12.6 → 4.0 ms | 94 → 44 ms |
| herb_hollow | 176–246 | 11.1 → 8.5 ms | 132 → 105 ms |

- **Held:** nobody failed or was dropped; the overload level went to N1 and back 135 times (no N2 when pinned; N2 33 and N3 6 times when sharing); every bot fought (about 11 000 blows, 970 kills, 72 bots fallen in 300 s); 3 seam crossings over 150 ms (22 when sharing).
- **Not met:** the 10 ms mean and the 41.7 ms worst. Almost all of a tick is the sim (`sim_us` is 91–95% of the mean), so the gateway and sockets are not the cost.
- **Why worse than `world_bench` on the same machine (2–2.5×):** the crowd drifts across seams (frost_pass and wolf_trail reach 430–460, stone_quarry falls to 103); seven zones share six threads with the gateway and the network; level 1 bots fall and walk back more. The bots' own core was full (rtt p50 37–70 ms seen by the bots), so they sent fewer orders than real players would, not more.
- **After the cuts** (same seeding, same pinning, same load: about 11 200 blows and 975 kills): N1 entered 3 times instead of 135, no slow seam crossing. The two zones still over the 10 ms mean are the crowded ones (wolf_trail 365–470, frost_pass 339–401).
- **Where the worst ticks are (2026-12-20):** the tick log now also gives `worst_sim_us` (`Zone::tick` alone) and `worst_checkpoint_us` (the 30 s snapshot of every player). In a full run (2000 combat bots, seven zones seeded one by one, 36 s idle per group so the first checkpoint saves them) the worst ticks of 55–120 ms had **`worst_sim_us` within 5–10% of `worst_us`**, and the checkpoint cost at most **9.6 ms** (28 ms with 1900 players in one zone). So the bursts are inside the sim, not in publishing or saving; the run's `sys` time was twice its `user` time (bots and server on one machine), so part of the spread is scheduling. Next: per-system timers on the worst ticks only (log which system took the tick).
- **Next:** single worst ticks of 80–110 ms remain (a burst of paths or a respawn wave in one tick, to be found with the per-system timers); the view is still most of a tick (line of sight is computed twice for each pair of players); repeat on the i7-1355U and run the bots from a second machine.

## Combat tick profiled and cut (2026-12-19)

Measured per system inside `Zone::tick` on `world_bench` (2000 players, seven zones; timers and counters added for the run, not kept). The view (`interest`) was about 40% of the tick, the state hash 17%, movement and commands (paths) 13% each, attacks 7%. Changes, each giving the same results as before (tests compare the new code with the old on random maps):

- **Line of sight**: each tile keeps, per quadrant, how far sight is open (`TileMap::open`, computed once per map). A line walk only visits tiles of one quadrant of each end, so a line no longer than that is clear without walking: 56% of the 89 million checks of a run, against 32% with one distance per tile.
- **View**: the nearby bodies are sorted once by id with a radix sort, then read against last tick's sight cache in one pass (they were searched one by one, then sorted again); bodies are found by walking forward through the sorted list.
- **Paths**: A* keeps its reached tiles in flat arrays per thread, marked by search number, instead of a tree (maps up to a million tiles; larger ones and starts off the map keep the tree).
- **Movement**: a body that is not walking costs one lookup, not five.
- **State hash**: every 10 ticks instead of every tick ([D129](decisions.md)).

Old and new run in turn five times on the i5-10210U (`world_bench 2000 ... 400`; the machine's speed changed during the runs, so pairs are compared): slowest zone mean **8.0–15.3 ms → 3.9–6.7 ms** (43–67% of before, median 48%), its worst tick **24–46 ms → 9–23 ms**; all zones in turn 28–49 ms → 17–27 ms.

## Overload levels measured (2026-12-21)

`world_bench N content 300 --load n0|n1|n2` ticks every zone at one overload level (same seed, same players, i5-10210U, two runs each, the machine's speed drifting between runs):

| Players | Level | Slowest zone mean | All zones in turn | Moves sent per tick |
|---|---|---|---|---|
| 300 | N0 / N1 / N2 | 0.75 / 0.75–0.77 / 0.75–0.79 ms | 3.5 / 3.5–3.7 / 3.6–3.7 ms | 1445 / 1445 / 1444 |
| 2000 | N0 / N1 / N2 | 7.9 / 7.8 / 9.1 ms | 31.8 / 31.5 / 37.0 ms | 51 564 / 51 564 / 51 501 |

Within noise, neither level makes a tick cheaper nor sends fewer moves ([D132](decisions.md)): a monster with no player near has no target and costs little already, and N2 only shifts a far move by one tick.

**Far moves merged and line of sight per pair (2026-12-22).** Same bench, 2000 players, old and new in turn twice:

- N2 now sends far moves to each player on one tick in eight, staggered by player, only the last tile ([D133](decisions.md)): **51 501 → 47 009 moves per tick (−9%)**, tick time unchanged (5.5–5.7 ms slowest zone). The saving is bandwidth: most moves are near ones, since the bots crowd around monsters.
- Line of sight walked once per pair of players (the one with the lower id walks, the other reads) was built and measured: the same moves, and **5–15% slower** (slowest zone 5.1–5.9 → 5.8–7.1 ms). Pairs of players are almost always settled by the sight cache or the open-quadrant check already; the lookup and the second pass cost more than the walks saved. Dropped ([D133](decisions.md)).

## Worst ticks found (2026-12-22)

The server now logs every simulation tick over 50 ms as `slow tick`, with its four slowest systems (`Zone::tick_with` marks each system; the server times the gaps, the zone reads no clock).

- **Balanced** (seven groups of 286 `combat` bots, 240 s, same pinning as above, after [D133](decisions.md)): zone means **2.0–4.3 ms**, worst tick 26 ms, no 5 s window over 50 ms, no load level change; bots' rtt p99 28–42 ms.
- **Unbalanced** (1100–1200 bots in meadow, about 200 in two other zones, 150 s): the only slow ticks outside meadow were spent in `interest`, 64 of 66 ms in a 200-player zone. `interest` is the one parallel system and the zones share the thread pool: a zone waiting for a piece another thread took steals pieces of the crowded zone meanwhile, and waits for them to end. **Pieces capped at 16 players** ([D134](decisions.md)): that zone went from a 5.0 ms mean and 66 ms worst to **2.1 ms and 14 ms**, and no tick over 50 ms remained in any zone (meadow itself: 23–27 ms mean, worst 49–50 ms with 1000–1100 players).
- The 80–110 ms ticks of 2026-12-19 came with crowds drifting to 430–460 in a zone, which matches this.

## Seams (Phase 10)

Gateway and two zones in three processes on one machine, `--threads 2` each, `bots --behavior seam` across the border.

| Bots | Time | Crossings | Second welcome / dropped | RTT p50 / p99 | Mean tick of the full zone | Memory per process |
|---|---|---|---|---|---|---|
| 50 | 2 min | 287 | 0 / 0 | 20.2 / 20.4 ms | 1.8 ms (~48 players) | 15–18 MB |
| 200 | 2 min | 121 | 0 / 0 | 20.2 / 20.7 ms | 7.5 ms (200 players) | 17–21 MB |

## Compared with other MMOs

| Game | Server tick | Players per world | Players per area |
|---|---|---|---|
| Astonia 3 | 24/s (41.7 ms) | ~30 areas, one process each | 255 per area |
| Tibia | — | ~1000, then a queue | one world, one server |
| World of Warcraft (2004) | 400 ms action batches | ~2500–3500 per realm | continents on separate servers |
| Old School RuneScape | 600 ms | 2000 | whole world in one process |
| EVE Online | 1 s | one world, 54–63 thousand | 1800 per system without slowdown; 6739 with time dilation |
| Albion Online | event queue | one world per region | 300 per map |
| New World | — | 2000 | — |
| **This kit (measured)** | **50 ms** | target 2000 | **~2000** with every tick < 41.7 ms (bots walking, no combat, one zone); 2000 fighting over seven zones held, ticks over target |

No game with separate worlds goes beyond ~3500 per world; everyone grows with more worlds. Per area this kit is above all of them, with the caveat that our numbers are walking bots, theirs real play.

## Techniques

Server: one thread pool for all zones with staggered ticks; per-player interest in parallel; cached line of sight; a cheap state hash; encode each entity once and share the bytes; no allocation in the tick (reused buffers); dense integer ids, no string lookups or `HashMap` on hot paths; seam ghosts as differences; a spatial grid; one creature per tile and a view radius; diffs only; degradation by levels; saving outside the tick in batches; argon2 on its own pool; TLS and idle connections in the gateway.

Client: one sprite atlas; light in a shader; the floor pre-rendered per chunk; CJK fonts cut to the characters in use (`pack`, [tools](tools.md#pack)).

Planned: lazy AI (monsters with no player near sleep), a bandwidth budget per player, CI benchmarks failing on a 5% regression.

## How to measure

Whole game, sim only: `cargo run --release -p sim --example world_bench -- 2000 <content dir> [ticks] [--sync] [--load n1|n2]` (it prints the eight slowest zone ticks and when they happened).

```sh
server --mode all --zone load_test --dev
bots --count 1000 --behavior walk --seconds 60
```

The server logs tick statistics every 5 s (mean, sim time, worst sim and checkpoint) and each zone's load level, and every tick over 50 ms with its slowest systems (`slow tick`). Groups created with `--start-zone` keep their place only once a checkpoint saved them: keep that server up 30 s.

Full world through the gateway: create each group of bots in its zone once, then run them all against one server (`--dev` keeps names as characters, so each returns where it stopped):

```sh
for z in flame_ruins frost_pass herb_hollow meadow mud_marsh stone_quarry wolf_trail; do
  server --dev --start-zone $z &           # stop it once the group has entered
  bots --count 286 --behavior idle --prefix ${z}_ --seconds 10
done
server --dev --threads 6 &                 # pin with taskset to keep the bots apart
for z in ...; do bots --count 286 --behavior combat --prefix ${z}_ --seconds 300 & done
```
