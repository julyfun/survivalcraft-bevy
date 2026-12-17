use crate::navigation::Orders;
use crate::{
    body_profile::{component, guid_index},
    catalog::parse_vec3,
};
use bevy::math::{Quat, Vec2, Vec3};
use roxmltree::Document;
use sc_core::noise::Random;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Phase {
    Mounting,
    Riding,
    Dismounting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RidingView {
    #[serde(default, skip_serializing_if = "idle")]
    pub rowing: u8,
    pub mount: u64,
    pub phase: Phase,
}

pub const ROWING_HZ: f64 = 1.1;
pub const LEFT: u8 = 1;
pub const RIGHT: u8 = 2;

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "Serde skip_serializing_if requires a reference to the field"
)]
pub(crate) fn idle(rowing: &u8) -> bool {
    *rowing == 0
}

impl RidingView {
    pub fn seated(self) -> Option<u64> {
        (self.phase == Phase::Riding).then_some(self.mount)
    }
}

pub fn riding_look(yaw: f32, pitch: f32, previous: f32, mount: f32) -> (f32, f32) {
    let limit = 140_f32.to_radians();
    let relative = crate::creature_roaming::normalize_angle(yaw - previous);
    (
        (mount + relative.clamp(-limit, limit)).rem_euclid(std::f32::consts::TAU),
        pitch.clamp(-82_f32.to_radians(), 82_f32.to_radians()),
    )
}

pub fn score_mount(
    eye: Vec3,
    forward: Vec3,
    position: Vec3,
    velocity: Vec3,
    yaw: f32,
    offset: Vec3,
) -> Option<f32> {
    let seat = position + Quat::from_rotation_y(yaw) * offset;
    let distance = eye.distance(seat);
    (distance < 2.5
        && velocity.length_squared() < 1.
        && forward.dot((seat - eye).try_normalize()?) > 0.33)
        .then_some(2.5 - distance)
}

#[derive(Clone)]
pub struct Mount {
    pub mount_offset: [f32; 3],
    pub dismount_offset: [f32; 3],
    pub boat: bool,
    pub steed: bool,
    pub dump_rider: bool,
    pub stubborn_probability: Option<f32>,
}

#[derive(bevy::prelude::Resource, Clone)]
pub struct Profiles {
    pub rider_offset: [f32; 3],
    pub mounts: HashMap<String, Mount>,
    pub saddled: HashMap<String, String>,
}

impl Profiles {
    pub fn seat(&self, mount: &Mount) -> Vec3 {
        Vec3::from_array(mount.mount_offset) + Vec3::from_array(self.rider_offset)
    }

    pub(crate) fn from_database(doc: &Document<'_>) -> Result<Self, String> {
        let by = guid_index(doc);
        let templates: HashMap<_, _> = doc
            .descendants()
            .filter(|n| n.has_tag_name("EntityTemplate"))
            .filter_map(|n| Some((n.attribute("Name")?, n)))
            .collect();
        let player = *templates.get("Player").ok_or("Missing Player template")?;
        let rider = component(player, "Rider", &by, 0)?;
        let rider_offset = parse_vec3(
            rider.get("RiderOffset").ok_or("Missing RiderOffset")?,
            "RiderOffset",
            "Player",
        )?;
        let mut mounts = HashMap::new();
        let mut saddled = HashMap::new();
        for (&name, &node) in &templates {
            let base = name
                .strip_suffix("_Saddled")
                .filter(|base| templates.contains_key(base));
            if let Some(base) = base {
                saddled.insert(base.to_owned(), name.to_owned());
            }
            let get = |key| component(node, key, &by, 0);
            let mount = get("Mount")?;
            if mount.is_empty() {
                continue;
            }
            let offset = |key: &str| {
                parse_vec3(
                    mount
                        .get(key)
                        .ok_or_else(|| format!("Missing {key} for {name}"))?,
                    key,
                    name,
                )
            };
            let stubborn = get("StubbornSteedBehavior")?;
            let stubborn_probability = if stubborn.is_empty() {
                None
            } else {
                Some(
                    stubborn
                        .get("StubbornProbability")
                        .and_then(|v| v.parse::<f32>().ok())
                        .filter(|v| v.is_finite() && *v >= 0.)
                        .ok_or_else(|| format!("Invalid StubbornProbability for {name}"))?,
                )
            };
            mounts.insert(
                name.to_owned(),
                Mount {
                    mount_offset: offset("MountOffset")?,
                    dismount_offset: offset("DismountOffset")?,
                    boat: !get("Boat")?.is_empty(),
                    steed: base.is_some() && !get("SteedBehavior")?.is_empty(),
                    dump_rider: !get("DumpRiderBehavior")?.is_empty(),
                    stubborn_probability,
                },
            );
        }
        Ok(Self {
            rider_offset,
            mounts,
            saddled,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Behavior {
    Free,
    Wait,
    Ride,
    Dump,
    Stubborn,
}

impl Behavior {
    pub fn importance(self) -> f32 {
        match self {
            Self::Free => 0.,
            Self::Wait => 4.,
            Self::Ride => 275.,
            Self::Dump => 220.,
            Self::Stubborn => 210.,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Steed {
    random: Random,
    pub stubborn_end_time: f64,
    wait_until: f64,
    gear: usize,
    held: bool,
    remaining: f32,
    blocked: f32,
    turn: f32,
    buck_in: f32,
    stubborn_offset: f64,
    pub head_shake: f32,
    pub drive: Option<(Orders, f32)>,
}

impl Steed {
    pub fn new(seed: u32) -> Self {
        Self {
            random: Random::new(seed),
            stubborn_end_time: 0.,
            wait_until: 0.,
            gear: 1,
            held: false,
            remaining: 0.,
            blocked: 0.,
            turn: 0.,
            buck_in: 0.,
            stubborn_offset: f64::from(Random::new(seed).unit()),
            head_shake: 0.,
            drive: None,
        }
    }

    pub fn behavior(
        &mut self,
        mount: &Mount,
        time: f64,
        dt: f32,
        ridden: bool,
        nearby: bool,
        fed: bool,
    ) -> Behavior {
        if fed {
            self.stubborn_end_time = 0.;
        }
        if !ridden {
            self.gear = 1;
            self.held = false;
            self.turn = 0.;
            self.blocked = 0.;
            self.buck_in = 0.;
            return if mount.steed && (nearby || time < self.wait_until) {
                Behavior::Wait
            } else {
                Behavior::Free
            };
        }
        if !mount.steed && mount.dump_rider {
            return Behavior::Dump;
        }
        if mount.steed {
            self.wait_until = time + 10.;
        }
        self.head_shake = (self.head_shake - dt).max(0.);
        if let Some(p) = mount.stubborn_probability
            && !fed
        {
            if time >= self.stubborn_end_time
                && p > 0.
                && crate::vitals::periodic(time, dt, 1., self.stubborn_offset)
                && self.random.unit() < p
            {
                self.stubborn_end_time = time + 60. + 60. * f64::from(self.random.unit());
            }
            if time < self.stubborn_end_time {
                self.gear = 1;
                self.turn = 0.;
                return Behavior::Stubborn;
            }
        }
        if mount.steed {
            Behavior::Ride
        } else {
            Behavior::Free
        }
    }

    pub fn ordered(axes: [f32; 3], jump: bool) -> bool {
        axes[0].abs() > 0.25 || axes[2].abs() > 0.25 || jump
    }

    pub fn refuse(&mut self) -> bool {
        if self.head_shake > 0. {
            return false;
        }
        self.head_shake = 0.6 + 0.4 * self.random.unit();
        true
    }

    pub fn control(&mut self, axes: [f32; 3], jump: bool, obstructed: bool, dt: f32) -> Orders {
        const SPEEDS: [f32; 5] = [-0.33, 0., 0.33, 0.66, 1.];
        let forward = -axes[2];
        if forward.abs() <= 0.25 {
            self.held = false;
        } else if !self.held && forward.abs() > 0.5 {
            self.held = true;
            let gear = self
                .gear
                .saturating_add_signed(forward.signum() as isize)
                .min(4);
            if gear != self.gear {
                self.gear = gear;
                self.remaining = match gear {
                    0 => 1.25,
                    4 => 8. + 4. * self.random.unit(),
                    _ => 0.,
                };
            }
        }
        if self.remaining > 0. {
            self.remaining -= dt;
            if self.remaining <= 0. {
                self.gear = self.gear.clamp(1, 3);
            }
        }
        self.blocked = if obstructed && self.gear != 1 {
            self.blocked + dt
        } else {
            0.
        };
        if self.blocked > 0.75 {
            self.gear = 1;
            self.blocked = 0.;
        }
        self.turn += (axes[0].clamp(-0.5, 0.5) - self.turn) * (2. * dt).min(1.);
        Orders {
            walk: Some(Vec2::Y * SPEEDS[self.gear]),
            turn: Vec2::X * self.turn,
            jump: f32::from(jump),
            ..Orders::default()
        }
    }

    pub fn buck(&mut self, dt: f32) -> (Orders, bool) {
        self.buck_in -= dt;
        let jump = self.buck_in <= 0.;
        if jump {
            self.buck_in = 0.6 + self.random.unit();
            self.turn = 2. * self.random.unit() - 1.;
        }
        let throw = jump && self.random.unit() < 0.25;
        (
            Orders {
                walk: Some(Vec2::Y),
                turn: Vec2::X * self.turn,
                jump: f32::from(jump),
                ..Orders::default()
            },
            throw,
        )
    }
}

#[test]
fn steed_shifts_once_per_press_and_times_out_at_both_limits() {
    let mut s = Steed::new(1);
    let mut step = |forward: f32, dt| {
        s.control([0., 0., -forward], false, false, dt)
            .walk
            .unwrap()
            .y
    };
    assert_eq!(step(0.5_f32, 0.), 0.);
    for (before, after) in [(0., 0.33), (0.33, 0.66), (0.66, 1.)] {
        assert_eq!(step(0.25, 0.), before);
        assert_eq!(step(1., 0.), after);
        assert_eq!(step(0.26, 0.), after);
        assert_eq!(step(1., 0.), after);
    }
    assert_eq!(step(1., 7.99), 1.);
    assert_eq!(step(1., 4.02), 0.66);
    for after in [0.33, 0., -0.33] {
        step(0., 0.);
        assert_eq!(step(-1., 0.), after);
    }
    assert_eq!(step(-1., 1.), -0.33);
    assert_eq!(step(-1., 0.25), 0.);
}

#[test]
fn steed_smooths_turn_forwards_jump_and_requires_continuous_obstruction() {
    let mut s = Steed::new(2);
    let o = s.control([1., 0., -1.], true, false, 0.1);
    assert_eq!(o.jump, 1.);
    assert_eq!(o.turn, Vec2::X * 0.1);
    for (blocked, dt, speed) in [
        (true, 0.75, 0.33),
        (false, 0.1, 0.33),
        (true, 0.75, 0.33),
        (true, 0.01, 0.),
    ] {
        let o = s.control([-1., 0., -1.], false, blocked, dt);
        assert_eq!(o.walk, Some(Vec2::Y * speed));
        assert_eq!(o.jump, 0.);
        assert!(o.turn.x.abs() <= 0.5);
    }
}

#[test]
fn steed_stubbornness_and_waiting_compete_with_ordinary_behaviors() {
    use Behavior::*;
    use crate::herding::{
        Behavior::{Walk, Fear, Mount},
        select,
    };
    let profiles =
        Profiles::from_database(crate::body_profile::original_database().unwrap()).unwrap();
    for (base, saddled) in &profiles.saddled {
        assert!(!profiles.mounts[base].steed);
        assert!(profiles.mounts[saddled].steed);
    }
    let mut m = profiles.mounts["Horse_Palomino_Saddled"].clone();
    let mut s = Steed::new(3);
    assert_eq!(s.behavior(&m, 1., 1., false, true, false), Wait);
    assert_eq!(s.behavior(&m, 2., 1., true, false, false), Ride);
    assert_eq!(s.behavior(&m, 3., 1., false, false, false), Wait);
    assert_eq!(s.behavior(&m, 30., 1., false, false, false), Free);
    m.stubborn_probability = Some(1.);
    assert_eq!(s.behavior(&m, 31., 1., true, false, true), Ride);
    assert_eq!(s.behavior(&m, 32., 1., true, false, false), Stubborn);
    assert!((92. ..=152.).contains(&s.stubborn_end_time));
    assert_eq!(s.behavior(&m, 90., 0., true, false, false), Stubborn);
    assert_eq!(s.behavior(&m, 91., 0., true, false, true), Ride);
    assert_eq!(s.stubborn_end_time, 0.);
    for (mode, level) in [(Ride, 275.), (Dump, 220.), (Stubborn, 210.)] {
        assert_eq!(mode.importance(), level);
        let mount = (Mount, level);
        assert_eq!(
            select(true, [(Walk, 10.), (Fear, 200.), mount]),
            Some(Mount)
        );
        assert_eq!(select(true, [(Fear, level + 1.), mount]), Some(Fear));
    }
}

#[test]
fn riding_look_tracks_turns_across_wrap_and_limits_both_axes() {
    for sign in [-1., 1.] {
        let (yaw, pitch) = riding_look(sign * 3., sign * 1.55, 0., 0.2);
        let relative = crate::creature_roaming::normalize_angle(yaw - 0.2);
        assert!((relative.to_degrees() - sign * 140.).abs() < 0.001);
        assert!((pitch.to_degrees() - sign * 82.).abs() < 0.001);
    }
    let (yaw, _) = riding_look(0.1, 0., std::f32::consts::TAU - 0.1, 0.2);
    assert!((yaw - 0.4).abs() < 1e-5);
}

#[test]
fn riding_templates_inherit_offsets_and_behavior_overrides() {
    let p = Profiles::from_database(crate::body_profile::original_database().unwrap()).unwrap();
    assert_eq!(p.rider_offset, [0., -0.71, 0.]);
    assert_eq!(p.saddled.len(), 7);
    assert!(!p.saddled.contains_key("Zebra"));
    for name in [
        "Horse_Bay",
        "Horse_Black",
        "Horse_Chestnut",
        "Horse_Palomino",
        "Horse_White",
        "Donkey",
        "Camel",
    ] {
        assert_eq!(p.saddled[name], format!("{name}_Saddled"));
        let m = &p.mounts[&p.saddled[name]];
        assert!(m.steed);
        assert_eq!(m.dump_rider, name != "Donkey");
        assert_eq!(m.dismount_offset, [1.5, 0.3, 0.]);
        let (offset, probability) = match name {
            "Donkey" => ([0., 1.27, 0.1], 0.025),
            "Camel" => ([0., 1.86, 0.12], 0.0025),
            "Horse_Palomino" => ([0., 1.35, 0.15], 0.),
            _ => ([0., 1.35, 0.15], 0.00125),
        };
        assert_eq!(m.mount_offset, offset);
        assert_eq!(m.stubborn_probability, Some(probability));
    }
    assert_eq!(p.mounts["Donkey"].stubborn_probability, Some(0.5));
    let boat = &p.mounts["Boat"];
    assert!(boat.boat && !boat.steed && !boat.dump_rider && boat.stubborn_probability.is_none());
}

#[test]
fn score_mount_strict_limits_and_preference() {
    let score = |position, velocity, forward| {
        score_mount(Vec3::ZERO, forward, position, velocity, 0., Vec3::ZERO)
    };
    let ahead = |p| score(p, Vec3::ZERO, Vec3::Z);
    assert_eq!(ahead(Vec3::Z * 2.5), None);
    assert_eq!(ahead(Vec3::new(0., 1.5, 2.)), None);
    assert_eq!(score(Vec3::Z, Vec3::X, Vec3::Z), None);
    assert_eq!(score(Vec3::Z, Vec3::X * 0.999, Vec3::Z), Some(1.5));
    let look = |z: f32| Vec3::new((1. - z * z).sqrt(), 0., z);
    assert_eq!(score(Vec3::Z, Vec3::ZERO, look(0.33)), None);
    assert_eq!(score(Vec3::Z, Vec3::ZERO, look(0.331)), Some(1.5));
    let best = [2., 1., 1.5]
        .into_iter()
        .filter_map(|d| ahead(Vec3::Z * d))
        .max_by(f32::total_cmp);
    assert_eq!(best, Some(1.5));
}

#[test]
fn score_mount_looks_at_rotated_seat_from_eye() {
    let score = |eye, yaw| {
        score_mount(
            eye,
            Vec3::X,
            Vec3::NEG_Z,
            Vec3::ZERO,
            yaw,
            Vec3::new(-1., 1., 0.5),
        )
    };
    let turn = std::f32::consts::FRAC_PI_2;
    assert_eq!(score(Vec3::Y, turn), Some(2.));
    assert_eq!(score(Vec3::Y - 2. * Vec3::X, turn), None);
    assert_eq!(score(Vec3::Y, 0.), None);
    assert_eq!(score(Vec3::Y, -turn), None);
}

#[test]
fn stubborn_checks_once_per_second_and_refuses_orders() {
    assert!(!Steed::ordered([0.2, 0., -0.25], false));
    assert!(Steed::ordered([0., 0., -0.5], false));
    assert!(Steed::ordered([0.3, 0., 0.], false));
    assert!(Steed::ordered([0., 0., 0.], true));

    let mut steed = Steed::new(7);
    assert!(steed.refuse());
    let shake = steed.head_shake;
    assert!((0.6..1.0).contains(&shake));
    assert!(!steed.refuse());

    let mount = Mount {
        steed: true,
        dump_rider: false,
        stubborn_probability: Some(1.0),
        mount_offset: [0.; 3],
        dismount_offset: [0.; 3],
        boat: false,
    };
    // Between periodic ticks (< 1.0s), stubbornness does not re-sample.
    let mut t = 0.0;
    let mut became_stubborn = false;
    for _ in 0..20 {
        t += 0.1;
        if steed.behavior(&mount, t, 0.1, true, true, false) == Behavior::Stubborn {
            became_stubborn = true;
            break;
        }
    }
    assert!(became_stubborn);
    assert_eq!(steed.behavior(&mount, t, 0.1, true, true, true), Behavior::Ride);

    let palomino = Mount {
        stubborn_probability: Some(0.0),
        ..mount
    };
    assert_eq!(steed.behavior(&palomino, 2.0, 0.1, true, true, false), Behavior::Ride);
}
