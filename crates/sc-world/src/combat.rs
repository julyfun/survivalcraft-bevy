//! Melee hit and body attack arithmetic. The authority validates ray/reach.
use crate::navigation;
use sc_core::noise::Random;
use bevy::math::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, OnceLock},
};
#[derive(Clone, Deserialize)]
pub struct Property {
    pub id: u16,
    pub power: Vec<f32>,
    pub probability: Vec<f32>,
}
#[derive(Clone, Deserialize)]
pub struct Profile {
    pub power: f32,
    pub category: u32,
    pub name: String,
    pub verbs: Vec<String>,
    pub resilience: f32,
}
#[derive(Clone, Deserialize)]
pub struct Data {
    pub blocks: Vec<Property>,
    pub profiles: BTreeMap<String, Profile>,
    pub body_sounds: Vec<String>,
    pub swoosh: String,
}
#[derive(bevy::prelude::Resource, Clone)]
pub struct Profiles(Arc<Data>);
impl Profiles {
    fn cached() -> std::result::Result<&'static Self, String> {
        static DATA: OnceLock<std::result::Result<Profiles, String>> = OnceLock::new();
        DATA.get_or_init(|| Self::from_json(include_str!("../../../data/combat24.json")))
            .as_ref()
            .map_err(Clone::clone)
    }
    pub fn load() -> std::result::Result<Self, String> {
        Self::cached().cloned()
    }

    pub fn all_profiles(&self) -> &BTreeMap<String, Profile> {
        &self.0.profiles
    }

    pub fn block_power(&self, id: u16) -> f32 {
        self.0
            .blocks
            .iter()
            .find(|b| b.id == id)
            .and_then(|b| b.power.first().copied())
            .unwrap_or(1.0)
    }

    pub fn set_block_power(&mut self, id: u16, value: f32) {
        let data = Arc::make_mut(&mut self.0);
        if let Some(block) = data.blocks.iter_mut().find(|b| b.id == id)
            && !block.power.is_empty()
        {
            block.power[0] = value;
        }
    }

    pub fn set_creature_power(&mut self, name: &str, value: f32) {
        let data = Arc::make_mut(&mut self.0);
        if let Some(profile) = data.profiles.get_mut(name) {
            profile.power = value;
        }
    }
    pub fn from_json(json: &str) -> std::result::Result<Self, String> {
        let data: Data = serde_json::from_str(json)
            .map_err(|error| format!("Invalid combat catalog: {error}"))?;
        if data.blocks.first().is_none_or(|block| block.id != 0) {
            return Err("Combat catalog must start with the unarmed fallback".into());
        }
        let mut ids = BTreeSet::new();
        for block in &data.blocks {
            if block.id >= 1024 || !ids.insert(block.id) {
                return Err(format!("Invalid or duplicate combat block {}", block.id));
            }
            for (name, values) in [("power", &block.power), ("probability", &block.probability)] {
                if values.is_empty() || values.iter().any(|v| !v.is_finite() || *v < 0.) {
                    return Err(format!("Invalid combat block {} {name}", block.id));
                }
            }
        }
        if !data.profiles.contains_key("Player") {
            return Err("Combat catalog has no Player profile".into());
        }
        for (name, profile) in &data.profiles {
            if !profile.power.is_finite()
                || profile.power < 0.
                || !profile.resilience.is_finite()
                || profile.resilience <= 0.
                || profile.category.count_ones() != 1
                || profile.verbs.is_empty()
                || profile.name.len() > 512
            {
                return Err(format!("Invalid combat profile {name}"));
            }
        }
        Ok(Self(Arc::new(data)))
    }
    pub fn data(&self) -> &Data {
        &self.0
    }
}
impl Data {
    fn property(&self, value: u32) -> &Property {
        self.blocks
            .iter()
            .find(|p| u32::from(p.id) == value & 1023)
            .unwrap_or(&self.blocks[0])
    }
}
#[expect(clippy::unwrap_used, reason = "test helper for embedded validated data")]
pub fn data() -> &'static Data {
    Profiles::cached().unwrap().data()
}
pub fn float(r: &mut Random, min: f32, max: f32) -> f32 {
    min + r.unit() * (max - min)
}
pub fn direction3(r: &mut Random) -> Vec3 {
    loop {
        let x = 2. * r.unit() - 1.;
        let y = 2. * r.unit() - 1.;
        let square = x * x + y * y;
        if square < 1. {
            let root = navigation::sqrt(1. - square);
            return Vec3::new(2. * x * root, 2. * y * root, 1. - 2. * square);
        }
    }
}
pub fn vector3(r: &mut Random, length: f32) -> Vec3 {
    navigation::normalize(direction3(r)) * length
}
pub fn direction2(r: &mut Random) -> Vec2 {
    loop {
        let x = 2. * r.unit() - 1.;
        let y = 2. * r.unit() - 1.;
        let xx = x * x;
        let yy = y * y;
        let square = xx + yy;
        if square < 1. {
            let inverse = 1. / square;
            return navigation::normalize2(Vec2::new((xx - yy) * inverse, 2. * x * y * inverse));
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Miner {
    pub random: Random,
    #[serde(skip)]
    pub last: f64,
    #[serde(default)]
    pub attempts: u64,
    #[serde(default)]
    pub hits: u64,
    #[serde(default)]
    pub kills: u64,
    #[serde(skip)]
    pub dig_blocked: bool,
}
impl Miner {
    pub fn new(seed: u32) -> Self {
        Self {
            random: Random::new(seed),
            last: 0.,
            attempts: 0,
            hits: 0,
            kills: 0,
            dig_blocked: false,
        }
    }
    pub fn hit_with(&mut self, data: &Data, c: &Hit) -> Option<Swing> {
        if c.time - self.last <= 0.6600000262260437 {
            return None;
        }
        self.last = c.time;
        if !c.sufficient {
            return Some(Swing {
                insufficient: true,
                power: 0.,
                hit: false,
                swoosh: None,
            });
        }
        let p = data.property(c.item);
        let mut power = if c.item != 0 {
            p.power[((c.item >> 14) as usize) % p.power.len()]
                * c.power
                * float(&mut self.random, 0.8, 1.2)
        } else {
            c.power * float(&mut self.random, 0.8, 1.2)
        };
        let mut chance = if c.item != 0 {
            p.probability[((c.item >> 14) as usize) % p.probability.len()]
        } else {
            0.66
        };
        chance *= if navigation::sqrt(navigation::dot(c.target_velocity, c.target_velocity)) < 0.05
        {
            2.
        } else {
            1.
        };
        let swoosh = c.player.then(|| float(&mut self.random, -0.2, 0.2));
        let hit = if c.player {
            let hit = self.random.unit() < chance;
            power *= c.strength;
            hit
        } else {
            true
        };
        if c.player {
            self.attempts += 1;
            self.hits += u64::from(hit);
        }
        Some(Swing {
            insufficient: false,
            power,
            hit,
            swoosh,
        })
    }
}
pub struct Hit {
    pub time: f64,
    pub item: u32,
    pub power: f32,
    pub strength: f32,
    pub target_velocity: Vec3,
    pub player: bool,
    pub sufficient: bool,
}
pub struct Swing {
    pub insufficient: bool,
    pub power: f32,
    pub hit: bool,
    pub swoosh: Option<f32>,
}
pub struct Attacker<'a> {
    pub mass: f32,
    pub name: &'a str,
    pub verbs: &'a [String],
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Shared {
    pub random: Random,
    pub particles: Random,
    pub friendly_fire: bool,
}
impl Shared {
    pub fn new(seed: u32) -> Self {
        Self {
            random: Random::new(seed ^ 0x4154544b),
            particles: Random::new(seed ^ 0x48495456),
            friendly_fire: true,
        }
    }
}
pub struct Target {
    pub health: f32,
    pub invulnerable: bool,
    pub resilience: f32,
    pub mass: f32,
    pub impulse: Vec3,
    pub stun: f32,
    pub cause: Option<String>,
}
pub struct Strike<'a> {
    pub power: f32,
    pub melee: bool,
    pub direction: Vec3,
    pub attacker: Option<Attacker<'a>>,
    pub friendly_disabled: bool,
}
#[derive(Default)]
pub struct Result {
    pub damage: f32,
    pub killed: bool,
    pub attacked: bool,
    pub body_pitch: Option<f32>,
    pub knockback: Vec3,
}
pub fn attack(random: &mut Random, target: &mut Target, c: &Strike) -> Result {
    let mut result = Result {
        damage: 0.,
        killed: false,
        attacked: false,
        body_pitch: None,
        knockback: Vec3::ZERO,
    };
    if c.friendly_disabled {
        return result;
    }
    if c.power > 0. {
        let amount = c.power / target.resilience;
        let cause = if let Some(a) = &c.attacker {
            let verb = &a.verbs[random.range(0, a.verbs.len() as i32 - 1) as usize];
            let name = a.name.to_lowercase();
            let article = if name.chars().next().is_some_and(|c| "aeiouy".contains(c)) {
                " by an "
            } else {
                " by a "
            };
            format!("{verb}{article}{name}")
        } else {
            [
                "force majeure",
                "accident",
                "bad luck",
                "unknown attacker",
                "wrong place wrong time",
                "unlucky",
            ][random.range(0, 5) as usize]
                .into()
        };
        let before = target.health;
        if amount > 0. && !target.invulnerable {
            if target.health > 0. {
                target.health = (target.health - amount).clamp(0., 1.);
                if target.health <= 0. {
                    target.cause = Some(cause);
                }
            }
            result.attacked = c.attacker.is_some();
        }
        result.killed = before > 0. && target.health <= 0.;
        result.damage = (before - target.health) * target.resilience;
        if amount > 0. {
            result.body_pitch = Some(float(random, -0.3, 0.3));
        }
    }
    let (speed, stun) = if c.melee
        && let Some(a) = c.attacker.as_ref()
    {
        let strength = if c.power >= 2. { 1.25 } else { 1. };
        let ratio = f64::from(a.mass / target.mass).powf(0.5) as f32;
        let factor = (strength * ratio).clamp(0., 1.);
        (5.5 * factor, 0.25 * factor)
    } else if c.power > 0. {
        (2., 0.2)
    } else {
        (0., 0.)
    };
    if speed > 0. {
        result.knockback =
            speed * navigation::normalize(c.direction + vector3(random, 0.1) + 0.2 * Vec3::Y);
        target.impulse += result.knockback;
        target.stun = target.stun.max(stun);
    }
    result
}
pub fn experience(random: &mut Random, resilience: f32) -> Vec<Vec3> {
    (0..(resilience / 12.).ceil() as usize)
        .map(|_| {
            let direction = direction2(random) * float(random, 2.5, 3.5);
            Vec3::new(direction.x, 6., direction.y)
        })
        .collect()
}
