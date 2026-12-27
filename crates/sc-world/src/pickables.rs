//! Original point-body pickables, deferred removal, attraction and collection.
use sc_core::builtin::Json;
use crate::{
    craft::Inventory,
    fluids::{self, Fluids},
    raycast,
    terrain::{Terrain, key},
};
use sc_core::noise::Random;
use bevy::math::{IVec3, Mat4, Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Debug, PartialEq)]
pub struct Properties {
    pub id: u16,
    pub density: f32,
    pub category: String,
    pub nutrition: f32,
    pub egg: bool,
    pub max_stack: u32,
    pub tip: f32,
    pub category_mask: u32,
    pub non_food_mask: u32,
}
#[derive(Deserialize)]
struct Table {
    items: Vec<Properties>,
}
static TABLE: Json<Table> = Json::new(
    "pickable-properties metadata",
    include_bytes!("../../../data/pickable-properties24.json"),
)
.checked(|table| {
    if table.items.len() != 1024
        || table
            .items
            .iter()
            .enumerate()
            .any(|(id, item)| usize::from(item.id) != id)
    {
        return Err("Invalid packed block table");
    }
    Ok(())
});

pub fn validate_metadata() -> Result<(), &'static str> {
    TABLE.validate()
}

pub fn properties(value: u32) -> &'static Properties {
    static DEFAULT: Properties = Properties {
        id: 0,
        density: 1.,
        category: String::new(),
        nutrition: 0.,
        egg: false,
        max_stack: 1,
        tip: 0.,
        category_mask: 0,
        non_food_mask: 0,
    };
    let id = (value & 1023) as u16;
    if let Some(custom) = crate::plugin_items::pickable_properties(id) {
        return custom;
    }
    TABLE
        .get()
        .ok()
        .and_then(|table| table.items.get(usize::from(id)))
        .unwrap_or(&DEFAULT)
}
fn lifetime(value: u32, population: usize) -> f32 {
    let p = properties(value);
    let data = value >> 14;
    let category = if data & p.category_mask != 0 {
        "Other"
    } else {
        &p.category
    };
    let food = p.nutrition != 0. && data & p.non_food_mask == 0;
    if category == "Terrain" || (category == "Plants" && !food) {
        if population > 80 { 60. } else { 120. }
    } else if p.egg {
        240.
    } else if population > 80 {
        120.
    } else {
        480.
    }
}
fn yes() -> bool {
    true
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Pickable {
    #[serde(default)]
    pub id: u64,
    pub value: u32,
    pub count: u32,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub creation_time: f64,
    pub fly_to: Option<[f32; 3]>,
    pub stuck: Option<[f32; 16]>,
    #[serde(default = "yes")]
    pub splash: bool,
    #[serde(default = "yes")]
    pub animate_spawn: bool,
    #[serde(default)]
    pub removed: bool,
}
pub struct Collector<'a> {
    pub id: u64,
    pub position: Vec3,
    pub velocity: Vec3,
    pub alive: bool,
    pub inventory: &'a mut Inventory,
    pub level: &'a mut f32,
}
#[derive(Clone, Debug)]
pub struct Effect {
    pub player: Option<u64>,
    pub kind: &'static str,
    pub position: [f32; 3],
}
#[derive(Clone, Copy, Debug)]
pub enum Event {
    Added {
        id: u64,
        value: u32,
        position: [f32; 3],
    },
    Removed(u64),
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Pickables {
    #[serde(skip)]
    pub events: Vec<Event>,
    pub items: Vec<Pickable>,
    next_id: u64,
    random: Random,
    #[serde(skip)]
    pub effects: Vec<Effect>,
}
impl Default for Pickables {
    fn default() -> Self {
        Self::new(42)
    }
}
impl Pickables {
    pub fn new(seed: u32) -> Self {
        Self {
            items: Vec::new(),
            events: Vec::new(),
            next_id: 1,
            random: Random::new(seed),
            effects: Vec::new(),
        }
    }
    pub fn valid(&self) -> bool {
        let mut ids = std::collections::BTreeSet::new();
        self.next_id > 0
            && self.items.iter().all(|p| {
                p.id > 0
                    && p.id < self.next_id
                    && ids.insert(p.id)
                    && p.value & 1023 != 0
                    && (p.count > 0 || p.removed)
                    && p.creation_time.is_finite()
                    && p.position.iter().chain(&p.velocity).all(|v| v.is_finite())
                    && p.fly_to.is_none_or(|v| v.iter().all(|v| v.is_finite()))
                    && p.stuck.is_none_or(|v| v.iter().all(|v| v.is_finite()))
            })
    }
    pub fn random_state(&self) -> u64 {
        self.random.state()
    }
    pub fn add(
        &mut self,
        value: u32,
        count: u32,
        position: [f32; 3],
        velocity: Option<[f32; 3]>,
        stuck: Option<[f32; 16]>,
        time: f64,
    ) -> u64 {
        let item = self.create(value, count, position, velocity, stuck, time);
        let id = item.id;
        self.items.push(item);
        id
    }
    /// Allocate shared identity, randomness and network events without choosing
    /// a storage owner. ECS callers retain the returned state as a component.
    pub fn create(
        &mut self,
        value: u32,
        count: u32,
        position: [f32; 3],
        velocity: Option<[f32; 3]>,
        stuck: Option<[f32; 16]>,
        time: f64,
    ) -> Pickable {
        let velocity = velocity.unwrap_or_else(|| {
            if value & 1023 == 248 {
                let v = loop {
                    let x = 2. * self.random.unit() - 1.;
                    let y = 2. * self.random.unit() - 1.;
                    let xx = x * x;
                    let yy = y * y;
                    let sum = xx + yy;
                    if sum < 1. {
                        let inverse = 1. / sum;
                        break Vec2::new((xx - yy) * inverse, 2. * x * y * inverse);
                    }
                };
                let v = if v.length() > 0. {
                    v / v.length()
                } else {
                    Vec2::X
                };
                let v = v * (1.5 + self.random.unit() * (2. - 1.5));
                [v.x, 3., v.y]
            } else {
                [
                    -0.5 + self.random.unit(),
                    1. + self.random.unit() * (1.2 - 1.),
                    -0.5 + self.random.unit(),
                ]
            }
        });
        let id = self.next_id;
        self.next_id += 1;
        let item = Pickable {
            id,
            value,
            count,
            position,
            velocity,
            creation_time: time,
            fly_to: None,
            stuck,
            splash: true,
            animate_spawn: true,
            removed: false,
        };
        self.events.push(Event::Added {
            id,
            value,
            position,
        });
        item
    }
    pub fn update(
        &mut self,
        world: &mut Terrain,
        fluids: &mut Fluids,
        players: &mut [Collector<'_>],
        time: f64,
        dt: f32,
    ) {
        self.update_with(world, fluids, players, time, dt, |_, _, _| {});
    }
    pub fn update_with(
        &mut self,
        world: &mut Terrain,
        fluids: &mut Fluids,
        players: &mut [Collector<'_>],
        time: f64,
        dt: f32,
        mut on_hit: impl FnMut(&mut Terrain, &crate::terrain::RayHit, &mut Pickable),
    ) {
        self.effects.clear();
        let dead: std::collections::BTreeSet<_> = self
            .items
            .iter()
            .filter(|p| p.removed)
            .map(|p| p.id)
            .collect();
        let mut items = std::mem::take(&mut self.items);
        let population = items.len();
        let mut removed = 0;
        let mut step = Step::new(world, fluids, players, time, dt, population);
        for item in &mut items {
            if item.removed {
                removed += 1;
                continue;
            }
            step.population = population - removed;
            self.step_item(item, &mut step, &mut on_hit);
        }
        self.items = items;
        // Only items already marked at entry are removed this frame.
        self.events.extend(
            self.items
                .iter()
                .filter(|p| dead.contains(&p.id))
                .map(|p| Event::Removed(p.id)),
        );
        self.items.retain(|p| !dead.contains(&p.id));
    }
    pub fn step_item(
        &mut self,
        item: &mut Pickable,
        step: &mut Step<'_, '_>,
        mut on_hit: impl FnMut(&mut Terrain, &crate::terrain::RayHit, &mut Pickable),
    ) {
        let Step {
            world,
            fluids,
            players,
            time,
            dt,
            air,
            water,
            population,
        } = step;
        let (time, dt, air, water, population) = (*time, *dt, *air, *water, *population);
        let age = time - item.creation_time;
        if age > f64::from(lifetime(item.value, population)) {
            item.removed = true;
            return;
        }
        let pos = Vec3::from_array(item.position);
        if !world.chunks.contains_key(&key(pos.floor().as_ivec3())) {
            return;
        }
        let mut velocity = Vec3::from_array(item.velocity);
        let mut next = pos + velocity * dt;
        if item.fly_to.is_none() && age > 0.5 {
            for player in players.iter_mut().filter(|p| p.alive) {
                let target = player.position + Vec3::new(0., 0.75, 0.);
                let distance = (target - pos).length_squared();
                if distance >= 3.0625 {
                    continue;
                }
                let xp = item.value & 1023 == 248;
                if !xp && player.inventory.acquire_capacity(item.value) == 0 {
                    continue;
                }
                if distance < 1. {
                    if xp {
                        for _ in 0..item.count {
                            *player.level += 0.011 / 1.08f32.powf((*player.level - 1.).floor());
                        }
                        item.removed = true;
                        self.effects.push(Effect {
                            player: Some(player.id),
                            kind: "experience",
                            position: item.position,
                        });
                    } else {
                        let count = item
                            .count
                            .min(player.inventory.acquire_capacity(item.value));
                        if count > 0 {
                            let remainder = player.inventory.add(item.value, count);
                            item.count -= count - remainder;
                        }
                        if item.count == 0 {
                            item.removed = true;
                            self.effects.push(Effect {
                                player: Some(player.id),
                                kind: "pickup",
                                position: item.position,
                            });
                        }
                    }
                } else if item.stuck.is_none() {
                    item.fly_to =
                        Some((target + 0.1 * distance.sqrt() * player.velocity).to_array());
                }
            }
        }
        if let Some(target) = item.fly_to {
            let difference = Vec3::from_array(target) - pos;
            let distance = difference.length_squared();
            if distance >= 0.25 {
                velocity = 6. * difference / distance.sqrt();
            } else {
                item.fly_to = None;
            }
        } else {
            let sample = Vec3::new(pos.x, pos.y + 0.1, pos.z).floor().as_ivec3();
            let surface = fluids::surface(world, sample);
            let flow = fluids.flow(world, sample, time);
            if let Some(stuck) = item.stuck {
                let matrix = Mat4::from_cols_array(&stuck);
                let point = matrix.w_axis.truncate()
                    + matrix.y_axis.truncate() * properties(item.value).tip;
                if raycast::segment(world, point, point).is_none() {
                    item.position = matrix.w_axis.truncate().to_array();
                    velocity = Vec3::ZERO;
                    item.stuck = None;
                }
            } else if let Some(hit) = raycast::segment(world, pos, next) {
                on_hit(world, &hit, item);
                if raycast::segment(world, pos, pos).is_some() {
                    let origin = pos.floor().as_ivec3();
                    let mut nearest = None;
                    for x in -3..=3 {
                        for y in -3..=3 {
                            for z in -3..=3 {
                                let p = origin + IVec3::new(x, y, z);
                                if !world.collidable[world.get(p) as usize] {
                                    let distance = x * x + y * y + z * z;
                                    if nearest.is_none_or(|(d, _)| distance < d) {
                                        nearest = Some((distance, p));
                                    }
                                }
                            }
                        }
                    }
                    if let Some((_, p)) = nearest {
                        item.fly_to = Some((p.as_vec3() + Vec3::splat(0.5)).to_array());
                    } else {
                        item.removed = true;
                    }
                } else {
                    let normal = (hit.adjacent - hit.cell).as_vec3();
                    let flowing = flow.is_some_and(|v| v != Vec2::ZERO);
                    let axis = if normal.x != 0. {
                        0
                    } else if normal.y != 0. {
                        1
                    } else {
                        2
                    };
                    let tangent = match axis {
                        0 => (velocity.y * velocity.y + velocity.z * velocity.z).sqrt(),
                        1 => (velocity.x * velocity.x + velocity.z * velocity.z).sqrt(),
                        _ => (velocity.x * velocity.x + velocity.y * velocity.y).sqrt(),
                    };
                    let bounce = if flowing || tangent > 10. { 0.95 } else { 0.25 };
                    let mut scale = Vec3::splat(bounce);
                    scale[axis] = -bounce;
                    velocity *= scale;
                    if axis == 1 && flowing {
                        velocity.y += 0.1 * normal.y;
                    }
                    next = pos;
                }
            }
            if surface.is_some_and(|(_, id)| fluids::is_water(id)) && !item.splash {
                self.random.unit();
                item.splash = true;
                self.effects.push(Effect {
                    player: None,
                    kind: "water_splash",
                    position: item.position,
                });
            } else if surface.is_some_and(|(_, id)| id == 92) && !item.splash {
                // TODO: forward explosive item values to the explosion subsystem.
                self.random.unit();
                item.splash = true;
                item.removed = true;
                self.effects.push(Effect {
                    player: None,
                    kind: "magma_splash",
                    position: item.position,
                });
            } else if surface.is_none() {
                item.splash = false;
            }
            if crate::spread::periodic(time - (item.id % 100) as f64 / 100., dt, 1.)
                && on_fire(world, sample)
            {
                self.random.unit();
                item.removed = true;
                self.effects.push(Effect {
                    player: None,
                    kind: "sizzle",
                    position: item.position,
                });
            }
            if item.stuck.is_none() {
                if let Some(flow) = flow
                    && let Some((height, _)) = surface
                {
                    let immersion = (3. * (height - pos.y)).clamp(0., 1.);
                    velocity.x += 4. * dt * (flow.x - velocity.x);
                    velocity.y -= 10. * dt;
                    velocity.y += 10. * (1. / properties(item.value).density * immersion) * dt;
                    velocity.z += 4. * dt * (flow.y - velocity.z);
                    velocity.y *= water;
                } else {
                    velocity.y -= 10. * dt;
                    velocity *= air;
                }
            }
        }
        item.position = next.to_array();
        item.velocity = velocity.to_array();
    }
}
pub struct Step<'w, 'p> {
    pub world: &'w mut Terrain,
    pub fluids: &'w mut Fluids,
    pub players: &'w mut [Collector<'p>],
    pub time: f64,
    pub dt: f32,
    air: f32,
    water: f32,
    pub population: usize,
}
impl<'w, 'p> Step<'w, 'p> {
    pub fn new(
        world: &'w mut Terrain,
        fluids: &'w mut Fluids,
        players: &'w mut [Collector<'p>],
        time: f64,
        dt: f32,
        population: usize,
    ) -> Self {
        Self {
            world,
            fluids,
            players,
            time,
            dt,
            air: 0.5f32.powf(dt),
            water: 0.001f32.powf(dt),
            population,
        }
    }
}
fn on_fire(world: &Terrain, p: IVec3) -> bool {
    if world.get(p) == 104 {
        return true;
    }
    for (face, d) in [IVec3::Z, IVec3::X, IVec3::NEG_Z, IVec3::NEG_X]
        .into_iter()
        .enumerate()
    {
        let v = world.value(p + d);
        if v & 1023 == 104 && (v >> 14) & (1 << ((face + 2) % 4)) != 0 {
            return true;
        }
    }
    let above = world.value(p + IVec3::Y);
    above & 1023 == 104 && above >> 14 == 0
}
