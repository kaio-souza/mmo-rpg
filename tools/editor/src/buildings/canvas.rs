//! The drawing surface of the building generator: an isometric canvas where
//! a point of the world (x, y, z) lands at ((x - y) * 32, (x + y) * 16 - z).
//! Faces are filled polygons painted by a function of the pixel, so a wall
//! can be bricks with windows and a door without any image to start from.

pub const TW: f32 = 32.0;
pub const TH: f32 = 16.0;

/// Painted where a wall is open (a gate's arch): left transparent.
pub const HOLE: Rgb = [1, 2, 3];
/// Empty pixels left on each side of a sprite (the eaves go there).
pub const PAD: i32 = 20;

pub type Rgb = [u8; 3];

pub fn hex(s: u32) -> Rgb {
    [(s >> 16) as u8, (s >> 8) as u8, s as u8]
}

pub fn mul(c: Rgb, k: f32) -> Rgb {
    c.map(|v| (f32::from(v) * k).clamp(0.0, 255.0) as u8)
}

/// A small hash of two numbers: the same texture every time.
pub fn h2(a: i32, b: i32) -> u32 {
    let n = (a.wrapping_mul(73_856_093) ^ b.wrapping_mul(19_349_663)) as u32;
    let n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    (n ^ (n >> 16)) & 0xFFFF
}

/// A picture of RGBA pixels, as the generator hands it on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Image {
    pub fn get(&self, x: i32, y: i32) -> Option<[u8; 4]> {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return None;
        }
        let i = (y as usize * self.width as usize + x as usize) * 4;
        let p = self.rgba.get(i..i + 4)?;
        Some([*p.first()?, *p.get(1)?, *p.get(2)?, *p.get(3)?])
    }
}

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub img: Image,
    /// Image position of the world's (0, 0, 0).
    ox: f32,
    oy: f32,
}

impl Canvas {
    /// A canvas for a footprint of `fw` × `fh` tiles with `top` pixels above
    /// its flat diamond, wide enough for the eaves.
    pub fn new(fw: u32, fh: u32, top: i32, pad: i32) -> Canvas {
        let (fw, fh) = (fw as i32, fh as i32);
        let width = (fw + fh) * TW as i32 + 2 * pad;
        let height = (fw + fh) * TH as i32 + top;
        Canvas {
            w: width,
            h: height,
            img: Image {
                width: width as u32,
                height: height as u32,
                rgba: vec![0; width as usize * height as usize * 4],
            },
            ox: (fh as f32) * TW + pad as f32,
            oy: height as f32 - (fw + fh) as f32 * TH,
        }
    }

    pub fn scr(&self, x: f32, y: f32, z: f32) -> (f32, f32) {
        (self.ox + (x - y) * TW, self.oy + (x + y) * TH - z)
    }

    pub fn put(&mut self, x: i32, y: i32, c: Rgb) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        let i = (y as usize * self.w as usize + x as usize) * 4;
        // An opening (a gate's arch) stays see-through: the ground shows.
        let a = if c == HOLE { 0 } else { 255 };
        if let Some(p) = self.img.rgba.get_mut(i..i + 4) {
            p.copy_from_slice(&[c[0], c[1], c[2], a]);
        }
    }

    /// Fills a convex polygon of screen points; a pixel counts when its
    /// centre is at most half a pixel outside, so two faces that meet leave
    /// no seam between them.
    pub fn fill(&mut self, pts: &[(f32, f32)], f: &dyn Fn(i32, i32) -> Rgb) {
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in pts {
            x0 = x0.min(p.0);
            y0 = y0.min(p.1);
            x1 = x1.max(p.0);
            y1 = y1.max(p.1);
        }
        // Which side is inside: the sign of the area.
        let area: f32 = pts
            .iter()
            .zip(pts.iter().cycle().skip(1))
            .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
            .sum();
        let side = if area >= 0.0 { 1.0 } else { -1.0 };
        for iy in (y0.floor() as i32 - 1).max(0)..=(y1.ceil() as i32 + 1).min(self.h - 1) {
            for ix in (x0.floor() as i32 - 1).max(0)..=(x1.ceil() as i32 + 1).min(self.w - 1) {
                let (px, py) = (ix as f32 + 0.5, iy as f32 + 0.5);
                let inside = pts.iter().zip(pts.iter().cycle().skip(1)).all(|(a, b)| {
                    let (ex, ey) = (b.0 - a.0, b.1 - a.1);
                    let len = (ex * ex + ey * ey).sqrt().max(1e-6);
                    side * (ex * (py - a.1) - ey * (px - a.0)) / len >= -0.5
                });
                if inside {
                    let c = f(ix, iy);
                    self.put(ix, iy, c);
                }
            }
        }
    }

    pub fn poly(&mut self, pts: &[(f32, f32, f32)], f: &dyn Fn(i32, i32) -> Rgb) {
        let s: Vec<(f32, f32)> = pts.iter().map(|p| self.scr(p.0, p.1, p.2)).collect();
        self.fill(&s, f);
    }

    /// A 1 px line between two screen points.
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), c: Rgb) {
        let n = ((b.0 - a.0).abs().max((b.1 - a.1).abs())).ceil().max(1.0) as i32;
        for i in 0..=n {
            let t = i as f32 / n as f32;
            self.put(
                (a.0 + (b.0 - a.0) * t).round() as i32,
                (a.1 + (b.1 - a.1) * t).round() as i32,
                c,
            );
        }
    }

    pub fn edge(&mut self, pts: &[(f32, f32, f32)], c: Rgb, closed: bool) {
        let s: Vec<(f32, f32)> = pts.iter().map(|p| self.scr(p.0, p.1, p.2)).collect();
        for w in s.windows(2) {
            if let [a, b] = w {
                self.line(*a, *b, c);
            }
        }
        if closed && let (Some(a), Some(b)) = (s.last(), s.first()) {
            self.line(*a, *b, c);
        }
    }

    /// A wall along x at `y` (the front-left face).
    pub fn face_a(&mut self, y: f32, (x0, x1): (f32, f32), (z0, z1): (f32, f32), wall: &Wall, shade: f32) {
        let (ox, oy) = (self.ox, self.oy);
        let paint = |ix: i32, iy: i32| {
            let (sx, sy) = (ix as f32 - ox, iy as f32 - oy);
            let x = sx / TW + y;
            let z = (x + y) * TH - sy;
            wall.color((x - x0) * TW, z - z0, shade, (x1 - x0) * TW)
        };
        self.poly(&[(x0, y, z0), (x1, y, z0), (x1, y, z1), (x0, y, z1)], &paint);
    }

    /// A wall along y at `x` (the front-right face).
    pub fn face_b(&mut self, x: f32, (y0, y1): (f32, f32), (z0, z1): (f32, f32), wall: &Wall, shade: f32) {
        let (ox, oy) = (self.ox, self.oy);
        let paint = |ix: i32, iy: i32| {
            let (sx, sy) = (ix as f32 - ox, iy as f32 - oy);
            let y = x - sx / TW;
            let z = (x + y) * TH - sy;
            wall.color((y - y0) * TW, z - z0, shade, (y1 - y0) * TW)
        };
        self.poly(&[(x, y0, z0), (x, y1, z0), (x, y1, z1), (x, y0, z1)], &paint);
    }

    pub fn top(&mut self, (x0, y0, x1, y1): (f32, f32, f32, f32), z: f32, color: Rgb, noise: bool) {
        self.poly(
            &[(x0, y0, z), (x1, y0, z), (x1, y1, z), (x0, y1, z)],
            &|ix, iy| {
                if noise && h2(ix / 2, iy / 2).is_multiple_of(9) {
                    mul(color, 0.92)
                } else {
                    color
                }
            },
        );
    }

    /// A plain box; `cols` are its top, left and right colours.
    pub fn boxed(&mut self, (x0, y0, x1, y1): (f32, f32, f32, f32), (z0, z1): (f32, f32), cols: [Rgb; 3]) {
        let [top, left, right] = cols;
        self.poly(
            &[(x0, y1, z0), (x1, y1, z0), (x1, y1, z1), (x0, y1, z1)],
            &|_, _| left,
        );
        self.poly(
            &[(x1, y0, z0), (x1, y1, z0), (x1, y1, z1), (x1, y0, z1)],
            &|_, _| right,
        );
        self.poly(
            &[(x0, y0, z1), (x1, y0, z1), (x1, y1, z1), (x0, y1, z1)],
            &|_, _| top,
        );
        let d = mul(left, 0.6);
        self.edge(&[(x0, y1, z0), (x1, y1, z0), (x1, y0, z0)], d, false);
        self.edge(&[(x0, y1, z1), (x1, y1, z1), (x1, y0, z1)], mul(top, 0.7), false);
        self.edge(&[(x1, y1, z0), (x1, y1, z1)], d, false);
    }

    pub fn ellipse(&mut self, (cx, cy): (f32, f32), r: f32, fill: Rgb, rim: Rgb) {
        let n = r.ceil() as i32 + 1;
        for dy in -n..=n {
            for dx in -n..=n {
                let d = ((dx * dx + dy * dy) as f32).sqrt();
                if d <= r {
                    let c = if d > r - 1.2 { rim } else { fill };
                    self.put(cx.round() as i32 + dx, cy.round() as i32 + dy, c);
                }
            }
        }
    }

    /// One pixel of dark outline around the silhouette.
    pub fn finish(mut self, outline: Rgb) -> Image {
        let src = self.img.clone();
        for y in 0..self.h {
            for x in 0..self.w {
                if src.get(x, y).is_some_and(|p| p[3] == 0)
                    && [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .any(|(dx, dy)| src.get(x + dx, y + dy).is_some_and(|p| p[3] > 0))
                {
                    self.put(x, y, outline);
                }
            }
        }
        self.img
    }
}

// ---------- what a wall is made of ----------

/// Something drawn over a wall: a window, a door, an arch, a slit.
#[derive(Clone, Copy, Debug)]
pub enum Item {
    Window { lit: bool },
    Door,
    Arch,
    Slit,
}

#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub item: Item,
    /// Centre along the wall, in tiles.
    pub at: f32,
    /// Height of its bottom above the floor, in pixels.
    pub z: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    Stone,
    /// Timber frame with cream plaster.
    Timber,
}

pub struct Wall<'a> {
    pub material: Material,
    pub items: &'a [Placed],
}

impl Wall<'_> {
    /// The colour at `u` pixels along the wall and `v` above its foot.
    pub fn color(&self, u: f32, v: f32, shade: f32, length: f32) -> Rgb {
        for e in self.items {
            if let Some(c) = e.paint(u, v) {
                return c;
            }
        }
        match self.material {
            Material::Stone => stone(u, v, shade),
            Material::Timber => plaster(u, v, shade, length),
        }
    }
}

fn stone(u: f32, v: f32, shade: f32) -> Rgb {
    let (mid, dark, light) = (hex(0x818993), hex(0x5b606a), hex(0xa8b1b8));
    let row = v as i32 / 8;
    let off = 8 * (row % 2);
    let col = (u as i32 + off) / 16;
    if v as i32 % 8 == 0 || (u as i32 + off) % 16 == 0 {
        return mul(dark, shade);
    }
    let c = [mid, hex(0x8a929c), hex(0x7a828c), hex(0x858d97)][(h2(row, col) % 4) as usize];
    mul(if v as i32 % 8 == 7 { light } else { c }, shade)
}

fn plaster(u: f32, v: f32, shade: f32, length: f32) -> Rgb {
    let (beam, cream, shadow) = (hex(0x492d24), hex(0xd9c9a8), hex(0xbfae8c));
    if u < 5.0 || u > length - 6.0 || v < 6.0 || (u as i32) % 48 < 4 {
        return mul(beam, shade);
    }
    mul(
        if h2(u as i32 / 3, v as i32 / 3).is_multiple_of(7) {
            shadow
        } else {
            cream
        },
        shade,
    )
}

impl Placed {
    fn paint(&self, u: f32, v: f32) -> Option<Rgb> {
        let (du, dv) = (u - (self.at * TW - self.w / 2.0), v - self.z);
        if !(0.0..self.w).contains(&du) || !(0.0..self.h).contains(&dv) {
            return None;
        }
        let (w, h) = (self.w, self.h);
        let round = |du: f32, dv: f32| {
            let r = w / 2.0;
            let inside_arch = dv > h - r && (du - r).powi(2) + (dv - (h - r)).powi(2) > r * r;
            (r, inside_arch)
        };
        match self.item {
            Item::Window { lit } => {
                if du < 2.0
                    || du >= w - 2.0
                    || dv < 2.0
                    || dv >= h - 2.0
                    || (du - w / 2.0).abs() < 1.0
                    || (dv - h / 2.0).abs() < 1.0
                {
                    return Some(hex(0x2b2e36));
                }
                Some(match (lit, dv > h / 2.0) {
                    (true, true) => hex(0xffd36a),
                    (true, false) => hex(0xf0b64a),
                    (false, true) => hex(0x7da0c4),
                    (false, false) => hex(0x5f7fa3),
                })
            }
            Item::Door => {
                if round(du, dv).1 {
                    return None;
                }
                if du < 2.0 || du >= w - 2.0 || dv >= h - 2.0 {
                    return Some(hex(0x3a2616));
                }
                if du as i32 % 5 == 0 {
                    return Some(hex(0x4e341f));
                }
                Some(if (du - w / 2.0).abs() > 0.5 {
                    hex(0x6b4a2c)
                } else {
                    hex(0x3a2616)
                })
            }
            Item::Arch => {
                let (r, outside) = round(du, dv);
                if outside {
                    return None;
                }
                let rim = du < 3.0
                    || du >= w - 3.0
                    || (dv > h - r && (du - r).powi(2) + (dv - (h - r)).powi(2) > (r - 3.0).powi(2));
                Some(if rim { hex(0xa8b1b8) } else { HOLE })
            }
            Item::Slit => Some(hex(0x16151f)),
        }
    }
}
