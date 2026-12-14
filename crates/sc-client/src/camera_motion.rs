//! Bounded presentation interpolation of authoritative eye positions. No physics,
//! prediction, extrapolation, input permissions or saved state live here.
use bevy::{platform::time::Instant, prelude::*};

#[derive(Component)]
pub struct Seat {
    pub mount: u64,
    pub offset: Vec3,
}

type MountFilter = (Without<crate::Player>, Without<crate::client::PlayerAvatar>);

#[derive(bevy::ecs::system::SystemParam)]
pub struct Seats<'w, 's> {
    mounts: Query<'w, 's, (&'static Seat, &'static Transform), MountFilter>,
}

impl Seats<'_, '_> {
    pub fn feet(&self, id: u64) -> Option<Vec3> {
        self.mounts
            .iter()
            .find(|(seat, _)| seat.mount == id)
            .map(|(seat, transform)| transform.transform_point(seat.offset))
    }
}

#[derive(Default)]
pub struct Motion {
    segment: Option<Segment>,
}
struct Segment {
    from: Vec3,
    target: Vec3,
    tick: u64,
    received: Instant,
    duration: f32,
}
impl Motion {
    pub fn push(&mut self, target: Vec3, tick: u64, now: Instant, reset: bool) {
        let from = self.sample(now).unwrap_or(target);
        let duration = self.segment.as_ref().map_or(0., |s| {
            (tick.saturating_sub(s.tick) as f32 * sc_world::protocol::DT)
                .clamp(sc_world::protocol::DT, 0.1)
        });
        if !reset && let Some(previous) = &mut self.segment {
            if tick < previous.tick {
                return;
            }
            if target == previous.target {
                previous.tick = tick;
                return;
            }
        }
        let snap = reset || self.segment.is_none() || from.distance_squared(target) > 4.;
        self.segment = Some(Segment {
            from: if snap { target } else { from },
            target,
            tick,
            received: now,
            duration,
        });
    }
    pub fn sample(&self, now: Instant) -> Option<Vec3> {
        self.segment.as_ref().map(|s| {
            let alpha = if s.duration > 0. {
                (now.saturating_duration_since(s.received).as_secs_f32() / s.duration).min(1.)
            } else {
                1.
            };
            s.from.lerp(s.target, alpha)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn thirty_hz_authority_has_continuous_120_hz_presentation_and_no_extrapolation() {
        let start = Instant::now();
        let mut motion = Motion::default();
        motion.push(Vec3::ZERO, 0, start, true);
        let mut previous = Vec3::ZERO;
        for tick in 1..=30 {
            let at = start + Duration::from_secs_f64(tick as f64 / 30.);
            motion.push(Vec3::X * tick as f32 * 0.1, tick, at, false);
            for frame in 1..=4 {
                let p = motion
                    .sample(at + Duration::from_secs_f32(frame as f32 / 120.))
                    .unwrap();
                assert!(p.x > previous.x);
                assert!((p.x - previous.x - 0.025).abs() < 0.00001);
                previous = p;
            }
        }
        assert_eq!(
            motion.sample(start + Duration::from_secs(5)),
            Some(Vec3::X * 3.)
        );
    }
    #[test]
    fn stationary_packets_do_not_restart_blends_and_resets_snap() {
        let now = Instant::now();
        let mut m = Motion::default();
        m.push(Vec3::ZERO, 0, now, true);
        m.push(Vec3::X, 1, now, false);
        m.push(Vec3::X, 2, now + Duration::from_millis(10), false);
        assert_eq!(m.sample(now + Duration::from_millis(40)), Some(Vec3::X));
        m.push(Vec3::ZERO, 0, now, false);
        assert_eq!(m.sample(now + Duration::from_millis(40)), Some(Vec3::X));
        m.push(Vec3::Y, 3, now, true);
        assert_eq!(m.sample(now), Some(Vec3::Y));
        m.push(Vec3::splat(100.), 4, now, false);
        assert_eq!(m.sample(now), Some(Vec3::splat(100.)));
    }
}
