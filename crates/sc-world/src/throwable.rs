//! Throwable aim rules and launch scatter vector.
use crate::{
    navigation,
    weapon_aim::{Context, Output, Phase, Pose, Shot, State},
};
use sc_core::noise::Random;
use bevy::math::Vec3;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};
#[derive(Deserialize)]
pub struct Profile {
    pub speed: f32,
    pub spear: bool,
}
#[derive(bevy::prelude::Resource, Clone)]
pub struct Profiles(Arc<BTreeMap<u16, Profile>>);
impl Profiles {
    fn cached() -> Result<&'static Self, String> {
        static DATA: OnceLock<Result<Profiles, String>> = OnceLock::new();
        DATA.get_or_init(|| Self::from_json(include_str!("../../../data/throwables24.json")))
            .as_ref()
            .map_err(Clone::clone)
    }
    pub fn load() -> Result<Self, String> {
        Self::cached().cloned()
    }
    pub fn from_json(json: &str) -> Result<Self, String> {
        let data: BTreeMap<u16, Profile> =
            serde_json::from_str(json).map_err(|e| format!("Invalid throwable catalog: {e}"))?;
        if data
            .iter()
            .any(|(&id, p)| id == 0 || id >= 1024 || !p.speed.is_finite() || p.speed < 0.)
        {
            return Err("Invalid throwable profile".into());
        }
        Ok(Self(Arc::new(data)))
    }
    pub fn supported(&self, value: u32) -> bool {
        self.0.contains_key(&((value & 1023) as u16))
    }
}
#[expect(clippy::unwrap_used, reason = "test helper for embedded validated data")]
pub fn profiles() -> &'static BTreeMap<u16, Profile> {
    &Profiles::cached().unwrap().0
}
pub struct Thrower {
    pub count: u32,
    pub inventory: bool,
    pub player: bool,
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
#[expect(clippy::unwrap_used, reason = "test helper for embedded validated data")]
pub fn step(
    state: &mut State,
    random: &mut Random,
    c: &Context,
    count: u32,
    inventory: bool,
    player: bool,
    fire: impl FnMut(Shot) -> bool,
) -> Output {
    Profiles::load().unwrap().step(
        state,
        random,
        c,
        Thrower {
            count,
            inventory,
            player,
        },
        fire,
    )
}
impl Profiles {
    #[expect(clippy::unwrap_used, reason = "test helper for embedded validated data")]
pub fn step(
        &self,
        state: &mut State,
        random: &mut Random,
        c: &Context,
        thrower: Thrower,
        mut fire: impl FnMut(Shot) -> bool,
    ) -> Output {
        let mut out = Output {
            value: c.value,
            ..Default::default()
        };
        let profile = self.0.get(&((c.value & 1023) as u16));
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
                if thrower.inventory && thrower.count > 0 {
                    let Some(profile) = profile else {
                        return out;
                    };
                    let mut speed = profile.speed;
                    if thrower.player {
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
}

#[cfg(test)]
#[path = "throwable_tests.rs"]
mod tests;
