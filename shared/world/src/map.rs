use base::{RegionId, TilePos};
use std::fmt;

/// Chunk side sent to the client (same as `protocol::CHUNK_SIZE`).
pub const CHUNK_SIZE: i32 = 32;
pub const CHUNK_TILES: usize = (CHUNK_SIZE * CHUNK_SIZE) as usize;
/// Bit set in a chunk tile word when the tile blocks movement; the low 13
/// bits are the floor (same encoding as `protocol::TILE_BLOCKS`).
pub const TILE_BLOCKS: u16 = 0x8000;
/// Bit set when the tile blocks sight (protocol 18,: the client
/// shades what the player cannot see).
pub const TILE_HIDES: u16 = 0x4000;
/// Bit set when a player can switch the tile (protocol 21,: a
/// brazier lit or put out).
pub const TILE_SWITCH: u16 = 0x2000;
/// Floor bits of a tile word.
pub const TILE_FLOOR: u16 = 0x1fff;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Tile {
    /// Floor sprite, 1..=0x1fff (`0` means nothing).
    pub floor: u16,
    pub blocks_movement: bool,
    pub blocks_sight: bool,
    pub region: RegionId,
    /// The floor a player switches this tile to (`0`: none); switching
    /// swaps the two, so the next switch brings the first one back.
    pub switch: u16,
}

impl Tile {
    /// The tile as a chunk word.
    pub fn word(&self) -> u16 {
        self.floor
            | if self.blocks_movement { TILE_BLOCKS } else { 0 }
            | if self.blocks_sight { TILE_HIDES } else { 0 }
            | if self.switch != 0 { TILE_SWITCH } else { 0 }
    }
}

/// The part of the world map one zone owns, in global coordinates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TileMap {
    origin: TilePos,
    width: i32,
    height: i32,
    tiles: Vec<Tile>,
    /// One bit per tile, set when it blocks sight: line of sight reads it
    /// at every step, and a bit set stays in cache where the tiles do not.
    /// What a tile blocks never changes (`switch` keeps it).
    hides: Vec<u64>,
    /// Per tile and quadrant ([`quadrant`]), how far sight is open: every
    /// other tile of the closed quadrant within this Chebyshev distance is on
    /// the map and hides nothing (up to 255). A line walk only visits tiles
    /// of one quadrant of each end, so a line no longer than that from
    /// either end is clear without a walk.
    open: Vec<[u8; 4]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapError {
    BadSize { width: i32, height: i32 },
    TileCount { expected: usize, got: usize },
    FloorTooLarge { floor: u16 },
}

impl fmt::Display for MapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadSize { width, height } => write!(f, "bad map size {width}x{height}"),
            Self::TileCount { expected, got } => write!(f, "map has {got} tiles, expected {expected}"),
            Self::FloorTooLarge { floor } => write!(f, "floor {floor} does not fit in 14 bits"),
        }
    }
}

impl std::error::Error for MapError {}

/// Quadrant of `(dx, dy)` in `open`: bit 0 for `dx < 0`, bit 1 for
/// `dy < 0`. A step along an axis is in two closed quadrants; either works.
pub(crate) fn quadrant(dx: i32, dy: i32) -> usize {
    usize::from(dx < 0) | (usize::from(dy < 0) << 1)
}

/// `open` of every tile, per quadrant. For quadrant `(ex, ey)` first the
/// Chebyshev distance `q` from each tile to the nearest tile of its closed
/// quadrant that hides or is off the map (0 on such a tile; else one more
/// than the least of its three neighbours toward the quadrant, one pass
/// from the far corner), then per tile the least `q` of those three
/// neighbours: the nearest hiding tile of the quadrant other than the tile
/// itself is one step past it.
fn open_around(width: i32, height: i32, hides: &[u64]) -> Vec<[u8; 4]> {
    let (w, h) = (width as i64, height as i64);
    let hidden = |x: i64, y: i64| {
        let i = (y * w + x) as usize;
        hides.get(i / 64).is_some_and(|b| b >> (i % 64) & 1 == 1)
    };
    let mut open = vec![[0u8; 4]; (w * h) as usize];
    let mut q = vec![0u16; (w * h) as usize];
    for (quad, (ex, ey)) in [(1i64, 1i64), (-1, 1), (1, -1), (-1, -1)].into_iter().enumerate() {
        let at = |q: &[u16], x: i64, y: i64| -> u16 {
            if x < 0 || y < 0 || x >= w || y >= h {
                0
            } else {
                q.get((y * w + x) as usize).copied().unwrap_or(0)
            }
        };
        let xs: Vec<i64> = if ex > 0 {
            (0..w).rev().collect()
        } else {
            (0..w).collect()
        };
        let ys: Vec<i64> = if ey > 0 {
            (0..h).rev().collect()
        } else {
            (0..h).collect()
        };
        for &y in &ys {
            for &x in &xs {
                let near = at(&q, x + ex, y)
                    .min(at(&q, x, y + ey))
                    .min(at(&q, x + ex, y + ey));
                let v = if hidden(x, y) { 0 } else { near.saturating_add(1) };
                if let Some(c) = q.get_mut((y * w + x) as usize) {
                    *c = v;
                }
                if let Some(o) = open.get_mut((y * w + x) as usize).and_then(|o| o.get_mut(quad)) {
                    *o = near.min(255) as u8;
                }
            }
        }
    }
    open
}

/// Largest side of a zone map.
const MAX_SIDE: i32 = 4096;

impl TileMap {
    /// `tiles` row by row (`y` then `x`).
    pub fn new(origin: TilePos, width: i32, height: i32, tiles: Vec<Tile>) -> Result<TileMap, MapError> {
        if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
            return Err(MapError::BadSize { width, height });
        }
        let expected = (width * height) as usize;
        if tiles.len() != expected {
            return Err(MapError::TileCount {
                expected,
                got: tiles.len(),
            });
        }
        if let Some(t) = tiles.iter().find(|t| (t.floor | t.switch) & !TILE_FLOOR != 0) {
            return Err(MapError::FloorTooLarge {
                floor: t.floor.max(t.switch),
            });
        }
        let mut hides = vec![0u64; tiles.len().div_ceil(64)];
        for (i, t) in tiles.iter().enumerate() {
            if t.blocks_sight
                && let Some(w) = hides.get_mut(i / 64)
            {
                *w |= 1 << (i % 64);
            }
        }
        let open = open_around(width, height, &hides);
        Ok(TileMap {
            origin,
            width,
            height,
            tiles,
            hides,
            open,
        })
    }

    pub fn origin(&self) -> TilePos {
        self.origin
    }

    pub fn width(&self) -> i32 {
        self.width
    }

    pub fn height(&self) -> i32 {
        self.height
    }

    pub fn contains(&self, p: TilePos) -> bool {
        self.index(p).is_some()
    }

    /// The tile at `index` (the inverse of `index`).
    pub(crate) fn pos_of(&self, index: usize) -> TilePos {
        let w = self.width as usize;
        TilePos::new(
            self.origin.x + (index % w) as i32,
            self.origin.y + (index / w) as i32,
        )
    }

    /// Number of tiles.
    pub(crate) fn len(&self) -> usize {
        self.tiles.len()
    }

    pub(crate) fn index(&self, p: TilePos) -> Option<usize> {
        let lx = p.x.checked_sub(self.origin.x)?;
        let ly = p.y.checked_sub(self.origin.y)?;
        if (0..self.width).contains(&lx) && (0..self.height).contains(&ly) {
            Some((ly * self.width + lx) as usize)
        } else {
            None
        }
    }

    pub fn tile(&self, p: TilePos) -> Option<&Tile> {
        self.tiles.get(self.index(p)?)
    }

    /// Outside the map blocks.
    pub fn blocks_movement(&self, p: TilePos) -> bool {
        self.tile(p).is_none_or(|t| t.blocks_movement)
    }

    /// `p` in this map's own coordinates, when it is on the map.
    pub(crate) fn local(&self, p: TilePos) -> Option<(i32, i32)> {
        self.index(p)?;
        Some((p.x - self.origin.x, p.y - self.origin.y))
    }

    /// `blocks_sight` for a tile already known to be on the map, in local
    /// coordinates (line of sight's inner loop).
    pub(crate) fn hides_local(&self, x: i32, y: i32) -> bool {
        let i = (y * self.width + x) as usize;
        self.hides.get(i / 64).is_none_or(|w| w >> (i % 64) & 1 == 1)
    }

    /// How far sight is open from a tile already known to be on the map,
    /// toward quadrant `quad` (see `open`).
    pub(crate) fn open_local(&self, x: i32, y: i32, quad: usize) -> u32 {
        self.open
            .get((y * self.width + x) as usize)
            .and_then(|o| o.get(quad))
            .map_or(0, |&o| u32::from(o))
    }

    /// Outside the map blocks.
    pub fn blocks_sight(&self, p: TilePos) -> bool {
        self.index(p)
            .and_then(|i| self.hides.get(i / 64).map(|w| w >> (i % 64) & 1 == 1))
            .unwrap_or(true)
    }

    pub fn region(&self, p: TilePos) -> Option<RegionId> {
        self.tile(p).map(|t| t.region)
    }

    /// Switches a tile that can be switched (its floor and `switch` trade
    /// places; what it blocks stays). The new word, or `None`.
    pub fn switch(&mut self, p: TilePos) -> Option<u16> {
        let i = self.index(p)?;
        let t = self.tiles.get_mut(i).filter(|t| t.switch != 0)?;
        std::mem::swap(&mut t.floor, &mut t.switch);
        Some(t.word())
    }

    /// Tile words of chunk `(cx, cy)` in global chunk coordinates; tiles
    /// outside this map are `0`.
    pub fn chunk_words(&self, cx: i32, cy: i32) -> Vec<u16> {
        let mut out = Vec::with_capacity(CHUNK_TILES);
        let (x0, y0) = (cx.saturating_mul(CHUNK_SIZE), cy.saturating_mul(CHUNK_SIZE));
        for ly in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let p = TilePos::new(x0.saturating_add(lx), y0.saturating_add(ly));
                out.push(self.tile(p).map_or(0, Tile::word));
            }
        }
        out
    }

    /// Chunks that overlap this map, row by row.
    pub fn chunks(&self) -> impl Iterator<Item = (i32, i32)> {
        let x0 = self.origin.x.div_euclid(CHUNK_SIZE);
        let y0 = self.origin.y.div_euclid(CHUNK_SIZE);
        let x1 = (self.origin.x + self.width - 1).div_euclid(CHUNK_SIZE);
        let y1 = (self.origin.y + self.height - 1).div_euclid(CHUNK_SIZE);
        (y0..=y1).flat_map(move |cy| (x0..=x1).map(move |cx| (cx, cy)))
    }

    /// Map from text rows, for tests and tools: `#` wall (blocks both),
    /// `+` glass (blocks movement only), anything else floor.
    pub fn from_rows(origin: TilePos, rows: &[&str]) -> Result<TileMap, MapError> {
        let height = rows.len() as i32;
        let width = rows.first().map_or(0, |r| r.chars().count()) as i32;
        let tiles = rows
            .iter()
            .flat_map(|r| r.chars())
            .map(|c| Tile {
                floor: 1,
                blocks_movement: c == '#' || c == '+',
                blocks_sight: c == '#',
                region: RegionId::new(0),
                switch: 0,
            })
            .collect();
        TileMap::new(origin, width, height, tiles)
    }
}

#[cfg(test)]
mod open_tests {
    use super::*;

    /// `open` against its definition, tile by tile, on a random map.
    #[test]
    fn open_is_the_nearest_hiding_tile_of_each_quadrant() {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let rows: Vec<String> = (0..13)
            .map(|_| {
                (0..17)
                    .map(|_| {
                        seed ^= seed << 13;
                        seed ^= seed >> 7;
                        seed ^= seed << 17;
                        if seed % 100 < 12 { '#' } else { '.' }
                    })
                    .collect()
            })
            .collect();
        let refs: Vec<&str> = rows.iter().map(String::as_str).collect();
        let m = TileMap::from_rows(TilePos::new(0, 0), &refs).unwrap();
        for y in 0..13 {
            for x in 0..17 {
                for (ex, ey) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
                    let mut want = u32::MAX;
                    for d in 1..40i32 {
                        let hit = (0..=d).any(|i| {
                            [(i, d), (d, i)].into_iter().any(|(a, b)| {
                                let p = TilePos::new(x + ex * a, y + ey * b);
                                m.blocks_sight(p)
                            })
                        });
                        if hit {
                            want = (d - 1) as u32;
                            break;
                        }
                    }
                    assert_eq!(
                        m.open_local(x, y, quadrant(ex, ey)),
                        want.min(255),
                        "({x}, {y}) toward ({ex}, {ey})"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn global_coordinates() {
        let m = TileMap::from_rows(TilePos::new(-2, 100), &["..#", "..."]).unwrap();
        assert!(!m.blocks_movement(TilePos::new(-2, 100)));
        assert!(m.blocks_movement(TilePos::new(0, 100)));
        assert!(m.blocks_movement(TilePos::new(1, 100))); // outside
        assert!(m.blocks_movement(TilePos::new(-2, 99)));
        assert!(m.contains(TilePos::new(0, 101)));
    }

    #[test]
    fn chunks_and_words() {
        let m = TileMap::from_rows(TilePos::new(-1, 0), &["#.", ".."]).unwrap();
        assert_eq!(m.chunks().collect::<Vec<_>>(), [(-1, 0), (0, 0)]);
        let w = m.chunk_words(-1, 0);
        assert_eq!(w.len(), CHUNK_TILES);
        assert_eq!(w[31], 1 | TILE_BLOCKS | TILE_HIDES); // global (-1, 0), a wall
        assert_eq!(w[31] & TILE_FLOOR, 1);
        assert_eq!(w[63], 1); // global (-1, 1)
        assert_eq!(w[0], 0);
        assert_eq!(m.chunk_words(0, 0)[0], 1);
    }

    #[test]
    fn a_switch_trades_floors_and_keeps_what_blocks() {
        let mut m = TileMap::from_rows(TilePos::new(0, 0), &["+."]).unwrap();
        assert_eq!(m.switch(TilePos::new(0, 0)), None, "nothing to switch");
        let brazier = Tile {
            floor: 6,
            switch: 19,
            blocks_movement: true,
            ..Tile::default()
        };
        let mut m = TileMap::new(TilePos::new(0, 0), 1, 1, vec![brazier]).unwrap();
        let p = TilePos::new(0, 0);
        assert_eq!(m.chunk_words(0, 0)[0], 6 | TILE_BLOCKS | TILE_SWITCH);
        assert_eq!(m.switch(p), Some(19 | TILE_BLOCKS | TILE_SWITCH));
        assert!(m.blocks_movement(p));
        assert_eq!(m.switch(p), Some(6 | TILE_BLOCKS | TILE_SWITCH), "and back");
        assert_eq!(m.switch(TilePos::new(5, 5)), None, "outside");
    }

    #[test]
    fn rejects_bad_maps() {
        assert!(TileMap::new(TilePos::new(0, 0), 0, 1, vec![]).is_err());
        assert!(TileMap::new(TilePos::new(0, 0), 2, 1, vec![Tile::default()]).is_err());
        let big = Tile {
            floor: 0x8000,
            ..Tile::default()
        };
        assert!(TileMap::new(TilePos::new(0, 0), 1, 1, vec![big]).is_err());
    }
}
