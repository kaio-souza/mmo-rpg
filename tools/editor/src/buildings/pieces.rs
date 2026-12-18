//! The pieces the generator can draw: houses (outside, cut away, with the
//! windows lit), curtain walls, a gate, a tower and the props of a town.

use super::canvas::{Canvas, Image, Item, Material, PAD, Placed, Rgb, Wall, hex, mul};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Roof {
    Slate,
    Terracotta,
}

impl Roof {
    /// Base, light, dark and outline colours.
    fn colors(self) -> [Rgb; 4] {
        match self {
            Roof::Slate => [hex(0x637795), hex(0x8e9db3), hex(0x46556a), hex(0x2e3745)],
            Roof::Terracotta => [hex(0xc05037), hex(0xd4806d), hex(0x893927), hex(0x59251a)],
        }
    }

    fn texture(self, shade: f32) -> impl Fn(i32, i32) -> Rgb {
        let [base, light, dark, _] = self.colors();
        move |ix, iy| {
            let r = iy.div_euclid(5);
            let c = match iy.rem_euclid(5) {
                0 => light,
                4 => dark,
                _ if (ix + (r % 2) * 4).rem_euclid(8) == 0 => dark,
                _ => base,
            };
            mul(c, shade)
        }
    }
}

fn window(at: f32, z: f32, lit: bool) -> Placed {
    Placed {
        item: Item::Window { lit },
        at,
        z,
        w: 14.0,
        h: 18.0,
    }
}

fn door(at: f32) -> Placed {
    Placed {
        item: Item::Door,
        at,
        z: 0.0,
        w: 18.0,
        h: 34.0,
    }
}

const OUTLINE: Rgb = [0x2a, 0x26, 0x30];

#[derive(Clone, Copy, Debug)]
pub struct House {
    pub w: u32,
    pub h: u32,
    pub material: Material,
    pub roof: Roof,
    pub storeys: u32,
    /// Column of the door on the front row.
    pub door: u32,
}

impl House {
    fn wall_height(&self) -> f32 {
        52.0 * self.storeys as f32 + if self.storeys > 1 { 6.0 } else { 0.0 }
    }

    fn roof_height(&self) -> f32 {
        ((self.w.min(self.h) as f32 / 2.0) + 0.28) * 26.0
    }

    fn canvas(&self) -> Canvas {
        let top = (self.wall_height() + self.roof_height()) as i32 + 30;
        Canvas::new(self.w, self.h, top, PAD)
    }

    /// The house seen from outside; `lit` turns the windows on (night).
    pub fn outside(&self, lit: bool) -> Image {
        let mut a = self.canvas();
        let (w, h) = (self.w as f32, self.h as f32);
        let hw = self.wall_height();
        let mut front = vec![door(self.door as f32 + 0.5)];
        for i in 0..self.w {
            if i == self.door {
                continue;
            }
            for s in 0..self.storeys {
                front.push(window(i as f32 + 0.5, 22.0 + 52.0 * s as f32, lit));
            }
        }
        if self.storeys > 1 {
            front.push(window(self.door as f32 + 0.5, 74.0, lit));
        }
        a.face_a(
            h,
            (0.0, w),
            (0.0, hw),
            &Wall {
                material: self.material,
                items: &front,
            },
            0.82,
        );
        let mut side = Vec::new();
        for j in 0..self.h {
            if j % 2 == 0 || self.h < 3 {
                for s in 0..self.storeys {
                    side.push(window(j as f32 + 0.5, 22.0 + 52.0 * s as f32, lit));
                }
            }
        }
        a.face_b(
            w,
            (0.0, h),
            (0.0, hw),
            &Wall {
                material: self.material,
                items: &side,
            },
            1.0,
        );
        a.edge(
            &[(0.0, h, 0.0), (w, h, 0.0), (w, 0.0, 0.0)],
            mul(hex(0x3c3e45), 0.9),
            false,
        );
        // The gable wall under the roof on the visible end.
        if self.w >= self.h {
            let peak = hw + (w.min(h) / 2.0 * 26.0).floor();
            let colour = if self.material == Material::Timber {
                hex(0xd9c9a8)
            } else {
                hex(0x818993)
            };
            a.poly(&[(w, 0.0, hw), (w, h, hw), (w, h / 2.0, peak)], &|_, _| colour);
        }
        self.gable_roof(&mut a);
        // A chimney on the roof.
        let (cx, cy) = if self.w >= self.h {
            (w * 0.7, h * 0.3)
        } else {
            (w * 0.3, h * 0.7)
        };
        let base = hw + 14.0;
        a.boxed(
            (cx - 0.12, cy - 0.12, cx + 0.12, cy + 0.12),
            (base, base + 26.0),
            [hex(0xa8b1b8), hex(0x6d625b), hex(0x818993)],
        );
        a.finish(OUTLINE)
    }

    fn gable_roof(&self, a: &mut Canvas) {
        let (w, h, hw, o) = (self.w as f32, self.h as f32, self.wall_height(), 0.28);
        let ridge = hw + self.roof_height().floor();
        let [_, _, dark, line] = self.roof.colors();
        if self.w >= self.h {
            let slope = [
                (-o, h + o, hw),
                (w + o, h + o, hw),
                (w + o, h / 2.0, ridge),
                (-o, h / 2.0, ridge),
            ];
            let back = [
                (-o, -o, hw),
                (w + o, -o, hw),
                (w + o, h / 2.0, ridge),
                (-o, h / 2.0, ridge),
            ];
            a.poly(&back, &self.roof.texture(0.7));
            a.poly(&slope, &self.roof.texture(0.88));
            a.edge(&slope, line, true);
            a.edge(&[(-o, h + o, hw), (w + o, h + o, hw)], line, false);
            let side = [(w + o, -o, hw), (w + o, h + o, hw), (w + o, h / 2.0, ridge)];
            a.poly(&side, &|_, _| dark);
            a.edge(&side, line, true);
        } else {
            let slope = [
                (w + o, -o, hw),
                (w + o, h + o, hw),
                (w / 2.0, h + o, ridge),
                (w / 2.0, -o, ridge),
            ];
            let side = [(-o, h + o, hw), (w + o, h + o, hw), (w / 2.0, h + o, ridge)];
            let back = [
                (-o, -o, hw),
                (-o, h + o, hw),
                (w / 2.0, h + o, ridge),
                (w / 2.0, -o, ridge),
            ];
            a.poly(&back, &self.roof.texture(0.7));
            a.poly(&slope, &self.roof.texture(1.0));
            a.edge(&slope, line, true);
            a.poly(&side, &|_, _| dark);
            a.edge(&side, line, true);
        }
    }

    /// The same house with roof and front walls cut away: the interior.
    pub fn inside(&self) -> Image {
        let mut a = self.canvas();
        let (w, h) = (self.w as f32, self.h as f32);
        let hw = self.wall_height();
        let floor = |ix: i32, iy: i32| {
            if ((ix + iy * 2) / 6) % 2 == 0 {
                hex(0xa07a4c)
            } else {
                hex(0x94703f)
            }
        };
        a.poly(
            &[(0.0, 0.0, 0.0), (w, 0.0, 0.0), (w, h, 0.0), (0.0, h, 0.0)],
            &floor,
        );
        let back = [window(w / 2.0, 24.0, true)];
        let left = [window(h / 2.0, 24.0, true)];
        a.face_a(
            0.0,
            (0.0, w),
            (0.0, hw),
            &Wall {
                material: self.material,
                items: &back,
            },
            0.72,
        );
        a.face_b(
            0.0,
            (0.0, h),
            (0.0, hw),
            &Wall {
                material: self.material,
                items: &left,
            },
            0.62,
        );
        // A rug, a table and a bed against the back wall.
        a.poly(
            &[
                (0.9, 0.9, 1.0),
                (w - 0.9, 0.9, 1.0),
                (w - 0.9, h - 0.4, 1.0),
                (0.9, h - 0.4, 1.0),
            ],
            &|ix, iy| {
                if (ix + iy) % 9 != 0 {
                    hex(0x8a3a3a)
                } else {
                    hex(0xa54a4a)
                }
            },
        );
        let wood = [hex(0xb08a5c), hex(0x94703f), hex(0x785330)];
        a.boxed(
            (w / 2.0 - 0.25, h / 2.0 - 0.2, w / 2.0 + 0.25, h / 2.0 + 0.2),
            (0.0, 16.0),
            wood,
        );
        a.boxed(
            (0.1, 0.1, 0.9, 0.7),
            (0.0, 10.0),
            [hex(0xe8e0d0), hex(0xc8c0b0), hex(0xa8a090)],
        );
        // Low front walls.
        let none: [Placed; 0] = [];
        a.face_a(
            h,
            (0.0, w),
            (0.0, 12.0),
            &Wall {
                material: self.material,
                items: &none,
            },
            0.82,
        );
        a.face_b(
            w,
            (0.0, h),
            (0.0, 12.0),
            &Wall {
                material: self.material,
                items: &none,
            },
            1.0,
        );
        let rim = if self.material == Material::Stone {
            hex(0xa8b1b8)
        } else {
            hex(0xbfae8c)
        };
        a.top((0.0, h - 0.06, w, h), 12.0, rim, false);
        a.finish(OUTLINE)
    }

    /// Rows of the footprint: `x` blocks, `.` is free. The hall behind the
    /// door is free; the rest of the wall blocks.
    pub fn solid(&self) -> Vec<String> {
        let (w, h) = (self.w as usize, self.h as usize);
        (0..h)
            .map(|y| {
                (0..w)
                    .map(|x| {
                        let edge = x == 0 || x + 1 == w;
                        let blocked = if y == 0 {
                            true
                        } else if y + 1 == h {
                            x != self.door as usize
                        } else {
                            edge
                        };
                        if blocked { 'x' } else { '.' }
                    })
                    .collect()
            })
            .collect()
    }
}

// ---------- walls, gate, tower ----------

/// Cells a gate of `len` tiles leaves free in its middle: three from five
/// tiles on, else one.
pub fn gate_free(len: u32) -> u32 {
    if len >= 5 { 3 } else { 1 }
}

pub fn wall_piece(w: u32, h: u32, gate: bool) -> Image {
    let mut a = Canvas::new(w, h, 88 + 24, 8);
    let mut hw = 64.0;
    let (wf, hf) = (w as f32, h as f32);
    let along_x = h == 1;
    let cells = if along_x { w } else { h };
    let stone = Material::Stone;
    let none: [Placed; 0] = [];
    if gate {
        // The arch spans the free cells (one, or three from five tiles on);
        // its opening is see-through, so the road shows under it.
        let free = gate_free(cells) as f32;
        hw += if free > 1.0 { 34.0 } else { 14.0 };
        let arch = Placed {
            item: Item::Arch,
            at: 0.0,
            z: 0.0,
            w: free * 32.0 - 4.0,
            h: if free > 1.0 { 88.0 } else { 74.0 },
        };
        let mid = (cells / 2) as f32 + 0.5;
        if along_x {
            let items = [Placed { at: mid, ..arch }];
            a.face_a(
                1.0,
                (0.0, wf),
                (0.0, hw),
                &Wall {
                    material: stone,
                    items: &items,
                },
                0.82,
            );
            a.face_b(
                wf,
                (0.0, 1.0),
                (0.0, hw),
                &Wall {
                    material: stone,
                    items: &none,
                },
                1.0,
            );
        } else {
            let items = [Placed { at: hf - mid, ..arch }];
            a.face_a(
                hf,
                (0.0, 1.0),
                (0.0, hw),
                &Wall {
                    material: stone,
                    items: &none,
                },
                0.82,
            );
            a.face_b(
                1.0,
                (0.0, hf),
                (0.0, hw),
                &Wall {
                    material: stone,
                    items: &items,
                },
                0.95,
            );
        }
    } else {
        a.face_a(
            hf,
            (0.0, wf),
            (0.0, hw),
            &Wall {
                material: stone,
                items: &none,
            },
            0.82,
        );
        a.face_b(
            wf,
            (0.0, hf),
            (0.0, hw),
            &Wall {
                material: stone,
                items: &none,
            },
            1.0,
        );
    }
    a.top((0.0, 0.0, wf, hf), hw, hex(0xa8b1b8), true);
    let merlon = [hex(0xa8b1b8), hex(0x818993), hex(0x6d6f78)];
    for i in 0..cells * 2 {
        // Walls keep a merlon in every other half tile; a gate the gaps.
        if (i % 2 == 1) != gate {
            continue;
        }
        let t = i as f32 * 0.5 + 0.06;
        let area = if along_x {
            (t, 0.2, t + 0.38, 0.8)
        } else {
            (0.2, t, 0.8, t + 0.38)
        };
        a.boxed(area, (hw, hw + 10.0), merlon);
    }
    a.finish(OUTLINE)
}

pub fn tower() -> Image {
    let (w, h, hw) = (2.0, 2.0, 100.0);
    let mut a = Canvas::new(2, 2, 170, PAD);
    let slits = [
        Placed {
            item: Item::Slit,
            at: 1.0,
            z: 56.0,
            w: 4.0,
            h: 20.0,
        },
        Placed {
            item: Item::Slit,
            at: 0.5,
            z: 56.0,
            w: 4.0,
            h: 20.0,
        },
    ];
    a.face_a(
        h,
        (0.0, w),
        (0.0, hw),
        &Wall {
            material: Material::Stone,
            items: &slits,
        },
        0.82,
    );
    a.face_b(
        w,
        (0.0, h),
        (0.0, hw),
        &Wall {
            material: Material::Stone,
            items: &slits[..1],
        },
        1.0,
    );
    a.boxed(
        (-0.12, -0.12, w + 0.12, h + 0.12),
        (hw - 4.0, hw + 10.0),
        [hex(0xa8b1b8), hex(0x6d6f78), hex(0x818993)],
    );
    let apex = (w / 2.0, h / 2.0, hw + 62.0);
    let front = [(-0.2, h + 0.2, hw + 10.0), (w + 0.2, h + 0.2, hw + 10.0), apex];
    let right = [(w + 0.2, -0.2, hw + 10.0), (w + 0.2, h + 0.2, hw + 10.0), apex];
    a.poly(&front, &Roof::Slate.texture(0.85));
    a.poly(&right, &Roof::Slate.texture(1.0));
    let line = hex(0x2e3745);
    a.edge(&front, line, true);
    a.edge(&right, line, true);
    a.finish(OUTLINE)
}

// ---------- props ----------

const WOOD: [Rgb; 3] = [[0x7a, 0x5a, 0x3a], [0x6b, 0x4a, 0x2c], [0x5a, 0x3d, 0x22]];
const PLANK: [Rgb; 3] = [[0xa0, 0x7a, 0x4c], [0x86, 0x63, 0x3b], [0x6b, 0x4a, 0x2c]];
const LIGHT_PLANK: [Rgb; 3] = [[0xb0, 0x8a, 0x5c], [0x94, 0x70, 0x3f], [0x78, 0x53, 0x30]];

pub fn well() -> Image {
    let mut a = Canvas::new(2, 2, 100, PAD);
    a.boxed(
        (0.2, 0.2, 1.8, 1.8),
        (0.0, 22.0),
        [hex(0x5b606a), hex(0x818993), hex(0x6d6f78)],
    );
    a.poly(
        &[
            (0.45, 0.45, 22.0),
            (1.55, 0.45, 22.0),
            (1.55, 1.55, 22.0),
            (0.45, 1.55, 22.0),
        ],
        &|ix, iy| {
            if (ix + iy) % 7 != 0 {
                hex(0x2f5d8a)
            } else {
                hex(0x4f86b8)
            }
        },
    );
    a.boxed((0.3, 0.9, 0.42, 1.02), (22.0, 74.0), WOOD);
    a.boxed((1.58, 0.9, 1.7, 1.02), (22.0, 74.0), WOOD);
    a.boxed((0.3, 0.97, 1.7, 1.03), (66.0, 72.0), WOOD);
    let r1 = [
        (0.1, 1.15, 72.0),
        (1.9, 1.15, 72.0),
        (1.9, 1.0, 94.0),
        (0.1, 1.0, 94.0),
    ];
    let r2 = [(1.9, 0.85, 72.0), (1.9, 1.15, 72.0), (1.9, 1.0, 94.0)];
    a.poly(&r1, &Roof::Terracotta.texture(0.95));
    a.poly(&r2, &|_, _| hex(0x893927));
    a.edge(&r1, hex(0x59251a), true);
    a.edge(&r2, hex(0x59251a), true);
    a.finish(OUTLINE)
}

pub fn stall(awning: Rgb) -> Image {
    let mut a = Canvas::new(2, 1, 86, PAD);
    a.boxed((0.1, 0.45, 1.9, 0.95), (0.0, 20.0), WOOD);
    a.boxed(
        (0.1, 0.45, 1.9, 0.95),
        (20.0, 24.0),
        [hex(0xb08a5c), hex(0x8a6a4a), hex(0x6b4a2c)],
    );
    for (c, x) in [
        (0xd94f3a, 0.35),
        (0xe9c24a, 0.75),
        (0x6aa84f, 1.15),
        (0xc07cd0, 1.55),
    ] {
        let c = hex(c);
        a.boxed(
            (x - 0.1, 0.55, x + 0.1, 0.75),
            (24.0, 32.0),
            [c, mul(c, 0.8), mul(c, 0.65)],
        );
    }
    for (x, y) in [(0.08, 0.05), (1.84, 0.05), (0.08, 0.95), (1.84, 0.95)] {
        a.boxed((x, y, x + 0.08, y + 0.08), (0.0, 70.0), WOOD);
    }
    let cream = hex(0xf1e6cc);
    let ox = a.scr(0.0, 0.0, 0.0).0;
    let stripes = move |ix: i32, _| {
        if ((ix as f32 - ox) / 8.0).floor() as i32 % 2 == 0 {
            awning
        } else {
            cream
        }
    };
    let awn = [
        (0.0, 1.15, 62.0),
        (2.0, 1.15, 62.0),
        (2.0, 0.0, 80.0),
        (0.0, 0.0, 80.0),
    ];
    a.poly(&awn, &stripes);
    a.edge(&awn, mul(awning, 0.5), true);
    a.finish(OUTLINE)
}

pub fn lamp_post() -> Image {
    let mut a = Canvas::new(1, 1, 110, 10);
    let dark = [hex(0x3a3a46), hex(0x2a2a34), hex(0x202028)];
    a.boxed(
        (0.3, 0.3, 0.7, 0.7),
        (0.0, 8.0),
        [hex(0x5b606a), hex(0x4a4e58), hex(0x3a3e48)],
    );
    a.boxed((0.46, 0.46, 0.54, 0.54), (8.0, 78.0), dark);
    a.boxed(
        (0.36, 0.36, 0.64, 0.64),
        (78.0, 96.0),
        [hex(0xffe9a0), hex(0xffd36a), hex(0xf0b64a)],
    );
    a.boxed((0.32, 0.32, 0.68, 0.68), (96.0, 100.0), dark);
    a.finish(OUTLINE)
}

pub fn crates() -> Image {
    let mut a = Canvas::new(1, 1, 64, 10);
    a.boxed((0.12, 0.2, 0.62, 0.85), (0.0, 24.0), PLANK);
    a.boxed((0.5, 0.1, 0.92, 0.55), (0.0, 20.0), LIGHT_PLANK);
    a.boxed((0.2, 0.28, 0.55, 0.7), (24.0, 44.0), LIGHT_PLANK);
    a.finish(OUTLINE)
}

pub fn cart() -> Image {
    let mut a = Canvas::new(2, 1, 70, PAD);
    a.boxed((0.2, 0.3, 1.7, 0.85), (14.0, 34.0), PLANK);
    a.boxed(
        (0.25, 0.35, 1.65, 0.8),
        (34.0, 36.0),
        [hex(0xd9b25a), hex(0xc49a40), hex(0xa98233)],
    );
    a.boxed((1.7, 0.5, 2.1, 0.58), (18.0, 22.0), PLANK);
    for cx in [0.55, 1.4] {
        let c = a.scr(cx, 0.88, 14.0);
        a.ellipse(c, 11.0, hex(0x4a3322), hex(0x2a1c12));
        a.ellipse(c, 4.0, hex(0xa07a4c), hex(0xa07a4c));
    }
    a.finish(OUTLINE)
}

pub fn bench() -> Image {
    let mut a = Canvas::new(2, 1, 40, PAD);
    a.boxed((0.15, 0.35, 0.25, 0.65), (0.0, 14.0), PLANK);
    a.boxed((1.75, 0.35, 1.85, 0.65), (0.0, 14.0), PLANK);
    a.boxed((0.1, 0.3, 1.9, 0.7), (14.0, 18.0), LIGHT_PLANK);
    a.finish(OUTLINE)
}

pub fn fence(len: u32, along_x: bool) -> Image {
    let (w, h) = if along_x { (len, 1) } else { (1, len) };
    let mut a = Canvas::new(w, h, 44, 6);
    let n = len as f32;
    for i in 0..=len * 3 {
        let t = i as f32 / 3.0;
        let at = if along_x {
            (t - 0.05, 0.45, t + 0.05, 0.55)
        } else {
            (0.45, t - 0.05, 0.55, t + 0.05)
        };
        a.boxed(at, (0.0, 28.0), LIGHT_PLANK);
    }
    for z in [8.0, 18.0] {
        let rail = if along_x {
            (0.0, 0.47, n, 0.53)
        } else {
            (0.47, 0.0, 0.53, n)
        };
        a.boxed(rail, (z, z + 4.0), LIGHT_PLANK);
    }
    a.finish(OUTLINE)
}

pub fn signpost() -> Image {
    let mut a = Canvas::new(1, 1, 80, 10);
    a.boxed((0.46, 0.46, 0.54, 0.54), (0.0, 52.0), PLANK);
    a.boxed(
        (0.2, 0.42, 0.8, 0.58),
        (38.0, 54.0),
        [hex(0xc49a60), hex(0xa07a4c), hex(0x86633b)],
    );
    a.finish(OUTLINE)
}

pub fn flowerbed() -> Image {
    let mut a = Canvas::new(2, 1, 40, PAD);
    a.boxed((0.08, 0.15, 1.92, 0.85), (0.0, 10.0), WOOD);
    a.poly(
        &[
            (0.16, 0.22, 10.0),
            (1.84, 0.22, 10.0),
            (1.84, 0.78, 10.0),
            (0.16, 0.78, 10.0),
        ],
        &|_, _| hex(0x4f7a3a),
    );
    let colours = [0xe85a7a, 0xf2c14e, 0xc07cd0, 0xf5f5f5, 0xe0603a];
    for i in 0..14 {
        let x = 0.25 + (i as f32 * 0.113) % 1.5;
        let y = 0.3 + (super::canvas::h2(i, 3) % 40) as f32 / 100.0;
        let (sx, sy) = a.scr(x, y, 10.0);
        let (sx, sy) = (sx as i32, sy as i32);
        for (dx, dy) in [(0, 0), (1, 0), (0, -1)] {
            a.put(sx + dx, sy + dy - 2, hex(colours[(i % 5) as usize]));
        }
        a.put(sx, sy - 1, hex(0x2f5a28));
    }
    a.finish(OUTLINE)
}
