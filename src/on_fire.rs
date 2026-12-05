//! ComponentOnFire, including its strict cadence, expanded contact boxes and deferred visual stop.
use crate::{locomotion::BodyId, noise::Random};
use bevy::math::{IVec3, Vec3};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::Arc};
#[derive(bevy::prelude::Resource, Clone)]
pub struct Profiles(Arc<HashMap<String, Profile>>);
struct Profile {
    fire: bool,
    attack: f32,
}
impl Profiles {
    #[cfg(test)]
    pub fn load() -> Result<Self, String> {
        static DATA: std::sync::OnceLock<Result<Profiles, String>> = std::sync::OnceLock::new();
        DATA.get_or_init(|| Self::from_xml(include_str!("../assets/imported/Database.xml")))
            .clone()
    }
    #[cfg(test)]
    pub fn from_xml(xml: &str) -> Result<Self, String> {
        let doc = roxmltree::Document::parse(xml).map_err(|e| format!("OnFire database: {e}"))?;
        Self::from_database(&doc)
    }

    pub(crate) fn from_database(doc: &roxmltree::Document<'_>) -> Result<Self, String> {
        let by = doc
            .descendants()
            .filter_map(|n| n.attribute("Guid").map(|id| (id, n)))
            .collect();
        let mut entries = HashMap::new();
        for node in doc
            .descendants()
            .filter(|n| n.has_tag_name("EntityTemplate"))
        {
            let name = node
                .attribute("Name")
                .ok_or("OnFire template name is missing")?;
            let values = crate::body_profile::component(node, "OnFire", &by, 0)?;
            let health = crate::body_profile::component(node, "Health", &by, 0)?;
            // Bodies without Health used the original adapter's unit attack resilience.
            let attack: f32 = health
                .get("AttackResilience")
                .map_or(Ok(1.), |v| v.parse())
                .map_err(|e| format!("Body profile {name}/AttackResilience: {e}"))?;
            if !attack.is_finite() || attack <= 0. {
                return Err(format!("Invalid body attack resilience for {name}"));
            }
            entries.insert(
                name.to_owned(),
                Profile {
                    attack,
                    fire: values
                        .get("Class")
                        .is_some_and(|v| v == "Game.ComponentOnFire"),
                },
            );
        }
        if !entries.contains_key("Player") {
            return Err("OnFire database has no Player profile".into());
        }
        Ok(Self(Arc::new(entries)))
    }
    pub fn supports(&self, name: &str) -> bool {
        self.0
            .get(name)
            .or_else(|| self.0.get("Player"))
            .is_some_and(|p| p.fire)
    }
    pub fn attack(&self, name: &str) -> f32 {
        self.0
            .get(name)
            .or_else(|| self.0.get("Player"))
            .map_or(1., |p| p.attack)
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct State {
    pub random: Random,
    pub duration: f32,
    pub touches: bool,
    pub count: i32,
    pub next: f64,
    pub attacker: Option<u64>,
    pub particles: bool,
    pub particle_position: [f32; 3],
    pub radius: f32,
    pub sound_volume: f32,
}
#[derive(Clone, Copy)]
pub struct Body {
    pub min: Vec3,
    pub max: Vec3,
    pub feet: Vec3,
    pub immersion: f32,
    pub water: bool,
    pub magma: bool,
    pub added: bool,
}
#[cfg(test)]
pub struct Health {
    pub fire_resilience: f32,
    pub level_resilience: f32,
    pub invulnerable: bool,
}
pub trait World {
    fn value(&self, p: IVec3) -> u32;
    fn listener(&self, p: Vec3) -> f32;
    fn sizzle(&mut self, p: Vec3);
}
pub fn use_match(
    random: &mut Random,
    state: &mut State,
    attacker: Option<u64>,
    challenging: bool,
) -> f32 {
    if !challenging || random.unit() < 0.33 {
        let duration = 6. + 2. * random.unit();
        state.set(attacker, duration);
    }
    -0.1 + 0.2 * random.unit()
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct View {
    pub id: BodyId,
    pub position: [f32; 3],
    pub feet: [f32; 3],
    pub radius: f32,
    pub duration: f32,
    pub touches: bool,
    pub emitting: bool,
}
pub fn touches(min: Vec3, max: Vec3, at: impl Fn(IVec3) -> u32) -> bool {
    let min = min - Vec3::splat(0.25);
    let max = max + Vec3::splat(0.25);
    let from = min.floor().as_ivec3();
    let to = max.floor().as_ivec3();
    for x in from.x..=to.x {
        for y in from.y..=to.y {
            for z in from.z..=to.z {
                let p = IVec3::new(x, y, z);
                let value = at(p);
                let data = value >> 14;
                let intersects = |lo: Vec3, hi: Vec3| {
                    hi.x >= min.x
                        && lo.x <= max.x
                        && hi.y >= min.y
                        && lo.y <= max.y
                        && hi.z >= min.z
                        && lo.z <= max.z
                };
                let lo = p.as_vec3();
                let hi = lo + Vec3::ONE;
                match value & 1023 {
                    104 => {
                        if data == 0 && intersects(lo, hi) {
                            return true;
                        }
                        for (bit, a, b) in [
                            (1, Vec3::new(0., 0., 0.5), Vec3::ZERO),
                            (2, Vec3::new(0.5, 0., 0.), Vec3::ZERO),
                            (4, Vec3::ZERO, Vec3::new(0., 0., 0.5)),
                            (8, Vec3::ZERO, Vec3::new(0.5, 0., 0.)),
                        ] {
                            if data & bit != 0 && intersects(lo + a, hi - b) {
                                return true;
                            }
                        }
                    }
                    209 if data > 0 && intersects(lo + Vec3::splat(0.2), hi - Vec3::splat(0.2)) => {
                        return true;
                    }
                    _ => {}
                }
            }
        }
    }
    false
}
impl State {
    pub fn new(seed: u32) -> Self {
        Self {
            random: Random::new(seed),
            duration: 0.,
            touches: false,
            count: 0,
            next: 0.,
            attacker: None,
            particles: false,
            particle_position: [0.; 3],
            radius: 0.,
            sound_volume: 0.,
        }
    }
    #[cfg(test)]
    pub fn load_duration(seed: u32, duration: f32) -> Self {
        let mut s = Self::new(seed);
        if duration > 0. {
            s.set(None, duration);
        }
        s
    }
    pub fn valid(&self) -> bool {
        self.duration.is_finite()
            && self.duration >= 0.
            && self.next.is_finite()
            && self.next >= 0.
            && self.count >= 0
            && self.particle_position.iter().all(|v| v.is_finite())
            && self.radius.is_finite()
            && self.radius >= 0.
            && self.sound_volume.is_finite()
            && self.sound_volume >= 0.
    }
    pub fn set(&mut self, attacker: Option<u64>, duration: f32) {
        if self.duration <= 0. {
            self.attacker = attacker;
        }
        self.duration = self.duration.max(duration);
    }
    pub fn extinguish(&mut self) {
        self.attacker = None;
        self.duration = 0.;
    }
    #[cfg(test)]
    pub fn update(
        &mut self,
        world: &mut impl World,
        body: Body,
        time: f64,
        real_time: f64,
        dt: f32,
    ) {
        self.update_clocks(world, body, time, real_time, dt, dt);
    }
    pub fn update_clocks(
        &mut self,
        world: &mut impl World,
        body: Body,
        time: f64,
        real_time: f64,
        dt: f32,
        frame_dt: f32,
    ) {
        if !body.added {
            return;
        }
        if self.duration > 0. {
            self.duration = (self.duration - dt).max(0.);
            self.particles = true;
            self.particle_position = (0.5 * (body.min + body.max)).to_array();
            self.radius = 0.5 * (body.max.x - body.min.x).min(body.max.z - body.min.z);
            if body.immersion > 0.5 && body.water {
                self.extinguish();
                world.sizzle(Vec3::from_array(self.particle_position));
            }
            if crate::spread::periodic(real_time, frame_dt, 0.5) {
                let d = world.listener(body.feet);
                self.sound_volume = if d > 2. {
                    2. / (2. + (5. * (d - 2.)).max(0.))
                } else {
                    1.
                };
            }
        } else {
            self.particles = false;
            self.particle_position = [0.; 3];
            self.radius = 0.;
            self.sound_volume = 0.;
        }
        if time <= self.next {
            return;
        }
        self.next = time + f64::from(0.9 + (1.1f32 - 0.9) * self.random.unit());
        self.touches = touches(body.min, body.max, |p| world.value(p));
        if self.touches {
            self.count += 1;
            if self.count >= 5 {
                let duration = 12. + 3. * self.random.unit();
                self.set(None, duration);
            }
        } else {
            self.count = 0;
        }
        if body.immersion > 0.2 && body.magma {
            let duration = 12. + 3. * self.random.unit();
            self.set(None, duration);
        }
    }
    /// The fire/magma branch of original Health.Update; other health systems stay independent.
    #[cfg(test)]
    pub fn injure(&self, health: f32, body: Body, params: Health, time: f64, dt: f32) -> f32 {
        if params.invulnerable {
            return health;
        }
        let mut health = health;
        if body.magma && body.immersion > 0. {
            health = (health - 2. * body.immersion * dt).clamp(0., 1.);
        }
        if crate::spread::periodic(time, dt, 1.) && (self.duration > 0. || self.touches) {
            health =
                (health - (1. / params.fire_resilience) / params.level_resilience).clamp(0., 1.);
        }
        health
    }
}
