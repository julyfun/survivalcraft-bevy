//! Authority adapters for original sleep rules. Clients submit only logical
//! requests; terrain, clocks, fatigue, wake thresholds and spawn points stay here.
use crate::{
    authority::{Actor, Core},
    locomotion::{BodyId, EYE},
    protocol::{DT, ServerMessage},
    sleep::{self, Effect, Fatigue, Notice, State},
};
use bevy::math::Vec3;
use std::sync::OnceLock;
// A server scheduling choice, not a claim that the original renderer is capped.
const SLEEP_REFERENCE_HZ: f64 = 60.;
fn position(actor: &Actor) -> [f32; 3] {
    actor.body.as_ref().map_or_else(
        || (Vec3::from_array(actor.view.position) - Vec3::Y * EYE).to_array(),
        |body| body.position,
    )
}
fn ensure(actor: &mut Actor) {
    actor.sleep.get_or_insert_with(State::default);
    actor.fatigue.get_or_insert_with(|| Fatigue::new(1.));
}
pub fn suitability(value: u32) -> f32 {
    static DATA: OnceLock<Vec<f32>> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("data/sleep-suitability24.json")).unwrap()
    })[(value & 1023) as usize]
}
impl Core {
    pub(crate) fn request_sleep(&mut self, id: u64) -> Result<(), String> {
        let actor = &self.players[&id];
        if actor.sleep_blocked() {
            return Err("Player is already sleeping".into());
        }
        let feet = Vec3::from_array(position(actor));
        let result = sleep::can_sleep(
            actor
                .body
                .as_ref()
                .and_then(|b| b.standing)
                .map(suitability),
            actor.body.as_ref().map_or(0., |b| b.immersion_depth),
            actor.fatigue.as_ref().map_or(1., |f| f.rest),
            actor.vitals.wetness,
            |x, z| {
                let start = feet + Vec3::new(x as f32, 1., z as f32);
                crate::raycast::segment_matching(
                    &self.world,
                    start,
                    Vec3::new(start.x, 255., start.z),
                    |v| v & 1023 != 0,
                )
                .is_some()
            },
        );
        if let Err(reason) = result {
            self.events.push((
                id,
                ServerMessage::SleepNotice {
                    reason,
                    blinking: false,
                    notify: false,
                },
            ));
            return Ok(());
        }
        let actor = self.players.get_mut(&id).unwrap();
        ensure(actor);
        actor
            .sleep
            .as_mut()
            .unwrap()
            .sleep(self.elapsed, true, &mut actor.sleep_statistics);
        actor.open_bench = None;
        actor.crossbow_drag = None;
        actor.inspecting_stats = false;
        actor.view.mining = None;
        actor.view.sleep = actor.sleep_view(self.elapsed);
        self.save_requested = true;
        Ok(())
    }
    pub(crate) fn request_wake(&mut self, id: u64) -> Result<(), String> {
        let actor = self.players.get_mut(&id).unwrap();
        let feet = position(actor);
        let state = actor.sleep.as_mut().ok_or("Player is not sleeping")?;
        if !state.manual || !state.start.is_some_and(|t| (self.elapsed - t) as f32 > 10.) {
            return Err("Early wake is not available".into());
        }
        let mut spawn = actor.personal_spawn.unwrap_or([0.; 3]);
        state.wake(feet, &mut spawn);
        state.pending.push(sleep::Pending {
            at: self.calendar.game_time + 2.,
            reason: Notice::EarlyWake,
        });
        actor.personal_spawn = Some(spawn);
        actor.view.sleep = actor.sleep_view(self.elapsed);
        self.save_requested = true;
        Ok(())
    }
    pub(crate) fn sleep_attacked(&mut self, target: BodyId) {
        let BodyId::Player(id) = target else { return };
        let actor = self.players.get_mut(&id).unwrap();
        let feet = position(actor);
        ensure(actor);
        let fatigue = actor.fatigue.as_mut().unwrap();
        fatigue.last_attack = Some(self.calendar.game_time);
        let state = actor.sleep.as_mut().unwrap();
        let was_sleeping = state.sleeping();
        let mut spawn = actor.personal_spawn.unwrap_or([0.; 3]);
        state.attacked(fatigue.rest, feet, &mut spawn);
        if was_sleeping && !state.sleeping() {
            actor.personal_spawn = Some(spawn);
            self.save_requested = true;
        }
        actor.view.sleep = actor.sleep_view(self.elapsed);
    }
    fn sleep_effects(&mut self, id: u64, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Notice { reason, notify } => self.events.push((
                    id,
                    ServerMessage::SleepNotice {
                        reason,
                        notify,
                        blinking: true,
                    },
                )),
                Effect::Moan => {
                    let actor = self.players.get_mut(&id).unwrap();
                    let feet = position(actor);
                    let (last, random) = actor
                        .vital_sounds
                        .get_or_insert_with(|| (-1000., crate::noise::Random::new(id as u32)));
                    if self.calendar.game_time > *last + 1. {
                        *last = self.calendar.game_time;
                        let pitch = -0.1 + 0.2 * random.unit();
                        self.physiology_sound("Audio/Creatures/MaleMoan", pitch, feet, 4.);
                    }
                }
            }
        }
    }
    pub(crate) fn update_fatigue(&mut self) {
        let creative = !self.config.survival;
        let mechanics = self.mechanics();
        let ids: Vec<_> = self.connected.iter().copied().collect();
        for id in ids {
            let actor = self.players.get_mut(&id).unwrap();
            actor.sleep_overlay = Default::default();
            if actor.view.health <= 0. {
                continue;
            }
            ensure(actor);
            let state = actor.sleep.as_mut().unwrap();
            let mut effects = state.delayed(self.calendar.game_time);
            let density = actor.clothing.as_ref().unwrap().density;
            let metabolism = actor.metabolism.get_or_insert_with(|| {
                crate::metabolism::State::new(
                    actor.view.food,
                    self.config.seed ^ id as u32 ^ 0x56495441,
                    density,
                )
            });
            let previous = state.sleeping();
            let (overlay, fatigue_effects) = actor.fatigue.as_mut().unwrap().update(
                state,
                &mut metabolism.random,
                &mut actor.sleep_statistics,
                &sleep::FatigueContext {
                    time: self.calendar.game_time,
                    dt: self.sim_dt,
                    age: self.elapsed,
                    creative,
                    mechanics,
                    immersion: actor.body.as_ref().map_or(0., |b| b.immersion_factor),
                },
            );
            actor.sleep_overlay = overlay;
            effects.extend(fatigue_effects);
            if !previous && state.sleeping() {
                actor.open_bench = None;
                actor.crossbow_drag = None;
                actor.inspecting_stats = false;
                self.save_requested = true;
            }
            self.sleep_effects(id, effects);
        }
    }
    /// The source runs 20 fixed 0.05s updates per PRESENTED frame while asleep.
    /// Use a stable 60Hz reference on the authority, independent of network and
    /// client rendering rates. Recheck the source policy after every substep so
    /// a waking player immediately stops the extra work.
    pub(crate) fn sleep_update_budget(&self) -> u32 {
        if self.clock.updates > 1 {
            (f64::from(self.clock.updates) * SLEEP_REFERENCE_HZ / crate::protocol::HZ).round()
                as u32
        } else {
            self.clock.updates
        }
    }
    pub(crate) fn update_sleep(&mut self) {
        let frame = if self.clock.updates > 1 {
            (1. / SLEEP_REFERENCE_HZ) as f32
        } else {
            DT
        };
        let day = self.calendar.view(self.elapsed);
        for &id in &self.connected {
            let actor = self.players.get_mut(&id).unwrap();
            let feet = position(actor);
            let Some(state) = actor.sleep.as_mut() else {
                continue;
            };
            let previous = state.sleeping();
            let mut spawn = actor.personal_spawn.unwrap_or([0.; 3]);
            let (overlay, _) = state.update(
                &sleep::Context {
                    time: self.calendar.game_time,
                    age: self.elapsed,
                    age_delta: self.sim_dt,
                    frame,
                    health: actor.view.health,
                    health_change: actor.life.as_ref().map_or(0., |l| l.change),
                    rest: actor.fatigue.as_ref().map_or(1., |f| f.rest),
                    wetness: actor.vitals.wetness,
                    creative: !self.config.survival,
                    day: day.time_of_day,
                    day_start: day.starts[1],
                    dusk_start: day.starts[2],
                    input: false,
                    dialog: false,
                    position: feet,
                },
                &mut actor.sleep_statistics,
                &mut spawn,
            );
            actor.sleep_overlay.merge(overlay);
            if previous && !state.sleeping() {
                actor.personal_spawn = Some(spawn);
                self.save_requested = true;
            }
            actor.view.sleep = actor.sleep_view(self.elapsed);
        }
    }
    pub(crate) fn respawn_position(&mut self, id: u64) -> [f32; 3] {
        let initial = (Vec3::from_array(self.spawn) - Vec3::Y * EYE).to_array();
        let desired = self.players[&id].personal_spawn.unwrap_or(initial);
        let other: Vec<_> = self
            .players
            .iter()
            .filter(|(other, _)| **other != id)
            .map(|(_, a)| a.personal_spawn.unwrap_or(initial))
            .collect();
        let origin = Vec3::from_array(desired).floor().as_ivec3();
        for x in -1..=1 {
            for z in -1..=1 {
                self.world
                    .ensure(crate::terrain::key(origin) + bevy::math::IVec2::new(x, z));
            }
        }
        let feet = crate::player_spawn::find(desired, &other, |p| {
            let properties =
                crate::thermal::properties(self.world.value(bevy::math::IVec3::from_array(p)));
            (properties.transparent, properties.collidable)
        });
        (Vec3::from_array(feet) + Vec3::Y * EYE).to_array()
    }
}
