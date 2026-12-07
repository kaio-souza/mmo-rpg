//! Player homes and farming ([homes](../../../docs/player-homes.md)).
//!
//! A home is an instance zone that remembers: its owner enters it by using
//! the deed, and the plots keep what was planted in the owner's sheet.
//!
//! ```ron
//! // content/homes/cottage.ron
//! (zone: "cottage", deed: "cottage_deed", plot_sprite: "plot",
//!  plots: [(x: 503, y: 4), (x: 504, y: 4)])
//! // content/crops/wheat.ron
//! (seed: "wheat_seed", stages: ["wheat_1", "wheat_2", "wheat_ripe"],
//!  days_per_stage: 1, loot: "wheat_harvest", proficiency: "farming", xp: 20)
//! ```
//!
//! The texts are `home.<id>.plot` (an empty plot) and `crop.<id>.name`.
//! A crop moves one stage per `days_per_stage` world days, counted from the
//! day it was planted when the home is seen (never a timer): it never
//! dies, and the last stage is ripe.

use crate::npc::valid_id;
use base::{ItemId, LootTableId, ProficiencyId, TextId, TilePos, ZoneId};
use serde::{Deserialize, Serialize};

/// Most plots a home may have.
pub const MAX_PLOTS: usize = 64;
/// Most visitors a home may hold at once.
pub const MAX_VISITORS: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeDef {
    pub id: String,
    /// `home.<id>.plot`: what an empty plot is called.
    pub plot_name: TextId,
    /// The instance zone a copy of which is the home.
    pub zone: ZoneId,
    /// Using it takes its holder home.
    pub deed: ItemId,
    /// Tiles that take seeds, global coordinates, in order (the order is
    /// saved: plots are only appended).
    pub plots: Vec<TilePos>,
    pub plot_sprite: String,
    /// Furniture that may stand in it at once.
    pub max_furniture: u16,
    /// Visitors inside at once, besides the owner (0: no visits).
    pub max_visitors: u8,
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct HomeFile {
    /// The zone (with `instance`) a copy of which is the home.
    #[cfg_attr(feature = "editor", schemars(with = "crate::editor::ZoneRef"))]
    pub zone: String,
    /// The item that takes its holder home (bound to the character).
    #[cfg_attr(feature = "editor", schemars(with = "crate::editor::ItemRef"))]
    pub deed: String,
    /// Tiles that take seeds; only appended (what grows is saved by place).
    #[serde(default)]
    pub plots: Vec<TilePos>,
    /// Picture of an empty plot.
    #[cfg_attr(feature = "editor", schemars(with = "crate::editor::SpriteRef"))]
    pub plot_sprite: String,
    /// Furniture that may stand in it at once.
    #[serde(default = "forty")]
    pub max_furniture: u16,
    /// Visitors inside at once, besides the owner (0: no visits; at most 32).
    #[serde(default = "eight")]
    pub max_visitors: u8,
}

fn eight() -> u8 {
    8
}

fn forty() -> u16 {
    40
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CropDef {
    pub id: String,
    /// `crop.<id>.name`.
    pub name: TextId,
    /// The item planted (one is spent).
    pub seed: ItemId,
    /// A picture per stage; the last is ripe.
    pub stages: Vec<String>,
    /// World days in each stage before the last.
    pub days_per_stage: u16,
    /// What a harvest yields.
    pub loot: LootTableId,
    /// Raised by planting and harvesting.
    pub proficiency: ProficiencyId,
    /// Points of it needed to plant.
    pub min_points: u8,
    /// Base XP of a harvest.
    pub xp: u64,
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct CropFile {
    #[cfg_attr(feature = "editor", schemars(with = "crate::editor::ItemRef"))]
    pub seed: String,
    /// Pictures of the stages, the last one ripe (at least two).
    #[cfg_attr(feature = "editor", schemars(with = "Vec<crate::editor::SpriteRef>"))]
    pub stages: Vec<String>,
    #[serde(default = "one")]
    pub days_per_stage: u16,
    #[cfg_attr(feature = "editor", schemars(with = "crate::editor::LootTableRef"))]
    pub loot: String,
    #[cfg_attr(feature = "editor", schemars(with = "crate::editor::ProficiencyRef"))]
    pub proficiency: String,
    #[serde(default)]
    pub min_points: u8,
    #[serde(default)]
    pub xp: u64,
}

fn one() -> u16 {
    1
}

pub fn home_plot_key(id: &str) -> String {
    format!("home.{id}.plot")
}

pub fn crop_name_key(id: &str) -> String {
    format!("crop.{id}.name")
}

pub(crate) fn parse_home(id: &str, text: &str) -> Result<HomeFile, String> {
    if !valid_id(id) {
        return Err(format!("home id `{id}` must be [a-z0-9_]"));
    }
    let f: HomeFile = ron::from_str(text).map_err(|e| format!("{id}.ron: {e}"))?;
    if f.plots.len() > MAX_PLOTS {
        return Err(format!("plots: at most {MAX_PLOTS}"));
    }
    for (i, p) in f.plots.iter().enumerate() {
        if f.plots.iter().skip(i + 1).any(|q| q == p) {
            return Err(format!("plots: ({}, {}) twice", p.x, p.y));
        }
    }
    Ok(f)
}

pub(crate) fn parse_crop(id: &str, text: &str) -> Result<CropFile, String> {
    if !valid_id(id) {
        return Err(format!("crop id `{id}` must be [a-z0-9_]"));
    }
    let f: CropFile = ron::from_str(text).map_err(|e| format!("{id}.ron: {e}"))?;
    if f.stages.len() < 2 {
        return Err("stages: at least two (growing and ripe)".into());
    }
    if f.days_per_stage == 0 {
        return Err("days_per_stage: at least 1".into());
    }
    Ok(f)
}

impl CropDef {
    /// The stage reached on `today` by a crop planted on `planted` (world
    /// days); the last one is ripe.
    pub fn stage(&self, planted: u64, today: u64) -> usize {
        let days = today.saturating_sub(planted);
        let step = days / u64::from(self.days_per_stage.max(1));
        let last = self.stages.len().saturating_sub(1);
        usize::try_from(step).unwrap_or(usize::MAX).min(last)
    }

    pub fn ripe(&self, planted: u64, today: u64) -> bool {
        self.stage(planted, today) + 1 >= self.stages.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crop_grows_one_stage_per_period_and_stays_ripe() {
        let c = CropDef {
            id: "wheat".into(),
            name: TextId::new(0),
            seed: ItemId::new(0),
            stages: vec!["a".into(), "b".into(), "c".into()],
            days_per_stage: 2,
            loot: LootTableId::new(0),
            proficiency: ProficiencyId::new(0),
            min_points: 0,
            xp: 0,
        };
        assert_eq!(c.stage(10, 10), 0);
        assert_eq!(c.stage(10, 11), 0);
        assert_eq!(c.stage(10, 12), 1);
        assert!(!c.ripe(10, 13));
        assert!(c.ripe(10, 14));
        assert_eq!(c.stage(10, 1000), 2, "never past ripe, never dies");
        assert_eq!(c.stage(10, 5), 0, "a clock set back is day 0");
    }

    #[test]
    fn checks_files() {
        assert!(parse_crop("w", r#"(seed: "s", stages: ["a"], loot: "l", proficiency: "p")"#).is_err());
        assert!(
            parse_crop(
                "w",
                r#"(seed: "s", stages: ["a", "b"], loot: "l", proficiency: "p")"#
            )
            .is_ok()
        );
        assert!(
            parse_crop(
                "w",
                r#"(seed: "s", stages: ["a", "b"], days_per_stage: 0, loot: "l", proficiency: "p")"#
            )
            .is_err()
        );
        assert!(
            parse_home(
                "h",
                r#"(zone: "z", deed: "d", plot_sprite: "p", plots: [(x: 1, y: 1), (x: 1, y: 1)])"#
            )
            .is_err()
        );
    }
}
