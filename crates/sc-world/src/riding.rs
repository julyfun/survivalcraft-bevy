use crate::{
    body_profile::{component, guid_index},
    catalog::parse_vec3,
};
use bevy::math::{Quat, Vec3};
use roxmltree::Document;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Phase {
    Mounting,
    Riding,
    Dismounting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RidingView {
    pub mount: u64,
    pub phase: Phase,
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
    rider: Vec3,
    eye: Vec3,
    forward: Vec3,
    position: Vec3,
    velocity: Vec3,
    yaw: f32,
    offset: Vec3,
) -> Option<f32> {
    let distance = rider.distance(position);
    if distance < 2.5 && velocity.length_squared() < 1. {
        let seat = position + Quat::from_rotation_y(yaw) * offset;
        if forward.dot((seat - eye).try_normalize()?) > 0.33 {
            return Some(2.5 - distance);
        }
    }
    None
}

#[derive(Clone)]
pub struct Mount {
    pub mount_offset: [f32; 3],
    pub dismount_offset: [f32; 3],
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
            if let Some(base) = name.strip_suffix("_Saddled")
                && templates.contains_key(base)
            {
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
                    steed: !get("SteedBehavior")?.is_empty(),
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
    assert!(!boat.steed && !boat.dump_rider && boat.stubborn_probability.is_none());
}

#[test]
fn score_mount_strict_limits_and_preference() {
    let score = |position, velocity, forward| {
        score_mount(
            Vec3::ZERO,
            Vec3::ZERO,
            forward,
            position,
            velocity,
            0.,
            Vec3::ZERO,
        )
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
    let score = |yaw| {
        score_mount(
            Vec3::ZERO,
            Vec3::Y,
            Vec3::X,
            Vec3::NEG_Z,
            Vec3::ZERO,
            yaw,
            Vec3::new(-1., 1., 0.5),
        )
    };
    assert_eq!(score(std::f32::consts::FRAC_PI_2), Some(1.5));
    assert_eq!(score(0.), None);
    assert_eq!(score(-std::f32::consts::FRAC_PI_2), None);
}
