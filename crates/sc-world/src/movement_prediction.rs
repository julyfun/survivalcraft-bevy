//! Owned-player presentation prediction. Only immutable replicated terrain and
//! cloned authoritative physics are used; this never edits Core, saves or items.
use crate::{
    locomotion::{Body, Control},
    protocol::{DT, Input},
    terrain::Terrain,
};
use bevy::{
    math::{IVec2, Vec3},
    platform::time::Instant,
};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

const PREDICTION_GRACE: f32 = 2.5;
const PREDICTION_STEPS: usize = 90;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Seed {
    pub body: Body,
    pub motion: crate::locomotion_state::State,
    pub frame: u64,
    pub input_frame: u64,
    pub speed: f32,
    pub flying: bool,
    pub allow_flight: bool,
    pub phase: f64,
    pub game_time: f64,
    pub elapsed: f64,
}
impl Seed {
    pub fn from_frame(
        frame: crate::protocol::MovementFrame,
        flying: bool,
        id: crate::protocol::PlayerId,
        game_time: f64,
        elapsed: f64,
    ) -> Self {
        Self {
            body: frame.body,
            motion: frame.motion,
            frame: frame.frame,
            input_frame: frame.input_frame,
            speed: frame.speed,
            flying,
            allow_flight: frame.allow_flight,
            phase: (id % 1000) as f64,
            game_time,
            elapsed,
        }
    }
}
#[derive(Clone)]
pub struct Step {
    pub frame: u64,
    pub input: Input,
}
pub struct Prediction {
    pub seed: Option<Seed>,
    pub body: Option<Body>,
    pub steps: VecDeque<Step>,
    pub frame: u64,
    pub previous: Vec3,
    pub current: Vec3,
    pub error: Vec3,
    pub accumulator: f32,
    pub received: Option<Instant>,
    pub clock: Option<Instant>,
    pub suspended: bool,
    pub flying: bool,
    pub jump: bool,
    pub crouch: bool,
    pub flight: bool,
    last_steps: u32,
    driving: bool,
}
impl Default for Prediction {
    fn default() -> Self {
        Self {
            seed: None,
            body: None,
            steps: VecDeque::new(),
            frame: 1,
            previous: Vec3::ZERO,
            current: Vec3::ZERO,
            error: Vec3::ZERO,
            accumulator: 0.,
            received: None,
            clock: None,
            suspended: false,
            flying: false,
            jump: false,
            crouch: false,
            flight: false,
            last_steps: 0,
            driving: false,
        }
    }
}
pub fn simulate(
    body: &mut Body,
    flying: &mut bool,
    seed: &Seed,
    input: &Input,
    world: &Terrain,
    age: f64,
) {
    let toggle_flight = input.toggle_flight && seed.allow_flight;
    if toggle_flight {
        *flying = !*flying;
    }
    let takeoff = toggle_flight && *flying;
    if takeoff {
        body.target_crouch = 0.;
    }
    let control = Control {
        axes: input.axes,
        yaw: input.yaw,
        pitch: input.pitch,
        jump: takeoff || input.jump,
        toggle_crouch: input.toggle_crouch && !input.toggle_flight,
        flying: *flying,
        flight_upward_bias: input.view_directed_flight,
        speed_factor: seed.speed,
        fluid_phase: seed.phase,
        game_time: seed.game_time + age,
        ..Default::default()
    };
    body.drive(world, &control, DT);
    body.integrate(
        world,
        &control,
        DT,
        &mut [],
        &mut crate::fluids::Fluids::default(),
        seed.elapsed + age,
    );
    if body.target_crouch > 0. {
        *flying = false;
    }
    // Predicted contacts/footfalls are presentation data, never gameplay events.
    body.motion.footfalls.clear();
}
impl Prediction {
    pub fn confirmed_stance(&self) -> (bool, bool) {
        self.seed.as_ref().map_or((false, false), |seed| {
            (seed.flying, seed.body.target_crouch > 0.)
        })
    }

    pub fn walk_motion(&self, dt: f32) -> Option<crate::footsteps::Motion> {
        let body = self.body.as_ref()?;
        let fresh = self
            .received
            .is_some_and(|at| at.elapsed().as_secs_f32() <= 0.5);
        Some(crate::footsteps::Motion {
            velocity: if fresh {
                Vec3::from_array(body.velocity)
            } else {
                Vec3::ZERO
            },
            standing_velocity: if fresh {
                Vec3::from_array(body.standing_velocity)
            } else {
                Vec3::ZERO
            },
            ladder: body.motion.ladder.is_some(),
            flying: self.flying,
            slip: if fresh { body.motion.slip } else { None },
            speed: 0.48,
            dt,
        })
    }
    pub fn ready(&self) -> bool {
        self.body.is_some()
    }
    pub fn frame(&self) -> u64 {
        self.frame
    }
    pub fn last_steps(&self) -> u32 {
        self.last_steps
    }
    pub fn driving(&self) -> bool {
        self.driving
    }
    fn rendered(&self) -> Vec3 {
        self.previous
            .lerp(self.current, (self.accumulator / DT).clamp(0., 1.))
            + self.error
    }
    pub fn reconcile(&mut self, seed: Seed, world: &Terrain, now: Instant, reset: bool, yaw: f32) {
        if !seed.body.valid() || !seed.speed.is_finite() || seed.speed < 0. {
            return;
        }
        let reset = reset || self.suspended;
        let old = self.rendered();
        let initialized = self.ready();
        if reset {
            self.steps.clear();
            self.accumulator = 0.;
            self.jump = false;
            self.crouch = false;
            self.flight = false;
        }
        let mut carried_jump = false;
        let mut carried_flight = false;
        let mut carried_crouch = false;
        while self.steps.front().is_some_and(|s| s.frame <= seed.frame)
            && let Some(popped) = self.steps.pop_front()
        {
            if popped.frame > seed.input_frame {
                carried_jump |= popped.input.jump;
                carried_flight ^= popped.input.toggle_flight;
                carried_crouch ^= popped.input.toggle_crouch;
            }
        }
        // A hold tick must not keep postponing the next unsent input.
        if !reset
            && self.steps.is_empty()
            && seed.frame > self.frame
            && seed.input_frame >= self.frame
            && let Some(clock) = &mut self.clock
        {
            self.accumulator = 0.;
            // The snapshot covers the stall. Keep one tick for the current input.
            let tick = std::time::Duration::from_secs_f32(DT);
            if now.saturating_duration_since(*clock) > tick {
                *clock = now - tick;
            }
        }
        self.frame = self.frame.max(seed.frame).max(seed.input_frame);
        let mut body = seed.body.clone();
        body.motion = seed.motion.clone();
        let mut flying = seed.flying;
        // With no unconfirmed steps, preserve a render interval rather than
        // collapsing both interpolation endpoints onto the new snapshot.
        let mut previous = body.eye_with_yaw(yaw) - Vec3::from_array(body.velocity) * DT;
        if reset || !initialized {
            previous = body.eye_with_yaw(yaw);
        }
        if self.steps.is_empty() {
            if carried_flight && seed.allow_flight {
                flying = !flying;
            }
            if carried_crouch && body.profile.can_crouch {
                body.target_crouch = if body.target_crouch == 0. { 1. } else { 0. };
                if body.target_crouch > 0. {
                    flying = false;
                }
            }
        }
        for (index, step) in self.steps.iter().enumerate() {
            previous = body.eye_with_yaw(step.input.yaw);
            let mut replay = step.input.clone();
            if step.frame <= seed.input_frame {
                // One-shot edges from this input were already applied to the authoritative body.
                replay.jump = false;
                replay.toggle_flight = false;
                replay.toggle_crouch = false;
            }
            if index == 0 {
                replay.jump |= carried_jump;
                replay.toggle_flight ^= carried_flight;
                replay.toggle_crouch ^= carried_crouch;
            }
            simulate(
                &mut body,
                &mut flying,
                &seed,
                &replay,
                world,
                (index + 1) as f64 * f64::from(DT),
            );
        }
        self.current = body.eye_with_yaw(yaw);
        self.previous = previous;
        self.body = Some(body);
        self.flying = flying;
        self.seed = Some(seed);
        self.received = Some(now);
        if self.clock.is_none() {
            self.clock = Some(now);
        }
        let correction = old - self.rendered() + self.error;
        self.error = if initialized && !reset && correction.length_squared() < 4. {
            correction
        } else {
            Vec3::ZERO
        };
    }
    pub fn advance(
        &mut self,
        world: &Terrain,
        input: &Input,
        now: Instant,
        displayed_eye: Option<Vec3>,
    ) -> Option<Vec3> {
        self.last_steps = 0;
        self.driving = false;
        let dt = self
            .clock
            .replace(now)
            .map_or(0., |previous| {
                now.saturating_duration_since(previous).as_secs_f32()
            })
            .min(0.1);
        let Some(displayed_eye) = displayed_eye else {
            self.suspended = true;
            self.steps.clear();
            self.error = Vec3::ZERO;
            self.accumulator = 0.;
            self.jump = false;
            self.crouch = false;
            self.flight = false;
            return None;
        };
        if std::mem::take(&mut self.suspended)
            && let Some(received) = self.received
            && let Some(seed) = self.seed.take()
        {
            // The authority drove the camera while controls were suspended.
            // Resume from the last displayed pose without replaying old inputs.
            self.reconcile(seed, world, received, true, input.yaw);
            let correction = displayed_eye - self.current;
            if correction.length_squared() < 4. {
                self.error = correction;
            }
        }
        let body = self.body.as_ref()?;
        // Do not invent motion indefinitely after a lost connection, or move
        // through terrain which has not arrived from the authority.
        if self
            .received
            .is_none_or(|t| now.saturating_duration_since(t).as_secs_f32() > PREDICTION_GRACE)
        {
            return Some(self.rendered());
        }
        let center = crate::terrain::key(Vec3::from_array(body.position).floor().as_ivec3());
        if (-1..=1)
            .any(|x| (-1..=1).any(|z| !world.chunks.contains_key(&(center + IVec2::new(x, z)))))
        {
            return Some(self.rendered());
        }
        let (Some(body), Some(seed)) = (&mut self.body, &self.seed) else {
            return None;
        };
        self.driving = true;
        self.jump |= input.jump;
        self.crouch |= input.toggle_crouch;
        self.flight |= input.toggle_flight;
        self.accumulator += dt;
        while self.accumulator >= DT {
            self.accumulator -= DT;
            self.last_steps = self.last_steps.saturating_add(1);
            let mut command = input.clone();
            command.jump = self.jump;
            command.toggle_crouch = self.crouch;
            command.toggle_flight = self.flight;
            self.jump = false;
            self.crouch = false;
            self.flight = false;
            self.frame = self.frame.saturating_add(1);
            self.previous = self.current;
            simulate(
                body,
                &mut self.flying,
                seed,
                &command,
                world,
                f64::from(self.frame.saturating_sub(seed.frame) as f32 * DT),
            );
            self.current = body.eye_with_yaw(input.yaw);
            self.steps.push_back(Step {
                frame: self.frame,
                input: command,
            });
            if self.steps.len() > PREDICTION_STEPS {
                self.steps.pop_front();
            }
        }
        self.error *= (-dt / 0.08).exp();
        Some(self.rendered())
    }
}
