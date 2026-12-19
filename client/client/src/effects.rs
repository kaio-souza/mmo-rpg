//! Visual effects: bursts of small particles for what happens in a fight
//! (a hit, a death, a heal) and for techniques (cast, a bolt in flight,
//! its impact). Which burst shows when is data, `assets/effects.ron`
//! (checked by `defs::EffectConfig`, edited on the editor's Effects
//! screen); like the sounds, it is read again a second after the editor
//! saves it.
//!
//! Purely client side ([D84](../../../docs/decisions.md)): nothing here
//! reaches the simulation, and the randomness is the client's own.

use client_render::{ItemDesign, Layer, Rgba, Shape};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use tracing::warn;
use web_time::Instant;

/// How often `effects.ron` is looked at for a change.
const POLL: Duration = Duration::from_secs(1);
/// Most particles alive at once; a new burst past it is cut short.
const MAX_PARTICLES: usize = 2000;
/// The limits of `defs::Burst`, so a hand-edited file never floods the screen.
const MAX_COUNT: u16 = 64;
const MAX_SIZE: u8 = 16;
/// A bolt in flight throws its trail this often, in ms.
const TRAIL_EVERY_MS: f64 = 35.0;
/// Where a burst starts, in pixels above the ground point (zoom 1).
pub const CHEST: f32 = 22.0;
pub const FEET: f32 = 4.0;

/// One burst as `effects.ron` writes it (`defs::Burst`).
#[derive(Deserialize)]
struct BurstFile {
    count: u16,
    colors: Vec<String>,
    size: u8,
    speed: u16,
    #[serde(default)]
    rise: i16,
    #[serde(default)]
    gravity: u16,
    life: u16,
    #[serde(default = "yes")]
    glow: bool,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize, Default, Clone)]
struct TechniqueFile {
    #[serde(default)]
    cast: String,
    #[serde(default)]
    bolt: String,
    #[serde(default)]
    impact: String,
    #[serde(default)]
    travel: u16,
}

#[derive(Deserialize, Default)]
struct ConfigFile {
    #[serde(default)]
    bursts: BTreeMap<String, BurstFile>,
    #[serde(default)]
    events: BTreeMap<String, String>,
    #[serde(default)]
    techniques: BTreeMap<String, TechniqueFile>,
}

/// A burst ready to throw: colours parsed, units as the client draws them.
struct Burst {
    count: usize,
    colors: Vec<Rgba>,
    size: f32,
    /// Tiles per second.
    speed: f32,
    /// Pixels per second, and per second squared.
    rise: f32,
    gravity: f32,
    life_ms: f64,
    glow: bool,
}

fn rgba(hex: &str) -> Option<Rgba> {
    let c = u32::from_str_radix(hex.strip_prefix('#')?, 16).ok()?;
    let ch = |s: u32| ((c >> s) & 0xff) as f32 / 255.0;
    Some(Rgba::new(ch(16), ch(8), ch(0), 1.0))
}

impl Burst {
    fn from_file(f: &BurstFile) -> Burst {
        let colors: Vec<Rgba> = f.colors.iter().filter_map(|c| rgba(c)).collect();
        Burst {
            count: usize::from(f.count.min(MAX_COUNT)),
            colors: if colors.is_empty() {
                vec![Rgba::WHITE]
            } else {
                colors
            },
            size: f32::from(f.size.clamp(1, MAX_SIZE)),
            speed: f32::from(f.speed) / 100.0,
            rise: f32::from(f.rise),
            gravity: f32::from(f.gravity),
            life_ms: f64::from(f.life.max(1)),
            glow: f.glow,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Particle {
    /// Tile where it started, its spread in tiles per second.
    at: (f32, f32),
    vel: (f32, f32),
    /// Pixels above the ground at the start, and per second.
    lift: f32,
    rise: f32,
    gravity: f32,
    born_ms: f64,
    life_ms: f64,
    color: Rgba,
    size: f32,
    glow: bool,
}

impl Particle {
    /// Where it is and how it looks at `now_ms`; `None` once it is gone.
    fn at_time(&self, now_ms: f64) -> Option<ItemDesign> {
        let age = now_ms - self.born_ms;
        if !(0.0..self.life_ms).contains(&age) {
            return None;
        }
        let t = (age / 1000.0) as f32;
        let tile = (self.at.0 + self.vel.0 * t, self.at.1 + self.vel.1 * t);
        // Falls under its pull and rests on the ground.
        let lift = (self.lift + self.rise * t - self.gravity * t * t / 2.0).max(0.0);
        let fade = 1.0 - (age / self.life_ms) as f32;
        let c = self.color;
        Some(ItemDesign {
            shape: Shape::Spark {
                color: Rgba::new(c.r, c.g, c.b, c.a * fade),
                // Shrinks a little toward the end.
                size: self.size * (0.5 + fade / 2.0),
                lift,
                glow: self.glow,
            },
            tile,
            layer: Layer::Effect,
        })
    }
}

/// A technique's bolt flying from its user to its target.
struct Bolt {
    from: (f32, f32),
    to: (f32, f32),
    born_ms: f64,
    travel_ms: f64,
    trail: String,
    impact: String,
    last_trail_ms: f64,
}

impl Bolt {
    fn head(&self, now_ms: f64) -> (f32, f32) {
        let k = ((now_ms - self.born_ms) / self.travel_ms).clamp(0.0, 1.0) as f32;
        (
            self.from.0 + (self.to.0 - self.from.0) * k,
            self.from.1 + (self.to.1 - self.from.1) * k,
        )
    }
}

pub struct Effects {
    /// The game's `assets/`.
    dir: PathBuf,
    path: PathBuf,
    bursts: BTreeMap<String, Burst>,
    events: BTreeMap<String, String>,
    techniques: BTreeMap<String, TechniqueFile>,
    particles: Vec<Particle>,
    bolts: Vec<Bolt>,
    /// The client's own randomness (xorshift).
    seed: u32,
    /// When each chimney (by its object's corner) last puffed.
    puffed: std::collections::HashMap<(i32, i32), f64>,
    seen: Option<SystemTime>,
    polled: Instant,
    /// `false` turns every effect off (with the rest of the game feel).
    pub enabled: bool,
}

impl Effects {
    /// No effects at all (before the game folder is known, and in tests).
    pub fn none() -> Effects {
        Effects {
            dir: PathBuf::new(),
            path: PathBuf::new(),
            bursts: BTreeMap::new(),
            events: BTreeMap::new(),
            techniques: BTreeMap::new(),
            particles: Vec::new(),
            bolts: Vec::new(),
            seed: 0x9e37_79b9,
            puffed: std::collections::HashMap::new(),
            seen: None,
            polled: Instant::now(),
            enabled: true,
        }
    }

    /// Reads `assets/effects.ron`, or the kit's when the game has none.
    pub fn open(assets: &Path) -> Effects {
        let mut e = Effects {
            dir: assets.to_path_buf(),
            path: assets.join("effects.ron"),
            ..Effects::none()
        };
        e.reload();
        e
    }

    fn reload(&mut self) {
        self.seen = client_files::modified(&self.path);
        let file = match client_ui::defaults::read_to_string(&self.dir, "effects.ron") {
            Some(text) => self.parse(&text),
            None => ConfigFile::default(),
        };
        self.load(file);
    }

    fn parse(&self, text: &str) -> ConfigFile {
        ron::from_str(text).unwrap_or_else(|e| {
            warn!("effects.ron: {e}");
            ConfigFile::default()
        })
    }

    fn load(&mut self, file: ConfigFile) {
        self.bursts = file
            .bursts
            .iter()
            .map(|(n, b)| (n.clone(), Burst::from_file(b)))
            .collect();
        self.events = file.events;
        self.techniques = file.techniques;
    }

    /// Once a second: `effects.ron` saved by the editor shows at once.
    pub fn poll(&mut self) {
        if self.polled.elapsed() < POLL {
            return;
        }
        self.polled = Instant::now();
        if client_files::modified(&self.path) != self.seen {
            self.reload();
        }
    }

    fn random(&mut self) -> f32 {
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.seed = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }

    /// Throws the burst `name` at `tile`, `lift` pixels above the ground.
    fn burst(&mut self, name: &str, tile: (f32, f32), lift: f32, now_ms: f64) {
        if !self.enabled || self.particles.len() >= MAX_PARTICLES {
            return;
        }
        let Some(b) = self.bursts.get(name) else {
            return;
        };
        let (count, colors, size, speed, rise, gravity, life, glow) = (
            b.count,
            b.colors.clone(),
            b.size,
            b.speed,
            b.rise,
            b.gravity,
            b.life_ms,
            b.glow,
        );
        for _ in 0..count.min(MAX_PARTICLES - self.particles.len()) {
            let angle = self.random() * std::f32::consts::TAU;
            // Some slower, some faster: a burst, not a ring.
            let v = speed * (0.35 + 0.65 * self.random());
            let pick = (self.random() * colors.len() as f32) as usize;
            let color = colors
                .get(pick)
                .or(colors.first())
                .copied()
                .unwrap_or(Rgba::WHITE);
            let r = rise * (0.6 + 0.4 * self.random());
            let life_ms = life * f64::from(0.7 + 0.3 * self.random());
            self.particles.push(Particle {
                at: tile,
                vel: (angle.cos() * v, angle.sin() * v),
                lift,
                rise: r,
                gravity,
                born_ms: now_ms,
                life_ms,
                color,
                size,
                glow,
            });
        }
    }

    /// One of `defs::EFFECT_EVENTS` happened at `tile`.
    pub fn event(&mut self, event: &str, tile: (f32, f32), lift: f32, now_ms: f64) {
        if let Some(name) = self.events.get(event).cloned() {
            self.burst(&name, tile, lift, now_ms);
        }
    }

    /// The technique `id` was used from `from` on `to`: its cast at the
    /// user, then its bolt and impact. `to` is `None` for one with no
    /// target in view (a buff); its impact then shows at the user.
    pub fn technique(&mut self, id: &str, from: (f32, f32), to: Option<(f32, f32)>, now_ms: f64) {
        let Some(t) = self.techniques.get(id).cloned() else {
            return;
        };
        if !t.cast.is_empty() {
            self.burst(&t.cast, from, CHEST, now_ms);
        }
        let to = to.unwrap_or(from);
        if t.travel > 0 && from != to && !t.bolt.is_empty() {
            if self.enabled {
                self.bolts.push(Bolt {
                    from,
                    to,
                    born_ms: now_ms,
                    travel_ms: f64::from(t.travel),
                    trail: t.bolt,
                    impact: t.impact,
                    last_trail_ms: f64::NEG_INFINITY,
                });
            }
        } else if !t.impact.is_empty() {
            self.burst(&t.impact, to, CHEST, now_ms);
        }
    }

    /// A chimney in view: throws its burst when `every_ms` has passed. The
    /// first puff waits a little, by the chimney's place, so a town's smoke
    /// does not rise in step.
    pub fn puff(&mut self, m: &crate::scene::Smoke, now_ms: f64) {
        let every = f64::from(m.every_ms.max(100));
        let last = *self.puffed.entry(m.key).or_insert_with(|| {
            now_ms - every + f64::from(m.key.0.wrapping_mul(31).wrapping_add(m.key.1).unsigned_abs() % 500)
        });
        if now_ms - last >= every {
            self.puffed.insert(m.key, now_ms);
            self.burst(&m.effect, m.tile, m.lift, now_ms);
        }
    }

    /// Moves the bolts and drops what has faded.
    pub fn update(&mut self, now_ms: f64) {
        let mut landed = Vec::new();
        let mut trails = Vec::new();
        self.bolts.retain_mut(|b| {
            if now_ms - b.last_trail_ms >= TRAIL_EVERY_MS {
                b.last_trail_ms = now_ms;
                trails.push((b.trail.clone(), b.head(now_ms)));
            }
            let done = now_ms - b.born_ms >= b.travel_ms;
            if done && !b.impact.is_empty() {
                landed.push((b.impact.clone(), b.to));
            }
            !done
        });
        for (name, at) in trails {
            self.burst(&name, at, CHEST, now_ms);
        }
        for (name, at) in landed {
            self.burst(&name, at, CHEST, now_ms);
        }
        self.particles.retain(|p| now_ms - p.born_ms < p.life_ms);
    }

    /// The particles to draw this frame, appended to `items`.
    pub fn draw(&self, now_ms: f64, items: &mut Vec<ItemDesign>) {
        items.extend(self.particles.iter().filter_map(|p| p.at_time(now_ms)));
        // The head of each bolt: a larger spark of its trail's first colour.
        for b in &self.bolts {
            if let Some(burst) = self.bursts.get(&b.trail) {
                items.push(ItemDesign {
                    shape: Shape::Spark {
                        color: burst.colors.first().copied().unwrap_or(Rgba::WHITE),
                        size: burst.size * 2.0,
                        lift: CHEST,
                        glow: burst.glow,
                    },
                    tile: b.head(now_ms),
                    layer: Layer::Effect,
                });
            }
        }
    }

    /// Particles alive (tests and the debug line).
    #[cfg(test)]
    fn alive(&self) -> usize {
        self.particles.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn effects() -> Effects {
        let mut e = Effects::none();
        let text = r##"(
            bursts: {
                "spark": (count: 5, colors: ["#ffffff", "#ff0000"], size: 2, speed: 200, rise: 50, gravity: 100, life: 300),
                "boom": (count: 64, colors: ["#ffaa00"], size: 3, speed: 100, life: 500, glow: false),
            },
            events: { "hit": "spark" },
            techniques: { "fireball": (cast: "spark", bolt: "spark", impact: "boom", travel: 200) },
        )"##;
        let file = e.parse(text);
        e.load(file);
        e
    }

    #[test]
    fn an_event_throws_its_burst_and_it_fades() {
        let mut e = effects();
        e.event("hit", (3.0, 4.0), CHEST, 0.0);
        e.event("nothing_bound", (3.0, 4.0), CHEST, 0.0);
        assert_eq!(e.alive(), 5);
        let mut items = Vec::new();
        e.draw(10.0, &mut items);
        assert_eq!(items.len(), 5);
        assert!(items.iter().all(|i| i.layer == Layer::Effect));
        e.update(1000.0);
        assert_eq!(e.alive(), 0, "every particle lives at most 300 ms");
    }

    #[test]
    fn a_bolt_flies_then_lands() {
        let mut e = effects();
        e.technique("fireball", (0.0, 0.0), Some((4.0, 0.0)), 0.0);
        assert_eq!(e.alive(), 5, "the cast at the user");
        let mut items = Vec::new();
        e.update(100.0);
        e.draw(100.0, &mut items);
        let head = items
            .iter()
            .find(|i| matches!(i.shape, Shape::Spark { size, .. } if size == 4.0));
        assert_eq!(
            head.map(|h| h.tile),
            Some((2.0, 0.0)),
            "halfway at half the flight"
        );
        e.update(250.0);
        assert!(e.bolts.is_empty());
        assert!(e.alive() >= 64, "the impact landed");
    }

    #[test]
    fn switched_off_shows_nothing() {
        let mut e = effects();
        e.enabled = false;
        e.event("hit", (0.0, 0.0), CHEST, 0.0);
        e.technique("fireball", (0.0, 0.0), Some((4.0, 0.0)), 0.0);
        assert_eq!(e.alive(), 0);
        assert!(e.bolts.is_empty());
    }

    #[test]
    fn particles_rest_on_the_ground() {
        let p = Particle {
            at: (0.0, 0.0),
            vel: (0.0, 0.0),
            lift: 10.0,
            rise: 0.0,
            gravity: 2000.0,
            born_ms: 0.0,
            life_ms: 1000.0,
            color: Rgba::WHITE,
            size: 2.0,
            glow: true,
        };
        let Some(ItemDesign {
            shape: Shape::Spark { lift, .. },
            ..
        }) = p.at_time(900.0)
        else {
            panic!("still alive");
        };
        assert_eq!(lift, 0.0);
        assert!(p.at_time(1000.0).is_none());
    }
}
