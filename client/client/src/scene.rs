//! `WorldState` → draw list. Phase 6b: floors, walls and beings come from
//! the sprite sheet by name (`graphics`, `assets/tiles.ron`); anything
//! without an image keeps the flat test look, so a missing file never hides
//! the game.
//!
//! Phase 10: the lights of the frame too: shining floors and sprites (drawn
//! glowing) and the light the player carries.
//!
//! Ground the player cannot see (beyond the view radius or behind
//! what blocks sight, the server's own rule) is drawn shaded, so a monster
//! that vanishes there plainly went out of sight. The ground takes it from
//! a sight mask the renderer blends between tile centers (a soft edge, not
//! tile steps); walls and glowing tiles take the same smoothed value as a
//! tint. When the sight changes (a step) the old mask fades into the new
//! one along the step being drawn, so the edge glides with the player
//! instead of jumping a tile.

use crate::graphics::{Graphics, Pose, TileLook};
use base::TilePos;
use client_render::{
    Camera, ItemDesign, Layer, PointLight, RenderConfig, Rgba, Shape, SightMask, Sprite, visible_tiles,
};
use client_state::WorldState;
use protocol::{EntityKind, TILE_BLOCKS, TILE_FLOOR};

const FLOOR: Rgba = Rgba::new(0.22, 0.30, 0.21, 1.0);
const WALL: Rgba = Rgba::new(0.45, 0.42, 0.40, 1.0);
const ME: Rgba = Rgba::new(0.35, 0.85, 0.45, 1.0);
const PLAYER: Rgba = Rgba::new(0.35, 0.60, 0.95, 1.0);
const NPC: Rgba = Rgba::new(0.90, 0.45, 0.35, 1.0);
const MONSTER: Rgba = Rgba::new(0.75, 0.20, 0.65, 1.0);
const DESTINATION: Rgba = Rgba::new(1.0, 0.9, 0.3, 0.8);
const TARGET: Rgba = Rgba::new(0.95, 0.25, 0.2, 0.9);
/// Multiplies a being's colours for a moment after a hit.
const HIT_FLASH: Rgba = Rgba::new(1.0, 0.35, 0.35, 1.0);
/// `0xRRGGBB` as a tint.
fn rgba(c: u32) -> Rgba {
    let ch = |s: u32| ((c >> s) & 0xff) as f32 / 255.0;
    Rgba::new(ch(16), ch(8), ch(0), 1.0)
}

/// What unseen ground is multiplied by: darker and a little cold.
const FOG: Rgba = Rgba::new(0.42, 0.44, 0.55, 1.0);

/// Blank tiles around the square of sight, so the blur fades out inside
/// the mask and anything past it reads as unseen.
const FOG_BORDER: i32 = 2;

/// Which tiles around the player are in sight, worked out again only when
/// the player's tile, the terrain or the radius changes.
#[derive(Default)]
pub struct Fog {
    key: Option<(TilePos, usize, u16)>,
    center: TilePos,
    radius: i32,
    seen: Vec<bool>,
    /// The same, blurred (0..=255), with `FOG_BORDER` blank tiles around.
    mask: Option<SightMask>,
    /// What was shown when the sight last changed: it fades into `mask`.
    before: Option<SightMask>,
    /// What is drawn this frame: `before` and `mask` blended.
    shown: Option<SightMask>,
}

impl Fog {
    fn update(&mut self, state: &WorldState, now_ms: f64) {
        let Some((me, progress)) = state.me().map(|e| (e.pos, e.step_progress(now_ms))) else {
            self.key = None;
            return;
        };
        let key = (me, state.chunk_count(), state.view_radius());
        if self.key != Some(key) {
            self.key = Some(key);
            self.before = self.shown.take();
            self.recompute(state, me);
        }
        self.blend(progress);
    }

    fn recompute(&mut self, state: &WorldState, me: TilePos) {
        self.center = me;
        self.radius = i32::from(state.view_radius());
        let side = 2 * self.radius + 1;
        self.seen.clear();
        for dy in -self.radius..=self.radius {
            for dx in -self.radius..=self.radius {
                self.seen.push(state.sees(me, TilePos::new(me.x + dx, me.y + dy)));
            }
        }
        debug_assert_eq!(self.seen.len(), (side * side) as usize);
        self.mask = Some(self.blurred());
    }

    /// `before` toward `mask` by `t` (0..=1), each read on the new square;
    /// outside the old square counts as unseen.
    fn blend(&mut self, t: f64) {
        let Some(to) = &self.mask else {
            self.shown = None;
            return;
        };
        let from = self.before.as_ref().filter(|_| t < 1.0);
        let Some(from) = from else {
            self.before = None;
            if self.shown.as_ref() != Some(to) {
                self.shown = Some(to.clone());
            }
            return;
        };
        let side = to.side as i32;
        let (fside, k) = (from.side as i32, t as f32);
        let mut seen = Vec::with_capacity(to.seen.len());
        for dy in 0..side {
            for dx in 0..side {
                let (x, y) = (to.origin.x + dx - from.origin.x, to.origin.y + dy - from.origin.y);
                let old = if (0..fside).contains(&x) && (0..fside).contains(&y) {
                    f32::from(from.seen[(y * fside + x) as usize])
                } else {
                    0.0
                };
                let new = f32::from(to.seen[(dy * side + dx) as usize]);
                seen.push((old + (new - old) * k).round() as u8);
            }
        }
        self.shown = Some(SightMask {
            origin: to.origin,
            side: to.side,
            seen,
            shade: to.shade,
        });
    }

    /// The seen tiles as bytes, softened by a 3×3 [1 2 1] blur so the edge
    /// fades over about two tiles.
    fn blurred(&self) -> SightMask {
        let r = self.radius + FOG_BORDER;
        let side = 2 * r + 1;
        let raw = |dx: i32, dy: i32| -> u32 {
            u32::from(self.sees(TilePos::new(self.center.x + dx, self.center.y + dy))) * 255
        };
        let mut seen = Vec::with_capacity((side * side) as usize);
        for dy in -r..=r {
            for dx in -r..=r {
                let mut sum = 0;
                for (oy, wy) in [(-1, 1), (0, 2), (1, 1)] {
                    for (ox, wx) in [(-1, 1), (0, 2), (1, 1)] {
                        sum += raw(dx + ox, dy + oy) * wx * wy;
                    }
                }
                seen.push(u8::try_from(sum / 16).unwrap_or(u8::MAX));
            }
        }
        SightMask {
            origin: TilePos::new(self.center.x - r, self.center.y - r),
            side: side as u32,
            seen,
            shade: FOG,
        }
    }

    /// For the renderer: `None` when sight is not known (all seen).
    pub fn mask(&self) -> Option<&SightMask> {
        self.shown
            .as_ref()
            .filter(|_| self.key.is_some() && self.radius > 0)
    }

    /// Tint of a standing tile (wall, glow): the smoothed sight at it.
    fn tint(&self, p: TilePos) -> Rgba {
        let Some(m) = self.mask() else {
            return Rgba::WHITE;
        };
        let (dx, dy) = (p.x - m.origin.x, p.y - m.origin.y);
        let side = m.side as i32;
        let k = if (0..side).contains(&dx) && (0..side).contains(&dy) {
            f32::from(m.seen[(dy * side + dx) as usize]) / 255.0
        } else {
            0.0
        };
        let mix = |fog: f32| fog + (1.0 - fog) * k;
        Rgba::new(mix(FOG.r), mix(FOG.g), mix(FOG.b), 1.0)
    }

    /// Not known (no player yet or no radius): everything is seen.
    fn sees(&self, p: TilePos) -> bool {
        if self.key.is_none() || self.radius == 0 {
            return true;
        }
        let (dx, dy) = (p.x - self.center.x, p.y - self.center.y);
        if dx.abs() > self.radius || dy.abs() > self.radius {
            return false;
        }
        let side = 2 * self.radius + 1;
        let i = (dy + self.radius) * side + dx + self.radius;
        usize::try_from(i)
            .ok()
            .and_then(|i| self.seen.get(i))
            .copied()
            .unwrap_or(false)
    }
}

/// Up to four seconds of offset per tile, the same every frame.
fn scatter(x: i32, y: i32) -> f64 {
    let h = (x as u32).wrapping_mul(0x9e37_79b9) ^ (y as u32).wrapping_mul(0x85eb_ca6b);
    f64::from(h >> 24) / 64.0
}

/// A hash of the tile and a salt: the same on every client and every frame.
fn tile_hash(x: i32, y: i32, salt: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b9)
        ^ (y as u32).wrapping_mul(0x85eb_ca6b)
        ^ salt.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^ (h >> 13)
}

/// The sprite of a floor at a tile: its own or one of its variants.
fn variant_of(look: &TileLook, x: i32, y: i32) -> &str {
    if look.variants.is_empty() {
        return &look.sprite;
    }
    let n = look.variants.len() + 1;
    match tile_hash(x, y, 1) as usize % n {
        0 => &look.sprite,
        i => look.variants.get(i - 1).map_or(&look.sprite, String::as_str),
    }
}

/// What lies under a standing tile: its `ground`, else the commonest flat
/// floor among the four neighbours.
fn ground_of<'a>(
    state: &WorldState,
    gfx: &'a Graphics,
    look: Option<&'a TileLook>,
    p: TilePos,
) -> Option<&'a TileLook> {
    if let Some(g) = look.and_then(|l| l.ground.as_deref())
        && let Some(l) = gfx.tile_named(g)
    {
        return Some(l);
    }
    let mut seen: Vec<(u16, u8)> = Vec::new();
    for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
        let Some(w) = state.tile(TilePos::new(p.x + dx, p.y + dy)) else {
            continue;
        };
        let f = w & TILE_FLOOR;
        let flat = gfx.tile(f).is_some_and(|l| !l.wall && !l.sprite.is_empty());
        if !flat {
            continue;
        }
        match seen.iter_mut().find(|(k, _)| *k == f) {
            Some((_, n)) => *n += 1,
            None => seen.push((f, 1)),
        }
    }
    // The first neighbour wins a tie.
    let best = seen.iter().fold(None::<(u16, u8)>, |b, &c| match b {
        Some(x) if x.1 >= c.1 => Some(x),
        _ => Some(c),
    })?;
    gfx.tile(best.0)
}

/// The column `k` of an object's sprite, drawn at the footprint cell that
/// stands in front of it, so a player behind a house is hidden by it and a
/// player at its door is not ([D106]).
struct Footprint {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Footprint {
    /// The cell whose depth sorts a column centred `u` diagonals from the
    /// footprint's origin diagonal: the nearest to the viewer on that line.
    fn front_cell(&self, u: f32) -> (i32, i32) {
        let mut best: Option<((i32, i32), f32)> = None;
        for dy in 0..self.h {
            for dx in 0..self.w {
                let (tx, ty) = (self.x + dx, self.y + dy);
                let d = ((tx - ty) as f32 - u).abs();
                let better = match best {
                    None => true,
                    Some(((bx, by), bd)) => {
                        if (d - bd).abs() < 0.5 && d <= 0.5 + 1e-3 && bd <= 0.5 + 1e-3 {
                            tx + ty > bx + by
                        } else {
                            d < bd
                        }
                    }
                };
                if better {
                    best = Some(((tx, ty), d));
                }
            }
        }
        best.map_or((self.x, self.y), |b| b.0)
    }
}

/// A chimney to puff this frame: the effect starts at `tile`, every
/// `every_ms`; `key` tells one chimney from another.
pub struct Smoke {
    pub key: (i32, i32),
    pub tile: (f32, f32),
    pub effect: String,
    pub lift: f32,
    pub every_ms: u32,
}

/// Draws an object of several tiles as sprite columns, each sorted by the
/// depth of the cell in front of it.
fn push_object(
    items: &mut Vec<ItemDesign>,
    (lights, smokes): (&mut Vec<PointLight>, &mut Vec<Smoke>),
    (cfg, gfx, fog): (&RenderConfig, &Graphics, &Fog),
    o: &protocol::ChunkObject,
    (secs, night, inside): (f64, bool, bool),
) {
    let (hw, hh) = (cfg.tile_w / 2.0, cfg.tile_h / 2.0);
    let fp = Footprint {
        x: o.x,
        y: o.y,
        w: i32::from(o.w),
        h: i32::from(o.h),
    };
    // Footprint centre in tiles and on the world plane.
    let (cx, cy) = (
        o.x as f32 + (f32::from(o.w) - 1.0) / 2.0,
        o.y as f32 + (f32::from(o.h) - 1.0) / 2.0,
    );
    let foot = ((cx - cy) * hw, (cx + cy) * hh);
    let bottom = foot.1 + (f32::from(o.w) + f32::from(o.h)) * hh / 2.0;
    let tint = fog.tint(TilePos::new(cx.round() as i32, cy.round() as i32));
    // Cut away while the player is inside; lit windows at night.
    let cutaway = inside && !o.inside.is_empty();
    let name = if cutaway {
        &o.inside
    } else if night && !o.night.is_empty() {
        &o.night
    } else {
        &o.sprite
    };
    let Some((fw, fh, cols)) = gfx.columns(name, tint, Pose::still(secs), hw) else {
        return;
    };
    for (k, mut s) in cols.into_iter().enumerate() {
        let left = k as f32 * hw;
        let mid = left + s.size.0 / 2.0 - fw / 2.0;
        // The interior is the floor under whoever is inside: sorted at the
        // back corner, never over the player.
        let (tx, ty) = if cutaway {
            (o.x, o.y)
        } else {
            fp.front_cell(cx - cy + mid / hw)
        };
        let cell = ((tx - ty) as f32 * hw, (tx + ty) as f32 * hh);
        s.anchor = (s.size.0 / 2.0 - (foot.0 + mid - cell.0), fh - (bottom - cell.1));
        items.push(ItemDesign {
            shape: Shape::Sprite(s),
            tile: (tx as f32, ty as f32),
            layer: Layer::Object,
        });
    }
    if let Some(l) = gfx.sprite_light(&o.sprite) {
        lights.push(PointLight {
            tile: (cx, cy),
            radius: l.radius,
            color: l.rgba(),
        });
    }
    // Smoke from the chimney, except in the cut-away view of the inside.
    if let Some(m) = gfx.sprite_smoke(&o.sprite).filter(|_| !cutaway) {
        smokes.push(Smoke {
            key: (o.x, o.y),
            tile: (cx + m.at.0, cy + m.at.1),
            effect: m.effect.clone(),
            lift: m.lift,
            every_ms: m.every_ms,
        });
    }
}

fn shade(c: Rgba, k: Rgba) -> Rgba {
    Rgba::new(c.r * k.r, c.g * k.g, c.b * k.b, c.a)
}

#[allow(clippy::too_many_arguments)]
pub fn build(
    state: &WorldState,
    cfg: &RenderConfig,
    cam: &Camera,
    now_ms: f64,
    destination: Option<TilePos>,
    target: Option<base::EntityId>,
    (gfx, night, weather, juice): (&Graphics, bool, Option<u8>, &crate::juice::Juice),
    (items, lights, fog): (&mut Vec<ItemDesign>, &mut Vec<PointLight>, &mut Fog),
    smokes: &mut Vec<Smoke>,
) {
    items.clear();
    lights.clear();
    smokes.clear();
    fog.update(state, now_ms);
    let (lo, hi) = visible_tiles(cfg, cam, 2);
    for y in lo.y..=hi.y {
        for x in lo.x..=hi.x {
            let Some(word) = state.tile(TilePos::new(x, y)) else {
                continue;
            };
            let tile = (x as f32, y as f32);
            let blocks = word & TILE_BLOCKS != 0;
            let look = gfx.tile(word & TILE_FLOOR);
            let wall = look.map_or(blocks, |l| l.wall);
            // A fire put out by day shows its own sprite, without light.
            let by_day = look.and_then(|l| l.day_sprite.as_deref()).filter(|_| !night);
            // Rain and snow have their own look of a tile, when it has one.
            let by_weather = look.and_then(|l| match weather {
                Some(0) => l.rain_sprite.as_deref(),
                Some(1) => l.snow_sprite.as_deref(),
                _ => None,
            });
            let shine = look.and_then(|l| l.light).filter(|_| by_day.is_none());
            // The ground is shaded by the renderer from the sight mask;
            // walls and glowing tiles skip it and are tinted here.
            let tint = if wall || shine.is_some() {
                fog.tint(TilePos::new(x, y))
            } else {
                Rgba::WHITE
            };
            // Animated scenery (fire, water): each tile a little out of step.
            let pose = Pose::still(now_ms / 1000.0 + scatter(x, y));
            let sprite = look.and_then(|l| {
                let name = by_day.or(by_weather).unwrap_or_else(|| variant_of(l, x, y));
                gfx.sprite_at(name, tint, pose)
            });
            if let Some(l) = shine {
                lights.push(PointLight {
                    tile,
                    radius: l.radius,
                    color: l.rgba(),
                });
            }
            let shape = match sprite {
                Some(s) if shine.is_some() => Shape::Glow(s),
                Some(s) => Shape::Sprite(s),
                None if wall => Shape::Wall(shade(WALL, tint)),
                None => Shape::Floor(shade(FLOOR, tint)),
            };
            // A standing tile still needs ground under it.
            if wall && sprite.is_some() {
                let under = ground_of(state, gfx, look, TilePos::new(x, y))
                    .and_then(|g| gfx.sprite_at(variant_of(g, x, y), Rgba::WHITE, Pose::still(0.0)));
                items.push(ItemDesign {
                    shape: under.map_or(Shape::Floor(FLOOR), Shape::Sprite),
                    tile,
                    layer: Layer::Floor,
                });
            }
            let layer = if wall { Layer::Object } else { Layer::Floor };
            items.push(ItemDesign { shape, tile, layer });
            // Soft edges where a neighbouring floor meets this one.
            if let (Some(l), false) = (look, wall) {
                for b in &l.blends {
                    let mut mask = 0u32;
                    for (bit, (dx, dy)) in [(1, (0, -1)), (2, (1, 0)), (4, (0, 1)), (8, (-1, 0))] {
                        let near = state.tile(TilePos::new(x + dx, y + dy)).map(|w| w & TILE_FLOOR);
                        if near == Some(b.neighbour) {
                            mask |= bit;
                        }
                    }
                    if mask != 0
                        && let Some(s) =
                            gfx.frame_at(&b.sprite, mask, Rgba::WHITE, now_ms / 1000.0 + scatter(x, y))
                    {
                        items.push(ItemDesign {
                            shape: Shape::Sprite(s),
                            tile,
                            layer: Layer::Floor,
                        });
                    }
                }
            }
            // Decoration over a flat floor: it never blocks and no rule sees it.
            if let (Some(l), false, false) = (look, wall, blocks) {
                for (i, d) in l.scatter.iter().enumerate() {
                    let roll = tile_hash(x, y, 16 + i as u32) % 1000;
                    if roll < u32::from(d.permille) {
                        if let Some(s) = gfx.sprite_at(&d.sprite, Rgba::WHITE, Pose::still(0.0)) {
                            items.push(ItemDesign {
                                shape: Shape::Sprite(s),
                                tile,
                                layer: Layer::Floor,
                            });
                        }
                        break;
                    }
                }
            }
        }
    }
    for o in state.objects() {
        let reach = i32::from(o.w.max(o.h));
        if o.x + reach >= lo.x - 8 && o.x <= hi.x + 8 && o.y + reach >= lo.y - 8 && o.y <= hi.y + 8 {
            let inside = state.me().is_some_and(|m| {
                let p = m.pos;
                p.x >= o.x && p.x < o.x + i32::from(o.w) && p.y >= o.y && p.y < o.y + i32::from(o.h)
            });
            push_object(
                items,
                (lights, smokes),
                (cfg, gfx, fog),
                o,
                (now_ms / 1000.0, night, inside),
            );
        }
    }
    let me = state.my_id();
    for e in state.entities() {
        let (x, y) = e.visual_pos(now_ms);
        let tile = (x as f32, y as f32);
        let skin = crate::interface::skin_of(state, e.look).map(rgba);
        let color = match e.kind {
            EntityKind::Player if skin.is_some() => skin.unwrap_or(PLAYER),
            _ if Some(e.id) == me => ME,
            EntityKind::Player => PLAYER,
            EntityKind::Npc | EntityKind::Node | EntityKind::Companion => NPC,
            EntityKind::Monster => MONSTER,
        };
        // Monsters darken as they lose HP.
        let shade = match e.kind {
            EntityKind::Monster => 0.35 + 0.65 * f32::from(e.health.min(100)) / 100.0,
            _ => 1.0,
        };
        // A player is layers (body, clothes, hair); the first is the shape
        // below, the others go over it.
        // An armour made for a part takes that part's place in the stack.
        let on_parts: Vec<(usize, &str, bool)> = e.equipment[1..]
            .iter()
            .filter_map(|&v| {
                let (part, tinted) = state.worn_part(v)?;
                Some((part, state.sprite_name(v)?, tinted))
            })
            .collect();
        let layers = match e.kind {
            EntityKind::Player => crate::interface::worn_layers(state, e.look, &on_parts),
            _ => Vec::new(),
        };
        let (name, tint) = match e.kind {
            EntityKind::Player => (
                layers.first().map(|l| l.0),
                layers.first().and_then(|l| l.1).map_or(Rgba::WHITE, rgba),
            ),
            _ => (state.sprite_name(e.appearance), Rgba::WHITE),
        };
        // A hit tints the being red for a moment (game feel, see juice).
        let flash = if juice.flashing(e.id, now_ms) {
            HIT_FLASH
        } else {
            Rgba::WHITE
        };
        let tint = Rgba::new(
            tint.r * shade * flash.r,
            tint.g * shade * flash.g,
            tint.b * shade * flash.b,
            tint.a,
        );
        let shine = name.and_then(|n| gfx.sprite_light(n));
        if let Some(l) = shine {
            lights.push(PointLight {
                tile,
                radius: l.radius,
                color: l.rgba(),
            });
        }
        // Phase 11: the light of an equipped item (a torch).
        if let Some(l) = e
            .light
            .checked_sub(1)
            .and_then(|i| state.item(base::ItemId::new(i)))
            .and_then(|i| i.light)
        {
            let [r, g, b] = l.color.map(|c| f32::from(c) / 255.0);
            lights.push(PointLight {
                tile,
                radius: f32::from(l.radius),
                color: Rgba::new(r, g, b, 1.0),
            });
        }
        if Some(e.id) == me
            && let Some(l) = gfx.carried_light()
        {
            lights.push(PointLight {
                tile,
                radius: l.radius,
                color: l.rgba(),
            });
        }
        // Resting: the game's `<sprite>_rest` art when it has one, else the
        // same figure sitting lower.
        let resting = Some(e.id) == me && state.stats().is_some_and(|s| s.resting);
        let sprite_at = |n: &str, t: Rgba, p: Pose| {
            if !resting {
                return gfx.sprite_at(n, t, p);
            }
            gfx.sprite_at(&format!("{n}_rest"), t, p)
                .or_else(|| gfx.sprite_at(n, t, p).map(seated))
        };
        let pose = Pose {
            secs: now_ms / 1000.0 + f64::from(e.id.get() % 97) / 97.0,
            facing: e.direction,
            moving: e.moving(now_ms),
        };
        let shape = match name.and_then(|n| sprite_at(n, tint, pose)) {
            Some(s) if shine.is_some() => Shape::Glow(s),
            Some(s) => Shape::Sprite(s),
            None => Shape::Figure(Rgba::new(
                color.r * shade * flash.r,
                color.g * shade * flash.g,
                color.b * shade * flash.b,
                1.0,
            )),
        };
        items.push(ItemDesign {
            shape,
            tile,
            layer: Layer::Object,
        });
        for (layer, tone) in layers.iter().skip(1) {
            let t = tone.map_or(Rgba::WHITE, rgba);
            let t = Rgba::new(t.r * shade, t.g * shade, t.b * shade, t.a);
            if let Some(s) = sprite_at(layer, t, pose) {
                items.push(ItemDesign {
                    shape: Shape::Sprite(s),
                    tile,
                    layer: Layer::Object,
                });
            }
        }
        // Armor, feet, head, off hand and weapon, over the body (same
        // depth: drawn in order), except what a player wears on a part.
        let [weapon, armor, offhand, head, feet] = e.equipment;
        for v in [armor, feet, head, offhand, weapon] {
            if e.kind == EntityKind::Player && state.worn_part(v).is_some() {
                continue;
            }
            if let Some(s) = state.sprite_name(v).and_then(|n| sprite_at(n, Rgba::WHITE, pose)) {
                items.push(ItemDesign {
                    shape: Shape::Sprite(s),
                    tile,
                    layer: Layer::Object,
                });
            }
        }
    }
    // The selected target: a red outline under its feet.
    if let Some(e) = target.and_then(|t| state.entity(t)) {
        let (x, y) = e.visual_pos(now_ms);
        items.push(ItemDesign {
            shape: Shape::Marker(TARGET),
            tile: (x as f32, y as f32),
            layer: Layer::Effect,
        });
    }
    if let Some(d) = destination {
        items.push(ItemDesign {
            shape: Shape::Marker(DESTINATION),
            tile: (d.x as f32, d.y as f32),
            layer: Layer::Effect,
        });
    }
}

/// How much of its height a figure keeps while it sits to rest.
const SEATED: f32 = 0.78;

/// A figure sitting: shorter, its feet on the same spot.
fn seated(mut s: Sprite) -> Sprite {
    s.size.1 *= SEATED;
    s.anchor.1 *= SEATED;
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Radius 3 around (10, 10); everything in the square seen.
    fn fog() -> Fog {
        let radius = 3;
        let side = (2 * radius + 1) as usize;
        let mut f = Fog {
            key: Some((TilePos::new(10, 10), 1, radius as u16)),
            center: TilePos::new(10, 10),
            radius,
            seen: vec![true; side * side],
            mask: None,
            before: None,
            shown: None,
        };
        f.mask = Some(f.blurred());
        f.blend(1.0);
        f
    }

    #[test]
    fn the_sight_mask_fades_at_the_edge() {
        let f = fog();
        let m = f.mask().expect("mask");
        let side = m.side as i32;
        assert_eq!(side, 2 * (3 + FOG_BORDER) + 1);
        let at = |x: i32, y: i32| m.seen[((y - m.origin.y) * side + x - m.origin.x) as usize];
        assert_eq!(at(10, 10), 255, "the middle is in plain sight");
        assert_eq!(at(10 + 3 + FOG_BORDER, 10), 0, "past the square is not");
        // The last seen tile and the first unseen one share the edge.
        let (inside, outside) = (at(13, 10), at(14, 10));
        assert!(
            0 < outside && outside < inside && inside < 255,
            "{inside} {outside}"
        );
    }

    /// A step east: the old edge fades into the new one along the step.
    #[test]
    fn the_sight_edge_glides_with_the_step() {
        let mut f = fog();
        let at = |m: &SightMask, x: i32, y: i32| {
            let side = m.side as i32;
            m.seen[((y - m.origin.y) * side + x - m.origin.x) as usize]
        };
        let old = at(f.mask().unwrap(), 14, 10);
        f.before = f.shown.take();
        f.center = TilePos::new(11, 10);
        f.key = Some((f.center, 1, 3));
        f.mask = Some(f.blurred());
        let new = at(f.mask.as_ref().unwrap(), 14, 10);
        assert!(old < new, "{old} {new}");
        f.blend(0.0);
        assert_eq!(
            at(f.mask().unwrap(), 14, 10),
            old,
            "the step starts on the old sight"
        );
        f.blend(0.5);
        let mid = at(f.mask().unwrap(), 14, 10);
        assert!(old < mid && mid < new, "{old} {mid} {new}");
        f.blend(1.0);
        assert_eq!(f.mask(), f.mask.as_ref(), "and ends on the new one");
    }

    #[test]
    fn walls_take_the_smoothed_tint() {
        let f = fog();
        assert_eq!(f.tint(TilePos::new(10, 10)), Rgba::WHITE);
        assert_eq!(f.tint(TilePos::new(40, 40)), FOG);
        let edge = f.tint(TilePos::new(14, 10));
        assert!(FOG.r < edge.r && edge.r < 1.0);
    }

    #[test]
    fn variants_are_stable_and_all_appear() {
        let look = TileLook {
            sprite: "a".into(),
            variants: vec!["b".into(), "c".into()],
            ..serde_json_free_look()
        };
        let again = variant_of(&look, 7, 9);
        assert_eq!(variant_of(&look, 7, 9), again, "same tile, same sprite");
        let mut seen = std::collections::BTreeSet::new();
        for x in 0..20 {
            for y in 0..20 {
                seen.insert(variant_of(&look, x, y).to_string());
            }
        }
        assert_eq!(seen.len(), 3);
        let plain = TileLook {
            variants: Vec::new(),
            ..look
        };
        assert_eq!(variant_of(&plain, 3, 3), "a");
    }

    fn serde_json_free_look() -> TileLook {
        TileLook {
            sprite: String::new(),
            wall: false,
            light: None,
            day_sprite: None,
            rain_sprite: None,
            snow_sprite: None,
            variants: Vec::new(),
            ground: None,
            scatter: Vec::new(),
            blends: Vec::new(),
        }
    }

    #[test]
    fn a_column_is_sorted_by_the_cell_in_front_of_it() {
        // A 3x2 footprint at (10, 20): cells x 10..=12, y 20..=21.
        let fp = Footprint {
            x: 10,
            y: 20,
            w: 3,
            h: 2,
        };
        // The diagonal of the front corner (12, 21) is x - y = -9.
        assert_eq!(fp.front_cell(-9.0), (12, 21));
        // The leftmost diagonal holds one cell: (10, 21).
        assert_eq!(fp.front_cell(-11.0), (10, 21));
        // Beyond the footprint the nearest diagonal is used.
        assert_eq!(fp.front_cell(-40.0), (10, 21));
        // Between two diagonals the nearer cell to the viewer wins.
        let (x, y) = fp.front_cell(-9.5);
        assert!(x + y >= 32, "{x},{y}");
    }
}
