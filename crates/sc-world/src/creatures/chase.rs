//! Original Chase behavior, target scoring, attack geometry and callbacks.
use super::{motion::Rotation, path::DirectPath};
use crate::{
    locomotion::BodyId,
    navigation::{self, Pilot, Target},
    protocol::HUMAN_IDS,
    terrain::Terrain,
    world_rules::Mode,
};
use sc_core::noise::Random;
use bevy::math::Vec3;
use serde::{Deserialize, Serialize};
pub fn body_hash(id: BodyId) -> i32 {
    let encoded = match id {
        BodyId::Player(id) => id << 1,
        BodyId::Creature(id) => (id << 1) | 1,
    };
    (sc_core::noise::hash(encoded as u32 ^ 0x48415348) & 0x7fff_ffff) as i32
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub chase: bool,
    pub day_range: f32,
    pub night_range: f32,
    pub day_time: f32,
    pub night_time: f32,
    pub mask: u32,
    pub non_player: f32,
    pub attacked: f32,
    pub touch: f32,
    pub feed: bool,
    pub auto_interact: f32,
    pub texture: String,
}
impl Profile {
    fn can_hunt(&self, target: &Body, mode: u8) -> bool {
        match target.id {
            BodyId::Player(id) => mode > Mode::Harmless as u8 || !HUMAN_IDS.contains(&id),
            BodyId::Creature(_) => target.category & self.mask != 0,
        }
    }

    pub fn validate(&self, name: &str) -> Result<(), String> {
        for (field, value) in [
            ("day_range", self.day_range),
            ("night_range", self.night_range),
            ("day_time", self.day_time),
            ("night_time", self.night_time),
            ("non_player", self.non_player),
            ("attacked", self.attacked),
            ("touch", self.touch),
            ("auto_interact", self.auto_interact),
        ] {
            if !value.is_finite() || value < 0. {
                return Err(format!("Chase {name}.{field} must be finite and nonnegative"));
            }
        }
        Ok(())
    }
}
#[derive(Clone, Debug)]
pub struct Body {
    pub id: BodyId,
    pub position: Vec3,
    pub velocity: Vec3,
    pub min: Vec3,
    pub max: Vec3,
    pub eye: Vec3,
    pub rotation: Rotation,
    pub category: u32,
    pub player: bool,
    pub added: bool,
    pub health: f32,
    pub immersion: f32,
    pub parent: Option<BodyId>,
    pub standing: Option<BodyId>,
    pub hash: i32,
}
impl Body {
    pub fn center(&self) -> Vec3 {
        0.5 * (self.min + self.max)
    }
}
fn squared(v: Vec3) -> f32 {
    navigation::dot(v, v)
}
fn float(r: &mut Random, min: f32, max: f32) -> f32 {
    min + r.unit() * (max - min)
}
fn child(body: &Body, parent: BodyId, bodies: &[Body]) -> bool {
    body.parent.is_some_and(|id| {
        id == parent
            || bodies
                .iter()
                .find(|b| b.id == id)
                .is_some_and(|b| child(b, parent, bodies))
    })
}
pub fn in_water(target: &Body, bodies: &[Body]) -> bool {
    target.immersion > 0.
        || target
            .parent
            .and_then(|id| bodies.iter().find(|b| b.id == id))
            .is_some_and(|b| in_water(b, bodies))
        || target
            .standing
            .and_then(|id| bodies.iter().find(|b| b.id == id))
            .is_some_and(|b| b.position.y < target.position.y && in_water(b, bodies))
}
pub fn body_in_range(me: &Body, target: &Body) -> bool {
    let delta = target.center() - me.center();
    let length = navigation::sqrt(squared(delta));
    let direction = delta / length;
    let width = 0.5 * (me.max.x - me.min.x + target.max.x - target.min.x);
    let height = 0.5 * (me.max.y - me.min.y + target.max.y - target.min.y);
    if delta.y.abs() < height * 0.99 {
        length < width + 0.99 && navigation::dot(direction, me.rotation.forward()) > 0.25
    } else {
        length < height + 0.3 && navigation::dot(direction, Vec3::Y).abs() > 0.8
    }
}
pub fn in_range(me: &Body, target: &Body, bodies: &[Body]) -> bool {
    body_in_range(me, target)
        || target
            .parent
            .and_then(|id| bodies.iter().find(|b| b.id == id))
            .is_some_and(|b| in_range(me, b, bodies))
        || target
            .standing
            .and_then(|id| bodies.iter().find(|b| b.id == id))
            .is_some_and(|b| b.position.y < target.position.y && in_range(me, b, bodies))
}
pub fn get_hit(
    world: &Terrain,
    me: &Body,
    target: &Body,
    bodies: &[Body],
    reach: f32,
) -> Option<(BodyId, Vec3)> {
    if !target.added {
        return None;
    }
    let start = me.center();
    let direction = navigation::normalize(target.center() - start);
    let displacement = (start + direction * 15.) - start;
    let length = navigation::sqrt(squared(displacement));
    let segment = navigation::normalize(displacement);
    let mut nearest = None;
    for b in bodies {
        if !b.added || b.id == me.id || child(b, me.id, bodies) || child(me, b.id, bodies) {
            continue;
        }
        let Some(distance) = crate::raycast::box_distance(
            start,
            segment,
            b.min - Vec3::splat(0.35),
            b.max + Vec3::splat(0.35),
        ) else {
            continue;
        };
        if distance > length
            || squared(start + distance * direction - me.eye) > reach * reach
            || navigation::dot(navigation::normalize(b.center() - start), direction) <= 0.7
        {
            continue;
        }
        if nearest.as_ref().is_none_or(|(_, d)| distance < *d) {
            nearest = Some((b.id, distance));
        }
    }
    let (id, distance) = nearest?;
    let terrain = crate::raycast::cast_from_eye(
        world,
        start,
        direction,
        me.eye,
        crate::raycast::Mode::Interaction,
        reach,
    );
    if terrain.is_some_and(|h| h.distance <= distance) || distance >= 1.75 {
        return None;
    }
    let b = bodies.iter().find(|b| b.id == id)?;
    (id == target.id
        || child(b, target.id, bodies)
        || child(target, id, bodies)
        || target.standing == Some(id))
    .then_some((id, start + distance * segment))
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Phase {
    #[default]
    LookingForTarget,
    Chasing,
    RandomMoving,
}
impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Self::LookingForTarget => "LookingForTarget",
            Self::Chasing => "Chasing",
            Self::RandomMoving => "RandomMoving",
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    pub random: Random,
    #[serde(skip)]
    pub phase: Phase,
    #[serde(skip)]
    pub active: bool,
    #[serde(skip)]
    pub importance: f32,
    #[serde(skip)]
    pub target: Option<BodyId>,
    #[serde(skip)]
    last_target: Option<Body>,
    #[serde(skip)]
    removed: bool,
    #[serde(skip)]
    pub range: f32,
    #[serde(skip)]
    pub remaining: f32,
    #[serde(skip)]
    pub persistent: bool,
    #[serde(skip)]
    pub suppression: f32,
    #[serde(skip)]
    pub in_range_time: f32,
    #[serde(skip)]
    pub unsuitable: f32,
    #[serde(skip)]
    pub next: f64,
    #[serde(skip)]
    pub dt: f32,
}
#[derive(Clone, Copy)]
pub enum Voice {
    Idle,
    Attack,
}
#[derive(Default)]
pub struct Actions {
    pub hit: Option<(BodyId, Vec3, Vec3)>,
    pub voices: Vec<Voice>,
    pub attack: bool,
    pub look: Option<Vec3>,
    pub feed_at: Option<f64>,
}
pub struct Context<'a> {
    pub me: &'a Body,
    pub bodies: &'a [Body],
    pub time: f64,
    pub dt: f32,
    pub light: f32,
    pub mode: u8,
    pub fixed: bool,
    pub hit_moment: bool,
    pub feed_available: bool,
    pub reach: f32,
}
impl State {
    pub fn retained_target_position(&self) -> Option<Vec3> {
        self.target
            .and_then(|_| self.last_target.as_ref().map(|b| b.position))
    }
    pub fn new(seed: u32) -> Self {
        Self {
            random: Random::new(seed),
            phase: Phase::LookingForTarget,
            active: false,
            importance: 0.,
            target: None,
            last_target: None,
            removed: false,
            range: 0.,
            remaining: 0.,
            persistent: false,
            suppression: 0.,
            in_range_time: 0.,
            unsuitable: 0.,
            next: 0.,
            dt: 0.,
        }
    }
    pub fn attack(&mut self, target: &Body, range: f32, time: f32, persistent: bool) {
        self.target = Some(target.id);
        self.last_target = Some(target.clone());
        self.removed = false;
        self.next = 0.;
        self.range = range;
        self.remaining = time;
        self.persistent = persistent;
        self.importance = 200.;
    }
    pub fn entity_removed(&mut self, id: BodyId, last: Option<&Body>) {
        if self.target == Some(id) {
            if let Some(last) = last {
                self.last_target = Some(last.clone());
            }
            self.removed = true;
            if let Some(b) = self.last_target.as_mut() {
                b.added = false;
            }
        }
    }
    pub fn attacked(&mut self, p: &Profile, target: &Body) {
        if self.random.unit() < p.attacked {
            if p.attacked >= 1. {
                self.attack(target, 30., 60., true);
            } else {
                self.attack(target, 7., 7., false);
            }
        }
    }
    pub fn collided(&mut self, p: &Profile, c: &Context, target: &Body) -> f32 {
        if self.target.is_none()
            && self.suppression <= 0.
            && self.random.unit() < p.touch
            && p.can_hunt(target, c.mode)
        {
            self.attack(target, 7., 7., false);
        }
        if self.target == Some(target.id) && !self.removed && target.standing == Some(c.me.id) {
            1.
        } else {
            0.
        }
    }
    pub fn score(&self, p: &Profile, c: &Context, target: &Body) -> f32 {
        let current = self.target == Some(target.id) && !self.removed;
        let input = 0.004999999888241291 * c.time
            + f64::from((c.me.hash % 1000) as f32 / 1000.)
            + f64::from((target.hash % 1000) as f32 / 1000.);
        let gate = target.player || input - input.floor() < f64::from(p.non_player);
        if target.id != c.me.id
            && (current || (p.can_hunt(target, c.mode) && gate))
            && target.added
            && target.health > 0.
            && ((c.me.category != 4 && c.me.category != 8) || in_water(target, c.bodies))
        {
            let distance = navigation::sqrt(squared(c.me.position - target.position));
            if distance < self.range {
                return self.range - distance;
            }
        }
        0.
    }
    fn transition(
        &mut self,
        phase: Phase,
        path: &mut DirectPath,
        pilot: &mut Pilot,
        c: &Context,
        actions: &mut Actions,
    ) {
        if self.phase == phase {
            return;
        }
        if self.phase == Phase::RandomMoving {
            path.stop(pilot, c.me.position);
        }
        self.phase = phase;
        match phase {
            Phase::LookingForTarget => {
                self.importance = 0.;
                self.target = None;
                self.last_target = None;
            }
            Phase::Chasing => {
                actions.voices.push(Voice::Idle);
                self.next = 0.;
            }
            Phase::RandomMoving => {
                let x = 6. * float(&mut self.random, -1., 1.);
                let z = 6. * float(&mut self.random, -1., 1.);
                path.set(Target {
                    point: Some(c.me.position + Vec3::new(x, 0., z)),
                    speed: 1.,
                    range: 1.,
                    ignore_height: true,
                    ..Default::default()
                });
            }
        }
    }
    pub fn begin_update(&mut self, c: &Context, world: &Terrain) -> Actions {
        if self.target.is_some() && !self.removed {
            if let Some(target) = c.bodies.iter().find(|b| Some(b.id) == self.target) {
                self.last_target = Some(target.clone());
            } else {
                self.removed = true;
                if let Some(b) = self.last_target.as_mut() {
                    b.added = false;
                }
            }
        }
        let mut actions = Actions::default();
        self.suppression -= c.dt;
        if self.active
            && let Some(target) = self.last_target.as_ref().filter(|_| self.target.is_some())
        {
            self.remaining -= c.dt;
            actions.look = Some(target.eye);
            if in_range(c.me, target, c.bodies) {
                actions.attack = true;
            }
            if c.hit_moment
                && let Some((id, point)) = get_hit(world, c.me, target, c.bodies, c.reach)
            {
                let extension = if self.persistent {
                    float(&mut self.random, 8., 10.)
                } else {
                    2.
                };
                self.remaining = self.remaining.max(extension);
                actions.hit = Some((id, point, c.me.rotation.forward()));
                actions.voices.push(Voice::Attack);
            }
        }
        actions
    }
    pub fn complete_hit(&mut self, id: BodyId, health: f32) {
        if self.target == Some(id)
            && let Some(target) = self.last_target.as_mut()
        {
            target.health = health;
        }
    }
    pub fn finish_update(
        &mut self,
        p: &Profile,
        c: &Context,
        path: &mut DirectPath,
        pilot: &mut Pilot,
        actions: &mut Actions,
    ) {
        if c.time < self.next {
            return;
        }
        self.dt = float(&mut self.random, 0.25, 0.35) + ((c.time - self.next) as f32).min(0.1);
        self.next = c.time + f64::from(self.dt);
        match self.phase {
            Phase::LookingForTarget => {
                if self.active {
                    self.transition(Phase::Chasing, path, pilot, c, actions);
                } else if self.suppression <= 0.
                    && self
                        .last_target
                        .as_ref()
                        .filter(|_| self.target.is_some())
                        .is_none_or(|t| self.score(p, c, t) <= 0.)
                    && c.me.health > 0.4
                {
                    self.range = if c.light < 0.2 {
                        p.night_range
                    } else {
                        p.day_range
                    };
                    let mut best = 0.;
                    let mut found = None;
                    for target in c.bodies {
                        let score = self.score(p, c, target);
                        if score > best {
                            best = score;
                            found = Some(target);
                        }
                    }
                    if found.is_some() {
                        self.in_range_time += self.dt;
                    } else {
                        self.in_range_time = 0.;
                    }
                    if self.in_range_time > 3. {
                        let day = c.light >= 0.1;
                        let range = if day {
                            p.day_range + 6.
                        } else {
                            p.night_range + 6.
                        };
                        let duration = (if day { p.day_time } else { p.night_time })
                            * float(&mut self.random, 0.75, 1.);
                        if let Some(target) = found {
                            self.attack(target, range, duration, !day);
                        }
                    }
                }
            }
            Phase::RandomMoving => {
                if path.stuck || path.target.point.is_none() {
                    self.transition(Phase::Chasing, path, pilot, c, actions);
                }
                if !self.active {
                    self.transition(Phase::LookingForTarget, path, pilot, c, actions);
                }
            }
            Phase::Chasing => {
                if !self.active {
                    self.transition(Phase::LookingForTarget, path, pilot, c, actions);
                } else if self.remaining <= 0. {
                    self.suppression = float(&mut self.random, 10., 60.);
                    self.importance = 0.;
                } else if self.target.is_none() || self.last_target.is_none() {
                    self.importance = 0.;
                } else if self
                    .last_target
                    .as_ref()
                    .is_some_and(|target| target.health <= 0.)
                {
                    if p.feed && c.feed_available {
                        actions.feed_at = Some(c.time + f64::from(float(&mut self.random, 1., 3.)));
                    }
                    self.importance = 0.;
                } else if !self.persistent && path.stuck {
                    self.importance = 0.;
                } else if self.persistent && path.stuck {
                    self.transition(Phase::RandomMoving, path, pilot, c, actions);
                } else if let Some(target) = self.last_target.as_ref() {
                    if self.score(p, c, target) <= 0. {
                        self.unsuitable += self.dt;
                    } else {
                        self.unsuitable = 0.;
                    }
                    if self.unsuitable > 3. {
                        self.importance = 0.;
                    } else {
                        let count = if self.persistent {
                            if c.fixed { 2000 } else { 500 }
                        } else {
                            0
                        };
                        let center = target.center();
                        let distance = navigation::sqrt(squared(c.me.center() - center));
                        let lead = if distance < 4. { 0.2 } else { 0. };
                        path.set_search(
                            Target {
                                point: Some(center + lead * distance * target.velocity),
                                speed: 1.,
                                range: 1.5,
                                ray: true,
                                dont: Some(target.id),
                                ..Default::default()
                            },
                            count,
                            true,
                        );
                        if self.random.unit() < 0.33 * self.dt {
                            actions.voices.push(Voice::Attack);
                        }
                    }
                }
            }
        }
    }
    /// Source injury is synchronous, before the same frame's state update.
    pub fn update(
        &mut self,
        p: &Profile,
        c: &Context,
        path: &mut DirectPath,
        pilot: &mut Pilot,
        world: &Terrain,
        mut hit: impl FnMut(BodyId, Vec3, Vec3) -> f32,
    ) -> Actions {
        let mut actions = self.begin_update(c, world);
        if let Some((id, point, direction)) = actions.hit {
            let health = hit(id, point, direction);
            self.complete_hit(id, health);
        }
        self.finish_update(p, c, path, pilot, &mut actions);
        actions
    }
}
