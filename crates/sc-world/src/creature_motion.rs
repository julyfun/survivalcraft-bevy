//! Non-player Locomotion.Update / NormalMovement, retaining real Body integration.
use crate::{
    locomotion::Body,
    navigation::{self, Orders, Profile},
    terrain::Terrain,
};
use bevy::math::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Rotation(pub [f32; 4]);
impl Default for Rotation {
    fn default() -> Self {
        Self([0., 0., 0., 1.])
    }
}
impl Rotation {
    fn axis(axis: Vec3, angle: f32) -> Self {
        let sin = f64::from(angle * 0.5).sin() as f32;
        let cos = f64::from(angle * 0.5).cos() as f32;
        Self([axis.x * sin, axis.y * sin, axis.z * sin, cos])
    }
    pub fn yaw(value: f32) -> Self {
        let mut q = Self::axis(Vec3::Y, value);
        let [x, y, z, w] = q.0;
        let inverse = 1. / navigation::sqrt(x * x + y * y + z * z + w * w);
        for v in &mut q.0 {
            *v *= inverse;
        }
        q
    }
    pub fn angle(&self) -> f32 {
        let [x, y, z, w] = self.0;
        f64::from(2. * y * w - 2. * x * z).atan2(f64::from(1. - 2. * y * y - 2. * z * z)) as f32
    }
    pub fn axes(&self) -> [Vec3; 3] {
        let [x, y, z, w] = self.0;
        let (xx, yy, zz) = (x * x, y * y, z * z);
        let (xy, xz, yz) = (x * y, x * z, y * z);
        let (wx, wy, wz) = (w * x, w * y, w * z);
        [
            Vec3::new(1. - 2. * (yy + zz), 2. * (xy + wz), 2. * (xz - wy)),
            Vec3::new(2. * (xy - wz), 1. - 2. * (xx + zz), 2. * (yz + wx)),
            Vec3::new(2. * (xz + wy), 2. * (yz - wx), 1. - 2. * (xx + yy)),
        ]
    }
    fn multiplied(self, other: Self) -> Self {
        let [x, y, z, w] = self.0;
        let [a, b, c, d] = other.0;
        let cross_x = y * c - z * b;
        let cross_y = z * a - x * c;
        let cross_z = x * b - y * a;
        let dot = x * a + y * b + z * c;
        let mut result = [
            x * d + a * w + cross_x,
            y * d + b * w + cross_y,
            z * d + c * w + cross_z,
            w * d - dot,
        ];
        let inverse = 1.
            / navigation::sqrt(
                result[0] * result[0]
                    + result[1] * result[1]
                    + result[2] * result[2]
                    + result[3] * result[3],
            );
        for v in &mut result {
            *v *= inverse;
        }
        Self(result)
    }
    pub fn water(self, angles: [f32; 2], enabled: [bool; 2]) -> Self {
        let mut result = self;
        if enabled[0] {
            result = result.multiplied(Self::axis(Vec3::Y, angles[0]));
        }
        if enabled[1] {
            result = result.multiplied(Self::axis(Vec3::X, angles[1]));
        }
        result
    }
    pub fn right(&self) -> Vec3 {
        self.axes()[0]
    }
    pub fn forward(&self) -> Vec3 {
        -self.axes()[2]
    }
    fn transform(&self, v: Vec3) -> Vec3 {
        let a = self.axes();
        Vec3::new(
            v.x * a[0].x + v.y * a[1].x + v.z * a[2].x,
            v.x * a[0].y + v.y * a[1].y + v.z * a[2].y,
            v.x * a[0].z + v.y * a[1].z + v.z * a[2].z,
        )
    }
}
#[derive(Clone, Debug, Default)]
pub struct Motion {
    pub rotation: Rotation,
    pub look: Vec2,
    pub look_order: Vec2,
    pub last_walk: Option<Vec2>,
    pub last_swim: Option<Vec3>,
    pub last_fly: Option<Vec3>,
    pub last_turn: Vec2,
    pub last_jump: f32,
    pub burst: f32,
    pub speeds: [f32; 3],
    pub climbing: Option<bevy::math::IVec2>,
}
pub struct Drive<'a> {
    pub profile: &'a Profile,
    pub orders: &'a Orders,
    pub dt: f32,
    pub health: f32,
    pub embedded: bool,
}
impl Motion {
    pub fn update(&mut self, body: &mut Body, world: &Terrain, c: &Drive) {
        self.update_with_speed(self.speeds[0], body, world, c);
    }

    pub fn update_with_speed(
        &mut self,
        walk_speed: f32,
        body: &mut Body,
        world: &Terrain,
        c: &Drive,
    ) {
        body.motion.slip = None;
        body.motion.footfalls.clear();
        body.stun_time = (body.stun_time - c.dt).max(0.);
        let orders = Orders::default().combine(c.orders);
        let p = c.profile;
        self.climbing = None;
        if c.health > 0. && body.stun_time <= 0. {
            self.burst = (0.1 * self.burst + c.dt).clamp(0., 1.);
            self.look += p.look_speed * self.look_order * c.dt;
            self.look.x = self.look.x.clamp(
                -crate::quadruped::radians(140.),
                crate::quadruped::radians(140.),
            );
            self.look.y = self.look.y.clamp(
                -crate::quadruped::radians(82.),
                crate::quadruped::radians(82.),
            );
            if !c.embedded {
                self.rotation =
                    Rotation::yaw(self.rotation.angle() + (-p.turn_speed) * orders.turn.x * c.dt);
                body.motion.gravity = true;
                body.motion.ground_drag = true;
                body.motion.water_drag = true;
                let mut velocity = Vec3::from_array(body.velocity);
                let right = self.rotation.right();
                let forward = Rotation::axis(right, self.look.y).transform(self.rotation.forward());
                if walk_speed > 0.
                    && let Some(mut walk) = orders.walk
                {
                    if p.walk_speed_when_turning > 0. && orders.turn.x.abs() > 0.02 {
                        walk.y = walk.y.max(
                            p.walk_speed_when_turning * (2. * orders.turn.x.abs()).clamp(0., 1.),
                        );
                    }
                    let mut speed = walk_speed;
                    if body.immersion_factor > 0.2 {
                        speed *= 0.66;
                    }
                    if walk.y < 0. {
                        speed *= 0.6;
                    }
                    let target = speed
                        * (walk.x * navigation::normalize(Vec3::new(right.x, 0., right.z))
                            + walk.y * navigation::normalize(Vec3::new(forward.x, 0., forward.z)))
                        + Vec3::from_array(body.standing_velocity);
                    let friction = body.standing.map_or(p.in_air_walk_factor, |v| {
                        world.friction[(v & 1023) as usize].max(body.profile.min_friction)
                    });
                    let acceleration =
                        (c.dt * 6. * body.profile.acceleration * friction).clamp(0., 1.);
                    if body.standing.is_some() && friction < 0.25 {
                        body.motion.slip =
                            Some(speed * navigation::sqrt(walk.x * walk.x + walk.y * walk.y));
                    }
                    velocity.x += acceleration * (target.x - velocity.x);
                    velocity.z += acceleration * (target.z - velocity.z);
                    let pitched = walk.x * right + walk.y * forward;
                    velocity.y +=
                        10. * body.profile.acceleration * pitched.y * body.immersion_factor * c.dt;
                    body.motion.ground_drag = false;
                }
                if p.climb
                    && walk_speed > 0.
                    && let Some(climb) = orders.climb
                    && let Some(trunk) =
                        navigation::attached_trunk(world, Vec3::from_array(body.position))
                {
                    self.climbing = Some(trunk);
                    body.motion.gravity = false;
                    body.motion.ground_drag = false;
                    velocity.y = climb * 0.75 * walk_speed;
                    if orders.walk.is_none() {
                        let pos = Vec3::from_array(body.position);
                        let tc = Vec2::new(trunk.x as f32 + 0.5, trunk.y as f32 + 0.5);
                        let diff = Vec2::new(pos.x, pos.z) - tc;
                        let normal = if diff.x.abs() >= diff.y.abs() {
                            Vec2::new(diff.x.signum(), 0.)
                        } else {
                            Vec2::new(0., diff.y.signum())
                        };
                        let anchor = tc + normal * (0.5 + 0.5 * body.profile.size[0] + 0.02);
                        velocity.x = ((anchor.x - pos.x) * 4.).clamp(-walk_speed, walk_speed);
                        velocity.z = ((anchor.y - pos.z) * 4.).clamp(-walk_speed, walk_speed);
                    }
                }
                if self.speeds[1] > 0.
                    && let Some(fly) = orders.fly
                {
                    let target = self.speeds[1] * fly;
                    velocity +=
                        (2. * body.profile.acceleration * c.dt).clamp(0., 1.) * (target - velocity);
                    body.motion.gravity = false;
                }
                if self.speeds[2] > 0.
                    && body.immersion_factor > 0.5
                    && let Some(swim) = orders.swim
                {
                    let mut target = self.speeds[2] * swim;
                    let mut rate = 2.;
                    if navigation::dot(swim, swim) >= 0.99 {
                        target *= 1. + self.burst;
                        rate *= 1. + 3. * self.burst;
                        self.burst -= c.dt;
                    }
                    velocity += (rate * body.profile.acceleration * c.dt).clamp(0., 1.)
                        * (target - velocity);
                    body.motion.gravity = swim.y.abs() <= 0.07;
                    body.motion.water_drag = false;
                    body.motion.ground_drag = false;
                }
                if orders.jump > 0. && (body.standing.is_some() || body.immersion_factor > 0.5) {
                    body.target_crouch = 0.;
                    velocity.y = (velocity.y + orders.jump.clamp(0., 1.) * body.profile.jump)
                        .min(body.profile.jump);
                    body.record_footfall(2.);
                }
                if body.motion.collision[1].abs() > 3. {
                    body.record_footfall(2.);
                }
                if navigation::dot(velocity, velocity) > 625. {
                    velocity = 25. * navigation::normalize(velocity);
                }
                body.velocity = velocity.to_array();
            }
        } else {
            body.motion.gravity = true;
            body.motion.ground_drag = true;
            body.motion.water_drag = true;
        }
        self.last_walk = orders.walk;
        self.last_swim = orders.swim;
        self.last_fly = orders.fly;
        self.last_turn = orders.turn;
        self.last_jump = orders.jump;
        self.look_order = Vec2::new(
            if p.look_auto_level_x {
                -10. * self.look.x / p.look_speed
            } else {
                0.
            },
            if p.look_auto_level_y {
                -10. * self.look.y / p.look_speed
            } else {
                0.
            },
        );
    }
}
