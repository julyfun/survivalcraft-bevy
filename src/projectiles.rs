//! Original SubsystemProjectiles integration order, collision response and deferred removal.
#[cfg(test)]
use crate::explosions::{pow, random_direction};
use crate::{
    explosions::{self, length, normalized},
    noise::Random,
    terrain::RayHit,
};
use bevy::math::{IVec3, Vec3};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, OnceLock};

#[derive(Deserialize)]
pub struct Properties {
    pub align: bool,
    pub(crate) damping: f32,
    pub(crate) tip: f32,
    pub(crate) disintegrates: bool,
    pub(crate) stickable: bool,
    pub(crate) resilience: f32,
    pub(crate) stick_probability: f32,
    pub(crate) power: Vec<f32>,
}
#[derive(bevy::prelude::Resource, Clone)]
pub struct Profiles(Arc<Vec<Properties>>);
impl Profiles {
    pub fn load() -> Result<Self, String> {
        static DATA: OnceLock<Result<Profiles, String>> = OnceLock::new();
        DATA.get_or_init(|| Self::from_json(include_str!("data/projectile-properties24.json")))
            .as_ref()
            .cloned()
            .map_err(Clone::clone)
    }
    pub fn from_json(json: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Data {
            items: Vec<Properties>,
        }
        let data: Data =
            serde_json::from_str(json).map_err(|e| format!("Invalid projectile catalog: {e}"))?;
        if data.items.len() != 1024
            || data.items.iter().any(|p| {
                !p.tip.is_finite()
                    || p.tip < 0.
                    || !p.damping.is_finite()
                    || !(0. ..=1.).contains(&p.damping)
                    || !p.resilience.is_finite()
                    || !(0. ..=1.).contains(&p.resilience)
                    || !p.stick_probability.is_finite()
                    || !(0. ..=1.).contains(&p.stick_probability)
                    || p.power.len() != 16
                    || p.power.iter().any(|v| !v.is_finite() || *v < 0.)
            })
        {
            return Err("Invalid projectile profile".into());
        }
        Ok(Self(Arc::new(data.items)))
    }
    pub fn get(&self, value: u32) -> &Properties {
        &self.0[(value & 1023) as usize]
    }
    pub fn tip(&self, value: u32) -> f32 {
        self.get(value).tip
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Trail {
    pub size: f32,
    pub duration: f32,
    pub position: [f32; 3],
    pub stopped: bool,
    pub offset: [f32; 3],
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Projectile {
    pub id: u64,
    pub value: u32,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub rotation: [f32; 3],
    pub angular: [f32; 3],
    pub water: bool,
    pub last_noise: f64,
    pub creation_time: f64,
    pub removed: bool,
    pub no_chunk: bool,
    pub incendiary: bool,
    pub stop: u8,
    pub trail: Option<Trail>,
    #[serde(default)]
    pub owner: Option<u64>,
}
impl Projectile {
    pub fn create(
        id: u64,
        debris: explosions::Debris,
        time: f64,
        owner: Option<u64>,
        water: bool,
    ) -> Self {
        Self {
            id,
            value: debris.value,
            position: debris.position,
            velocity: debris.velocity,
            rotation: [0.; 3],
            angular: debris.angular,
            water,
            last_noise: 0.,
            creation_time: time,
            removed: false,
            no_chunk: false,
            incendiary: debris.incendiary,
            stop: debris.stop,
            trail: debris.trail.map(|t| Trail {
                size: t.size,
                duration: t.duration,
                position: [0.; 3],
                stopped: false,
                offset: [0.; 3],
            }),
            owner,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct BodyHit {
    pub id: u64,
    pub distance: f32,
    pub point: Vec3,
}
pub enum Effect {
    Impact {
        value: u32,
        position: Vec3,
    },
    Debris {
        value: u32,
        position: Vec3,
    },
    Splash {
        magma: bool,
        position: Vec3,
    },
    Sound {
        kind: &'static str,
        pitch: f32,
        position: Vec3,
    },
    Noise {
        position: Vec3,
    },
    Explosion(explosions::Request),
    Trail {
        id: u64,
        stopped: bool,
    },
    Removed {
        id: u64,
    },
}
/// Hooks execute at the original call sites, including both hits before selecting the nearest.
pub trait World: explosions::World {
    fn ready(&self, p: IVec3) -> bool;
    #[cfg(test)]
    fn ray(&self, start: Vec3, end: Vec3, collidable_only: bool) -> Option<RayHit>;
    fn body_ray(&self, start: Vec3, end: Vec3) -> Option<BodyHit>;
    fn on_hit_as(
        &mut self,
        terrain: Option<&RayHit>,
        body: Option<&BodyHit>,
        projectile: &mut Projectile,
    ) -> bool;
    fn on_hit_by(&mut self, hit: &RayHit, projectile: &mut Projectile);
    fn attack(&mut self, id: u64, point: Vec3, direction: Vec3, power: f32, owner: Option<u64>);
    fn can_burn_body(&self, id: u64) -> bool;
    fn burn_body(&mut self, id: u64, duration: f32, owner: Option<u64>);
    fn destroy(&mut self, p: IVec3);
    #[cfg(test)]
    fn water_surface(&self, p: IVec3) -> Option<f32>;
    #[cfg(test)]
    fn on_fire(&self, p: IVec3) -> bool;
    fn pickable(&mut self, value: u32, position: [f32; 3], stuck: Option<[f32; 16]>);
    fn effect(&mut self, effect: Effect);
}
#[derive(Clone, Serialize, Deserialize)]
pub struct State {
    pub random: Random,
    pub items: Vec<Projectile>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SavedProjectile {
    pub id: u64,
    pub value: u32,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub creation_time: f64,
}
impl From<&Projectile> for SavedProjectile {
    fn from(p: &Projectile) -> Self {
        Self {
            id: p.id,
            value: p.value,
            position: p.position,
            velocity: p.velocity,
            creation_time: p.creation_time,
        }
    }
}
fn is_water(world: &impl World, p: Vec3) -> bool {
    crate::fluids::is_water((world.value(p.floor().as_ivec3()) & 1023) as u16)
}
#[cfg(test)]
fn is_magma(world: &impl World, p: Vec3) -> bool {
    world.value(p.floor().as_ivec3()) & 1023 == 92
}
pub(crate) fn periodic(time: f64, dt: f32, offset: f64) -> bool {
    let t = time - offset;
    let boundary = t.floor();
    t >= boundary && t - f64::from(dt) < boundary
}
#[cfg(test)]
fn noise(world: &mut impl World, item: &mut Projectile, time: f64) {
    if time - item.last_noise > 0.5 {
        world.effect(Effect::Noise {
            position: Vec3::from_array(item.position),
        });
        item.last_noise = time;
    }
}
#[cfg(test)]
fn try_explode(world: &mut impl World, item: &Projectile) {
    let props = explosions::properties(item.value);
    let pressure = props.pressure[((item.value >> 14) & 15) as usize];
    if pressure > 0. {
        world.effect(Effect::Explosion(explosions::Request {
            cell: Vec3::from_array(item.position)
                .floor()
                .as_ivec3()
                .to_array(),
            pressure,
            incendiary: props.incendiary,
            silent: false,
        }));
    }
}
pub(crate) fn align_matrix(position: Vec3, velocity: Vec3) -> [f32; 16] {
    let up = normalized(velocity);
    let right = normalized(up.cross(Vec3::Y));
    let backward = -normalized(up.cross(right));
    [
        right.x, right.y, right.z, 0., up.x, up.y, up.z, 0., backward.x, backward.y, backward.z,
        0., position.x, position.y, position.z, 1.,
    ]
}
pub(crate) fn rotate_offset(v: Vec3, rotation: Vec3) -> Vec3 {
    let axis = normalized(rotation);
    let angle = f64::from(length(rotation));
    let (s, c) = (angle.sin() as f32, angle.cos() as f32);
    let (x, y, z) = (axis.x, axis.y, axis.z);
    let (xx, yy, zz, xy, xz, yz) = (x * x, y * y, z * z, x * y, x * z, y * z);
    let m11 = xx + c * (1. - xx);
    let m12 = xy - c * xy + s * z;
    let m13 = xz - c * xz - s * y;
    let m21 = xy - c * xy - s * z;
    let m22 = yy + c * (1. - yy);
    let m23 = yz - c * yz + s * x;
    let m31 = xz - c * xz + s * y;
    let m32 = yz - c * yz - s * x;
    let m33 = zz + c * (1. - zz);
    Vec3::new(
        v.x * m11 + v.y * m21 + v.z * m31,
        v.x * m12 + v.y * m22 + v.z * m32,
        v.x * m13 + v.y * m23 + v.z * m33,
    )
}
impl State {
    pub fn new(seed: u32) -> Self {
        Self {
            random: Random::new(seed),
            items: Vec::new(),
        }
    }
    pub fn save_entities(&self) -> Vec<SavedProjectile> {
        self.items.iter().map(SavedProjectile::from).collect()
    }
    /// Original Load creates new Projectile objects, rather than calling AddProjectile.
    pub fn load_entities(seed: u32, saved: Vec<SavedProjectile>) -> Self {
        let mut state = Self::new(seed);
        state.items = saved
            .into_iter()
            .map(|p| Projectile {
                id: p.id,
                value: p.value,
                position: p.position,
                velocity: p.velocity,
                creation_time: p.creation_time,
                rotation: [0.; 3],
                angular: [0.; 3],
                water: false,
                last_noise: 0.,
                removed: false,
                no_chunk: false,
                incendiary: false,
                stop: 0,
                trail: None,
                owner: None,
            })
            .collect();
        state
    }
    pub fn add(
        &mut self,
        world: &impl World,
        id: u64,
        debris: explosions::Debris,
        time: f64,
        owner: Option<u64>,
    ) {
        let water = is_water(world, Vec3::from_array(debris.position));
        self.items
            .push(Projectile::create(id, debris, time, owner, water));
    }
    // Independent scalar/source oracle; the production collection runs ProjectileStep.
    #[cfg(test)]
    pub fn update(&mut self, profiles: &Profiles, world: &mut impl World, time: f64, dt: f32) {
        let mut remove = Vec::new();
        for (index, item) in self.items.iter_mut().enumerate() {
            if matches!(
                item.step(profiles, &mut self.random, world, time, dt),
                Lifecycle::Retire
            ) {
                remove.push(index);
            }
        }
        for &index in &remove {
            let item = &self.items[index];
            if item.trail.is_some() {
                world.effect(Effect::Trail {
                    id: item.id,
                    stopped: true,
                });
            }
            world.effect(Effect::Removed { id: item.id });
        }
        let mut removed = remove.into_iter().peekable();
        let mut index = 0;
        self.items.retain(|_| {
            let keep = removed.peek() != Some(&index);
            if !keep {
                removed.next();
            }
            index += 1;
            keep
        });
    }
}

/// Removal remains deferred: newly removed objects retain their final frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifecycle {
    Keep,
    Retire,
}
impl Projectile {
    /// Updates one authoritative body without owning its collection or identity.
    /// Callbacks remain synchronous and consume the shared random stream in source order.
    #[cfg(test)]
    pub fn step(
        &mut self,
        profiles: &Profiles,
        random: &mut Random,
        world: &mut impl World,
        time: f64,
        dt: f32,
    ) -> Lifecycle {
        if self.removed {
            return Lifecycle::Retire;
        }
        let block = profiles.get(self.value);
        if time - self.creation_time > 40. {
            self.removed = true;
        }
        if !world.ready(Vec3::from_array(self.position).floor().as_ivec3()) {
            self.no_chunk = true;
            if let Some(trail) = &mut self.trail {
                trail.stopped = true;
            }
            return Lifecycle::Keep;
        }
        self.no_chunk = false;
        let position = Vec3::from_array(self.position);
        let mut velocity = Vec3::from_array(self.velocity);
        let mut angular = Vec3::from_array(self.angular);
        let mut next = position + velocity * dt;
        let tip = normalized(velocity) * block.tip;
        let body = world.body_ray(position + tip, next + tip);
        let terrain = world.ray(position + tip, next + tip, true);
        let mut disintegrates = block.disintegrates;
        if terrain.is_some() || body.is_some() {
            disintegrates |= world.on_hit_as(terrain.as_ref(), body.as_ref(), self);
            self.removed |= disintegrates;
            velocity = Vec3::from_array(self.velocity);
            angular = Vec3::from_array(self.angular);
        }
        let mut stuck = None;
        if let Some(hit) = body
            .as_ref()
            .filter(|b| terrain.as_ref().is_none_or(|t| b.distance < t.distance))
        {
            if length(velocity) > 10. {
                world.attack(
                    hit.id,
                    hit.point,
                    normalized(velocity),
                    block.power[((self.value >> 14) & 15) as usize],
                    self.owner,
                );
            }
            if self.incendiary && world.can_burn_body(hit.id) {
                world.burn_body(hit.id, 6. + 2. * random.unit(), self.owner);
            }
            next = position;
            velocity *= -0.05;
            velocity += random_direction(random) * (0.33 * length(velocity));
            angular *= -0.05;
        } else if let Some(hit) = &terrain {
            let value = world.value(hit.cell);
            let target = profiles.get(value);
            let speed = length(velocity);
            world.on_hit_by(hit, self);
            velocity = Vec3::from_array(self.velocity);
            angular = Vec3::from_array(self.angular);
            if speed > 10. && random.unit() > target.resilience {
                world.destroy(hit.cell);
                world.effect(Effect::Impact { value, position });
            }
            if self.incendiary {
                world.ignite(hit.cell, 1.);
                let start = position - normalized(velocity) * 0.75;
                for i in 0..8 {
                    let direction = if i == 0 {
                        normalized(velocity)
                    } else {
                        random_direction(random) * 1.5
                    };
                    if let Some(h) = world.ray(start, start + direction, false) {
                        world.ignite(h.cell, 1.);
                    }
                }
            }
            if speed > 5. {
                world.effect(Effect::Impact { value, position });
            }
            if block.stickable && speed > 10. && random.unit() < target.stick_probability {
                let direction = normalized(velocity);
                let depth = 0.1 + 0.1 * ((speed - 15.) / 20.).clamp(0., 1.);
                stuck = Some(position + direction * hit.distance + direction * depth);
            } else {
                next = position;
                velocity *= match hit.face {
                    1 | 3 => Vec3::new(-0.3, 0.3, 0.3),
                    4 | 5 => Vec3::new(0.3, -0.3, 0.3),
                    _ => Vec3::new(0.3, 0.3, -0.3),
                };
                let speed = length(velocity);
                let direction = random_direction(random);
                let size = speed / 6. + (speed / 3. - speed / 6.) * random.unit();
                velocity = normalized(velocity + direction * size) * speed;
                angular *= -0.3;
            }
            noise(world, self, time);
        }
        if terrain.is_some() || body.is_some() {
            if disintegrates {
                world.effect(Effect::Debris {
                    value: self.value,
                    position: Vec3::from_array(self.position),
                });
            } else if !self.removed && (stuck.is_some() || length(velocity) < 1.) {
                match self.stop {
                    0 => {
                        let value = crate::item_damage::damage(self.value, 1);
                        if value != 0 {
                            world.pickable(
                                value,
                                if stuck.is_some() {
                                    self.position
                                } else {
                                    position.to_array()
                                },
                                stuck.map(|p| align_matrix(p, velocity)),
                            );
                        }
                        self.removed = true;
                    }
                    1 => self.removed = true,
                    _ => {}
                }
            }
        }
        let damping = pow(if self.water { 0.001 } else { block.damping }, dt);
        velocity.y += -10. * dt;
        velocity *= damping;
        angular *= damping;
        self.velocity = velocity.to_array();
        self.angular = angular.to_array();
        self.position = next.to_array();
        self.rotation = (Vec3::from_array(self.rotation) + angular * dt).to_array();
        if let Some(trail) = &mut self.trail {
            world.effect(Effect::Trail {
                id: self.id,
                stopped: false,
            });
            let offset = Vec3::from_array(trail.offset);
            trail.position = (next
                + if offset != Vec3::ZERO {
                    rotate_offset(offset, Vec3::from_array(self.rotation))
                } else {
                    Vec3::ZERO
                })
            .to_array();
            if self.water {
                trail.stopped = true;
            }
        }
        let mut water = is_water(world, next);
        if self.water != water {
            if water {
                // Original Vector2(single) uses X+Z in both components, including cancellation.
                let x = velocity.x + velocity.z;
                let horizontal = (x * x + x * x).sqrt();
                if horizontal > 6. && horizontal > 4. * velocity.y.abs() {
                    velocity *= 0.5;
                    velocity.y *= -1.;
                    water = false;
                } else {
                    velocity *= 0.2;
                }
                self.velocity = velocity.to_array();
                if let Some(surface) = world.water_surface(next.floor().as_ivec3()) {
                    world.effect(Effect::Splash {
                        magma: false,
                        position: Vec3::new(next.x, surface, next.z),
                    });
                    world.effect(Effect::Sound {
                        kind: "splash",
                        pitch: -0.2 + 0.4 * random.unit(),
                        position: next,
                    });
                    noise(world, self, time);
                }
            }
            self.water = water;
        }
        if is_magma(world, next) {
            world.effect(Effect::Splash {
                magma: true,
                position: next,
            });
            world.effect(Effect::Sound {
                kind: "sizzle",
                pitch: -0.2 + 0.4 * random.unit(),
                position: next,
            });
            self.removed = true;
            try_explode(world, self);
        }
        let sample = Vec3::new(next.x, next.y + 0.1, next.z).floor().as_ivec3();
        if periodic(time, dt, (self.id % 100) as f64 / 100.)
            && (world.on_fire(sample) || world.on_fire(sample - IVec3::Y))
        {
            world.effect(Effect::Sound {
                kind: "sizzle",
                pitch: -0.2 + 0.4 * random.unit(),
                position: next,
            });
            self.removed = true;
            try_explode(world, self);
        }
        Lifecycle::Keep
    }
}
