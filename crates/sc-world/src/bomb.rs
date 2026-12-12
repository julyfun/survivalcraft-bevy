//! Original Bomb registration and elapsed-time expiry. No independent ticking timer.
use crate::projectiles::{Projectile, Trail};
pub fn supported(value: u32) -> bool {
    matches!(value & 1023, 201 | 228)
}
pub fn register(p: &mut Projectile) {
    p.stop = 2;
    p.trail = Some(Trail {
        size: 0.33,
        duration: f32::MAX,
        position: p.position,
        stopped: false,
        offset: [0., 0.25, 0.1],
    });
}
pub fn expired(p: &Projectile, elapsed: f64) -> bool {
    supported(p.value) && elapsed - p.creation_time > 5.
}

#[cfg(test)]
#[path = "bomb_tests.rs"]
mod tests;
