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
    pub speed: f32,
    pub flying: bool,
    pub allow_flight: bool,
    pub phase: f64,
    pub game_time: f64,
    pub elapsed: f64,
}
#[derive(Clone)]
struct Step {
    frame: u64,
    input: Input,
}
pub struct Prediction {
    seed: Option<Seed>,
    body: Option<Body>,
    steps: VecDeque<Step>,
    frame: u64,
    previous: Vec3,
    current: Vec3,
    error: Vec3,
    accumulator: f32,
    received: Option<Instant>,
    clock: Option<Instant>,
    flying: bool,
    jump: bool,
    crouch: bool,
    flight: bool,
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
            flying: false,
            jump: false,
            crouch: false,
            flight: false,
        }
    }
}
fn simulate(
    body: &mut Body,
    flying: &mut bool,
    seed: &Seed,
    input: &Input,
    world: &Terrain,
    age: f64,
) {
    if input.toggle_flight && seed.allow_flight {
        *flying = !*flying;
        if *flying {
            body.target_crouch = 0.;
        }
    }
    let control = Control {
        axes: input.axes,
        yaw: input.yaw,
        pitch: input.pitch,
        jump: input.jump,
        toggle_crouch: input.toggle_crouch && !input.toggle_flight,
        flying: *flying,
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
    fn rendered(&self) -> Vec3 {
        self.previous
            .lerp(self.current, (self.accumulator / DT).clamp(0., 1.))
            + self.error
    }
    pub fn reconcile(&mut self, seed: Seed, world: &Terrain, now: Instant, reset: bool, yaw: f32) {
        if !seed.body.valid() || !seed.speed.is_finite() || seed.speed < 0. {
            return;
        }
        let old = self.rendered();
        let initialized = self.ready();
        if reset {
            self.steps.clear();
            self.accumulator = 0.;
            self.jump = false;
            self.crouch = false;
            self.flight = false;
        }
        while self.steps.front().is_some_and(|s| s.frame <= seed.frame) {
            self.steps.pop_front();
        }
        self.frame = self.frame.max(seed.frame);
        let mut body = seed.body.clone();
        body.motion = seed.motion.clone();
        let mut flying = seed.flying;
        // With no unconfirmed steps, preserve a render interval rather than
        // collapsing both interpolation endpoints onto the new snapshot.
        let mut previous = body.eye_with_yaw(yaw) - Vec3::from_array(body.velocity) * DT;
        if reset || !initialized {
            previous = body.eye_with_yaw(yaw);
        }
        for (index, step) in self.steps.iter().enumerate() {
            previous = body.eye_with_yaw(step.input.yaw);
            simulate(
                &mut body,
                &mut flying,
                &seed,
                &step.input,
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
        enabled: bool,
    ) -> Option<Vec3> {
        let dt = self
            .clock
            .replace(now)
            .map_or(0., |previous| {
                now.saturating_duration_since(previous).as_secs_f32()
            })
            .min(0.1);
        if !enabled {
            self.accumulator = 0.;
            self.jump = false;
            self.crouch = false;
            self.flight = false;
            return None;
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
        self.jump |= input.jump;
        self.crouch |= input.toggle_crouch;
        self.flight |= input.toggle_flight;
        self.accumulator += dt;
        while self.accumulator >= DT {
            self.accumulator -= DT;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn missing_seed_does_not_consume_input_edges_or_advance_a_partial_prediction() {
        let (world, seed) = scene();
        let now = Instant::now();
        let mut prediction = Prediction::default();
        prediction.reconcile(seed.clone(), &world, now, false, 0.);
        prediction.seed = None;
        let frame = prediction.frame;
        let input = Input {
            jump: true,
            toggle_crouch: true,
            active: true,
            ..Default::default()
        };
        assert!(
            prediction
                .advance(&world, &input, now + Duration::from_millis(40), true)
                .is_none()
        );
        assert_eq!(prediction.frame, frame);
        assert!(prediction.steps.is_empty());
        assert!(!prediction.jump && !prediction.crouch);
        prediction.reconcile(seed, &world, now + Duration::from_millis(40), false, 0.);
        assert!(
            prediction
                .advance(&world, &input, now + Duration::from_millis(80), true)
                .is_some()
        );
        assert!(prediction.frame > frame);
    }
    fn scene() -> (Terrain, Seed) {
        let mut world = Terrain::new(42, true);
        for x in -1..=1 {
            for z in -1..=1 {
                world.ensure(IVec2::new(x, z));
            }
        }
        let body = Body {
            position: [0.5, 65., 0.5],
            standing: Some(8),
            ..Default::default()
        };
        let seed = Seed {
            motion: body.motion.clone(),
            body,
            frame: 1,
            speed: 1.,
            flying: false,
            allow_flight: false,
            phase: 0.,
            game_time: 0.,
            elapsed: 0.,
        };
        (world, seed)
    }
    #[test]
    fn local_input_moves_without_waiting_for_delayed_server_then_freezes_on_outage() {
        let (world, seed) = scene();
        let start = Instant::now();
        let mut p = Prediction::default();
        p.reconcile(seed, &world, start, true, 0.);
        let input = Input {
            axes: [0., 0., 1.],
            active: true,
            ..Default::default()
        };
        let mut last = Vec3::ZERO;
        let mut moving_frames = 0;
        for frame in 1..=48 {
            let position = p
                .advance(
                    &world,
                    &input,
                    start + Duration::from_secs_f64(frame as f64 / 120.),
                    true,
                )
                .unwrap();
            moving_frames += usize::from(frame > 8 && position.z > last.z);
            last = position;
        }
        assert!(
            last.z > 0.8 && moving_frames > 30,
            "Local movement must run before a delayed snapshot: {last:?}"
        );
        let after_jitter = p
            .advance(&world, &input, start + Duration::from_secs(2), true)
            .unwrap();
        assert!(after_jitter.z > last.z);
        let frozen = p
            .advance(&world, &input, start + Duration::from_secs(3), true)
            .unwrap();
        assert_eq!(
            p.advance(&world, &input, start + Duration::from_secs(4), true),
            Some(frozen)
        );
    }
    #[test]
    fn reconciliation_replays_only_unconfirmed_inputs_and_does_not_change_authority() {
        let (world, mut seed) = scene();
        let original = seed.body.position;
        let start = Instant::now();
        let mut p = Prediction::default();
        p.reconcile(seed.clone(), &world, start, true, 0.);
        let input = Input {
            axes: [0., 0., 1.],
            active: true,
            ..Default::default()
        };
        p.advance(&world, &input, start + Duration::from_millis(100), true);
        seed.frame = p.steps.front().unwrap().frame;
        let mut flying = false;
        let seed_copy = seed.clone();
        simulate(
            &mut seed.body,
            &mut flying,
            &seed_copy,
            &input,
            &world,
            f64::from(DT),
        );
        seed.motion = seed.body.motion.clone();
        p.reconcile(
            seed.clone(),
            &world,
            start + Duration::from_millis(100),
            false,
            0.,
        );
        assert!(p.steps.iter().all(|s| s.frame > seed.frame));
        assert_eq!(original, [0.5, 65., 0.5]);
        assert!(p.body.as_ref().unwrap().position[2] > seed.body.position[2]);
        let mut jumped = seed.clone();
        jumped.body.position = [20., 65., 20.];
        p.reconcile(jumped, &world, start + Duration::from_millis(110), true, 0.);
        assert!(p.steps.is_empty());
        assert_eq!(p.error, Vec3::ZERO);
    }

    #[test]
    fn authoritative_core_with_133ms_round_trip_keeps_local_camera_moving() {
        for latency_frames in [0, 8, 12] {
            use crate::{
                authority::{Config, Core},
                catalog::Catalog,
                protocol::{Intent, ServerMessage},
            };
            let directory = tempfile::tempdir().unwrap();
            let mut core = Core::open(
                Config {
                    natural_spawning: false,
                    seed: 42,
                    flat: true,
                    survival: true,
                    save: directory.path().join("world.json"),
                    source: None,
                },
                Catalog::load(std::path::Path::new("assets")).unwrap(),
            )
            .unwrap();
            core.simulation
                .set_spawn_point([0.5, 65. + crate::locomotion::EYE, 0.5]);
            let (id, _) = core.join("Prediction delay test".into(), None).unwrap();
            core.command(
                id,
                1,
                core.tick(),
                Intent::Input(Input {
                    active: true,
                    prediction_frame: 1,
                    ..Default::default()
                }),
            )
            .unwrap();
            core.step();
            let ServerMessage::Snapshot {
                movement: Some(seed),
                ..
            } = core.snapshot(id)
            else {
                panic!("Missing owned movement state")
            };
            let start = Instant::now();
            let mut prediction = Prediction::default();
            prediction.reconcile(seed, core.simulation.terrain(), start, true, 0.);
            let mut outgoing = VecDeque::new();
            let mut incoming = VecDeque::new();
            let mut sequence = 1;
            let mut poses = Vec::new();
            for frame in 1..=240 {
                let now = start + Duration::from_secs_f64(frame as f64 / 120.);
                while incoming.front().is_some_and(|(due, _)| *due <= frame) {
                    let (_, seed) = incoming.pop_front().unwrap();
                    prediction.reconcile(seed, core.simulation.terrain(), now, false, 0.);
                }
                let input = Input {
                    active: true,
                    axes: [0., 0., 1.],
                    prediction_frame: prediction.frame(),
                    ..Default::default()
                };
                poses.push(
                    prediction
                        .advance(core.simulation.terrain(), &input, now, true)
                        .unwrap(),
                );
                if frame % 4 == 0 {
                    outgoing.push_back((
                        frame + latency_frames,
                        Input {
                            prediction_frame: prediction.frame(),
                            ..input
                        },
                    ));
                    while outgoing.front().is_some_and(|(due, _)| *due <= frame) {
                        let (_, input) = outgoing.pop_front().unwrap();
                        sequence += 1;
                        core.command(id, sequence, core.tick(), Intent::Input(input))
                            .unwrap();
                    }
                    core.step();
                    let ServerMessage::Snapshot {
                        movement: Some(seed),
                        ..
                    } = core.snapshot(id)
                    else {
                        panic!("Missing movement state")
                    };
                    incoming.push_back((frame + latency_frames, seed));
                }
            }
            assert!(
                poses[7].z > poses[0].z,
                "Must move before first delayed input reaches authority"
            );
            assert!(poses.last().unwrap().z > 3.);
            let changing = poses
                .windows(2)
                .filter(|p| p[0].distance_squared(p[1]) > 1e-8)
                .count();
            assert!(
                changing > 225,
                "120 Hz local presentation must not fall back to network snapshot cadence: {changing}"
            );
            assert!(
                poses.windows(2).all(|p| p[0].distance(p[1]) < 0.15),
                "Reconciliation must not produce visible jumps on flat ground"
            );
            let stored = serde_json::to_value(core.player(id).unwrap()).unwrap();
            assert!(
                stored.get("input").is_none(),
                "Prediction frame IDs must not leak into saved gameplay state"
            );
            let before = Vec3::from_array(core.player(id).unwrap().view.position);
            core.command(
                id,
                sequence + 1,
                core.tick(),
                Intent::Input(Input {
                    active: true,
                    axes: [0., 0., 1.],
                    prediction_frame: u64::MAX,
                    ..Default::default()
                }),
            )
            .unwrap();
            core.step();
            assert!(
                before.distance(Vec3::from_array(core.player(id).unwrap().view.position)) < 0.5,
                "A client frame counter must never advance authority time or grant movement"
            );
            println!(
                "RTT {} ms: {changing}/239 render intervals moved; authority frame-counter limit passed",
                latency_frames * 1000 / 60
            );
        }
    }
}
