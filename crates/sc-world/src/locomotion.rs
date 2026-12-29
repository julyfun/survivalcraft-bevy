//! Character locomotion and rigid body movement.
//! Static terrain, stance, ledge guards and embedded-body recovery.
use crate::body_profile::BodyProfile;
use crate::fluids::Fluids;
use crate::terrain::Terrain;
use bevy::math::{IVec3, Quat, Vec3};
use serde::{Deserialize, Serialize};
pub const WIDTH: f32 = 0.5;
pub const HEIGHT: f32 = 1.77;
pub const EYE: f32 = 0.875 * HEIGHT;
const CROUCH_THRESHOLD: f32 = 0.8;

pub fn stance_height(standing: f32, crouch: f32) -> f32 {
    if crouch >= CROUCH_THRESHOLD {
        standing * 0.5
    } else {
        standing
    }
}

/// Finish folding the body when the short collision box takes effect.
pub fn crouch_weight(crouch: f32) -> f32 {
    let t = (crouch / CROUCH_THRESHOLD).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum BodyId {
    Player(u64),
    Creature(u64),
}
pub struct Neighbor {
    pub id: BodyId,
    pub min: Vec3,
    pub max: Vec3,
    pub mass: f32,
    pub velocity: Vec3,
}
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct Body {
    #[serde(default, skip_serializing_if = "ice_counter_zero")]
    pub ice_counter: i32,
    #[serde(skip)]
    pub motion: crate::locomotion_state::State,
    pub position: [f32; 3], // Feet, not camera position.
    pub velocity: [f32; 3],
    #[serde(default, skip_serializing_if = "vec3_zero")]
    pub total_impulse: [f32; 3],
    #[serde(default, skip_serializing_if = "f32_zero")]
    pub shaking: f32,
    #[serde(default, skip_serializing_if = "f32_zero")]
    pub stun_time: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standing: Option<u32>,
    #[serde(default, skip_serializing_if = "f32_zero")]
    pub crouch: f32,
    #[serde(default, skip_serializing_if = "f32_zero")]
    pub target_crouch: f32,
    #[serde(default, skip_serializing_if = "f32_zero")]
    pub crushed: f32,
    #[serde(default, skip_serializing_if = "is_default_profile")]
    pub profile: BodyProfile,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standing_body: Option<BodyId>,
    #[serde(default, skip_serializing_if = "vec3_zero")]
    pub standing_velocity: [f32; 3],
    #[serde(default, skip_serializing_if = "f32_zero")]
    pub immersion_depth: f32,
    #[serde(default, skip_serializing_if = "f32_zero")]
    pub immersion_factor: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub immersion_fluid: Option<u16>,
}
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "Serde skip_serializing_if requires a reference to the field"
)]
fn ice_counter_zero(value: &i32) -> bool {
    *value == 0
}
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "Serde skip_serializing_if requires a reference to the field"
)]
fn f32_zero(value: &f32) -> bool {
    *value == 0.
}
fn vec3_zero(value: &[f32; 3]) -> bool {
    *value == [0.; 3]
}
fn is_default_profile(profile: &BodyProfile) -> bool {
    *profile == BodyProfile::default()
}
pub struct Control {
    pub parent_target: Option<Vec3>,
    pub speed_factor: f32,
    pub axes: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub jump: bool,
    pub flying: bool,
    pub flight_upward_bias: bool,
    pub toggle_crouch: bool,
    pub walk_order: bool,
    pub fluid_phase: f64,
    pub water_rotation: [f32; 2],
    pub game_time: f64,
}
impl Default for Control {
    fn default() -> Self {
        Self {
            parent_target: None,
            speed_factor: 1.,
            axes: [0.; 3],
            yaw: 0.,
            pitch: 0.,
            jump: false,
            flying: false,
            flight_upward_bias: false,
            toggle_crouch: false,
            walk_order: true,
            fluid_phase: 0.,
            water_rotation: [0.; 2],
            game_time: 0.,
        }
    }
}
#[derive(Default)]
pub struct Outcome {
    pub water_angles: [f32; 2],
    pub water_rotation: bool,
    pub landing_speed: f32,
    pub crushed_sound: bool,
    pub contacts: Vec<BodyId>,
    pub cactus_impact: f32,
    pub spike_contact: bool,
    pub positions: Vec<[f32; 3]>,
}
#[derive(Clone, Copy)]
struct Box3 {
    min: Vec3,
    max: Vec3,
    value: u32,
    velocity: Vec3,
}
pub fn water_sway(mass: f32, time: f64) -> f32 {
    (f64::from(200. / mass) * time).sin() as f32
}

impl Body {
    pub fn embedded_in_ice(&self) -> bool {
        self.ice_counter >= 2
    }
    pub fn valid(&self) -> bool {
        Vec3::from_array(self.position).is_finite()
            && Vec3::from_array(self.total_impulse).is_finite()
            && self.shaking.is_finite()
            && self.shaking >= 0.
            && self.stun_time.is_finite()
            && self.stun_time >= 0.
            && Vec3::from_array(self.velocity).is_finite()
            && Vec3::from_array(self.standing_velocity).is_finite()
            && self.profile.valid()
            && self.crouch.is_finite()
            && (0. ..=1.).contains(&self.crouch)
            && self.target_crouch.is_finite()
            && (0. ..=1.).contains(&self.target_crouch)
            && self.crushed.is_finite()
            && self.crushed >= 0.
            && self.immersion_depth.is_finite()
            && self.immersion_depth >= 0.
            && self.immersion_factor.is_finite()
            && (0. ..=1.).contains(&self.immersion_factor)
            && self
                .immersion_fluid
                .is_none_or(|id| crate::fluids::max_level(id).is_some())
    }
    pub fn from_eye(eye: Vec3) -> Self {
        Self {
            position: (eye - Vec3::Y * EYE).to_array(),
            velocity: [0.; 3],
            standing: None,
            ..Default::default()
        }
    }
    pub fn eye_with_yaw(&self, yaw: f32) -> Vec3 {
        Vec3::from_array(self.position) + eye_offset(self.crouch, yaw)
    }
    pub fn height(&self) -> f32 {
        stance_height(self.profile.size[1], self.crouch)
    }
    fn size(&self) -> Vec3 {
        Vec3::new(self.profile.size[0], self.height(), self.profile.size[2])
    }
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let b = body_box(Vec3::from_array(self.position), Vec3::ZERO, self.size());
        (b.min, b.max)
    }
    pub fn neighbor(&self, id: BodyId) -> Neighbor {
        let (min, max) = self.bounds();
        Neighbor {
            id,
            min,
            max,
            mass: self.profile.mass,
            velocity: Vec3::from_array(self.velocity),
        }
    }
    fn recover(&mut self, world: &Terrain, pos: &mut Vec3, dt: f32, bodies: &[Box3]) -> bool {
        if let Some(p) =
            move_to_free_space(world, *pos, self.size(), self.profile.rise, 0.5, bodies)
        {
            *pos = p;
            self.crushed = 0.;
            return false;
        }
        let sound = self.crushed == 0.;
        let old = (self.target_crouch, self.crouch);
        if self.profile.can_crouch && old != (1., 1.) {
            self.target_crouch = 1.;
            self.crouch = 1.;
            if let Some(p) =
                move_to_free_space(world, *pos, self.size(), self.profile.rise, 0.5, bodies)
            {
                *pos = p;
                self.crushed = 0.;
                return sound;
            }
        }
        (self.target_crouch, self.crouch) = old;
        if let Some(p) = move_to_free_space(world, *pos, self.size(), self.profile.rise, 1., bodies)
        {
            *pos = p;
            self.crushed = 0.;
            return sound;
        }
        if self.profile.can_crouch && old != (1., 1.) {
            self.target_crouch = 1.;
            self.crouch = 1.;
            if let Some(p) =
                move_to_free_space(world, *pos, self.size(), self.profile.rise, 1., bodies)
            {
                *pos = p;
                self.crushed = 0.;
                return sound;
            }
        }
        self.crushed += dt;
        sound
    }
    pub fn step(&mut self, world: &Terrain, input: &Control, dt: f32) -> Outcome {
        self.drive(world, input, dt);
        self.integrate(world, input, dt, &mut [], &mut Fluids::default(), 0.)
    }
    pub(crate) fn toggle_crouch(&mut self) {
        if self.profile.can_crouch {
            self.target_crouch = if self.target_crouch == 0. && self.standing.is_some() {
                1.
            } else {
                0.
            };
        }
    }

    pub fn drive(&mut self, world: &Terrain, input: &Control, dt: f32) -> bool {
        self.motion.slip = None;
        self.motion.footfalls.clear();
        self.stun_time = (self.stun_time - dt).max(0.);
        if self.stun_time > 0. {
            self.motion.gravity = true;
            self.motion.ground_drag = true;
            self.motion.water_drag = true;
            return false;
        }
        let mut jumped = false;
        let mut velocity = Vec3::from_array(self.velocity);
        if !self.profile.can_crouch {
            self.crouch = 0.;
            self.target_crouch = 0.;
        }
        if input.toggle_crouch {
            self.toggle_crouch();
        }
        let flying = input.flying && self.target_crouch == 0.;
        let axes = Vec3::from_array(input.axes).clamp_length_max(1.);
        let local = Vec3::new(axes.x, 0., axes.z) * if self.crouch > 0. { 0.66 } else { 1. };
        let basis = Quat::from_rotation_y(input.yaw);
        if self.drive_ladder(world, input, local, dt, flying) {
            jumped = input.jump;
            velocity = Vec3::from_array(self.velocity);
        } else {
            self.motion.gravity = !flying;
            self.motion.ground_drag = !flying && (!input.walk_order || self.profile.walk <= 0.);
            self.motion.water_drag = true;
            if flying {
                let forward = basis * Quat::from_rotation_x(input.pitch) * Vec3::NEG_Z;
                let forward = if input.flight_upward_bias {
                    crate::explosions::normalized(forward + Vec3::Y * 0.1)
                } else {
                    forward
                };
                let target =
                    16. * (basis * Vec3::X * local.x + Vec3::Y * axes.y - forward * local.z);
                let rate = if local == Vec3::ZERO && input.axes[1] == 0. {
                    5.
                } else {
                    3.
                };
                velocity += (rate * dt).min(1.) * (target - velocity);
            } else {
                if input.walk_order && self.profile.walk > 0. {
                    let mut speed = self.profile.walk;
                    if self.immersion_factor > 0.2 {
                        speed *= 0.66;
                    }
                    if local.z > 0. {
                        speed *= 0.6;
                    }
                    speed *= input.speed_factor;
                    let target = basis * local * speed + Vec3::from_array(self.standing_velocity);
                    let factor = if let Some(v) = self.standing {
                        world.friction[(v & 1023) as usize].max(self.profile.min_friction)
                    } else {
                        self.profile.air_walk
                    };
                    if self.standing.is_some() && factor < 0.25 {
                        let length = f64::from(local.x * local.x + local.z * local.z).sqrt() as f32;
                        self.motion.slip = Some(speed * length);
                    }
                    let accel = (dt * 6. * self.profile.acceleration * factor).clamp(0., 1.);
                    velocity.x += accel * (target.x - velocity.x);
                    velocity.z += accel * (target.z - velocity.z);
                    velocity.y += 10.
                        * self.profile.acceleration
                        * ((-local.z * input.pitch.sin()) * input.speed_factor)
                        * self.immersion_factor
                        * dt;
                }
            }
            if input.jump && (self.standing.is_some() || self.immersion_factor > 0.5) {
                jumped = true;
                self.target_crouch = 0.;
                let speed = self.profile.jump * (0.25 * (input.speed_factor - 1.) + 1.);
                velocity.y = (velocity.y + speed).min(speed);
                self.record_footfall(2.);
            }
            if self.motion.collision[1].abs() > 3. {
                self.record_footfall(2.);
            }
        }
        // Velocity assignment caps speed before body physics applies gravity/drag.
        if velocity.length_squared() > 625. {
            velocity = 25. * velocity.normalize();
        }
        self.velocity = velocity.to_array();
        jumped
    }
    pub fn integrate(
        &mut self,
        world: &Terrain,
        input: &Control,
        dt: f32,
        neighbors: &mut [Neighbor],
        fluids: &mut Fluids,
        game_time: f64,
    ) -> Outcome {
        self.motion.collision = [0.; 3];
        let mut pos = Vec3::from_array(self.position);
        let mut velocity = Vec3::from_array(self.velocity);
        if self.shaking > 1. {
            let phase = |rate: f64| {
                f64::from(((rate * game_time) % 6.2831854820251465) as f32).sin() as f32
            };
            let shake = Vec3::new(
                self.shaking * phase(33.),
                0.3 * self.shaking * phase(25.299999237060547),
                self.shaking * phase(29.600000381469727),
            );
            velocity += shake * dt;
            if velocity.length_squared() > 625. {
                velocity = 25. * crate::explosions::normalized(velocity);
            }
            self.shaking *= (1. - 4.5 * dt).clamp(0., 1.);
        } else {
            self.shaking = 0.;
        }
        velocity += Vec3::from_array(std::mem::take(&mut self.total_impulse));
        // Body update applies the speed cap again when adding its impulse,
        // even when that impulse is zero. Earlier bodies may have changed our velocity.
        if velocity.length_squared() > 625. {
            velocity = 25. * velocity.normalize();
        }
        if input.parent_target.is_some()
            || velocity.length_squared() > 9.9999994E-11
            || self.target_crouch != self.crouch
            || self.crushed > 0.
        {
            self.motion.stopped = 0.;
        } else {
            self.motion.stopped += dt;
            // Original wall-clock periodic work uses shared server time here.
            if self.motion.stopped > 0.5 && !sc_core::periodic(game_time, dt, 0.25, 0.) {
                self.velocity = velocity.to_array();
                return Outcome::default();
            }
        }
        if self.target_crouch > self.crouch {
            self.crouch = (self.crouch + 2. * dt).min(self.target_crouch);
        }
        if self.target_crouch < self.crouch {
            self.crouch = (self.crouch - 2. * dt).max(self.target_crouch);
        }
        // Body update stops at an absent or not-yet-valid terrain chunk.
        // Server chunks are constructed valid; normal actor preparation loads
        // the surrounding area before driving any client-owned movement.
        let mut cell = pos.floor().as_ivec3();
        cell.y = cell.y.clamp(0, sc_core::WORLD_HEIGHT - 1);
        if world.loaded_value(cell).is_none() {
            self.velocity = [0.; 3];
            return Outcome::default();
        }
        if self.profile.can_embed_in_ice {
            let bounds = body_box(pos, Vec3::ZERO, self.size());
            let contact = terrain_boxes(world, bounds)
                .iter()
                .any(|other| other.value & 1023 == 62 && intersects(bounds, *other));
            self.ice_counter = if contact {
                self.ice_counter.wrapping_add(1)
            } else {
                0
            };
            if self.embedded_in_ice() {
                self.velocity = [0.; 3];
                return Outcome::default();
            }
        }
        let body_boxes: Vec<_> = neighbors
            .iter()
            .map(|n| Box3 {
                velocity: Vec3::ZERO,
                min: n.min,
                max: n.max,
                value: 0,
            })
            .collect();
        let crushed_sound = self.recover(world, &mut pos, dt, &body_boxes);
        let size = self.size();
        if self.motion.gravity {
            velocity.y -= 10. * dt;
            if self.immersion_factor > 0. {
                let phase = ((2. * game_time) % 6.2831854820251465) as f32;
                let displaced = self.immersion_factor * (1. + 0.03 * phase.sin());
                velocity.y += 10. * (1. / self.profile.density * displaced) * dt;
            }
        }
        let horizontal = 1. - (self.profile.air_drag[0] * dt).clamp(0., 1.);
        let vertical = 1. - (self.profile.air_drag[1] * dt).clamp(0., 1.);
        velocity.x *= horizontal;
        velocity.y *= vertical;
        velocity.z *= horizontal;
        let mut water_angles = [0.; 2];
        let mut water_rotation = false;
        if self.motion.water_drag
            && self.immersion_factor > 0.
            && let Some(fluid) = self.immersion_fluid
        {
            // Replace the original wall clock/object hash with simulation time/stable entity ID.
            let friction = world.friction[fluid as usize];
            let mult = if friction != 1.
                && sc_core::noise::noise1(((6. * game_time + input.fluid_phase) % 1000.) as f32) > 0.5
            {
                friction
            } else {
                1.
            };
            let flow_query = fluids.flow(
                world,
                Vec3::from_array(self.position).floor().as_ivec3(),
                game_time,
            );
            let flow = flow_query.unwrap_or_default();
            let f = (self.profile.water_drag[0] * mult * self.immersion_factor * dt).clamp(0., 1.);
            let fy = (self.profile.water_drag[1] * mult * dt).clamp(0., 1.);
            velocity.x += f * (flow.x - velocity.x);
            velocity.y += fy * (0. - velocity.y);
            velocity.z += f * (flow.y - velocity.z);
            if self.standing.is_none() && flow_query.is_some() {
                water_rotation = true;
                if input.water_rotation[0] > 0. {
                    let amount = (1.
                        - crate::navigation::sqrt(crate::navigation::dot(velocity, velocity)))
                    .clamp(0., 1.);
                    let direction = crate::navigation::normalize2(flow) * amount;
                    water_angles[0] =
                        input.water_rotation[0] * (-direction.x + 0.71 * direction.y) * dt;
                }
                if input.water_rotation[1] > 0. {
                    water_angles[1] = input.water_rotation[1]
                        * water_sway(self.profile.mass, game_time);
                }
            }
        }
        self.standing = None;
        self.standing_body = None;
        self.standing_velocity = [0.; 3];
        let mut outcome = Outcome {
            water_angles,
            water_rotation,
            crushed_sound,
            ..Default::default()
        };
        if pos.to_array() != self.position {
            outcome.positions.push(pos.to_array());
        }
        if let Some(target) = input.parent_target {
            velocity = (target - pos) / dt;
        }
        let before_collision = velocity;
        let speed = velocity.length();
        if speed > 0. && self.crushed == 0. {
            let max_dt = 0.45 * size.min_element() / speed;
            let mut remaining = dt;
            while remaining > 0. {
                let sub_dt = remaining.min(max_dt);
                let mut movement = velocity * sub_dt;
                let rising = if input.parent_target.is_none() && self.motion.smooth_rise {
                    handle_smooth_rise(
                        world,
                        pos,
                        &mut velocity,
                        &mut movement,
                        sub_dt,
                        size,
                        self.profile.rise,
                    )
                } else {
                    None
                };
                if let Some(value) = rising {
                    self.standing = Some(value);
                }
                let smooth = rising.is_some();
                // Original order is Y, X, Z. Axis collision snaps to the surface instead of discarding movement.
                for axis in [1, 0, 2] {
                    let amount = movement[axis];
                    let mut candidates = if self.crouch >= 1. && axis != 1 {
                        crouch_boxes(world, pos, size)
                    } else {
                        Vec::new()
                    };
                    pos[axis] += amount;
                    let inset = match axis {
                        0 => Vec3::new(0., 0.04, 0.04),
                        1 => Vec3::new(0.04, 0., 0.04),
                        _ => Vec3::new(0.04, 0.04, 0.),
                    };
                    let normal = body_box(pos, inset, size);
                    let mut raised = normal;
                    raised.min.y += self.profile.rise;
                    candidates.extend(terrain_boxes(world, normal));
                    let (push, value, surface_velocity) = push_back(
                        world,
                        normal,
                        if axis != 1 || smooth {
                            Some(raised)
                        } else {
                            None
                        },
                        axis,
                        &candidates,
                    );
                    let mut body_push = 0f32;
                    let mut hit = None;
                    for (i, &b) in body_boxes.iter().enumerate() {
                        let p = overlap(normal, b, axis);
                        if p.abs() > body_push.abs() {
                            body_push = p;
                            hit = Some(i);
                        }
                    }
                    if push.abs() > body_push.abs() {
                        match value & 1023 {
                            127 => outcome.cactus_impact += velocity[axis].abs(),
                            86 if value >> 14 & 1 == 0 => {
                                let face = match (axis, push > 0.) {
                                    (0, true) => 1,
                                    (0, false) => 3,
                                    (1, true) => 4,
                                    (1, false) => 5,
                                    (_, true) => 0,
                                    (_, false) => 2,
                                };
                                outcome.spike_contact |= crate::shapes::spike_face(value) == face;
                            }
                            _ => {}
                        }
                        if axis == 1 && amount < 0. {
                            self.standing = Some(value);
                            self.standing_velocity = surface_velocity.to_array();
                            outcome.landing_speed = outcome.landing_speed.max(-velocity.y);
                        }
                        pos[axis] += push;
                        velocity[axis] = surface_velocity[axis];
                    } else if let Some(i) = hit {
                        let other = &mut neighbors[i];
                        let before = velocity[axis];
                        let their = other.velocity[axis];
                        let inverse = 1. / (self.profile.mass + other.mass);
                        velocity[axis] = (0.5 * other.mass * (their - before)
                            + self.profile.mass * before
                            + other.mass * their)
                            * inverse;
                        other.velocity[axis] = (0.5 * self.profile.mass * (before - their)
                            + self.profile.mass * before
                            + other.mass * their)
                            * inverse;
                        pos[axis] += body_push;
                        if axis == 1 && amount < 0. {
                            self.standing = Some(0);
                            self.standing_body = Some(other.id);
                            self.standing_velocity = [other.velocity.x, 0., other.velocity.z];
                            outcome.landing_speed =
                                outcome.landing_speed.max((velocity.y - before).abs());
                        }
                        outcome.contacts.push(other.id);
                    }
                }
                outcome.positions.push(pos.to_array());
                remaining -= sub_dt;
            }
        }
        self.position = pos.to_array();
        self.motion.collision = (velocity - before_collision).to_array();
        if self.motion.ground_drag && self.standing.is_some() {
            velocity += (6. * dt) * (Vec3::from_array(self.standing_velocity) - velocity);
        }
        self.velocity = velocity.to_array();
        self.update_immersion(world);
        outcome
    }
    pub fn update_immersion(&mut self, world: &Terrain) {
        let p = Vec3::from_array(self.position);
        let cell = (p + Vec3::Y * 0.01).floor().as_ivec3();
        if let Some((surface, _)) = crate::fluids::surface(world, cell) {
            self.immersion_depth = (surface - p.y).max(0.);
            self.immersion_factor = (self.immersion_depth / self.height())
                .powf(0.7)
                .clamp(0., 1.);
            let id = world.get(cell);
            self.immersion_fluid = crate::fluids::max_level(id).map(|_| id);
        } else {
            self.immersion_depth = 0.;
            self.immersion_factor = 0.;
            self.immersion_fluid = None;
        }
    }
}
fn body_box(position: Vec3, inset: Vec3, size: Vec3) -> Box3 {
    Box3 {
        velocity: Vec3::ZERO,
        min: position - Vec3::new(size.x / 2., 0., size.z / 2.) + inset,
        max: position + Vec3::new(size.x / 2., size.y, size.z / 2.) - inset,
        value: 0,
    }
}
/// Fraction of a segment a cube can travel before contacting a solid shape.
pub fn sweep_fraction(world: &Terrain, start: Vec3, delta: Vec3, half: f32) -> f32 {
    let pad = Vec3::splat(half);
    let end = start + delta;
    collision_bounds(world, start.min(end) - pad, start.max(end) + pad)
        .filter_map(|(lo, hi)| crate::raycast::ray_box(start, delta, lo - pad, hi + pad))
        .fold(1., f32::min)
}

/// Candidate solid shapes in the queried cells, including moving blocks.
pub fn collision_bounds(world: &Terrain, min: Vec3, max: Vec3) -> impl Iterator<Item = (Vec3, Vec3)> {
    terrain_boxes(world, Box3 { min, max, velocity: Vec3::ZERO, value: 0 })
        .into_iter()
        .map(|b| (b.min, b.max))
}

fn terrain_boxes(world: &Terrain, b: Box3) -> Vec<Box3> {
    let lo = b.min.floor().as_ivec3();
    let hi = b.max.floor().as_ivec3();
    let mut result = Vec::new();
    for x in lo.x..=hi.x {
        for z in lo.z..=hi.z {
            for y in lo.y.max(0)..=hi.y.min(sc_core::WORLD_HEIGHT - 1) {
                let p = IVec3::new(x, y, z);
                let id = world.get(p);
                if id != 0 && world.collidable[id as usize] {
                    let value = world.value(p);
                    for b in crate::shapes::boxes(value) {
                        result.push(Box3 {
                            velocity: Vec3::ZERO,
                            min: p.as_vec3() + Vec3::new(b[0], b[1], b[2]),
                            max: p.as_vec3() + Vec3::new(b[3], b[4], b[5]),
                            value,
                        });
                    }
                }
            }
        }
    }
    result.extend(
        world
            .moving
            .in_box(b.min, b.max)
            .filter(|c| c.max.cmpge(b.min).all() && c.min.cmple(b.max).all())
            .map(|c| Box3 {
                min: c.min,
                max: c.max,
                value: c.value,
                velocity: c.velocity,
            }),
    );
    result
}
fn intersects(a: Box3, b: Box3) -> bool {
    a.max.cmpge(b.min).all() && a.min.cmple(b.max).all()
}
static RECOVERY_OFFSETS: sc_core::builtin::Json<Vec<[f32; 3]>> = sc_core::builtin::Json::new(
    "body recovery offsets",
    include_bytes!("../../../data/free-space-offsets24.json"),
);

pub fn validate_metadata() -> Result<(), &'static str> {
    RECOVERY_OFFSETS.validate()
}

fn move_to_free_space(
    world: &Terrain,
    position: Vec3,
    size: Vec3,
    rise: f32,
    fraction: f32,
    bodies: &[Box3],
) -> Option<Vec3> {
    let offsets = RECOVERY_OFFSETS.get().ok()?;
    let recovery_box = |p, epsilon| {
        let mut b = body_box(p, Vec3::ZERO, size);
        b.min += Vec3::new(epsilon, rise + epsilon, epsilon);
        b.max -= Vec3::splat(epsilon);
        b
    };
    for &offset in offsets {
        let candidate = position + Vec3::from_array(offset);
        if candidate.floor().as_ivec3() != position.floor().as_ivec3() {
            continue;
        }
        let b = recovery_box(candidate, 0.01);
        let mut boxes = terrain_boxes(world, b);
        boxes.extend_from_slice(bodies);
        if !boxes.iter().any(|&other| intersects(b, other)) {
            return Some(candidate);
        }
        let pushes: [f32; 3] =
            std::array::from_fn(|axis| push_back(world, b, None, axis, &boxes).0);
        let mut axes = [0, 1, 2];
        axes.sort_by(|&a, &b| (pushes[a] * pushes[a]).total_cmp(&(pushes[b] * pushes[b])));
        for axis in axes {
            let mut next = candidate;
            next[axis] += pushes[axis];
            if (next - position).abs().cmpgt(size * fraction).any() {
                continue;
            }
            let b = recovery_box(next, 0.02);
            if !terrain_boxes(world, b)
                .iter()
                .chain(bodies.iter())
                .any(|&other| intersects(b, other))
            {
                return Some(next);
            }
        }
    }
    None
}
fn crouch_boxes(world: &Terrain, position: Vec3, size: Vec3) -> Vec<Box3> {
    let cell = position.floor().as_ivec3();
    let collidable = |p| world.collidable[world.get(p) as usize];
    if collidable(cell - IVec3::Y) {
        return Vec::new();
    }
    let dx = if position.x < cell.x as f32 + 0.5 {
        -1
    } else {
        1
    };
    let dz = if position.z < cell.z as f32 + 0.5 {
        -1
    } else {
        1
    };
    let a = collidable(cell + IVec3::new(0, -1, dz));
    let b = collidable(cell + IVec3::new(dx, -1, 0));
    let c = collidable(cell + IVec3::new(dx, -1, dz));
    let barrier = |x: bool, z: bool| {
        let mut min = cell.as_vec3();
        let mut max = min + Vec3::ONE;
        if x {
            if dx < 0 {
                min.x += size.x - 0.08;
            } else {
                max.x -= size.x - 0.08;
            }
        }
        if z {
            if dz < 0 {
                min.z += size.z - 0.08;
            } else {
                max.z -= size.z - 0.08;
            }
        }
        Box3 {
            min,
            max,
            value: 0,
            velocity: Vec3::ZERO,
        }
    };
    let mut boxes = Vec::new();
    if (a && !b) || (!a && !b && c) {
        boxes.push(barrier(false, true));
    }
    if (!a && b) || (!a && !b && c) {
        boxes.push(barrier(true, false));
    }
    if a && b {
        boxes.push(barrier(true, true));
    }
    boxes
}
pub fn eye_sigmoid(progress: f32, steepness: f32) -> f32 {
    if progress <= 0. {
        0.
    } else if progress >= 1. {
        1.
    } else {
        let a = f64::from(steepness).exp() as f32;
        let b = f64::from(2. * steepness * progress).exp() as f32;
        a * (b - 1.) / ((a - 1.) * (b + a))
    }
}
pub fn eye_offset(crouch: f32, yaw: f32) -> Vec3 {
    let sigmoid = eye_sigmoid(crouch, 4.);
    let height = EYE + (0.45 * EYE - EYE) * sigmoid;
    Vec3::Y * height + (Quat::from_rotation_y(yaw) * Vec3::NEG_Z) * (-0.09 * sigmoid)
}
fn overlap(a: Box3, b: Box3, axis: usize) -> f32 {
    if a.max.x <= b.min.x
        || a.min.x >= b.max.x
        || a.max.y <= b.min.y
        || a.min.y >= b.max.y
        || a.max.z <= b.min.z
        || a.min.z >= b.max.z
    {
        return 0.;
    }
    // Keep Engine's operation order, including cancellation at large coordinates.
    let a_center = a.min[axis] + a.max[axis];
    let b_center = b.min[axis] + b.max[axis];
    let a_size = a.max[axis] - a.min[axis];
    let b_size = b.max[axis] - b.min[axis];
    let delta = b_center - a_center;
    let total = a_size + b_size;
    0.5 * if delta > 0. {
        delta - total
    } else {
        delta + total
    }
}
fn push_back(
    world: &Terrain,
    normal: Box3,
    raised: Option<Box3>,
    axis: usize,
    boxes: &[Box3],
) -> (f32, u32, Vec3) {
    let mut push = 0f32;
    let mut value = 0;
    let mut velocity = Vec3::ZERO;
    for &b in boxes {
        let shape = if world.no_smooth_rise[(b.value & 1023) as usize] {
            normal
        } else {
            raised.unwrap_or(normal)
        };
        let n = overlap(shape, b, axis);
        if n.abs() > push.abs() {
            push = n;
            value = b.value;
            velocity = b.velocity;
        }
    }
    (push, value, velocity)
}
fn handle_smooth_rise(
    world: &Terrain,
    pos: Vec3,
    velocity: &mut Vec3,
    movement: &mut Vec3,
    dt: f32,
    size: Vec3,
    rise: f32,
) -> Option<u32> {
    if rise <= 0. {
        return None;
    }
    let normal = body_box(pos, Vec3::new(0.04, 0., 0.04), size);
    let (n, value, _) = push_back(world, normal, None, 1, &terrain_boxes(world, normal));
    let n = n.max(0.);
    if !world.no_smooth_rise[(value & 1023) as usize] && n > 0.04 {
        movement.y = movement.y.max((4.5 * dt).min(n));
        velocity.y = velocity.y.max(0.);
        return Some(value);
    }
    None
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn high_blocks_collide_and_survive_region_roundtrip() {
    use crate::{
        region_store::{Index, Store, directory},
        terrain::key,
    };
    let save = std::env::temp_dir().join(format!("sc-height-{}", std::process::id()));
    let mut world = Terrain::new(1, true);
    world.storage_mut().bind(&save).unwrap();
    let cells = [8000, sc_core::WORLD_HEIGHT - 1].map(|y| IVec3::new(-1, y, 3));
    let k = key(cells[0]);
    assert_eq!(world.loaded_value(cells[0]), None);
    world.ensure(k);
    for y in [-1, sc_core::WORLD_HEIGHT] {
        let p = cells[0].with_y(y);
        world.edit(p, 3);
        assert_eq!(world.get(p), 0);
        assert!(world.storage().pending.is_empty());
    }
    for (i, p) in cells.into_iter().enumerate() {
        assert_eq!(world.loaded_value(p), Some(0));
        world.edit(p, 3 | ((i as u32 + 1) << 14));
    }
    let index = world.storage().stage().unwrap();
    world.chunks.clear();
    *world.storage_mut() = Store::open(&save, index).unwrap();
    world.ensure(k);
    assert_eq!(world.top_height(-1, 3), sc_core::WORLD_HEIGHT - 1);
    for (i, p) in cells.into_iter().enumerate().rev() {
        assert_eq!(world.value(p), 3 | ((i as u32 + 1) << 14));
        let center = p.as_vec3() + Vec3::splat(0.5);
        let bounds = body_box(center, Vec3::ZERO, Vec3::splat(0.25));
        assert_eq!(
            world
                .ray_hit(center + Vec3::X * 2., Vec3::NEG_X)
                .unwrap()
                .cell,
            p
        );
        assert_eq!(terrain_boxes(&world, bounds).len(), 1);
        world.edit(p, 0);
        assert!(terrain_boxes(&world, bounds).is_empty());
        assert_eq!(world.value(p), 0);
    }
    let index = world.storage().stage().unwrap();
    world.chunks.clear();
    *world.storage_mut() = Store::open(&save, index).unwrap();
    world.ensure(k);
    assert!(cells.iter().all(|&p| world.value(p) == 0));
    let store = world.storage();
    store.remove_unused(&store.index, &Index::default(), &Index::default());
    std::fs::remove_dir(directory(&save)).unwrap();
}
