//! Original Pilot scheduling, destination tests, avoidance and terrain safety.
use sc_core::builtin::Json;
use crate::{
    locomotion::BodyId,
    terrain::Terrain,
};
use sc_core::noise::Random;
use bevy::math::{IVec3, Vec2, Vec3};
use serde::{Deserialize, Serialize};
#[derive(Clone, Deserialize)]
struct BlockTable {
    blocks: Vec<Block>,
}
#[derive(Clone, Deserialize)]
pub struct Block {
    pub id: u32,
    pub collidable: bool,
    pub no_jump: bool,
    pub friction: f32,
    pub no_smooth: bool,
    pub avoid: Vec<u32>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub walk_speed: f32,
    pub swim_speed: f32,
    pub fly_speed: f32,
    pub turn_speed: f32,
    pub look_speed: f32,
    pub in_air_walk_factor: f32,
    pub walk_speed_when_turning: f32,
    pub look_auto_level_x: bool,
    pub look_auto_level_y: bool,
    #[serde(default)]
    pub auto_jump: bool,
    #[serde(default)]
    pub jump_strength: f32,
    #[serde(default)]
    pub climb: bool,
}
impl Profile {
    pub fn loaded_speeds(&self, random: &mut Random) -> [f32; 3] {
        [self.walk_speed, self.fly_speed, self.swim_speed]
            .map(|v| v * (0.85 + random.unit() * (1. - 0.85)))
    }
}
static DATA: Json<BlockTable> = Json::new(
    "navigation metadata",
    include_bytes!("../../../data/navigation24.json"),
)
.checked(|data: &BlockTable| {
    if data.blocks.first().is_none_or(|block| block.id != 0)
        || data
            .blocks
            .iter()
            .any(|block| block.avoid.first().is_none_or(|period| *period == 0))
    {
        return Err("Missing air block or invalid avoidance period");
    }
    Ok(())
});

pub fn validate_metadata() -> Result<(), &'static str> {
    DATA.validate()
}

pub fn blocks() -> &'static [Block] {
    DATA.get().map_or(&[], |d| d.blocks.as_slice())
}
pub fn block(value: u32) -> &'static Block {
    static UNKNOWN: Block = Block {
        id: 0,
        collidable: true,
        no_jump: true,
        friction: 1.,
        no_smooth: true,
        avoid: Vec::new(),
    };
    let blocks = blocks();
    blocks
        .iter()
        .find(|b| b.id == value & 1023)
        .or_else(|| blocks.first())
        .unwrap_or(&UNKNOWN)
}
pub fn avoids(value: u32) -> bool {
    let Some((&period, ranges)) = block(value).avoid.split_first() else {
        return true;
    };
    let index = (value >> 14) % period;
    let mut result = false;
    for pair in ranges.chunks_exact(2) {
        if pair[0] > index {
            break;
        }
        result = pair[1] != 0;
    }
    result
}
pub fn dot(a: Vec3, b: Vec3) -> f32 {
    a.x * b.x + a.y * b.y + a.z * b.z
}
pub fn sqrt(value: f32) -> f32 {
    f64::from(value).sqrt() as f32
}
pub fn normalize(v: Vec3) -> Vec3 {
    let length = sqrt(dot(v, v));
    if length > 0. {
        v * (1. / length)
    } else {
        Vec3::X
    }
}
pub fn normalize2(v: Vec2) -> Vec2 {
    let length = sqrt(v.x * v.x + v.y * v.y);
    if length > 0. {
        v * (1. / length)
    } else {
        Vec2::X
    }
}
pub fn angle(a: Vec2, b: Vec2) -> f32 {
    f64::from(a.x * b.y - a.y * b.x).atan2(f64::from(a.x * b.x + a.y * b.y)) as f32
}
fn cell(value: f32) -> i32 {
    if !value.is_finite() || value.floor() >= 2147483648. || value.floor() < -2147483648. {
        i32::MIN
    } else {
        value.floor() as i32
    }
}
fn at(world: &Terrain, p: Vec3, dx: i32, dy: i32, dz: i32) -> u32 {
    world.value(IVec3::new(
        cell(p.x).wrapping_add(dx),
        cell(p.y).wrapping_add(dy),
        cell(p.z).wrapping_add(dz),
    ))
}
pub fn safe(world: &Terrain, position: Vec3, direction: Vec3, risk: bool) -> bool {
    let horizontal = Vec3::new(direction.x, 0., direction.z);
    let ahead = position
        + Vec3::Y * 0.1
        + if dot(direction, direction) < 1.2 {
            horizontal
        } else {
            1.2 * normalize(horizontal)
        };
    for x in -1..=1 {
        for z in -1..=1 {
            if dot(direction, Vec3::new(x as f32, 0., z as f32)) <= 0. {
                continue;
            }
            for y in (-2..=0).rev() {
                let value = at(world, ahead, x, y, z);
                if avoids(value) {
                    return false;
                }
                if block(value).collidable {
                    break;
                }
            }
        }
    }
    let ahead = position
        + Vec3::Y * 0.1
        + if dot(direction, direction) < 1. {
            horizontal
        } else {
            normalize(horizontal)
        };
    for y in (-(if risk { 7 } else { 5 })..=0).rev() {
        let value = at(world, ahead, 0, y, 0);
        if (block(value).collidable || value & 1023 == 18) && !avoids(value) {
            return true;
        }
    }
    false
}
pub fn trunk_face(world: &Terrain, cell: IVec3) -> Option<bevy::math::IVec2> {
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let v = world.value(IVec3::new(cell.x + dx, cell.y, cell.z + dz));
        if crate::block_properties::wood_bark_tile((v & 1023) as u16).is_some() {
            return Some(bevy::math::IVec2::new(cell.x + dx, cell.z + dz));
        }
    }
    None
}
pub fn attached_trunk(world: &Terrain, position: Vec3) -> Option<bevy::math::IVec2> {
    let base = IVec3::new(cell(position.x), cell(position.y + 0.2), cell(position.z));
    trunk_face(world, base).or_else(|| {
        let rim = IVec3::new(cell(position.x), cell(position.y - 0.15), cell(position.z));
        trunk_face(world, rim)
    })
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Orders {
    pub walk: Option<Vec2>,
    pub fly: Option<Vec3>,
    pub swim: Option<Vec3>,
    pub turn: Vec2,
    pub jump: f32,
    pub climb: Option<f32>,
}
impl Orders {
    pub fn combine(&self, other: &Self) -> Self {
        fn v2(a: Option<Vec2>, b: Option<Vec2>) -> Option<Vec2> {
            match (a, b) {
                (Some(a), Some(b)) => Some(a + b),
                (a, None) | (None, a) => a,
            }
            .map(|v| {
                if v.length_squared() > 1. {
                    normalize2(v)
                } else {
                    v
                }
            })
        }
        fn v3(a: Option<Vec3>, b: Option<Vec3>) -> Option<Vec3> {
            match (a, b) {
                (Some(a), Some(b)) => Some(a + b),
                (a, None) | (None, a) => a,
            }
            .map(|v| if dot(v, v) > 1. { normalize(v) } else { v })
        }
        Self {
            walk: v2(self.walk, other.walk),
            fly: v3(self.fly, other.fly),
            swim: v3(self.swim, other.swim),
            turn: self.turn + other.turn,
            jump: self.jump.max(other.jump).clamp(0., 1.),
            climb: match (self.climb, other.climb) {
                (Some(a), Some(b)) => Some((a + b).clamp(-1., 1.)),
                (a, None) | (None, a) => a.map(|v| v.clamp(-1., 1.)),
            },
        }
    }
}
#[derive(Clone, Debug)]
pub struct BodyInfo {
    pub id: BodyId,
    pub position: Vec3,
    pub width: f32,
}
pub struct Context<'a> {
    pub time: f64,
    pub me: BodyInfo,
    pub forward: Vec3,
    pub collision: Vec3,
    pub standing: bool,
    pub immersion: f32,
    pub walk: f32,
    pub fly: f32,
    pub swim: f32,
    pub air_walk: f32,
    pub climb: bool,
    pub bodies: &'a [BodyInfo],
}
#[derive(Clone, Debug)]
pub struct Target {
    pub point: Option<Vec3>,
    pub speed: f32,
    pub range: f32,
    pub ignore_height: bool,
    pub ray: bool,
    pub risk: bool,
    pub dont: Option<BodyId>,
}
impl Default for Target {
    fn default() -> Self {
        Self {
            point: None,
            speed: 0.,
            range: 0.,
            ignore_height: false,
            ray: false,
            risk: false,
            dont: None,
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct Pilot {
    pub target: Target,
    pub stuck: bool,
    pub next: f64,
    pub last_check: f64,
    pub count: i32,
    pub above: Option<f64>,
    pub last_position: Option<Vec3>,
    pub bodies_next: f64,
    pub nearby: Vec<BodyInfo>,
    pub orders: Orders,
}
impl Pilot {
    pub fn set(&mut self, target: Target, position: Vec3) {
        let preserve = self
            .target
            .point
            .zip(target.point)
            .is_some_and(|(a, b)| dot(normalize(b - position), normalize(a - position)) > 0.5);
        if !preserve {
            self.stuck = false;
            self.last_position = None;
            self.above = None;
        }
        self.target = target;
    }
    pub fn stop(&mut self, position: Vec3) {
        self.set(Target::default(), position);
    }
    fn avoid(&mut self, c: &Context, destination: Vec3) -> Vec3 {
        let position = c.me.position;
        let d = Vec2::new(destination.x - position.x, destination.z - position.z);
        let direction = normalize2(d);
        if c.time >= self.bodies_next {
            self.bodies_next = c.time + 0.5;
            // Spatial body query returns all bodies in matching 8m
            // areas, not an exact-radius circle. Preserve source area/member order.
            let low = Vec2::new(
                ((position.x - 4.) / 8.).floor(),
                ((position.z - 4.) / 8.).floor(),
            );
            let high = Vec2::new(
                ((position.x + 4.) / 8.).floor(),
                ((position.z + 4.) / 8.).floor(),
            );
            self.nearby = c
                .bodies
                .iter()
                .filter(|b| {
                    let p = Vec2::new((b.position.x / 8.).floor(), (b.position.z / 8.).floor());
                    p.cmpge(low).all() && p.cmple(high).all()
                })
                .cloned()
                .collect();
        }
        let mut nearest = None;
        let mut distance = f32::MAX;
        for cached in &mut self.nearby {
            if let Some(now) = c.bodies.iter().find(|b| b.id == cached.id) {
                *cached = now.clone();
            }
            let b = &*cached;
            let delta = Vec2::new(b.position.x - position.x, b.position.z - position.z);
            if b.id == c.me.id
                || (b.position.y - position.y).abs() > 1.1
                || delta.dot(direction) <= 0.
            {
                continue;
            }
            let sq = delta.x * delta.x + delta.y * delta.y;
            if sq < distance {
                distance = sq;
                nearest = Some(b.clone());
            }
        }
        if let Some(b) = nearest.filter(|b| Some(b.id) != self.target.dont) {
            let radius = 0.72 * (b.width + c.me.width) + 0.5;
            let pos = Vec2::new(position.x, position.z);
            let other = Vec2::new(b.position.x, b.position.z);
            let t = ((other - pos).dot(d) / (d.x * d.x + d.y * d.y)).clamp(0., 1.);
            let v = pos + d * t - other;
            if v.x * v.x + v.y * v.y < radius * radius {
                let length = sqrt(d.x * d.x + d.y * d.y);
                let next = normalize2(other + normalize2(v) * radius - pos);
                if (d / length).dot(next) > 0.5 {
                    return Vec3::new(
                        position.x + next.x * length,
                        destination.y,
                        position.z + next.y * length,
                    );
                }
            }
        }
        destination
    }
    pub fn update(
        &mut self,
        random: &mut Random,
        c: &Context,
        world: &Terrain,
        smooth: &mut bool,
        existing: &Orders,
    ) -> Orders {
        if c.time >= self.next {
            self.next = c.time + f64::from(0.09 + random.unit() * (0.11 - 0.09));
            self.orders = Orders::default();
            if let Some(target) = self.target.point {
                let position = c.me.position;
                let dest = self.avoid(c, target);
                let delta = dest - position;
                let length = dot(delta, delta);
                let horizontal = delta.x * delta.x + delta.z * delta.z;
                let a = angle(
                    Vec2::new(c.forward.x, c.forward.z),
                    Vec2::new(delta.x, delta.z),
                );
                let interval = if c.collision.x * c.collision.x + c.collision.z * c.collision.z > 0.
                    && c.standing
                {
                    0.15_f32
                } else {
                    0.4_f32
                };
                if c.time >= self.last_check + f64::from(interval) || self.last_position.is_none() {
                    self.last_check = c.time;
                    if a.abs() > crate::quadruped::radians(20.)
                        || self
                            .last_position
                            .is_none_or(|last| dot(position - last, normalize(delta)) > 0.2)
                    {
                        self.last_position = Some(position);
                        self.count = 0;
                    } else {
                        self.count += 1;
                    }
                    self.stuck = self.count >= 4;
                }
                if c.fly > 0.
                    && (length > 9.
                        || delta.y > 0.5
                        || delta.y < -1.5
                        || (!c.standing && c.immersion == 0.))
                    && c.immersion < 1.
                {
                    let destination = dest + Vec3::Y * (0.08 * horizontal).min(12.);
                    let mut value = self.target.speed * normalize(destination - position);
                    value.y = value.y.max(-0.5);
                    self.orders.fly = Some(value);
                    self.orders.turn.x = a.clamp(-1., 1.);
                } else if c.swim > 0. && c.immersion > 0.5 {
                    let mut value = self.target.speed * normalize(delta);
                    value.y = value.y.clamp(-0.5, 0.5);
                    self.orders.swim = Some(value);
                    self.orders.turn.x = a.clamp(-1., 1.);
                } else if c.walk > 0. {
                    let here_trunk = if c.climb {
                        attached_trunk(world, position)
                    } else {
                        None
                    };
                    let dest_trunk = if c.climb {
                        attached_trunk(world, dest)
                    } else {
                        None
                    };
                    if c.climb
                        && horizontal < 1.2
                        && (delta.y > 0.1 || delta.y < -0.25)
                        && let Some(trunk) = here_trunk
                    {
                        let to_trunk = Vec2::new(
                            trunk.x as f32 + 0.5 - position.x,
                            trunk.y as f32 + 0.5 - position.z,
                        );
                        let trunk_angle = angle(Vec2::new(c.forward.x, c.forward.z), to_trunk);
                        self.orders.turn.x = trunk_angle.clamp(-1., 1.);
                        let speed = self.target.speed.max(0.5);
                        self.orders.climb = Some(if delta.y >= 0. { speed } else { -speed });
                        *smooth = true;
                        self.above = None;
                    } else {
                        if safe(world, position, delta, self.target.risk)
                            || (c.climb && dest_trunk.is_some())
                        {
                            self.orders.turn.x = a.clamp(-1., 1.);
                            let amount = if horizontal > 1. {
                                let blend = ((a.abs() - 0.33) / 0.66).clamp(0., 1.);
                                self.target.speed + (0. - self.target.speed) * blend
                            } else {
                                let speed = self.target.speed * sqrt(horizontal).min(1.);
                                speed + (0. - speed) * (2. * a.abs()).clamp(0., 1.)
                            };
                            self.orders.walk = Some(Vec2::new(0., amount));
                            if horizontal > 1.
                                && self.target.speed >= 1.
                                && c.air_walk >= 1.
                                && length > 1.
                                && random.unit() < 0.05
                            {
                                self.orders.jump = 1.;
                            }
                        } else {
                            self.stuck = true;
                        }
                        if c.climb && !c.standing && here_trunk.is_some() {
                            self.orders.climb =
                                Some(((dest.y + 0.05 - position.y) * 2.).clamp(-1., 1.));
                            self.above = None;
                        } else {
                            *smooth = !(horizontal < 1. && delta.y < -0.1);
                            if horizontal < 1. && (delta.y < -0.5 || delta.y > 1.) {
                                if delta.y > 0. && random.unit() < 0.05 {
                                    self.orders.jump = 1.;
                                }
                                if let Some(start) = self.above {
                                    if c.time - start > 2. && c.standing {
                                        self.stuck = true;
                                    }
                                } else {
                                    self.above = Some(c.time);
                                }
                            } else {
                                self.above = None;
                            }
                        }
                    }
                }
                let distance = if self.target.ignore_height {
                    horizontal
                } else {
                    length
                };
                if distance <= self.target.range * self.target.range
                    && (!self.target.ray
                        || crate::raycast::segment(
                            world,
                            position + Vec3::Y * 0.5,
                            dest + Vec3::Y * 0.5,
                        )
                        .is_none())
                {
                    self.target.point = None;
                }
            }
            if self.target.point.is_none() && c.fly > 0. && !c.standing && c.immersion == 0. {
                self.orders = Orders {
                    fly: Some(Vec3::new(0., -0.5, 0.)),
                    ..Default::default()
                };
            }
        }
        let result = existing.combine(&self.orders);
        self.orders.jump = 0.;
        result
    }
}

#[derive(Clone, Debug, Default)]
pub struct AutoJump {
    pub last: f64,
    pub collided: bool,
}
pub struct JumpContext {
    pub time: f64,
    pub position: Vec3,
    pub right: Vec3,
    pub forward: Vec3,
    pub collision: Vec3,
    pub last_walk: Option<Vec2>,
    pub crouch: f32,
    pub enabled: bool,
    pub strength: f32,
    pub jump: f32,
}
impl AutoJump {
    pub fn update(&mut self, world: &Terrain, c: &JumpContext) -> f32 {
        let mut jump = c.jump;
        if c.enabled
            && c.time - self.last > 0.30000001192092896
            && c.crouch == 0.
            && let Some(walk) = c.last_walk
        {
            let collision = Vec2::new(c.collision.x, c.collision.z);
            if collision != Vec2::ZERO && !self.collided {
                let collision = normalize2(collision);
                let world_direction = c.right * walk.x + c.forward * walk.y;
                let direction = normalize2(Vec2::new(world_direction.x, world_direction.z));
                if direction.dot(-collision) > 0.6 {
                    let axis = if direction.x > 0.6 {
                        Some(Vec3::X)
                    } else if -direction.x > 0.6 {
                        Some(Vec3::NEG_X)
                    } else if direction.y > 0.6 {
                        Some(Vec3::Z)
                    } else if -direction.y > 0.6 {
                        Some(Vec3::NEG_Z)
                    } else {
                        None
                    };
                    if let Some(axis) = axis {
                        let center = c.position + axis;
                        let side = if axis.x != 0. { Vec3::Z } else { Vec3::X };
                        let a = at(world, center, 0, 0, 0);
                        let b = at(world, center - side, 0, 0, 0);
                        let d = at(world, center + side, 0, 0, 0);
                        let atop = at(world, center, 0, 1, 0);
                        let btop = at(world, center - side, 0, 1, 0);
                        let dtop = at(world, center + side, 0, 1, 0);
                        if !block(a).no_jump
                            && ((block(a).collidable && !block(atop).collidable)
                                || (block(b).collidable && !block(btop).collidable)
                                || (block(d).collidable && !block(dtop).collidable))
                        {
                            jump = c.strength.max(jump);
                            self.last = c.time;
                        }
                    }
                }
            }
        }
        self.collided = false;
        jump
    }
}
