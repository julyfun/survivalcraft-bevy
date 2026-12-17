//! Original axis-front pressure propagation and debris generation, in original traversal order.
use sc_core::builtin::Json;
use sc_core::noise;
use crate::inventory::Slot;
use sc_core::noise::Random;
use bevy::math::{IVec3, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(bevy::prelude::Resource, Clone, Copy, Debug, PartialEq)]
pub struct Propagation {
    pub minimum_factor: f32,
    pub pressure_exponent: f32,
    pub damping: f32,
    pub damping_start: usize,
}

impl Default for Propagation {
    fn default() -> Self {
        Self {
            minimum_factor: 0.13,
            pressure_exponent: 0.66,
            damping: 5.,
            damping_start: 7,
        }
    }
}

impl Propagation {
    pub fn minimum(self, pressure: f32) -> f32 {
        (self.minimum_factor * pow(pressure, 0.5)).max(1.)
    }

    pub fn pressure_at(self, pressure: f32, count: usize, iteration: usize) -> f32 {
        let damping = self.damping * iteration.saturating_sub(self.damping_start) as f32;
        pressure / (pow(count as f32, self.pressure_exponent) + damping)
    }
}

#[derive(Deserialize)]
pub struct Properties {
    pub behaviors: String,
    pub keg: bool,
    pub detonator: bool,
    #[serde(deserialize_with = "resilience")]
    pub resilience: f32,
    pub keeps: bool,
    pub pressure: [f32; 16],
    pub incendiary: bool,
    pub fire_duration: f32,
    pub collidable: bool,
    pub fluid: bool,
}
fn resilience<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Value {
        Number(f32),
        Text(String),
    }
    match Value::deserialize(d)? {
        Value::Number(v) => Ok(v),
        Value::Text(v) if v == "Infinity" => Ok(f32::INFINITY),
        _ => Err(serde::de::Error::custom(
            "invalid original explosion resilience",
        )),
    }
}
#[derive(Deserialize)]
struct Table {
    blocks: Vec<Properties>,
}
static TABLE: Json<Table> = Json::new(
    "explosion-properties metadata",
    include_bytes!("../../../data/explosion-properties24.json"),
)
.checked(|table| {
    if table.blocks.len() != 1024 {
        return Err("Invalid packed block table");
    }
    Ok(())
});

pub fn validate_metadata() -> Result<(), &'static str> {
    TABLE.validate()
}

pub fn properties(value: u32) -> &'static Properties {
    static DEFAULT: Properties = Properties {
        behaviors: String::new(),
        keg: false,
        detonator: false,
        resilience: f32::INFINITY,
        keeps: true,
        pressure: [0.; 16],
        incendiary: false,
        fire_duration: 0.,
        collidable: true,
        fluid: false,
    };
    TABLE
        .get()
        .ok()
        .and_then(|table| table.blocks.get((value & 1023) as usize))
        .unwrap_or(&DEFAULT)
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Request {
    pub cell: [i32; 3],
    pub pressure: f32,
    pub incendiary: bool,
    #[serde(default)]
    pub silent: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Debris {
    pub value: u32,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub angular: [f32; 3],
    pub stop: u8,
    pub incendiary: bool,
    pub trail: Option<Trail>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Trail {
    pub size: f32,
    pub duration: f32,
}
/// Component presence is significant: an absent OnFire component consumes no ignition RNG.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BlastBody {
    pub position: [f32; 3],
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub mass: f32,
    pub impulse: [f32; 3],
    pub shaking: f32,
    pub health: Option<f32>,
    pub invulnerable: bool,
    pub hitpoints: Option<f32>,
    pub fire: Option<f32>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BlastPickable {
    pub value: u32,
    pub count: i32,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub to_remove: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Dynamics {
    pub bodies: Vec<BlastBody>,
    pub pickables: Vec<BlastPickable>,
    /// Existing projectiles followed by converted pickables. Newly generated debris stays in Kernel.
    pub projectiles: Vec<Debris>,
}
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Surrounding {
    pub pressure: f32,
    pub incendiary: bool,
}
pub trait World {
    fn value(&self, p: IVec3) -> u32;
    /// Cell mutation and silent destruction, including entity lifecycle notifications.
    fn change(&mut self, p: IVec3, value: u32);
    fn drops(&mut self, value: u32, next: u32, tool: u32) -> Vec<Slot>;
    fn on_explosion(&mut self, p: IVec3, pressure: f32);
    fn ignite(&mut self, p: IVec3, expandability: f32);
    /// Lifecycle callbacks may have created pickables while pressure/static callbacks ran.
    fn refresh_dynamics(&mut self, dynamics: &mut Dynamics);
}
/// Pressure and impulse sampling never mutates terrain.
pub trait ReadWorld {
    fn read(&self, p: IVec3) -> u32;
}
impl<T: World + ?Sized> ReadWorld for T {
    fn read(&self, p: IVec3) -> u32 {
        self.value(p)
    }
}
#[derive(Debug, Default, Serialize)]
pub struct Postprocess {
    pub particles: Vec<([i32; 3], f32)>,
    pub ignitions: Vec<([i32; 3], f32)>,
    pub sound_position: [i32; 3],
    pub total_pressure: f32,
    pub sound: u8,
    pub pitch: Option<f32>,
    pub noise_range: f32,
}
/// Persistent server-side queue and RNG; transient pressure grids belong to each update batch.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    pub random: Random,
    pub queued: Vec<Request>,
}
pub struct Batch {
    pub kernel: Kernel,
    pub post: Postprocess,
    pub processed: Vec<Request>,
}
impl State {
    pub fn new(seed: u32) -> Self {
        Self {
            random: Random::new(seed),
            queued: Vec::new(),
        }
    }
    pub fn add(&mut self, request: Request, dynamics: &mut Dynamics) -> bool {
        if request.pressure > 0. {
            apply_shaking(&request, &mut dynamics.bodies);
            self.queued.push(request);
            true
        } else {
            false
        }
    }
    pub fn update(
        &mut self,
        world: &mut impl World,
        dynamics: &mut Dynamics,
        listener: Vec3,
    ) -> Option<Batch> {
        let center = IVec3::from_array(self.queued.first()?.cell);
        let mut kernel = Kernel::new(center, 0);
        kernel.random = self.random.clone();
        kernel.queued = std::mem::take(&mut self.queued);
        let mut processed = Vec::new();
        let mut index = 0;
        let mut sound = false;
        // The anchor remains the first queued point. Chain requests appended during simulation
        // participate in the same scan; a previously skipped far request is not revisited.
        while index < kernel.queued.len() {
            let r = &kernel.queued[index];
            if (IVec3::from_array(r.cell) - center).abs().max_element() <= 4 {
                let r = kernel.queued.remove(index);
                kernel.simulate(world, IVec3::from_array(r.cell), r.pressure, r.incendiary);
                sound |= !r.silent;
                processed.push(r);
            } else {
                index += 1;
            }
        }
        let existing = dynamics.projectiles.len();
        let post = kernel.postprocess(world, listener, sound, dynamics);
        dynamics
            .projectiles
            .splice(existing..existing, kernel.debris.iter().cloned());
        self.random = kernel.random.clone();
        self.queued = std::mem::take(&mut kernel.queued);
        Some(Batch {
            kernel,
            post,
            processed,
        })
    }
}
pub struct Shake {
    center: Vec3,
    root: f32,
}
impl Shake {
    pub fn new(request: &Request) -> Self {
        Self {
            center: IVec3::from_array(request.cell).as_vec3() + Vec3::splat(0.5),
            root: request.pressure.sqrt(),
        }
    }

    pub fn at(&self, position: Vec3) -> f32 {
        let distance = length(position - self.center);
        (5. * self.root) / (distance / self.root + 1.)
    }
}
fn apply_shaking(request: &Request, bodies: &mut [BlastBody]) {
    let shake = Shake::new(request);
    for body in bodies {
        body.shaking += shake.at(Vec3::from_array(body.position));
    }
}
#[derive(Clone)]
pub struct Grid<T> {
    origin: IVec3,
    outside: T,
    cells: BTreeMap<u32, T>,
}
impl<T: Copy + Default + PartialEq> Grid<T> {
    pub fn new(center: IVec3, outside: T) -> Self {
        Self {
            origin: center - IVec3::splat(128),
            outside,
            cells: BTreeMap::new(),
        }
    }
    fn index(&self, p: IVec3) -> Option<u32> {
        let d = p - self.origin;
        if d.min_element() < 0 || d.max_element() >= 256 {
            return None;
        }
        let (x, y, z) = (d.x as u32, d.y as u32, d.z as u32);
        let outer = (x >> 4) | ((y >> 4) << 4) | ((z >> 4) << 8);
        let inner = (x & 15) | ((y & 15) << 4) | ((z & 15) << 8);
        Some((outer << 12) | inner)
    }
    pub fn get(&self, p: IVec3) -> T {
        self.index(p).map_or(self.outside, |i| {
            self.cells.get(&i).copied().unwrap_or_default()
        })
    }
    pub fn set(&mut self, p: IVec3, value: T) {
        if let Some(i) = self.index(p) {
            if value == T::default() {
                self.cells.remove(&i);
            } else {
                self.cells.insert(i, value);
            }
        }
    }
    pub fn ordered(&self) -> Vec<(IVec3, T)> {
        self.cells
            .iter()
            .map(|(&i, &v)| {
                let (outer, inner) = (i >> 12, i & 4095);
                let p = IVec3::new(
                    (((outer & 15) << 4) | (inner & 15)) as i32,
                    ((((outer >> 4) & 15) << 4) | ((inner >> 4) & 15)) as i32,
                    ((((outer >> 8) & 15) << 4) | ((inner >> 8) & 15)) as i32,
                );
                (self.origin + p, v)
            })
            .collect()
    }
}
#[derive(Clone, Copy)]
struct Point {
    p: IVec3,
    axis: i8,
}
pub struct Kernel {
    pub random: Random,
    pub pressures: Grid<f32>,
    pub surrounding: Grid<Surrounding>,
    pub queued: Vec<Request>,
    pub debris: Vec<Debris>,
    shakes: Vec<Request>,
}
pub fn length(v: Vec3) -> f32 {
    (v.x * v.x + v.y * v.y + v.z * v.z).sqrt()
}
pub fn normalized(v: Vec3) -> Vec3 {
    let n = length(v);
    if n > 0. { v * (1. / n) } else { Vec3::X }
}
pub fn pow(x: f32, n: f32) -> f32 {
    f64::from(x).powf(f64::from(n)) as f32
}
pub fn random_direction(random: &mut Random) -> Vec3 {
    loop {
        let x = 2. * random.unit() - 1.;
        let y = 2. * random.unit() - 1.;
        let r = x * x + y * y;
        if r < 1. && r > 0. {
            let f = (1. - r).sqrt();
            return normalized(Vec3::new(2. * x * f, 2. * y * f, 1. - 2. * r));
        }
    }
}
fn random_vector(random: &mut Random, size: f32) -> Vec3 {
    random_direction(random) * size
}
impl Kernel {
    pub fn new(center: IVec3, seed: u32) -> Self {
        Self {
            random: Random::new(seed),
            pressures: Grid::new(center, 0.),
            surrounding: Grid::new(center, Surrounding::default()),
            queued: Vec::new(),
            debris: Vec::new(),
            shakes: Vec::new(),
        }
    }
    /// Original static-field postprocess. Bodies and existing world items are a separate pass.
    pub fn post_static(
        &mut self,
        world: &mut impl World,
        listener: Vec3,
        sound: bool,
    ) -> Postprocess {
        self.postprocess(world, listener, sound, &mut Dynamics::default())
    }
    pub fn postprocess(
        &mut self,
        world: &mut impl World,
        listener: Vec3,
        sound: bool,
        dynamics: &mut Dynamics,
    ) -> Postprocess {
        let mut out = Postprocess::default();
        let mut nearest = f32::MAX;
        for (p, pressure) in self.pressures.ordered() {
            out.total_pressure += pressure;
            let distance = length(listener - p.as_vec3());
            if distance < nearest {
                nearest = distance;
                out.sound_position = p.to_array();
            }
            let reduction = 0.001 * pow(out.total_pressure, 0.5);
            let strength =
                (pressure / 15. - reduction).clamp(0., 1.) * (0.2 + 0.8 * self.random.unit());
            if strength > 0.1 {
                out.particles.push((p.to_array(), strength));
            }
        }
        for (p, exposure) in self.surrounding.ordered() {
            // Original obtains the contents before notifying handlers.
            let value = world.value(p);
            world.on_explosion(p, exposure.pressure);
            let block = properties(value);
            if block.fire_duration > 0.
                && exposure.pressure / block.resilience > 0.2
                && self.random.unit() < if exposure.incendiary { 0.5 } else { 0.2 }
            {
                let expand = if exposure.incendiary { 1. } else { 0.3 };
                out.ignitions.push((p.to_array(), expand));
                world.ignite(p, expand);
            }
        }
        world.refresh_dynamics(dynamics);
        self.affect_dynamics(world, dynamics);
        for request in std::mem::take(&mut self.shakes) {
            apply_shaking(&request, &mut dynamics.bodies);
        }
        let total = out.total_pressure;
        (out.sound, out.noise_range) = if total > 2_000_000. {
            (7, 130.)
        } else if total > 400_000. {
            (6, 100.)
        } else if total > 80_000. {
            (5, 70.)
        } else if total > 16_000. {
            (4, 50.)
        } else if total > 3500. {
            (3, 40.)
        } else if total > 80. {
            (2, 35.)
        } else if total > 0. {
            (1, 30.)
        } else {
            (0, 0.)
        };
        if out.sound != 0 && sound {
            out.pitch = Some(-0.1 + 0.2 * self.random.unit());
        }
        out
    }
    pub fn particles(&mut self, listener: Vec3) -> Postprocess {
        let mut out = Postprocess::default();
        let mut nearest = f32::MAX;
        for (p, pressure) in self.pressures.ordered() {
            out.total_pressure += pressure;
            let distance = length(listener - p.as_vec3());
            if distance < nearest {
                nearest = distance;
                out.sound_position = p.to_array();
            }
            let reduction = 0.001 * pow(out.total_pressure, 0.5);
            let strength =
                (pressure / 15. - reduction).clamp(0., 1.) * (0.2 + 0.8 * self.random.unit());
            if strength > 0.1 {
                out.particles.push((p.to_array(), strength));
            }
        }
        out
    }
    pub fn finish_post(
        &mut self,
        world: &impl ReadWorld,
        sound: bool,
        dynamics: &mut Dynamics,
        out: &mut Postprocess,
    ) {
        self.affect_dynamics(world, dynamics);
        for request in std::mem::take(&mut self.shakes) {
            apply_shaking(&request, &mut dynamics.bodies);
        }
        let total = out.total_pressure;
        (out.sound, out.noise_range) = if total > 2_000_000. {
            (7, 130.)
        } else if total > 400_000. {
            (6, 100.)
        } else if total > 80_000. {
            (5, 70.)
        } else if total > 16_000. {
            (4, 50.)
        } else if total > 3500. {
            (3, 40.)
        } else if total > 80. {
            (2, 35.)
        } else if total > 0. {
            (1, 30.)
        } else {
            (0, 0.)
        };
        if out.sound != 0 && sound {
            out.pitch = Some(-0.1 + 0.2 * self.random.unit());
        }
    }
    fn affect_dynamics(&mut self, world: &impl ReadWorld, dynamics: &mut Dynamics) {
        for body in &mut dynamics.bodies {
            let center =
                (Vec3::from_array(body.bounds_min) + Vec3::from_array(body.bounds_max)) * 0.5;
            let (mut impulse, mut damage) = self.impulse(world, center, body.mass, None);
            impulse *= 0.5 + self.random.unit();
            damage *= 0.5 + self.random.unit();
            body.impulse = (Vec3::from_array(body.impulse) + impulse).to_array();
            if let Some(health) = &mut body.health
                && damage > 0.
                && !body.invulnerable
                && *health > 0.
            {
                *health = (*health - damage).clamp(0., 1.);
            }
            if let Some(hitpoints) = &mut body.hitpoints
                && damage > 0.
                && *hitpoints > 0.
            {
                *hitpoints = (*hitpoints - damage).max(0.);
            }
            if let Some(fire) = &mut body.fire
                && self.random.unit() < (damage - 0.1).min(0.5)
            {
                *fire = fire.max(6. + 2. * self.random.unit());
            }
        }
        for pickable in &mut dynamics.pickables {
            let p = Vec3::from_array(pickable.position);
            let (impulse, damage) = self.impulse(world, p + Vec3::Y * 0.5, 20., None);
            if damage / properties(pickable.value).resilience > 0.1 {
                self.try_explode(p.floor().as_ivec3(), pickable.value);
                pickable.to_remove = true;
                continue;
            }
            let vector =
                (impulse + Vec3::Y * (0.1 * length(impulse))) * (0.75 + 0.25 * self.random.unit());
            if length(vector) > 10. {
                let angular = random_direction(&mut self.random) * (20. * self.random.unit());
                let trail = if self.random.unit() < 0.33 {
                    Some(Trail {
                        size: 0.75 + 0.75 * self.random.unit(),
                        duration: 1. + 5. * self.random.unit(),
                    })
                } else {
                    None
                };
                dynamics.projectiles.push(Debris {
                    value: pickable.value,
                    position: pickable.position,
                    velocity: (Vec3::from_array(pickable.velocity) + vector).to_array(),
                    angular: angular.to_array(),
                    stop: 0,
                    incendiary: false,
                    trail,
                });
                pickable.to_remove = true;
            } else {
                pickable.velocity = (Vec3::from_array(pickable.velocity) + vector).to_array();
            }
        }
        // This includes just-converted pickables, so they receive a second impulse in the original.
        for projectile in &mut dynamics.projectiles {
            let p = Vec3::from_array(projectile.position);
            let (impulse, _) = self.impulse(world, p + Vec3::Y * 0.5, 20., None);
            let vector =
                (impulse + Vec3::Y * (0.1 * length(impulse))) * (0.75 + 0.25 * self.random.unit());
            projectile.velocity = (Vec3::from_array(projectile.velocity) + vector).to_array();
        }
    }
    pub fn impulse(
        &self,
        world: &impl ReadWorld,
        position: Vec3,
        mass: f32,
        obstacle: Option<f32>,
    ) -> (Vec3, f32) {
        let center = position.floor().as_ivec3();
        let obstacle = obstacle.unwrap_or_else(|| self.pressures.get(center));
        let mut sum = 0.;
        let mut direction = Vec3::ZERO;
        for x in -1..=1 {
            for y in -1..=1 {
                for z in -1..=1 {
                    let d = IVec3::new(x, y, z);
                    let p = center + d;
                    let v = if world.read(p) & 1023 != 0 {
                        obstacle
                    } else {
                        self.pressures.get(p)
                    };
                    if d != IVec3::ZERO {
                        direction += normalized((-d).as_vec3()) * v;
                    }
                    sum += v;
                }
            }
        }
        let scale = pow(mass, 0.5).max(1.);
        let v = normalized(direction) * 5.5555553 * length(direction).sqrt();
        (v * (1. / scale), 2.5925925 * sum.sqrt() / scale)
    }
    pub fn simulate(
        &mut self,
        world: &mut impl World,
        center: IVec3,
        pressure: f32,
        incendiary: bool,
    ) {
        let propagation = Propagation::default();
        let minimum = propagation.minimum(pressure);
        world.change(center, 0);
        let mut processed = Grid::new(center, true);
        let (mut current, mut delayed, mut ahead) = (Vec::new(), Vec::new(), Vec::new());
        self.add_point(
            world,
            Point {
                p: center,
                axis: -1,
            },
            incendiary,
            &mut current,
            &mut processed,
        );
        let (mut count, mut iteration) = (0usize, 0usize);
        while !current.is_empty() || !delayed.is_empty() {
            count += current.len();
            iteration += 1;
            let value = propagation.pressure_at(pressure, count, iteration);
            if value >= minimum {
                for point in &current {
                    let p = point.p;
                    self.pressures.set(p, value + self.pressures.get(p));
                    for (axis, offsets) in [
                        [IVec3::NEG_X, IVec3::X],
                        [IVec3::NEG_Y, IVec3::Y],
                        [IVec3::NEG_Z, IVec3::Z],
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let straight = point.axis < 0 || point.axis == axis as i8;
                        for offset in offsets {
                            self.add_point(
                                world,
                                Point {
                                    p: p + offset,
                                    axis: if straight { axis as i8 } else { -1 },
                                },
                                incendiary,
                                if straight { &mut ahead } else { &mut delayed },
                                &mut processed,
                            );
                        }
                    }
                }
            }
            current.clear();
            std::mem::swap(&mut current, &mut delayed);
            std::mem::swap(&mut delayed, &mut ahead);
        }
    }
    fn add_point(
        &mut self,
        world: &mut impl World,
        point: Point,
        incendiary: bool,
        list: &mut Vec<Point>,
        processed: &mut Grid<bool>,
    ) {
        let p = point.p;
        if processed.get(p) {
            return;
        }
        let value = world.value(p);
        if value & 1023 != 0 {
            let h = (p.x as u32)
                .wrapping_add(913u32.wrapping_mul(p.y as u32))
                .wrapping_add(217546u32.wrapping_mul(p.z as u32));
            let h = noise::hash(h) % 100;
            let mut multiplier = 1. + h as f32 / 100.;
            if h.is_multiple_of(8) {
                multiplier *= 3.;
            }
            let block = properties(value);
            let pressure = [
                IVec3::NEG_X,
                IVec3::X,
                IVec3::NEG_Y,
                IVec3::Y,
                IVec3::NEG_Z,
                IVec3::Z,
            ]
            .into_iter()
            .map(|d| self.pressures.get(p + d))
            .fold(0., |a, b| a + b);
            let strength = pressure / (block.resilience * multiplier).max(1.);
            if strength > 1. {
                world.change(p, 0);
                let chance = if strength > 5. { 0.95 } else { 0.75 };
                let chain = self.random.unit() < chance && self.try_explode(p, value);
                if !chain {
                    self.make_debris(world, p, value, pressure, incendiary);
                }
            } else {
                self.surrounding.set(
                    p,
                    Surrounding {
                        pressure,
                        incendiary,
                    },
                );
                if block.collidable {
                    return;
                }
            }
        }
        list.push(point);
        processed.set(p, true);
    }
    pub fn try_explode(&mut self, p: IVec3, value: u32) -> bool {
        let block = properties(value);
        let pressure = block.pressure[((value >> 14) & 15) as usize];
        if pressure > 0. {
            let request = Request {
                cell: p.to_array(),
                pressure,
                incendiary: block.incendiary,
                silent: false,
            };
            self.shakes.push(request.clone());
            self.queued.push(request);
            true
        } else {
            false
        }
    }
    fn make_debris(
        &mut self,
        world: &mut impl World,
        p: IVec3,
        value: u32,
        pressure: f32,
        incendiary: bool,
    ) {
        let position = p.as_vec3() + Vec3::splat(0.5);
        let (impulse, _) = self.impulse(world, position, 60., Some(2. * pressure));
        let drops = world.drops(value, 0, 0);
        self.debris_from_drops(p, value, pressure, incendiary, impulse, drops);
    }
    pub fn debris_from_drops(
        &mut self,
        p: IVec3,
        value: u32,
        pressure: f32,
        incendiary: bool,
        impulse: Vec3,
        mut drops: Vec<Slot>,
    ) {
        let position = p.as_vec3() + Vec3::splat(0.5);
        let fallback = drops.is_empty();
        if fallback {
            drops.push(Slot { value, count: 1 });
        }
        for drop in drops {
            let block = properties(drop.value);
            if block.fluid {
                continue;
            }
            let n = self.debris.len();
            let chance = if n < 40 || block.keeps {
                1.
            } else if n < 60 {
                0.25
            } else if n < 80 {
                0.0625
            } else {
                1. / 64.
            };
            if self.random.unit() >= chance {
                continue;
            }
            let mut velocity = impulse + random_vector(&mut self.random, 0.05 * length(impulse));
            if n >= 1 {
                velocity *= 0.5 + 0.5 * self.random.unit();
                velocity += random_vector(&mut self.random, 0.2 * length(velocity));
            }
            let stop_chance = if fallback {
                0.
            } else if block.keeps {
                1.
            } else {
                1. - n as f32 / 25.
            };
            let angular = random_direction(&mut self.random) * (20. * self.random.unit());
            let stop = if self.random.unit() < stop_chance {
                0
            } else {
                1
            };
            let trail = if self.random.unit() < 0.5 && n < 35 {
                let duration = if pressure > 60. {
                    3. + 4. * self.random.unit()
                } else {
                    1. + 2. * self.random.unit()
                } + if incendiary { 10. } else { 0. };
                Some(Trail {
                    duration,
                    size: 0.75 + 0.75 * self.random.unit(),
                })
            } else {
                None
            };
            self.debris.push(Debris {
                value: drop.value,
                position: position.to_array(),
                velocity: velocity.to_array(),
                angular: angular.to_array(),
                stop,
                incendiary: incendiary && trail.is_some(),
                trail,
            });
        }
    }
}
