//! Original ThrowableBlockBehavior.OnAim and Random.Vector3(5,10).
use crate::{
    navigation,
    noise::Random,
    weapon_aim::{Context, Output, Phase, Pose, Shot, State},
};
use bevy::math::Vec3;
use serde::Deserialize;
use std::{collections::BTreeMap, sync::OnceLock};
#[derive(Deserialize)]
pub struct Profile {
    pub speed: f32,
    pub spear: bool,
}
pub fn profiles() -> &'static BTreeMap<u16, Profile> {
    static DATA: OnceLock<BTreeMap<u16, Profile>> = OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(include_str!("data/throwables24.json")).unwrap())
}
pub fn supported(value: u32) -> bool {
    profiles().contains_key(&((value & 1023) as u16))
}
fn float(r: &mut Random, lo: f32, hi: f32) -> f32 {
    lo + r.unit() * (hi - lo)
}
pub fn angular(random: &mut Random) -> Vec3 {
    loop {
        let x = 2. * random.unit() - 1.;
        let y = 2. * random.unit() - 1.;
        let radius = x * x + y * y;
        if radius < 1. {
            let h = navigation::sqrt(1. - radius);
            return navigation::normalize(Vec3::new(2. * x * h, 2. * y * h, 1. - 2. * radius))
                * float(random, 5., 10.);
        }
    }
}
pub fn step(
    state: &mut State,
    random: &mut Random,
    c: &Context,
    count: u32,
    inventory: bool,
    player: bool,
    mut fire: impl FnMut(Shot) -> bool,
) -> Output {
    let mut out = Output {
        value: c.value,
        ..Default::default()
    };
    let profile = profiles().get(&((c.value & 1023) as u16));
    let spear = profile.is_some_and(|p| p.spear);
    match c.phase {
        Phase::InProgress => {
            state.pose = Some(Pose {
                hand: 3.2,
                offset: if spear {
                    Vec3::new(0., -0.25, 0.)
                } else {
                    Vec3::ZERO
                },
                rotation: if spear {
                    Vec3::new(f32::from_bits(0x40490fd0), 0., 0.)
                } else {
                    Vec3::ZERO
                },
            });
            out.sights = Some(c.direction);
            out.first = Some((
                Vec3::new(0., 0.7, 0.34),
                if spear {
                    Vec3::new(-1.5, 0., 0.)
                } else {
                    Vec3::ZERO
                },
            ));
        }
        Phase::Cancelled => {}
        Phase::Completed => {
            let position = c.eye + c.right * 0.4;
            let direction = navigation::normalize(position + c.direction * 10. - position);
            if inventory && count > 0 {
                let Some(profile) = profile else {
                    return out;
                };
                let mut speed = profile.speed;
                if player {
                    speed *= 0.5 * (c.strength - 1.) + 1.;
                }
                let velocity = c.velocity + direction * speed;
                let spin = angular(random);
                if fire(Shot {
                    value: c.value,
                    position,
                    velocity,
                    angular: spin,
                    disappear: false,
                }) {
                    out.remove = 1;
                    out.poke = true;
                    out.sounds.push(crate::weapon_aim::Sound {
                        name: "Audio/Throw",
                        volume: float(random, 0.2, 0.3),
                        pitch: float(random, -0.2, 0.2),
                        position: Some(c.eye),
                        minimum: 2.,
                        delay: None,
                    });
                }
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "throwable_tests.rs"]
mod tests;
