//! Game feel: the camera shakes on a hard blow, a hit flashes the being
//! it lands on, and health bars glide to their new value.
//!
//! Purely client side: nothing here reaches the simulation or the
//! server, and it only reads what the server already sent. Every effect
//! is short. `enabled` is the switch for players sensitive to motion
//! or flashing: the Options window's "Shake and flashes" (`motion`).

use base::EntityId;
use std::collections::BTreeMap;

/// How long the camera keeps shaking after a blow, in ms.
const SHAKE_MS: f64 = 220.0;
/// Shake of a blow on the player, in tiles at its strongest.
const SHAKE_TAKEN: f32 = 0.18;
/// Shake of a critical blow on the player.
const SHAKE_CRIT: f32 = 0.32;
/// How long a being stays tinted after a hit, in ms.
pub const FLASH_MS: f64 = 110.0;
/// Health bars glide at this many hundredths per second.
const GLIDE_PER_SEC: f32 = 120.0;

/// The client's game-feel state. Times are `now_ms` of the frame.
#[derive(Debug, Default)]
pub struct Juice {
    /// Shake: when it began, and how strong (tiles).
    shake: Option<(f64, f32)>,
    /// When each being was last hit.
    flashes: BTreeMap<EntityId, f64>,
    /// Health bar as drawn, in hundredths, and when it was last moved.
    bars: BTreeMap<EntityId, (f32, f64)>,
    /// `false` turns every effect off.
    pub enabled: bool,
}

impl Juice {
    pub fn new() -> Self {
        Self {
            enabled: true,
            ..Self::default()
        }
    }

    /// A blow landed on `target`. `on_me`: it hit the player, who feels
    /// it through the camera.
    pub fn hit(&mut self, target: EntityId, now_ms: f64, on_me: bool, crit: bool) {
        if !self.enabled {
            return;
        }
        self.flashes.insert(target, now_ms);
        if on_me {
            let strength = if crit { SHAKE_CRIT } else { SHAKE_TAKEN };
            self.shake = Some((now_ms, strength));
        }
    }

    /// Camera offset in tiles for this frame; zero when still.
    pub fn shake_offset(&self, now_ms: f64) -> (f32, f32) {
        let Some((start, strength)) = self.shake.filter(|_| self.enabled) else {
            return (0.0, 0.0);
        };
        let t = now_ms - start;
        if !(0.0..SHAKE_MS).contains(&t) {
            return (0.0, 0.0);
        }
        // Fades out linearly; the wobble is only for looks.
        let fade = 1.0 - (t / SHAKE_MS) as f32;
        let phase = (t / 1000.0 * 170.0) as f32;
        (
            phase.sin() * strength * fade,
            (phase * 1.37).cos() * strength * fade,
        )
    }

    /// Whether `id` is still inside its hit flash.
    pub fn flashing(&self, id: EntityId, now_ms: f64) -> bool {
        self.enabled
            && self
                .flashes
                .get(&id)
                .is_some_and(|&at| (0.0..FLASH_MS).contains(&(now_ms - at)))
    }

    /// Moves the drawn health of every listed being toward its real
    /// value, and forgets the ones that are gone.
    pub fn glide(&mut self, beings: &[(EntityId, u8)], now_ms: f64) {
        self.flashes.retain(|_, at| now_ms - *at < FLASH_MS);
        self.bars.retain(|id, _| beings.iter().any(|(b, _)| b == id));
        for &(id, real) in beings {
            let real = f32::from(real);
            let entry = self.bars.entry(id).or_insert((real, now_ms));
            if !self.enabled {
                entry.0 = real;
            }
            let dt = ((now_ms - entry.1) / 1000.0).clamp(0.0, 0.25) as f32;
            entry.1 = now_ms;
            let step = GLIDE_PER_SEC * dt;
            entry.0 = if entry.0 > real {
                (entry.0 - step).max(real)
            } else {
                (entry.0 + step).min(real)
            };
        }
    }

    /// The health bar to draw for `id`: the glided value, or `real` when
    /// the being is not tracked.
    pub fn shown_health(&self, id: EntityId, real: u8) -> u8 {
        self.bars
            .get(&id)
            .map_or(real, |&(v, _)| v.round().clamp(0.0, 100.0) as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u32) -> EntityId {
        EntityId::new(n)
    }

    #[test]
    fn a_blow_on_me_shakes_then_stops() {
        let mut j = Juice::new();
        j.hit(id(1), 1000.0, true, false);
        assert_ne!(j.shake_offset(1050.0), (0.0, 0.0));
        assert_eq!(j.shake_offset(1000.0 + SHAKE_MS), (0.0, 0.0));
    }

    #[test]
    fn a_blow_on_another_does_not_shake_the_camera() {
        let mut j = Juice::new();
        j.hit(id(2), 1000.0, false, true);
        assert_eq!(j.shake_offset(1010.0), (0.0, 0.0));
    }

    #[test]
    fn a_crit_shakes_harder() {
        let mut a = Juice::new();
        let mut b = Juice::new();
        a.hit(id(1), 0.0, true, false);
        b.hit(id(1), 0.0, true, true);
        let (ax, _) = a.shake_offset(10.0);
        let (bx, _) = b.shake_offset(10.0);
        assert!(bx.abs() > ax.abs());
    }

    #[test]
    fn a_hit_flashes_only_for_a_moment() {
        let mut j = Juice::new();
        j.hit(id(3), 500.0, false, false);
        assert!(j.flashing(id(3), 500.0 + FLASH_MS / 2.0));
        assert!(!j.flashing(id(3), 500.0 + FLASH_MS));
        assert!(!j.flashing(id(4), 510.0));
    }

    #[test]
    fn health_glides_down_and_is_not_instant() {
        let mut j = Juice::new();
        j.glide(&[(id(5), 100)], 0.0);
        j.glide(&[(id(5), 50)], 100.0);
        let shown = j.shown_health(id(5), 50);
        assert!(shown > 50 && shown < 100, "shown {shown}");
        for frame in 1..=200 {
            j.glide(&[(id(5), 50)], 100.0 + f64::from(frame) * 16.0);
        }
        assert_eq!(j.shown_health(id(5), 50), 50);
    }

    #[test]
    fn an_untracked_being_shows_its_real_health() {
        let j = Juice::new();
        assert_eq!(j.shown_health(id(9), 42), 42);
    }

    #[test]
    fn turned_off_nothing_moves() {
        let mut j = Juice::new();
        j.enabled = false;
        j.hit(id(1), 0.0, true, true);
        assert_eq!(j.shake_offset(10.0), (0.0, 0.0));
        assert!(!j.flashing(id(1), 10.0));
        j.glide(&[(id(1), 100)], 0.0);
        j.glide(&[(id(1), 30)], 50.0);
        assert_eq!(j.shown_health(id(1), 30), 30);
    }
}
