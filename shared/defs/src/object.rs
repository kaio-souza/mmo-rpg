//! Objects of several tiles: a house, a well, a stall ([scenery](../../../docs/scenery.md)).
//!
//! ```ron
//! // content/objects/house_small.ron
//! (sprite: "house_small", w: 3, h: 3, solid: ["xxx", "xxx", "x.x"], hides: true)
//! // content/zones/meadow/objects.ron
//! [(object: "house_small", pos: (x: 40, y: 12))]
//! ```
//!
//! `pos` is the footprint's top-left (smallest x and y) global tile. `solid`
//! has one string per row (`h` rows of `w` characters): `x` blocks walking
//! (and sight, with `hides`), `.` is free (a door, a yard). Without `solid`
//! every cell blocks. At load the blocking is merged into the zone's tiles,
//! so the simulation never knows objects exist ([D106](../../../docs/decisions.md)).

use crate::npc::valid_id;
use base::TilePos;
use serde::{Deserialize, Serialize};

/// Most tiles on a side of a footprint.
pub const MAX_OBJECT_SIDE: u8 = 8;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ObjectDef {
    /// Sprite name (`assets/sprites/objects/<name>.png`): as wide as
    /// `(w + h)` half tiles, its bottom edge on the footprint's front corner.
    #[cfg_attr(feature = "editor", schemars(with = "crate::editor::SpriteRef"))]
    pub sprite: String,
    /// Footprint, in tiles (1 to 8).
    pub w: u8,
    pub h: u8,
    /// One string per row: `x` blocks, `.` is free. Empty: all block.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub solid: Vec<String>,
    /// Blocking cells also block sight.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hides: bool,
    /// Drawn instead while the local player stands on a free cell of the
    /// footprint (a house with its roof and front wall cut away). Same size.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[cfg_attr(feature = "editor", schemars(with = "crate::editor::SpriteRef"))]
    pub inside: String,
    /// Drawn instead at night (lit windows). Same size.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[cfg_attr(feature = "editor", schemars(with = "crate::editor::SpriteRef"))]
    pub night: String,
}

impl ObjectDef {
    /// Does the cell at (`dx`, `dy`) of the footprint block?
    pub fn blocks(&self, dx: u8, dy: u8) -> bool {
        match self.solid.get(usize::from(dy)) {
            None => true,
            Some(row) => row.as_bytes().get(usize::from(dx)) != Some(&b'.'),
        }
    }

    /// Every problem of this definition.
    pub(crate) fn problems(&self) -> Vec<String> {
        let mut errs = Vec::new();
        for (what, name) in [
            ("sprite", &self.sprite),
            ("inside", &self.inside),
            ("night", &self.night),
        ] {
            if !(valid_id(name) || (name.is_empty() && what != "sprite")) {
                errs.push(format!("{what} must be a name in [a-z0-9_]"));
            }
        }
        if !(1..=MAX_OBJECT_SIDE).contains(&self.w) || !(1..=MAX_OBJECT_SIDE).contains(&self.h) {
            errs.push(format!("w and h go from 1 to {MAX_OBJECT_SIDE}"));
            return errs;
        }
        if !self.solid.is_empty() {
            if self.solid.len() != usize::from(self.h) {
                errs.push(format!("solid needs {} rows (h)", self.h));
            }
            for (i, row) in self.solid.iter().enumerate() {
                if row.len() != usize::from(self.w) || !row.bytes().all(|b| b == b'x' || b == b'.') {
                    errs.push(format!("solid row {i}: {} characters, `x` or `.`", self.w));
                }
            }
        }
        errs
    }
}

/// One object placed in a zone (`zones/<zone>/objects.ron`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ObjectSpawn {
    #[cfg_attr(feature = "editor", schemars(with = "crate::editor::ObjectRef"))]
    pub object: String,
    /// Top-left tile of the footprint, global coordinates.
    pub pos: TilePos,
}

/// An object standing in a zone, as the client draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedObject {
    pub object: String,
    pub sprite: String,
    /// Empty: none (see [`ObjectDef::inside`]).
    pub inside: String,
    /// Empty: none (see [`ObjectDef::night`]).
    pub night: String,
    pub pos: TilePos,
    pub w: u8,
    pub h: u8,
}

pub(crate) fn parse_object(text: &str) -> Result<ObjectDef, String> {
    ron::from_str(text).map_err(|e| e.to_string())
}

pub(crate) fn parse_spawns(text: &str) -> Result<Vec<ObjectSpawn>, String> {
    ron::from_str(text).map_err(|e| format!("objects.ron: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(solid: &[&str]) -> ObjectDef {
        ObjectDef {
            sprite: "house".into(),
            w: 3,
            h: 2,
            solid: solid.iter().map(|s| (*s).to_owned()).collect(),
            hides: true,
            inside: String::new(),
            night: String::new(),
        }
    }

    #[test]
    fn solid_rows_say_what_blocks() {
        let d = def(&["xxx", "x.x"]);
        assert!(d.problems().is_empty());
        assert!(d.blocks(0, 0) && d.blocks(2, 1));
        assert!(!d.blocks(1, 1), "the door is free");
        assert!(def(&[]).blocks(1, 1), "no rows: all block");
    }

    #[test]
    fn a_wrong_shape_is_refused() {
        assert_eq!(def(&["xxx"]).problems().len(), 1, "one row, two needed");
        assert!(!def(&["xxx", "xx?"]).problems().is_empty());
        let mut big = def(&[]);
        big.w = 9;
        assert!(!big.problems().is_empty());
    }
}
