//! Server-owned weapon sessions. No input device or renderer is referenced here.
use crate::{
    authority::{Actor, Core},
    noise::Random,
    protocol::ServerMessage,
    weapon_aim::{Context, Notice, Phase, State, View},
};
use bevy::math::{Quat, Vec3};

#[derive(Clone, Default)]
pub struct Session {
    pub binding: Option<(usize, u32)>,
    pub state: State,
    pub view: Option<View>,
    pub direction: Vec3,
    pub blocked: bool,
    pub last_action: f64,
}
impl Core {
    pub(crate) fn cancel_weapon(&mut self, id: u64) {
        if let Some(mut actor) = self.players.remove(&id) {
            self.cancel_actor_weapon(&mut actor);
            self.players.insert(id, actor);
        }
    }
    pub(crate) fn cancel_actor_weapon(&mut self, a: &mut Actor) {
        if let Some((slot, value)) = a.weapon.binding
            && a.view.inventory.slot(slot).value == value
            && a.view.inventory.slot(slot).count > 0
        {
            self.weapon_call(a, Phase::Cancelled, a.weapon.direction);
        }
        a.weapon.binding = None;
        a.weapon.view = None;
        a.weapon.state = State::default();
        a.weapon.blocked = true;
    }
    fn weapon_call(&mut self, a: &mut Actor, phase: Phase, direction: Vec3) -> bool {
        let Some((slot, value)) = a.weapon.binding else {
            return false;
        };
        let Some(body) = a.body.as_ref() else {
            return false;
        };
        let context = Context {
            value,
            phase,
            direction,
            time: self.calendar.game_time,
            dt: self.sim_dt,
            eye: body.eye_with_yaw(a.view.yaw),
            right: Quat::from_rotation_y(a.view.yaw) * Vec3::X,
            up: Vec3::Y,
            velocity: Vec3::from_array(body.velocity),
            crouch: body.crouch,
            immersion: body.immersion_factor,
            strength: a.level_factors(self.mode() as u8).strength,
        };
        let bounds = body.bounds();
        let index = match value & 1023 {
            191 => 0,
            200 => 1,
            _ => 2,
        };
        // One independent stream per original aiming subsystem.
        let throwing = crate::throwable::supported(value);
        let seed = self.config.seed ^ 0x54485257;
        let had_throw_random = self.blast.throw_random.is_some();
        let mut random = if throwing {
            self.blast
                .throw_random
                .take()
                .unwrap_or_else(|| Random::new(seed))
        } else {
            std::mem::replace(&mut self.weapon_randoms[index], Random::new(0))
        };
        let before = random.state();
        let mut fire = |shot| {
            if self.fire_weapon_projectile(shot, bounds, a.view.id) {
                a.ranged.get_or_insert_default().attacks += 1;
                true
            } else {
                false
            }
        };
        let out = if throwing {
            crate::throwable::step(
                &mut a.weapon.state,
                &mut random,
                &context,
                a.view.inventory.slot(slot).count,
                true,
                true,
                &mut fire,
            )
        } else {
            a.weapon.state.step(&mut random, &context, &mut fire)
        };
        if throwing {
            if had_throw_random || before != random.state() {
                self.blast.throw_random = Some(random);
                self.save_requested = true;
            }
        } else {
            self.weapon_randoms[index] = random;
        }
        if out.remove > 0 {
            a.view.inventory.remove_slot(slot, out.remove);
            self.save_requested = true;
        }
        if out.poke {
            a.miner.poke(false);
        }
        if out.value != value {
            a.view.inventory.remove_slot(slot, 1);
            assert!(a.view.inventory.add_slot(slot, out.value, 1));
        }
        if let Some(wear) = out.wear
            && !a.view.inventory.creative
        {
            crate::item_damage::active(&mut a.view.inventory, slot, wear);
        }
        let current = a.view.inventory.slot(slot);
        a.weapon.binding = (current.count > 0).then_some((slot, current.value));
        a.weapon.view = out
            .sights
            .zip(out.first)
            .map(|(direction, (offset, rotation))| {
                let pose = a.weapon.state.pose.unwrap();
                View {
                    slot: slot as u8,
                    direction: direction.to_array(),
                    offset: offset.to_array(),
                    rotation: rotation.to_array(),
                    hand: pose.hand,
                    hand_offset: pose.offset.to_array(),
                    hand_rotation: pose.rotation.to_array(),
                }
            });
        for cue in out.sounds {
            let position = cue.position.unwrap_or(context.eye);
            let mut sound = self
                .blast
                .material_audio
                .get_or_insert_with(|| {
                    crate::material_audio::State::new(
                        self.config.seed ^ 0x534d5049,
                        self.config.seed ^ 0x534d434c,
                    )
                })
                .fixed(
                    cue.name.into(),
                    cue.volume,
                    cue.pitch,
                    position,
                    cue.minimum,
                    self.calendar.game_time,
                );
            if let Some(delay) = cue.delay {
                sound.at += f64::from(delay);
            }
            if cue.position.is_none() {
                self.events
                    .push((a.view.id, ServerMessage::MaterialSound(sound)));
            } else {
                for &id in &self.connected {
                    if let Some(listener) = self
                        .players
                        .get(&id)
                        .or_else(|| (id == a.view.id).then_some(a))
                    {
                        self.events.push((
                            id,
                            ServerMessage::MaterialSound(sound.for_listeners_with_delay(
                                std::iter::once(Vec3::from_array(listener.view.position)),
                                cue.delay.is_none(),
                            )),
                        ));
                    }
                }
            }
        }
        if let Some(notice) = out.notice {
            self.events
                .push((a.view.id, ServerMessage::WeaponNotice(notice)));
        }
        if let Some(body) = a.body.as_mut() {
            body.total_impulse = (Vec3::from_array(body.total_impulse) + out.impulse).to_array();
        }
        if let Some((position, loudness, range)) = out.noise {
            self.make_noise(None, position, loudness, range);
        }
        if let Some((position, direction)) = out.smoke {
            let serial = self.blast.next_debris;
            self.blast.next_debris += 1;
            self.emit_actor_blast(
                a,
                crate::blast::Effect::GunSmoke {
                    serial,
                    position: position.to_array(),
                    direction: direction.to_array(),
                    seed: self.tick as u32 ^ a.view.id as u32,
                },
            );
        }
        if out.value != value || out.wear.is_some() || matches!(phase, Phase::Completed) {
            self.save_requested = true;
        }
        out.abort
    }
    /// Returns whether the aim action consumed this frame's ordinary hit/dig action.
    pub(crate) fn update_weapon(&mut self, a: &mut Actor) -> bool {
        let held = a.input.aim || a.input.aim_started;
        if !a.input.active
            || a.input.cancel_aim
            || a.sleep_blocked()
            || a.view.health <= 0.
            || self.tick.saturating_sub(a.last_input) > 15
            || a.open_bench.is_some()
            || a.inspecting_stats
        {
            self.cancel_actor_weapon(a);
            return false;
        }
        if let Some((slot, value)) = a.weapon.binding
            && (slot != a.view.selected as usize
                || a.view.inventory.slot(slot).count == 0
                || a.view.inventory.slot(slot).value != value)
        {
            self.cancel_actor_weapon(a);
        }
        if !held {
            let active = a.weapon.binding.is_some();
            if active {
                self.weapon_call(a, Phase::Completed, a.weapon.direction);
                a.weapon.last_action = self.calendar.game_time;
                a.weapon.binding = None;
                a.weapon.state = State::default();
            }
            a.weapon.view = None;
            a.weapon.blocked = false;
            return active;
        }
        if a.weapon.blocked {
            return false;
        }
        let Some(item) = a
            .view
            .inventory
            .item(a.view.selected as usize)
            .filter(|v| crate::weapon_aim::supported(*v))
        else {
            return false;
        };
        let wait = if self.config.survival { 1.4f32 } else { 0.1f32 };
        if self.calendar.game_time - a.weapon.last_action <= f64::from(wait) {
            return false;
        }
        if !self.simulation.miner_profiles().sufficient(
            (item & 1023) as u16,
            a.view.level,
            !self.config.survival,
            self.mechanics(),
        ) {
            let level = self
                .simulation
                .miner_profiles()
                .all()
                .get(&((item & 1023) as u16))
                .map_or(1, |p| p.level);
            self.events.push((
                a.view.id,
                ServerMessage::WeaponNotice(Notice::RequiresLevel { item, level }),
            ));
            a.miner.poke(false);
            a.weapon.blocked = true;
            return true;
        }
        a.weapon.binding = Some((a.view.selected as usize, item));
        let direction =
            Quat::from_euler(bevy::math::EulerRot::YXZ, a.view.yaw, a.view.pitch, 0.) * Vec3::NEG_Z;
        a.weapon.direction = direction;
        if self.weapon_call(a, Phase::InProgress, direction) {
            let (last, random) = a
                .vital_sounds
                .get_or_insert_with(|| (-1000., Random::new(a.view.id as u32)));
            if self.elapsed > *last + 1. {
                *last = self.elapsed;
                let pitch = -0.1 + 0.2 * random.unit();
                self.emit_actor_blast(
                    a,
                    crate::blast::Effect::Sound {
                        directory: "Audio/Creatures/MaleMoan".into(),
                        pitch,
                        position: a.view.position,
                        minimum: 4.,
                    },
                );
            }
            self.cancel_actor_weapon(a);
        } else if !a.input.aim {
            // A complete short press can arrive between two server updates.
            self.weapon_call(a, Phase::Completed, direction);
            a.weapon.last_action = self.calendar.game_time;
            a.weapon.binding = None;
            a.weapon.state = State::default();
            a.weapon.view = None;
        }
        a.miner.cell = None;
        true
    }
}
