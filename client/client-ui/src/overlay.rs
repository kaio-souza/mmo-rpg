//! What the HUD draws over the world (phase 5): names, health bars and
//! quest markers over heads, rising damage numbers; and the tooltip box
//! the windows share.

use crate::fonts::Role;
use crate::paint::Rect;
use crate::theme::Color;
use crate::ui::Frame;

/// What the player has to do with an NPC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkerKind {
    /// A quest to start: `!`.
    Available,
    /// A `Talk` objective: `!` in the secondary color.
    Talk,
    /// A quest to hand in: `?`.
    Ready,
    /// Phase 7: the NPC keeps a shop (right click opens it): `$`.
    Shop,
}

/// One being on screen: `at` is the screen point just over its head.
#[derive(Clone, Debug, PartialEq)]
pub struct Overhead {
    pub at: (f32, f32),
    pub name: Option<String>,
    /// The name's own point (its top centre) when it is not stacked over
    /// the head: under the feet.
    pub name_at: Option<(f32, f32)>,
    /// Hundredths of the maximum; `None` hides the bar.
    pub health: Option<u8>,
    pub marker: Option<MarkerKind>,
    /// The selected target: name in the highlight color.
    pub target: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FloatKind {
    /// A blow of the player.
    Dealt,
    /// A blow on the player.
    Taken,
    Miss,
    /// Phase 9: a gesture (an emote), over anyone.
    Emote,
    /// An item that came into the backpack (gathered, crafted, bought,
    /// looted): its icon and `+N` over the player.
    Gained,
}

/// A number rising from a being; `age` goes from 0 (new) to 1 (gone).
#[derive(Clone, Debug, PartialEq)]
pub struct FloatText {
    pub at: (f32, f32),
    pub text: String,
    pub kind: FloatKind,
    pub crit: bool,
    pub age: f32,
    /// Protocol 20: an emote with a picture shows it in a bubble instead of
    /// the text.
    pub icon: Option<[f32; 4]>,
}

pub(crate) fn overheads(f: &mut Frame<'_>, list: &[Overhead]) {
    let s = f.theme.sizes.clone();
    let c = f.theme.colors.clone();
    let lh = f.line_height(Role::Text, s.small);
    let bar_w = f.px(40.0);
    let bar_h = f.px(4.0);
    for o in list {
        let (x, mut y) = o.at;
        if let Some(h) = o.health {
            y -= bar_h + f.px(2.0);
            let r = Rect::new(x - bar_w / 2.0, y, bar_w, bar_h);
            f.painter.bar(f.theme, r, u64::from(h.min(100)), 100, c.life);
        }
        if let Some(name) = &o.name {
            let (nx, ny) = match o.name_at {
                Some(at) => at,
                None => {
                    y -= lh;
                    (x, y)
                }
            };
            let color = if o.target { c.highlight } else { c.text };
            let px = f.px(s.small);
            let w = f.fonts.measure(Role::Text, px, name);
            f.painter.rect(
                Rect::new(nx - w / 2.0 - f.px(3.0), ny, w + f.px(6.0), lh),
                shade(c.background, 0.55),
            );
            f.label(Role::Text, s.small, (nx - w / 2.0, ny), color, name);
        }
        if let Some(m) = o.marker {
            let (glyph, color) = match m {
                MarkerKind::Available => ("!", c.highlight),
                MarkerKind::Talk => ("!", c.secondary),
                MarkerKind::Ready => ("?", c.highlight),
                MarkerKind::Shop => ("$", c.secondary),
            };
            let th = f.line_height(Role::Title, s.title);
            y -= th;
            let px = f.px(s.title);
            let w = f.fonts.measure(Role::Title, px, glyph);
            f.label(Role::Title, s.title, (x - w / 2.0, y), color, glyph);
        }
    }
}

pub(crate) fn floats(f: &mut Frame<'_>, list: &[FloatText]) {
    let s = f.theme.sizes.clone();
    let c = f.theme.colors.clone();
    let rise = f.px(36.0);
    for t in list {
        if let (FloatKind::Gained, Some(uv)) = (t.kind, t.icon) {
            gained(f, t, uv);
            continue;
        }
        if let Some(uv) = t.icon {
            emote_bubble(f, t, uv);
            continue;
        }
        let mut color = match t.kind {
            FloatKind::Dealt => c.text,
            FloatKind::Taken => c.life,
            FloatKind::Miss => c.dim_text,
            FloatKind::Emote | FloatKind::Gained => c.highlight,
        };
        if t.crit && t.kind == FloatKind::Dealt {
            color = c.highlight;
        }
        color[3] *= (1.0 - t.age).clamp(0.0, 1.0);
        let size = if t.crit { s.title } else { s.text };
        let role = if t.crit { Role::Title } else { Role::Numbers };
        let px = f.px(size);
        let w = f.fonts.measure(role, px, &t.text);
        let y = t.at.1 - rise * t.age;
        f.label(role, size, (t.at.0 - w / 2.0, y), color, &t.text);
    }
}

/// An item gained: its icon and `+N` rising from the head, fading out.
fn gained(f: &mut Frame<'_>, t: &FloatText, uv: [f32; 4]) {
    let s = f.theme.sizes.clone();
    let c = f.theme.colors.clone();
    let age = t.age.clamp(0.0, 1.0);
    let alpha = ((1.0 - age) / 0.35).min(1.0);
    let side = f.px(22.0);
    let px = f.px(s.text);
    let w = f.fonts.measure(Role::Numbers, px, &t.text);
    let gap = f.px(4.0);
    let x = t.at.0 - (side + gap + w) / 2.0;
    let y = t.at.1 - f.px(48.0) * age - side;
    f.painter
        .image(Rect::new(x, y, side, side), uv, [1.0, 1.0, 1.0, alpha]);
    let mut color = c.highlight;
    color[3] *= alpha;
    let ty = y + (side - f.line_height(Role::Numbers, s.text)) / 2.0;
    f.label(Role::Numbers, s.text, (x + side + gap, ty), color, &t.text);
}

/// An emote with a picture: the icon in a speech bubble over the head,
/// popping in, floating a little and fading at the end.
fn emote_bubble(f: &mut Frame<'_>, t: &FloatText, uv: [f32; 4]) {
    let c = f.theme.colors.clone();
    let age = t.age.clamp(0.0, 1.0);
    // Pops in during the first 10%, fades during the last 25%.
    let grow = (age / 0.1).min(1.0);
    let alpha = ((1.0 - age) / 0.25).min(1.0);
    let side = f.px(30.0) * (0.6 + 0.4 * grow);
    let pad = f.px(4.0);
    let x = t.at.0 - side / 2.0;
    let y = t.at.1 - side - pad * 2.0 - f.px(10.0) * age;
    let mut back = c.background;
    back[3] *= 0.85 * alpha;
    let mut edge = c.highlight;
    edge[3] *= alpha;
    let outer = Rect::new(x - pad, y - pad, side + pad * 2.0, side + pad * 2.0);
    f.painter.rect(
        Rect::new(outer.x - 1.0, outer.y - 1.0, outer.w + 2.0, outer.h + 2.0),
        edge,
    );
    f.painter.rect(outer, back);
    // The tail of the bubble, pointing at the head.
    let tail = (t.at.0, outer.y + outer.h + f.px(6.0));
    f.painter.tri(
        (t.at.0 - f.px(5.0), outer.y + outer.h),
        (t.at.0 + f.px(5.0), outer.y + outer.h),
        tail,
        back,
    );
    f.painter
        .image(Rect::new(x, y, side, side), uv, [1.0, 1.0, 1.0, alpha]);
}

/// Weather over the world (picture only): rain falls in slanted streaks,
/// snow drifts down, fog veils the view. Under every window.
pub(crate) fn weather(f: &mut Frame<'_>, kind: Option<u8>) {
    let Some(kind) = kind else { return };
    let (w, h) = f.input.screen;
    let t = f.input.now_ms as f32 / 1000.0;
    // A fixed scatter: each drop has its own column and phase.
    let spot = |i: u32, salt: u32| {
        let x = i
            .wrapping_mul(2_654_435_761)
            .wrapping_add(salt.wrapping_mul(40_503));
        (x % 10_000) as f32 / 10_000.0
    };
    match kind {
        // Rain.
        0 => {
            let n = ((w * h) / 9000.0) as u32;
            let len = f.px(14.0);
            for i in 0..n {
                let speed = 0.9 + spot(i, 3) * 0.4;
                let y = ((spot(i, 1) + t * speed) % 1.0) * (h + len) - len;
                let x = spot(i, 2) * w - (y / h) * f.px(30.0);
                f.painter
                    .rect(Rect::new(x, y, f.px(1.2), len), [0.75, 0.82, 0.95, 0.35]);
            }
        }
        // Snow.
        1 => {
            let n = ((w * h) / 12000.0) as u32;
            for i in 0..n {
                let speed = 0.08 + spot(i, 3) * 0.08;
                let y = ((spot(i, 1) + t * speed) % 1.0) * h;
                let sway = (t * 0.8 + spot(i, 4) * 6.0).sin() * f.px(12.0);
                let x = spot(i, 2) * w + sway;
                let size = f.px(2.0 + spot(i, 5) * 2.0);
                f.painter.rect(Rect::new(x, y, size, size), [1.0, 1.0, 1.0, 0.75]);
            }
        }
        // Fog.
        _ => {
            let breath = 0.22 + 0.05 * (t * 0.2).sin();
            f.painter
                .rect(Rect::new(0.0, 0.0, w, h), [0.82, 0.84, 0.88, breath]);
        }
    }
}

/// A box of lines next to the mouse, kept inside the screen. The first
/// line is the title. Drawn at the end of the frame, over every window.
pub(crate) fn tooltip(f: &mut Frame<'_>, lines: &[(String, Color)]) {
    f.tip = Some(lines.to_vec());
}

pub(crate) fn draw_tooltip(f: &mut Frame<'_>, lines: &[(String, Color)]) {
    if lines.is_empty() {
        return;
    }
    let s = f.theme.sizes.clone();
    let pad = f.px(s.padding);
    let px = f.px(s.small);
    let max_w = f.px(300.0);
    let mut rows: Vec<(String, Color, Role)> = Vec::new();
    for (i, (text, color)) in lines.iter().enumerate() {
        let role = if i == 0 { Role::Title } else { Role::Text };
        for l in f.fonts.wrap(role, px, text, max_w) {
            rows.push((l, *color, role));
        }
    }
    let w = rows
        .iter()
        .map(|(t, _, role)| f.fonts.measure(*role, px, t))
        .fold(0.0, f32::max)
        + 2.0 * pad;
    let lh = f.line_height(Role::Text, s.small);
    let h = rows.len() as f32 * lh + 2.0 * pad;
    let (mx, my) = f.input.mouse;
    let x = (mx + pad).min(f.input.screen.0 - w).max(0.0);
    // Under a finger the tooltip would be hidden: above it instead.
    let y = if f.input.touch {
        (my - h - 4.0 * pad).max(0.0)
    } else if my + pad + h > f.input.screen.1 {
        (my - h - pad).max(0.0)
    } else {
        my + pad
    };
    let r = Rect::new(x, y, w, h);
    f.panel(r, true);
    for (i, (text, color, role)) in rows.iter().enumerate() {
        f.label(
            *role,
            s.small,
            (r.x + pad, r.y + pad + lh * i as f32),
            *color,
            text,
        );
    }
}

fn shade(c: Color, alpha: f32) -> Color {
    [c[0], c[1], c[2], alpha]
}

/// Touch mode, over everything: the floating stick under the thumb and,
/// with the phone held upright, the request to turn it (landscape only,
/// [D71](../../../docs/decisions.md)).
pub(crate) fn draw_touch(f: &mut Frame<'_>) {
    let c = f.theme.colors.clone();
    if let Some((base, at)) = f.input.stick {
        let r = f.px(STICK_RADIUS);
        let ring = [c.panel[0], c.panel[1], c.panel[2], 0.45];
        f.painter
            .rect(Rect::new(base.0 - r, base.1 - r, 2.0 * r, 2.0 * r), ring);
        // The knob stays inside the ring.
        let (dx, dy) = (at.0 - base.0, at.1 - base.1);
        let len = (dx * dx + dy * dy).sqrt().max(1.0);
        let k = len.min(r) / len;
        let (kx, ky) = (base.0 + dx * k, base.1 + dy * k);
        let knob = r * 0.45;
        let tone = [c.highlight[0], c.highlight[1], c.highlight[2], 0.8];
        f.painter
            .rect(Rect::new(kx - knob, ky - knob, 2.0 * knob, 2.0 * knob), tone);
    }
    let (w, h) = f.input.screen;
    if h > w {
        let all = Rect::new(0.0, 0.0, w, h);
        f.panel(all, true);
        let text = f.tr("ui.touch.rotate");
        let size = f.theme.sizes.title;
        f.label_center(Role::Title, size, all, c.text, &text);
    }
}

/// Reach of the floating stick, in logical pixels: a thumb pushed this
/// far walks at full pace.
pub const STICK_RADIUS: f32 = 56.0;
