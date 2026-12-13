//! Visual effects: bursts of small glowing particles for what happens
//! in a fight. The client fires the events ([`EFFECT_EVENTS`]); which burst
//! each one shows is data, `assets/effects.ron`, edited on the editor's
//! Effects screen ([game feel](../../../docs/game-feel.md)).
//!
//! ```ron
//! (
//!     bursts: {
//!         "spark": (count: 8, colors: ["#ffe7a3", "#ffffff"], size: 3,
//!                   speed: 150, rise: 60, gravity: 300, life: 350, glow: true),
//!     },
//!     events: { "hit": "spark" },
//!     techniques: {
//!         "firebolt": (cast: "", bolt: "embers", impact: "fire_burst", travel: 300),
//!     },
//! )
//! ```
//!
//! Pure picture: nothing here reaches the simulation. An event with no
//! line shows nothing; a technique without a line shows the events alone.

use crate::npc::valid_id;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// The moments the client shows a burst for, in the order the editor lists them.
/// Append only: a game's file names them.
pub const EFFECT_EVENTS: [&str; 7] = ["hit", "crit", "miss", "death", "heal", "revive", "buff"];
/// Most particles in one burst.
pub const MAX_BURST_COUNT: u16 = 64;
/// Most colours one burst picks from.
pub const MAX_BURST_COLORS: usize = 8;
/// Largest particle, in pixels at zoom 1.
pub const MAX_BURST_SIZE: u8 = 16;
/// Fastest spread, in hundredths of a tile per second.
pub const MAX_BURST_SPEED: u16 = 1000;
/// Strongest upward (or downward) start, in pixels per second.
pub const MAX_BURST_RISE: i16 = 400;
/// Strongest pull down, in pixels per second per second.
pub const MAX_BURST_GRAVITY: u16 = 2000;
/// Shortest and longest life of a particle, in ms.
pub const BURST_LIFE: (u16, u16) = (50, 3000);
/// Longest flight of a technique's bolt, in ms.
pub const MAX_BOLT_TRAVEL: u16 = 2000;

/// One burst: particles thrown from a point, fading as they fall.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Burst {
    /// Particles thrown at once (1 to [`MAX_BURST_COUNT`]).
    pub count: u16,
    /// `#rrggbb`, one picked per particle.
    pub colors: Vec<String>,
    /// Particle size in pixels at zoom 1.
    pub size: u8,
    /// Spread over the ground, in hundredths of a tile per second.
    pub speed: u16,
    /// Start upward in pixels per second (negative: downward).
    #[serde(default)]
    pub rise: i16,
    /// Pull down in pixels per second per second.
    #[serde(default)]
    pub gravity: u16,
    /// Life of a particle in ms; it fades out over it.
    pub life: u16,
    /// Drawn at full brightness whatever the light (sparks, magic);
    /// `false`: lit like the world (dust, blood).
    #[serde(default = "yes")]
    pub glow: bool,
}

fn yes() -> bool {
    true
}

/// What one technique shows; each a name of `bursts`, empty for none.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TechniqueEffects {
    /// At the user, when it is used.
    #[serde(default)]
    pub cast: String,
    /// Thrown again and again along the flight from user to target.
    #[serde(default)]
    pub bolt: String,
    /// Where it lands.
    #[serde(default)]
    pub impact: String,
    /// Flight time of the bolt in ms (0: no flight, the impact at once).
    #[serde(default)]
    pub travel: u16,
}

/// `assets/effects.ron`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EffectConfig {
    #[serde(default)]
    pub bursts: BTreeMap<String, Burst>,
    /// Event ([`EFFECT_EVENTS`]) -> a name of `bursts`.
    #[serde(default)]
    pub events: BTreeMap<String, String>,
    /// Technique id -> what it shows.
    #[serde(default)]
    pub techniques: BTreeMap<String, TechniqueEffects>,
}

/// `#rrggbb` as `0xRRGGBB`.
pub fn parse_hex_color(s: &str) -> Option<u32> {
    let hex = s.strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

impl EffectConfig {
    /// Reads the text of an `effects.ron`; checks nothing but the format.
    pub fn parse(text: &str) -> Result<EffectConfig, String> {
        ron::from_str(text).map_err(|e| format!("effects.ron: {e}"))
    }

    /// Every error; empty when the file may be written.
    pub fn check(&self) -> Vec<String> {
        let mut errs = Vec::new();
        for (name, b) in &self.bursts {
            let at = format!("burst `{name}`");
            if !valid_id(name) {
                errs.push(format!("{at}: the name must be [a-z0-9_]"));
            }
            if b.count == 0 || b.count > MAX_BURST_COUNT {
                errs.push(format!("{at}: count goes from 1 to {MAX_BURST_COUNT}"));
            }
            if b.colors.is_empty() || b.colors.len() > MAX_BURST_COLORS {
                errs.push(format!("{at}: 1 to {MAX_BURST_COLORS} colours"));
            }
            for c in b.colors.iter().filter(|c| parse_hex_color(c).is_none()) {
                errs.push(format!("{at}: colour `{c}` is not #rrggbb"));
            }
            if b.size == 0 || b.size > MAX_BURST_SIZE {
                errs.push(format!("{at}: size goes from 1 to {MAX_BURST_SIZE}"));
            }
            if b.speed > MAX_BURST_SPEED {
                errs.push(format!("{at}: speed goes from 0 to {MAX_BURST_SPEED}"));
            }
            if b.rise.unsigned_abs() > MAX_BURST_RISE.unsigned_abs() {
                errs.push(format!(
                    "{at}: rise goes from -{MAX_BURST_RISE} to {MAX_BURST_RISE}"
                ));
            }
            if b.gravity > MAX_BURST_GRAVITY {
                errs.push(format!("{at}: gravity goes from 0 to {MAX_BURST_GRAVITY}"));
            }
            if !(BURST_LIFE.0..=BURST_LIFE.1).contains(&b.life) {
                errs.push(format!(
                    "{at}: life goes from {} to {} ms",
                    BURST_LIFE.0, BURST_LIFE.1
                ));
            }
        }
        for (id, burst) in &self.events {
            if !EFFECT_EVENTS.contains(&id.as_str()) {
                errs.push(format!(
                    "event `{id}`: no such event (one of {})",
                    EFFECT_EVENTS.join(", ")
                ));
            }
            if !self.bursts.contains_key(burst) {
                errs.push(format!("event `{id}`: no burst `{burst}`"));
            }
        }
        for (id, t) in &self.techniques {
            let at = format!("technique `{id}`");
            for name in [&t.cast, &t.bolt, &t.impact] {
                if !name.is_empty() && !self.bursts.contains_key(name) {
                    errs.push(format!("{at}: no burst `{name}`"));
                }
            }
            if t.travel > MAX_BOLT_TRAVEL {
                errs.push(format!("{at}: travel goes from 0 to {MAX_BOLT_TRAVEL} ms"));
            }
        }
        errs
    }

    /// Errors of technique ids the content does not have.
    pub fn check_refs<'a>(&self, techniques: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        let known: BTreeSet<&str> = techniques.into_iter().collect();
        self.techniques
            .keys()
            .filter(|t| !known.contains(t.as_str()))
            .map(|t| format!("technique `{t}`: no such technique in content/"))
            .collect()
    }

    /// The file in a fixed layout, one entry per line, so a change reads
    /// well in a diff.
    pub fn to_ron(&self) -> String {
        let mut out = String::from(
            "// Bursts of particles for what happens in a fight; edit on the editor's Effects screen.\n(\n    bursts: {\n",
        );
        for (name, b) in &self.bursts {
            let colors: Vec<String> = b.colors.iter().map(|c| format!("\"{c}\"")).collect();
            let _ = writeln!(
                out,
                "        \"{name}\": (count: {}, colors: [{}], size: {}, speed: {}, rise: {}, gravity: {}, life: {}, glow: {}),",
                b.count,
                colors.join(", "),
                b.size,
                b.speed,
                b.rise,
                b.gravity,
                b.life,
                b.glow
            );
        }
        out.push_str("    },\n    events: {\n");
        for (id, burst) in &self.events {
            let _ = writeln!(out, "        \"{id}\": \"{burst}\",");
        }
        out.push_str("    },\n    techniques: {\n");
        for (id, t) in &self.techniques {
            let _ = writeln!(
                out,
                "        \"{id}\": (cast: \"{}\", bolt: \"{}\", impact: \"{}\", travel: {}),",
                t.cast, t.bolt, t.impact, t.travel
            );
        }
        out.push_str("    },\n)\n");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spark() -> Burst {
        Burst {
            count: 8,
            colors: vec!["#ffe7a3".into()],
            size: 3,
            speed: 150,
            rise: 60,
            gravity: 300,
            life: 350,
            glow: true,
        }
    }

    #[test]
    fn a_good_file_round_trips() {
        let mut c = EffectConfig::default();
        c.bursts.insert("spark".into(), spark());
        c.events.insert("hit".into(), "spark".into());
        c.techniques.insert(
            "firebolt".into(),
            TechniqueEffects {
                bolt: "spark".into(),
                impact: "spark".into(),
                travel: 300,
                ..TechniqueEffects::default()
            },
        );
        assert!(c.check().is_empty(), "{:?}", c.check());
        assert_eq!(EffectConfig::parse(&c.to_ron()).unwrap(), c);
        assert_eq!(c.check_refs(["firebolt"]).len(), 0);
        assert_eq!(c.check_refs(["cleave"]).len(), 1);
    }

    #[test]
    fn reports_every_problem() {
        let mut c = EffectConfig::default();
        let mut bad = spark();
        bad.count = 0;
        bad.colors = vec!["red".into()];
        bad.size = 40;
        bad.life = 9000;
        c.bursts.insert("Bad".into(), bad);
        c.events.insert("explode".into(), "none".into());
        c.techniques.insert(
            "x".into(),
            TechniqueEffects {
                cast: "none".into(),
                travel: 5000,
                ..TechniqueEffects::default()
            },
        );
        // name, count, colour, size, life; event name and burst; cast, travel.
        assert_eq!(c.check().len(), 9, "{:?}", c.check());
    }

    #[test]
    fn the_shipped_files_are_good() {
        // The kit's default and every game's own file, when it has one.
        let mut files = vec![("kit".to_owned(), kit::text("effects.ron").unwrap().to_owned())];
        for game in ["../../templates/new-game", "../../examples/everyday-system"] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(game)
                .join("assets/effects.ron");
            #[allow(clippy::disallowed_methods)]
            if let Ok(text) = std::fs::read_to_string(&path) {
                files.push((game.to_owned(), text));
            }
        }
        for (game, text) in files {
            let c = EffectConfig::parse(&text).unwrap();
            assert!(c.check().is_empty(), "{game}: {:?}", c.check());
            assert_eq!(c.to_ron(), text, "{game}: not in the fixed layout");
        }
    }
}
