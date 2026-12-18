//! The building generator: a designer picks a size, a material, a roof and a
//! door, and gets the sprites of an object of several tiles (outside, cut
//! away inside, lit at night) with the footprint that goes with them, no
//! drawing needed ([scenery](../../../docs/scenery.md)).
//!
//! The sprite follows the rules of the objects the game draws: as wide as
//! `(w + h) * 32` pixels (the eaves may add a little on each side) with its
//! bottom edge on the footprint's front corner.

mod canvas;
mod pieces;

use canvas::{Image, Material, hex};
use pieces::{House, Roof};
use serde::{Deserialize, Serialize};

/// What the designer chose, as the page sends it.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Params {
    /// `house`, `wall`, `gate`, `tower`, `well`, `stall`, `lamp_post`,
    /// `crates`, `cart`, `bench`, `fence`, `signpost` or `flowerbed`.
    pub kind: String,
    /// Footprint of a house (3 to 8 each) or the length of a wall, gate or
    /// fence (1 to 8, a gate an odd number from 3).
    pub w: Option<u32>,
    pub h: Option<u32>,
    /// `stone` or `timber` (a house).
    pub material: Option<String>,
    /// `slate` or `terracotta` (a house).
    pub roof: Option<String>,
    /// 1 to 3 (a house).
    pub storeys: Option<u32>,
    /// Column of the door on the front row (a house).
    pub door: Option<u32>,
    /// `x` or `y`: the way a wall, a gate or a fence runs.
    pub along: Option<String>,
    /// Awning colour of a stall, `rrggbb`.
    pub color: Option<String>,
    /// Which picture the page asks for: `main` (default), `inside` or `night`.
    pub variant: Option<String>,
}

/// A light the sprite should carry in `sprites.ron`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Light {
    pub radius: f32,
    pub color: (f32, f32, f32),
    pub strength: f32,
}

#[derive(Debug)]
pub struct Built {
    pub w: u32,
    pub h: u32,
    pub solid: Vec<String>,
    pub hides: bool,
    pub light: Option<Light>,
    pub outside: Image,
    pub inside: Option<Image>,
    pub night: Option<Image>,
}

fn side(p: &Params, name: &str, min: u32, max: u32, default: u32) -> Result<u32, String> {
    let v = match name {
        "w" => p.w,
        _ => p.h,
    }
    .unwrap_or(default);
    if (min..=max).contains(&v) {
        Ok(v)
    } else {
        Err(format!("`{name}` goes from {min} to {max}"))
    }
}

fn along_x(p: &Params) -> bool {
    p.along.as_deref() != Some("y")
}

/// Draws what `p` asks for.
pub fn build(p: &Params) -> Result<Built, String> {
    let (w, h, solid, hides, light);
    let (outside, inside, night);
    match p.kind.as_str() {
        "house" => {
            let hw = side(p, "w", 3, 8, 3)?;
            let hh = side(p, "h", 3, 8, 3)?;
            let storeys = p.storeys.unwrap_or(1);
            if !(1..=3).contains(&storeys) {
                return Err("`storeys` goes from 1 to 3".into());
            }
            let door = p.door.unwrap_or((hw - 1) / 2);
            if door < 1 || door + 2 > hw {
                return Err(format!("`door` goes from 1 to {}", hw - 2));
            }
            let material = match p.material.as_deref().unwrap_or("stone") {
                "stone" => Material::Stone,
                "timber" => Material::Timber,
                m => return Err(format!("material `{m}`: stone or timber")),
            };
            let roof = match p.roof.as_deref().unwrap_or("slate") {
                "slate" => Roof::Slate,
                "terracotta" => Roof::Terracotta,
                r => return Err(format!("roof `{r}`: slate or terracotta")),
            };
            let house = House {
                w: hw,
                h: hh,
                material,
                roof,
                storeys,
                door,
            };
            (w, h, solid, hides, light) = (hw, hh, house.solid(), true, None);
            (outside, inside, night) = (
                house.outside(false),
                Some(house.inside()),
                Some(house.outside(true)),
            );
        }
        "wall" | "gate" => {
            let len = side(
                p,
                if along_x(p) { "w" } else { "h" },
                if p.kind == "gate" { 3 } else { 1 },
                8,
                3,
            )?;
            let gate = p.kind == "gate";
            if gate && len % 2 == 0 {
                return Err("a gate is an odd number of tiles long".into());
            }
            let (fw, fh) = if along_x(p) { (len, 1) } else { (1, len) };
            let mid = (len / 2) as usize;
            let half = (pieces::gate_free(len) / 2) as usize;
            let open = |j: usize| j.abs_diff(mid) <= half;
            solid = match (gate, along_x(p)) {
                (false, _) => Vec::new(),
                (true, true) => vec![
                    (0..len as usize)
                        .map(|j| if open(j) { '.' } else { 'x' })
                        .collect(),
                ],
                (true, false) => (0..len as usize)
                    .map(|i| if open(i) { ".".to_owned() } else { "x".to_owned() })
                    .collect(),
            };
            (w, h, hides, light) = (fw, fh, true, None);
            outside = pieces::wall_piece(fw, fh, gate);
            (inside, night) = (None, None);
        }
        other => {
            let (fw, fh, img, lamp): (u32, u32, Image, bool) = match other {
                "tower" => (2, 2, pieces::tower(), false),
                "well" => (2, 2, pieces::well(), false),
                "stall" => {
                    let c = p.color.as_deref().unwrap_or("d94f3a");
                    let v = u32::from_str_radix(c.trim_start_matches('#'), 16)
                        .map_err(|_| "`color` is rrggbb")?;
                    (2, 1, pieces::stall(hex(v)), false)
                }
                "lamp_post" => (1, 1, pieces::lamp_post(), true),
                "crates" => (1, 1, pieces::crates(), false),
                "cart" => (2, 1, pieces::cart(), false),
                "bench" => (2, 1, pieces::bench(), false),
                "signpost" => (1, 1, pieces::signpost(), false),
                "flowerbed" => (2, 1, pieces::flowerbed(), false),
                "fence" => {
                    let len = side(p, if along_x(p) { "w" } else { "h" }, 1, 8, 3)?;
                    let (a, b) = if along_x(p) { (len, 1) } else { (1, len) };
                    (a, b, pieces::fence(len, along_x(p)), false)
                }
                k => return Err(format!("`{k}` is not something the generator draws")),
            };
            (w, h, solid, hides) = (fw, fh, Vec::new(), other == "tower");
            light = lamp.then_some(Light {
                radius: 5.0,
                color: (1.0, 0.82, 0.45),
                strength: 0.8,
            });
            outside = img;
            (inside, night) = (None, None);
        }
    }
    Ok(Built {
        w,
        h,
        solid,
        hides,
        light,
        outside,
        inside,
        night,
    })
}

/// The picture as a PNG file.
pub fn png(image: &Image) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, image.width, image.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&image.rgba).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    /// Pixels a sprite of this footprint is wide, without eaves.
    fn base_width(w: u32, h: u32) -> u32 {
        (w + h) * 32
    }

    fn params(kind: &str) -> Params {
        Params {
            kind: kind.into(),
            ..Params::default()
        }
    }

    #[test]
    fn a_house_has_three_sprites_of_one_size() {
        let b = build(&Params {
            w: Some(4),
            h: Some(3),
            door: Some(1),
            ..params("house")
        })
        .unwrap();
        let (o, i, n) = (&b.outside, b.inside.as_ref().unwrap(), b.night.as_ref().unwrap());
        assert_eq!((o.width, o.height), (i.width, i.height));
        assert_eq!((o.width, o.height), (n.width, n.height));
        // As wide as the footprint plus the eaves' room.
        assert_eq!(o.width, base_width(4, 3) + 2 * 20);
        assert_eq!(b.solid, ["xxxx", "x..x", "x.xx"]);
        assert!(b.hides);
    }

    /// What the game's validator asks of an object sprite (`defs::assets`):
    /// `(w + h) * 32` wide plus eaves up to 32 a side, as tall as the floor.
    #[test]
    fn everything_drawn_passes_the_size_rule_of_the_validator() {
        let fits = |b: &Built, what: &str| {
            let base = (b.w + b.h) * 32;
            let w = b.outside.width;
            assert!(
                w >= base && w <= base + 64 && (w - base).is_multiple_of(2),
                "{what}: {w} for {base}"
            );
            assert!(b.outside.height >= (b.w + b.h) * 16, "{what}: too short");
            for other in [&b.inside, &b.night].into_iter().flatten() {
                assert_eq!(
                    (other.width, other.height),
                    (b.outside.width, b.outside.height),
                    "{what}"
                );
            }
        };
        // The extremes and a middle: every size would take a minute.
        for w in [3, 4, 8] {
            for h in [3, 5, 8] {
                for storeys in [1, 3] {
                    let b = build(&Params {
                        w: Some(w),
                        h: Some(h),
                        storeys: Some(storeys),
                        ..params("house")
                    })
                    .unwrap();
                    fits(&b, &format!("house {w}x{h}x{storeys}"));
                }
            }
        }
        for k in [
            "tower",
            "well",
            "stall",
            "lamp_post",
            "crates",
            "cart",
            "bench",
            "signpost",
            "flowerbed",
        ] {
            fits(&build(&params(k)).unwrap(), k);
        }
        for len in [1, 3, 8] {
            for along in ["x", "y"] {
                let p = |kind: &str| Params {
                    w: Some(len),
                    h: Some(len),
                    along: Some(along.into()),
                    ..params(kind)
                };
                fits(&build(&p("wall")).unwrap(), "wall");
                fits(&build(&p("fence")).unwrap(), "fence");
                if len % 2 == 1 && len >= 3 {
                    fits(&build(&p("gate")).unwrap(), "gate");
                }
            }
        }
    }

    #[test]
    fn the_hall_behind_the_door_is_free() {
        let b = build(&params("house")).unwrap();
        assert_eq!(b.solid, ["xxx", "x.x", "x.x"]);
    }

    #[test]
    fn the_bottom_of_the_picture_touches_the_ground() {
        let b = build(&params("house")).unwrap();
        let img = &b.outside;
        let last = (img.height - 1) as i32;
        assert!((0..img.width as i32).any(|x| img.get(x, last).unwrap()[3] > 0));
    }

    /// `DUMP_DIR=/some/dir cargo test -p editor dump_the_kit` writes every
    /// sprite as a PNG, to look at them.
    #[test]
    fn dump_the_kit() {
        let Ok(dir) = std::env::var("DUMP_DIR") else {
            return;
        };
        for k in [
            "house",
            "wall",
            "gate",
            "tower",
            "well",
            "stall",
            "lamp_post",
            "crates",
            "cart",
            "bench",
            "fence",
            "signpost",
            "flowerbed",
        ] {
            let b = build(&params(k)).unwrap();
            std::fs::write(format!("{dir}/{k}.png"), png(&b.outside).unwrap()).unwrap();
            if let (Some(i), Some(n)) = (&b.inside, &b.night) {
                std::fs::write(format!("{dir}/{k}_open.png"), png(i).unwrap()).unwrap();
                std::fs::write(format!("{dir}/{k}_lit.png"), png(n).unwrap()).unwrap();
            }
        }
    }

    #[test]
    fn night_differs_from_day_and_the_same_params_give_the_same_picture() {
        let a = build(&params("house")).unwrap();
        let b = build(&params("house")).unwrap();
        assert_eq!(a.outside, b.outside);
        assert_ne!(a.outside, a.night.unwrap());
    }

    #[test]
    fn a_gate_leaves_its_middle_free() {
        let g = build(&Params {
            w: Some(3),
            ..params("gate")
        })
        .unwrap();
        assert_eq!((g.w, g.h, g.solid.clone()), (3, 1, vec!["x.x".to_owned()]));
        let g = build(&Params {
            h: Some(5),
            along: Some("y".into()),
            ..params("gate")
        })
        .unwrap();
        assert_eq!(
            (g.w, g.h, g.solid),
            (1, 5, ["x", ".", ".", ".", "x"].map(String::from).to_vec())
        );
    }

    #[test]
    fn every_kind_draws_and_makes_a_png() {
        for k in [
            "house",
            "wall",
            "gate",
            "tower",
            "well",
            "stall",
            "lamp_post",
            "crates",
            "cart",
            "bench",
            "fence",
            "signpost",
            "flowerbed",
        ] {
            let b = build(&params(k)).unwrap_or_else(|e| panic!("{k}: {e}"));
            let bytes = png(&b.outside).unwrap();
            assert_eq!(
                crate::art::png_size(&bytes),
                Some((b.outside.width, b.outside.height)),
                "{k}"
            );
            assert!(b.outside.rgba.chunks(4).any(|p| p[3] > 0), "{k} drew nothing");
        }
    }

    #[test]
    fn bad_choices_are_refused_in_plain_words() {
        let msg = |p: Params| build(&p).unwrap_err();
        assert!(
            msg(Params {
                w: Some(2),
                ..params("house")
            })
            .contains("`w` goes from 3 to 8")
        );
        assert!(
            msg(Params {
                door: Some(0),
                ..params("house")
            })
            .contains("`door`")
        );
        assert!(
            msg(Params {
                material: Some("glass".into()),
                ..params("house")
            })
            .contains("stone or timber")
        );
        assert!(
            msg(Params {
                w: Some(4),
                ..params("gate")
            })
            .contains("odd")
        );
        assert!(msg(params("castle")).contains("not something"));
    }

    #[test]
    fn the_lamp_post_shines() {
        assert!(build(&params("lamp_post")).unwrap().light.is_some());
        assert!(build(&params("well")).unwrap().light.is_none());
    }
}
