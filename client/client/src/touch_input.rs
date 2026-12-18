//! Fingers in the client: `touch::Gestures` turned into the mouse and key
//! state the frame already reads, and the player's interface preferences
//! (`interface.ron` in the user folder: interface size and the stick).

use crate::App;
use crate::interface::config_dir;
use crate::touch::{self, Out};
use serde::{Deserialize, Serialize};
use tracing::warn;
use winit::event::{Touch, TouchPhase};
use winit::event_loop::ActiveEventLoop;

/// Interface size and the floating stick, kept on this device.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Interface size in percent, 80 to 150.
    pub scale_pct: u16,
    /// The floating stick shows in touch mode.
    pub stick: bool,
    /// Camera shake and hit flashes; off for players sensitive to motion
    /// or flashing.
    pub motion: bool,
    /// Names over beings (a key and the Options window turn them off).
    pub names: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            scale_pct: 100,
            stick: true,
            motion: true,
            names: true,
        }
    }
}

const FILE: &str = "interface.ron";
pub const SCALE_RANGE: (u16, u16) = (80, 150);

impl Prefs {
    pub fn load() -> Prefs {
        let Some(path) = config_dir().map(|d| d.join(FILE)) else {
            return Prefs::default();
        };
        let mut p: Prefs = client_files::read_to_string(&path)
            .ok()
            .and_then(|t| ron::from_str(&t).ok())
            .unwrap_or_default();
        p.scale_pct = p.scale_pct.clamp(SCALE_RANGE.0, SCALE_RANGE.1);
        p
    }

    fn save(&self) {
        let Some(dir) = config_dir() else { return };
        let text = format!(
            "// Interface: size in percent ({} to {}), the thumb stick on phones, camera shake and hit flashes, names over beings.\n(scale_pct: {}, stick: {}, motion: {}, names: {})\n",
            SCALE_RANGE.0, SCALE_RANGE.1, self.scale_pct, self.stick, self.motion, self.names
        );
        let written =
            client_files::create_dir_all(&dir).and_then(|()| client_files::write(dir.join(FILE), text));
        if let Err(e) = written {
            warn!(dir = %dir.display(), "cannot save {FILE}: {e}");
        }
    }

    /// One 10% step of the interface size.
    pub fn step_scale(&mut self, up: bool) {
        let v = if up {
            self.scale_pct.saturating_add(10)
        } else {
            self.scale_pct.saturating_sub(10)
        };
        self.scale_pct = v.clamp(SCALE_RANGE.0, SCALE_RANGE.1);
        self.save();
    }

    pub fn toggle_stick(&mut self) {
        self.stick = !self.stick;
        self.save();
    }

    pub fn toggle_motion(&mut self) {
        self.motion = !self.motion;
        self.save();
    }

    pub fn toggle_names(&mut self) {
        self.names = !self.names;
        self.save();
    }

    pub fn model(&self) -> client_ui::InterfaceModel {
        client_ui::InterfaceModel {
            scale_pct: self.scale_pct,
            stick: self.stick,
            motion: self.motion,
            names: self.names,
        }
    }
}

impl App {
    pub(crate) fn now_ms(&self) -> f64 {
        self.started.elapsed().as_secs_f64() * 1000.0
    }

    /// A finger touched, moved or lifted.
    pub(crate) fn touch(&mut self, event_loop: &ActiveEventLoop, t: Touch) {
        let now = self.now_ms();
        self.touch_mode = true;
        self.touched_ms = now;
        let p = (t.location.x as f32, t.location.y as f32);
        let scale = self.window.as_ref().map_or(1.0, |w| w.scale_factor() as f32);
        self.gestures.scale = scale;
        let out = match t.phase {
            TouchPhase::Started => {
                let ui = self.ui.over(p);
                let width = self.window.as_ref().map_or(0.0, |w| w.inner_size().width as f32);
                // The world's left half holds the stick; the right half
                // keeps tap to move and the targets.
                let stick = self.prefs.stick && self.flow.in_game() && !self.typing && p.0 < width / 2.0;
                self.gestures.start(t.id, p, now, ui, stick)
            }
            TouchPhase::Moved => self.gestures.moved(t.id, p),
            TouchPhase::Ended => self.gestures.ended(t.id, now),
            TouchPhase::Cancelled => self.gestures.cancelled(t.id, now),
        };
        self.apply_touch(event_loop, out);
    }

    /// The gestures as the mouse, the wheel, Esc and the movement keys.
    pub(crate) fn apply_touch(&mut self, event_loop: &ActiveEventLoop, out: Vec<Out>) {
        for o in out {
            match o {
                Out::Cursor(p) => self.cursor = p,
                Out::Click(p) => {
                    // Decided in the next frame, as a mouse press is.
                    self.cursor = p;
                    self.pending_click = true;
                    self.press_at = Some(p);
                    self.mouse_down = false;
                    self.input.released = true;
                }
                Out::Press(p) => {
                    self.cursor = p;
                    self.pending_click = true;
                    self.mouse_down = true;
                    self.press_at = Some(p);
                }
                Out::Release => {
                    self.mouse_down = false;
                    self.input.released = true;
                }
                Out::Right(p) => {
                    self.cursor = p;
                    self.input.right_clicked = true;
                }
                Out::Park => self.park = true,
                Out::Wheel(lines) => {
                    if self.flow.in_game() {
                        self.input.wheel += lines;
                    }
                }
                Out::Escape => {
                    if self.typing {
                        self.input.escape = true;
                        self.ui.hud.close_top();
                        self.ui.clear_focus();
                    } else if self.flow.in_game() {
                        self.action(event_loop, client_ui::Action::Menu, true);
                    }
                }
                Out::Stick(s) => {
                    self.stick = s;
                    let dead = client_ui::STICK_RADIUS * 0.25 * self.gestures.scale;
                    self.held = s.map_or([false; 4], |(base, at)| touch::stick_keys(base, at, dead));
                }
            }
        }
    }
}
