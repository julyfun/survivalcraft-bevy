use bevy::math::Vec3;
use sc_core::noise::Random;
use sc_sim::extensions::AreaEffect;
use sc_world::protocol::{HZ, PlayerId};
use serde::{Deserialize, Serialize};

const SECOND: u64 = HZ as u64;
const COOLDOWN: u64 = 2 * SECOND;
pub(crate) const LIMIT: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindRegion {
    pub center: [f32; 3],
    pub radius: f32,
    pub half_height: f32,
    pub direction: [f32; 3],
    pub strength: f32,
    pub start_tick: u64,
    pub end_tick: u64,
    pub seed: u32,
}

impl WindRegion {
    pub(crate) fn valid(&self) -> bool {
        let duration = self.end_tick.saturating_sub(self.start_tick);
        (5 * SECOND..=30 * SECOND).contains(&duration)
            && Vec3::from_array(self.center).is_finite()
            && Vec3::from_array(self.direction).is_normalized()
            && [self.radius, self.half_height, self.strength]
                .iter()
                .all(|x| x.is_finite() && *x > 0.)
            && self.strength <= 1.
    }

    /// Full strength in the inner half, tapering to zero at the wall and caps.
    pub fn sample(&self, pos: Vec3, tick: u64) -> f32 {
        if !(self.start_tick..self.end_tick).contains(&tick) {
            return 0.;
        }
        let d = pos - Vec3::from_array(self.center);
        let radial = d.x.hypot(d.z) / self.radius;
        let height = d.y.abs() / self.half_height;
        self.strength * (2. * (1. - radial.max(height))).clamp(0., 1.)
    }
}

#[derive(Default)]
pub struct WindField {
    regions: Vec<(PlayerId, WindRegion)>,
}

impl WindField {
    pub fn spawn_region(&mut self, player: PlayerId, region: WindRegion) -> Result<(), String> {
        if !region.valid() {
            return Err("Invalid region".into());
        }
        if self.regions.len() >= LIMIT {
            return Err("Too many active regions".into());
        }
        // Cooldown is shorter than the shortest lifetime, so no separate timer is needed.
        if self.regions.iter().any(|(id, r)| {
            *id == player && region.start_tick.saturating_sub(r.start_tick) < COOLDOWN
        }) {
            return Err("Action on cooldown".into());
        }
        self.regions.push((player, region));
        Ok(())
    }

    pub fn sample(&self, pos: Vec3, tick: u64) -> f32 {
        self.regions
            .iter()
            .map(|(_, r)| r.sample(pos, tick))
            .sum::<f32>()
            .min(1.)
    }

    pub fn expire(&mut self, tick: u64) -> bool {
        let count = self.regions.len();
        self.regions.retain(|(_, r)| r.end_tick > tick);
        count != self.regions.len()
    }
}

impl AreaEffect for WindField {
    fn trigger(&mut self, player: PlayerId, position: Vec3, tick: u64) -> Result<(), String> {
        let mut random = Random::new((tick ^ player.rotate_left(16)) as u32);
        let (z, x) = (std::f32::consts::TAU * random.unit()).sin_cos();
        self.spawn_region(
            player,
            WindRegion {
                center: position.to_array(),
                radius: 12.,
                half_height: 6.,
                direction: [x, 0., z],
                strength: 0.5 + random.unit() * 0.5,
                start_tick: tick,
                end_tick: tick.saturating_add(random.range(5, 30) as u64 * SECOND),
                seed: random.integer(),
            },
        )
    }

    fn expire(&mut self, tick: u64) -> bool {
        self.expire(tick)
    }

    fn clear(&mut self) {
        self.regions.clear();
    }

    fn snapshot(&self) -> Option<serde_json::Value> {
        (!self.regions.is_empty()).then(|| {
            self.regions
                .iter()
                .map(|(_, region)| serde_json::json!(region))
                .collect()
        })
    }

    fn thermal_delta(&self, position: Vec3, tick: u64) -> f32 {
        -6. * self.sample(position, tick)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(start_tick: u64) -> WindRegion {
        WindRegion {
            center: [0.; 3],
            radius: 10.,
            half_height: 4.,
            direction: Vec3::X.to_array(),
            strength: 0.75,
            start_tick,
            end_tick: start_tick + 5 * SECOND,
            seed: 1,
        }
    }

    #[test]
    fn cylinder_fades_at_both_boundaries_and_expires() -> Result<(), String> {
        let r = region(10);
        let mut field = WindField::default();
        field.spawn_region(1, r)?;
        assert_eq!(field.sample(Vec3::ZERO, 9), 0.);
        assert_eq!(field.sample(Vec3::ZERO, 10), 0.75);
        assert_eq!(field.sample(Vec3::Z * 7.5, 10), 0.375);
        assert_eq!(field.sample(-Vec3::Y * 3., 10), 0.375);
        assert_eq!(field.sample(Vec3::new(8., 0., 8.), 10), 0.);
        assert_eq!(field.sample(Vec3::Y * 4., 10), 0.);
        assert!(!field.expire(r.end_tick - 1));
        assert_eq!(field.sample(Vec3::ZERO, r.end_tick), 0.);
        assert!(field.expire(r.end_tick));
        assert!(field.snapshot().is_none());
        Ok(())
    }

    #[test]
    fn overlap_capacity_and_player_cooldown_are_bounded() -> Result<(), String> {
        let mut field = WindField::default();
        field.spawn_region(1, region(0))?;
        assert!(field.spawn_region(1, region(COOLDOWN - 1)).is_err());
        field.spawn_region(2, region(0))?;
        assert_eq!(field.sample(Vec3::ZERO, 0), 1.);
        assert_eq!(field.thermal_delta(Vec3::ZERO, 0), -6.);
        field.spawn_region(1, region(COOLDOWN))?;
        for id in 3..LIMIT as u64 {
            field.spawn_region(id, region(COOLDOWN))?;
        }
        assert!(field.spawn_region(100, region(COOLDOWN)).is_err());
        assert!(field.expire(5 * SECOND));
        field.spawn_region(100, region(5 * SECOND))?;
        for end_tick in [5 * SECOND - 1, 30 * SECOND + 1] {
            assert!(
                field
                    .spawn_region(
                        101,
                        WindRegion {
                            end_tick,
                            ..region(0)
                        }
                    )
                    .is_err()
            );
        }
        Ok(())
    }
}
