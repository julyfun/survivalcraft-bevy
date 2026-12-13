//! Original FireworksBlock bit decoding, projectile registration, and fuse expiry.
use crate::projectiles::{Projectile, Trail};

pub const ID: u16 = 215;

pub const COLORS: [[u8; 3]; 8] = [
    [255, 255, 255],
    [85, 255, 255],
    [255, 85, 85],
    [85, 85, 255],
    [255, 255, 85],
    [85, 255, 85],
    [255, 170, 0],
    [255, 85, 255],
];

pub fn supported(value: u32) -> bool {
    value & 1023 == u32::from(ID)
}

pub fn shape(data: u32) -> u8 {
    (data & 7) as u8
}

pub fn altitude(data: u32) -> u8 {
    ((data >> 3) & 1) as u8
}

pub fn flickering(data: u32) -> f32 {
    if (data >> 4) & 1 != 0 { 0.66 } else { 0. }
}

pub fn color(data: u32) -> [u8; 3] {
    COLORS[((data >> 5) & 7) as usize]
}

pub fn delay(value: u32) -> f64 {
    if altitude(value >> 14) != 0 { 1.3 } else { 0.8 }
}

pub fn scale(data: u32) -> f32 {
    if altitude(data) != 0 { 1.1 } else { 1.0 }
}

pub fn register(p: &mut Projectile) {
    p.stop = 1;
    p.trail = Some(Trail {
        size: 0.3,
        duration: f32::MAX,
        position: p.position,
        stopped: false,
        offset: [0.; 3],
    });
}

pub fn register_timed(p: &mut Projectile) -> bool {
    if supported(p.value) {
        register(p);
        true
    } else if crate::bomb::supported(p.value) {
        crate::bomb::register(p);
        true
    } else {
        false
    }
}

pub fn is_timed(value: u32) -> bool {
    supported(value) || crate::bomb::supported(value)
}

pub fn expired(p: &Projectile, elapsed: f64) -> bool {
    supported(p.value) && !p.removed && elapsed - p.creation_time >= delay(p.value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::explosions::Debris;

    fn firework_projectile(data: u32, creation_time: f64) -> Projectile {
        Projectile::create(
            1,
            Debris {
                value: u32::from(ID) | (data << 14),
                position: [0., 80., 0.],
                velocity: [0., 30., 0.],
                angular: [0.; 3],
                stop: 0,
                incendiary: false,
                trail: None,
            },
            creation_time,
            None,
            false,
        )
    }

    #[test]
    fn fireworks_decode_bits_and_respect_altitude_delay_and_removal() {
        let data = 5 | (1 << 3) | (1 << 4) | (6 << 5);
        assert_eq!(shape(data), 5);
        assert_eq!(altitude(data), 1);
        assert_eq!(flickering(data), 0.66);
        assert_eq!(color(data), [255, 170, 0]);
        assert_eq!(scale(data), 1.1);

        let mut low = firework_projectile(0, 10.0);
        register(&mut low);
        assert_eq!(low.stop, 1);
        assert!(low.trail.is_some());
        assert!(!expired(&low, 10.79));
        assert!(expired(&low, 10.8));
        low.removed = true;
        assert!(!expired(&low, 12.0));

        let high = firework_projectile(1 << 3, 10.0);
        assert!(!expired(&high, 11.29));
        assert!(expired(&high, 11.3));
    }
}
