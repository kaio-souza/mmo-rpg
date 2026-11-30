//! Touch: fingers become the input the client already has, before the
//! interface runs, so every screen and action works with a finger without
//! a second code path ([touch](../../../docs/touch.md)).
//!
//! | Gesture | Becomes |
//! |---|---|
//! | tap | left click where it lifts |
//! | hold, finger still | right click; the tooltip under it until it lifts |
//! | drag from the interface | the mouse's drag (slots, lists) |
//! | drag from the left half of the world | the floating stick (walk) |
//! | pinch | the wheel's zoom |
//! | two-finger tap | Esc |
//!
//! Pure: positions in physical pixels, times in ms, no window.

/// A finger that moves more than this many logical pixels is a drag.
const SLOP: f32 = 10.0;
/// A finger held still this long is a hold (right click).
pub const HOLD_MS: f64 = 450.0;
/// A pinch of this many logical pixels is one wheel line.
const PINCH_PER_LINE: f32 = 40.0;
/// Two fingers down and up within this, barely moving, is Esc.
const TWO_TAP_MS: f64 = 300.0;

type P = (f32, f32);

/// Where the pointer goes when a finger lifts: nowhere on screen.
pub const NOWHERE: P = (-1.0e6, -1.0e6);
/// Mouse moves this soon after a touch are the browser's own copies of
/// it, not a mouse: touch mode stays.
pub const MOUSE_AFTER_TOUCH_MS: f64 = 800.0;

/// What the client does with a gesture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Out {
    /// The pointer is here now.
    Cursor(P),
    /// A tap: press and release here, in one frame.
    Click(P),
    /// A drag starts here: the button goes down.
    Press(P),
    /// The drag ends: the button goes up.
    Release,
    /// A hold: right click here.
    Right(P),
    /// The finger lifted: after this frame the pointer is nowhere (no hover).
    Park,
    /// Zoom, in wheel lines (positive: closer).
    Wheel(f32),
    /// Esc.
    Escape,
    /// The floating stick: where it landed and where the thumb is; `None`
    /// when let go.
    Stick(Option<(P, P)>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Idle,
    /// One finger down, not yet a tap, hold or drag; `stick`: it may
    /// become the stick.
    Pending {
        id: u64,
        stick: bool,
        ui: bool,
    },
    Drag {
        id: u64,
        ui: bool,
    },
    Hold {
        id: u64,
    },
    Stick {
        id: u64,
    },
    /// Two fingers: their distance last time, when it began and whether
    /// they moved (a still two-finger tap is Esc).
    Pinch {
        a: u64,
        b: u64,
        last: f32,
        since: f64,
        moved: bool,
    },
    /// After a pinch, until every finger lifts.
    Done,
}

#[derive(Clone, Copy, Debug)]
struct Finger {
    id: u64,
    start: P,
    at: P,
    since: f64,
}

#[derive(Debug)]
pub struct Gestures {
    fingers: Vec<Finger>,
    mode: Mode,
    /// Physical pixels per logical pixel.
    pub scale: f32,
}

impl Default for Gestures {
    fn default() -> Self {
        Gestures {
            fingers: Vec::new(),
            mode: Mode::Idle,
            scale: 1.0,
        }
    }
}

fn dist(a: P, b: P) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

impl Gestures {
    fn finger(&self, id: u64) -> Option<Finger> {
        self.fingers.iter().find(|f| f.id == id).copied()
    }

    /// A finger touched at `p`. `ui`: it landed on the interface;
    /// `stick`: it may hold the stick (in the world's left half).
    pub fn start(&mut self, id: u64, p: P, now: f64, ui: bool, stick: bool) -> Vec<Out> {
        self.fingers.retain(|f| f.id != id);
        self.fingers.push(Finger {
            id,
            start: p,
            at: p,
            since: now,
        });
        match self.mode {
            Mode::Idle => {
                self.mode = Mode::Pending {
                    id,
                    stick: stick && !ui,
                    ui,
                };
                vec![Out::Cursor(p)]
            }
            // A second finger: whatever the first did stops; a pinch.
            Mode::Pending { id: a, .. }
            | Mode::Drag { id: a, .. }
            | Mode::Hold { id: a }
            | Mode::Stick { id: a } => {
                let mut out = match self.mode {
                    Mode::Drag { ui: true, .. } => vec![Out::Release],
                    Mode::Stick { .. } => vec![Out::Stick(None)],
                    _ => Vec::new(),
                };
                out.push(Out::Park);
                let last = self.finger(a).map_or(0.0, |f| dist(f.at, p));
                self.mode = Mode::Pinch {
                    a,
                    b: id,
                    last,
                    since: now,
                    moved: false,
                };
                out
            }
            Mode::Pinch { .. } | Mode::Done => Vec::new(),
        }
    }

    pub fn moved(&mut self, id: u64, p: P) -> Vec<Out> {
        let Some(f) = self.fingers.iter_mut().find(|f| f.id == id) else {
            return Vec::new();
        };
        f.at = p;
        let start = f.start;
        let far = dist(start, p) > SLOP * self.scale;
        match self.mode {
            Mode::Pending { id: m, stick, ui } if m == id && far => {
                if stick {
                    self.mode = Mode::Stick { id };
                    vec![Out::Stick(Some((start, p)))]
                } else {
                    self.mode = Mode::Drag { id, ui };
                    // A drag on the world does nothing (tap walks).
                    if ui {
                        vec![Out::Press(start), Out::Cursor(p)]
                    } else {
                        vec![Out::Cursor(p)]
                    }
                }
            }
            Mode::Pending { id: m, .. } if m == id => Vec::new(),
            Mode::Drag { id: m, .. } | Mode::Hold { id: m } if m == id => vec![Out::Cursor(p)],
            Mode::Stick { id: m } if m == id => vec![Out::Stick(Some((start, p)))],
            Mode::Pinch {
                a,
                b,
                last,
                since,
                moved,
            } if id == a || id == b => {
                let (Some(fa), Some(fb)) = (self.finger(a), self.finger(b)) else {
                    return Vec::new();
                };
                let d = dist(fa.at, fb.at);
                let lines = (d - last) / (PINCH_PER_LINE * self.scale);
                let moved = moved || far;
                if lines.abs() >= 0.25 {
                    self.mode = Mode::Pinch {
                        a,
                        b,
                        last: d,
                        since,
                        moved: true,
                    };
                    vec![Out::Wheel(lines)]
                } else {
                    self.mode = Mode::Pinch {
                        a,
                        b,
                        last,
                        since,
                        moved,
                    };
                    Vec::new()
                }
            }
            _ => Vec::new(),
        }
    }

    pub fn ended(&mut self, id: u64, now: f64) -> Vec<Out> {
        let Some(f) = self.finger(id) else {
            return Vec::new();
        };
        self.fingers.retain(|f| f.id != id);
        let out = match self.mode {
            Mode::Pending { id: m, .. } if m == id => vec![Out::Click(f.at), Out::Park],
            Mode::Drag { id: m, ui } if m == id => {
                if ui {
                    vec![Out::Release, Out::Park]
                } else {
                    vec![Out::Park]
                }
            }
            Mode::Hold { id: m } if m == id => vec![Out::Park],
            Mode::Stick { id: m } if m == id => vec![Out::Stick(None), Out::Park],
            Mode::Pinch {
                a, b, since, moved, ..
            } if id == a || id == b => {
                self.mode = Mode::Done;
                if !moved && now - since < TWO_TAP_MS {
                    vec![Out::Escape]
                } else {
                    Vec::new()
                }
            }
            _ => Vec::new(),
        };
        // Every finger up: ready for the next gesture. A single-finger
        // gesture whose finger lifted is over too.
        if self.fingers.is_empty() || (!matches!(self.mode, Mode::Done) && self.finger_of_mode().is_none()) {
            self.mode = if self.fingers.is_empty() {
                Mode::Idle
            } else {
                Mode::Done
            };
        }
        out
    }

    /// The finger lost (the system took it): as if it lifted, without a tap.
    pub fn cancelled(&mut self, id: u64, now: f64) -> Vec<Out> {
        if matches!(self.mode, Mode::Pending { id: m, .. } if m == id) {
            self.fingers.retain(|f| f.id != id);
            self.mode = if self.fingers.is_empty() {
                Mode::Idle
            } else {
                Mode::Done
            };
            return vec![Out::Park];
        }
        self.ended(id, now)
    }

    /// Each frame: a finger held still long enough becomes a hold.
    pub fn tick(&mut self, now: f64) -> Vec<Out> {
        if let Mode::Pending { id, .. } = self.mode
            && let Some(f) = self.finger(id)
            && now - f.since >= HOLD_MS
        {
            self.mode = Mode::Hold { id };
            return vec![Out::Right(f.at)];
        }
        Vec::new()
    }

    fn finger_of_mode(&self) -> Option<Finger> {
        match self.mode {
            Mode::Pending { id, .. } | Mode::Drag { id, .. } | Mode::Hold { id } | Mode::Stick { id } => {
                self.finger(id)
            }
            _ => None,
        }
    }
}

/// The stick as held movement keys `[up, down, left, right]` (screen
/// directions), eight ways; inside the dead zone, nothing.
pub fn stick_keys(base: P, at: P, dead: f32) -> [bool; 4] {
    let (dx, dy) = (at.0 - base.0, at.1 - base.1);
    if dist(base, at) < dead {
        return [false; 4];
    }
    // Eight sectors of 45°: a key is on when the push leans its way by
    // more than 22.5° from the perpendicular.
    let a = dy.atan2(dx);
    let lean = (std::f32::consts::PI / 8.0).sin();
    let (c, s) = (a.cos(), a.sin());
    [s < -lean, s > lean, c < -lean, c > lean]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g() -> Gestures {
        Gestures::default()
    }

    #[test]
    fn a_tap_clicks_where_it_lifts_and_leaves_no_hover() {
        let mut g = g();
        assert_eq!(
            g.start(1, (100.0, 100.0), 0.0, false, false),
            vec![Out::Cursor((100.0, 100.0))]
        );
        assert!(g.moved(1, (103.0, 101.0)).is_empty(), "inside the slop");
        assert_eq!(g.ended(1, 80.0), vec![Out::Click((103.0, 101.0)), Out::Park]);
        assert!(g.tick(1000.0).is_empty());
    }

    #[test]
    fn a_still_finger_becomes_a_right_click() {
        let mut g = g();
        g.start(1, (50.0, 50.0), 0.0, true, false);
        assert!(g.tick(HOLD_MS - 1.0).is_empty());
        assert_eq!(g.tick(HOLD_MS), vec![Out::Right((50.0, 50.0))]);
        assert!(g.tick(HOLD_MS + 100.0).is_empty(), "once");
        assert_eq!(g.ended(1, 900.0), vec![Out::Park]);
    }

    #[test]
    fn a_drag_on_the_interface_is_the_mouse_drag_and_on_the_world_nothing() {
        let mut g = g();
        g.start(1, (10.0, 10.0), 0.0, true, false);
        assert_eq!(
            g.moved(1, (40.0, 10.0)),
            vec![Out::Press((10.0, 10.0)), Out::Cursor((40.0, 10.0))]
        );
        assert_eq!(g.moved(1, (60.0, 10.0)), vec![Out::Cursor((60.0, 10.0))]);
        assert_eq!(g.ended(1, 500.0), vec![Out::Release, Out::Park]);
        g.start(2, (300.0, 10.0), 600.0, false, false);
        assert_eq!(g.moved(2, (340.0, 10.0)), vec![Out::Cursor((340.0, 10.0))]);
        assert_eq!(g.ended(2, 800.0), vec![Out::Park]);
    }

    #[test]
    fn a_thumb_on_the_left_holds_the_stick() {
        let mut g = g();
        g.start(1, (100.0, 300.0), 0.0, false, true);
        assert_eq!(
            g.moved(1, (100.0, 250.0)),
            vec![Out::Stick(Some(((100.0, 300.0), (100.0, 250.0))))]
        );
        assert!(g.tick(5000.0).is_empty(), "a held stick is no hold");
        assert_eq!(g.ended(1, 6000.0), vec![Out::Stick(None), Out::Park]);
        // On the interface the stick never starts.
        g.start(2, (100.0, 300.0), 7000.0, true, true);
        assert_eq!(g.moved(2, (100.0, 250.0))[0], Out::Press((100.0, 300.0)));
    }

    #[test]
    fn two_fingers_pinch_to_zoom_or_tap_for_escape() {
        let mut g = g();
        g.start(1, (100.0, 100.0), 0.0, false, true);
        assert_eq!(g.start(2, (200.0, 100.0), 10.0, false, false), vec![Out::Park]);
        let out = g.moved(2, (280.0, 100.0));
        assert!(matches!(out.as_slice(), [Out::Wheel(l)] if *l > 1.9), "{out:?}");
        assert!(g.ended(1, 500.0).is_empty(), "a pinch is no Esc");
        assert!(g.ended(2, 510.0).is_empty());
        // Down and up together, still: Esc.
        g.start(3, (100.0, 100.0), 1000.0, false, false);
        g.start(4, (200.0, 100.0), 1010.0, false, false);
        assert_eq!(g.ended(3, 1100.0), vec![Out::Escape]);
        assert!(g.ended(4, 1110.0).is_empty());
        // And everything is back to normal.
        g.start(5, (1.0, 1.0), 2000.0, false, false);
        assert_eq!(g.ended(5, 2050.0), vec![Out::Click((1.0, 1.0)), Out::Park]);
    }

    #[test]
    fn the_stick_walks_eight_ways() {
        let o = (0.0, 0.0);
        assert_eq!(stick_keys(o, (0.0, -50.0), 10.0), [true, false, false, false]);
        assert_eq!(stick_keys(o, (50.0, 0.0), 10.0), [false, false, false, true]);
        assert_eq!(stick_keys(o, (-40.0, 40.0), 10.0), [false, true, true, false]);
        assert_eq!(stick_keys(o, (3.0, 3.0), 10.0), [false; 4]);
    }
}
