//! Tick cost of a whole world: N players with combat, spread over every
//! zone of a game (instances left out), each zone ticked in turn.
//! `cargo run --release -p sim --example world_bench -- 2000 examples/everyday-system/content [ticks] [--sync] [--load n1|n2]`
//! `--load` ticks every zone at that overload level, to measure what N1 and N2 save.
//! Players walk to the nearest monster in sight and attack it; the fallen
//! give up at once and come back. It reports, per tick, the sum over all
//! zones (one thread) and the slowest single zone (zones run on separate threads).
#![allow(clippy::disallowed_types, clippy::disallowed_methods, clippy::unwrap_used)]

use base::{CharacterName, PlayerId, TilePos, ZoneId};
use sim::*;
use std::sync::Arc;
use std::time::Instant;

fn main() {
    let n: u32 = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(2000);
    let dir = std::env::args().nth(2).unwrap();
    let sync = std::env::args().any(|a| a == "--sync");
    let args: Vec<String> = std::env::args().collect();
    let level = match args
        .iter()
        .position(|a| a == "--load")
        .map(|i| args[i + 1].as_str())
    {
        Some("n1") => LoadLevel::N1,
        Some("n2") => LoadLevel::N2,
        _ => LoadLevel::N0,
    };
    let ticks: usize = std::env::args()
        .nth(3)
        .and_then(|a| a.parse().ok())
        .unwrap_or(600);
    let cat = defs::load(std::path::Path::new(&dir))
        .unwrap()
        .validate()
        .unwrap();
    let ids: Vec<(ZoneId, TilePos)> = cat
        .zones()
        .filter(|(_, z)| z.instance.is_none())
        .map(|(id, z)| (id, z.spawn))
        .collect();
    let content = Arc::new(sim::Content::new(cat));
    let mut zones: Vec<(Zone, TickOutput, Vec<PlayerId>)> = ids
        .iter()
        .map(|(id, _)| {
            (
                Zone::new(content.clone(), *id, 1).unwrap(),
                TickOutput::default(),
                Vec::new(),
            )
        })
        .collect();
    for i in 0..n {
        let k = i as usize % zones.len();
        let (zone, out, mine) = &mut zones[k];
        let mut sheet = CharacterSheet::new(CharacterName::try_from(format!("bot{i}")).unwrap());
        sheet.progress.level = 10;
        let player = PlayerId::new(i);
        mine.push(player);
        zone.tick(
            &TickInput {
                commands: &[Command::Enter {
                    player,
                    sheet: Box::new(sheet),
                    pos: Some(ids[k].1),
                }],
                now_unix: 0,
                load: LoadLevel::N0,
            },
            out,
        );
    }
    let (mut sum_total, mut sum_worst, mut zone_total, mut zone_worst) = (0u128, 0u128, 0u128, 0u128);
    let mut cmds: Vec<Command> = Vec::new();
    let mut spikes: Vec<(u128, usize, usize)> = Vec::new();
    // Moves sent to players: what N2 thins.
    let mut moves = 0usize;
    for t in 0..ticks {
        let mut sum = 0u128;
        let mut slowest = 0u128;
        for (zi, (zone, out, mine)) in zones.iter_mut().enumerate() {
            cmds.clear();
            // Every half second each player looks for a monster in sight.
            // Orders are spread: each player looks every 10 ticks, at its own
            // tick (`--sync` gives them all in the same tick, the worst case).
            {
                let monsters: Vec<_> = zone
                    .entity_states()
                    .into_iter()
                    .filter(|e| e.kind == EntityKind::Monster)
                    .map(|e| (e.id, e.pos))
                    .collect();
                for p in mine
                    .iter()
                    .filter(|p| sync || (u64::from(p.get()) + t as u64).is_multiple_of(10))
                {
                    let Some(pos) = zone.position_of(*p) else { continue };
                    cmds.push(Command::GiveUp { player: *p });
                    if let Some((id, at)) = monsters.iter().min_by_key(|(_, m)| m.distance(pos)) {
                        if at.distance(pos) > 1 {
                            cmds.push(Command::Move {
                                player: *p,
                                destination: *at,
                            });
                        }
                        cmds.push(Command::Attack {
                            player: *p,
                            target: *id,
                        });
                    }
                }
            }
            let start = Instant::now();
            zone.tick(
                &TickInput {
                    commands: &cmds,
                    now_unix: 0,
                    load: level,
                },
                out,
            );
            let us = start.elapsed().as_micros();
            moves += out.views.iter().map(|(_, v)| v.moved.len()).sum::<usize>();
            spikes.push((us, t, zi));
            sum += us;
            slowest = slowest.max(us);
        }
        sum_total += sum;
        sum_worst = sum_worst.max(sum);
        zone_total += slowest;
        zone_worst = zone_worst.max(slowest);
    }
    spikes.sort_unstable_by(|a, b| b.cmp(a));
    for (us, t, zi) in spikes.iter().take(8) {
        println!("  spike {us} us at tick {t} in zone {zi}");
    }
    let t = ticks as u128;
    println!(
        "{n} players over {} zones, {ticks} ticks: all zones in turn mean {} us worst {} us; slowest zone mean {} us worst {} us; {} moves sent per tick",
        zones.len(),
        sum_total / t,
        sum_worst,
        zone_total / t,
        zone_worst,
        moves / ticks
    );
}
