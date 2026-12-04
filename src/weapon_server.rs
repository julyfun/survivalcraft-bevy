//! Native presentation boundary for resident ECS weapon actions.
use crate::{
    authority::Core,
    noise::Random,
    protocol::ServerMessage,
    simulation::{
        Frame, Rules,
        weapons::{self, Effect, Operation},
    },
};
use bevy::math::Vec3;

impl Core {
    pub(crate) fn cancel_weapon(&mut self, id: u64) {
        if self.player(id).is_some()
            && let Err(error) = self.weapon_action(id, Operation::Cancel)
        {
            self.simulation_error = Some(error);
        }
    }
    pub(crate) fn weapon_action(&mut self, id: u64, operation: Operation) -> Result<bool, String> {
        if let Some(error) = &self.simulation_error {
            let error = error.clone();
            return Err(error);
        }
        let rules = Rules {
            seed: self.config.seed,
            survival: self.config.survival,
            mode: self.mode() as u8,
            mechanics: self.mechanics(),
        };
        let output = self.simulation.weapons(
            rules,
            Frame {
                tick: self.tick,
                age: self.simulation.time().elapsed,
                game_time: self.simulation.time().calendar.game_time,
                dt: self.sim_dt,
            },
            weapons::Batch {
                players: crate::simulation::players::Input::active([id]),
                requests: vec![weapons::Request {
                    player: id,
                    operation,
                }],
                randoms: weapons::Randoms {
                    weapons: std::mem::replace(
                        &mut self.weapon_randoms,
                        std::array::from_fn(|_| Random::new(0)),
                    ),
                    throwing: self.blast.throw_random.take(),
                },
            },
            &mut self.world,
        )?;
        self.weapon_randoms = output.randoms.weapons;
        self.blast.throw_random = output.randoms.throwing;
        let result = output
            .events
            .results
            .into_iter()
            .next()
            .ok_or_else(|| "Weapon action result is missing".to_owned())
            .and_then(|(_, r)| r);
        let consumed = match result {
            Ok(result) => result,
            Err(error) => {
                return Err(error);
            }
        };
        self.save_requested |= output.events.save_requested;
        for effect in output.events.effects {
            self.weapon_effect(effect);
        }
        if let Some(error) = &self.simulation_error {
            let error = error.clone();
            return Err(error);
        }
        Ok(consumed)
    }
    pub(crate) fn weapon_effect(&mut self, effect: Effect) {
        match effect {
            Effect::Sound { player, cue, eye } => {
                let position = cue.position.unwrap_or(eye);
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
                        self.simulation.time().calendar.game_time,
                    );
                if let Some(delay) = cue.delay {
                    sound.at += f64::from(delay);
                }
                if cue.position.is_none() {
                    self.events
                        .push((player, ServerMessage::MaterialSound(sound)));
                } else {
                    for &id in &self.connected {
                        if let Some(listener) = self.player(id).map(|a| a.view.position) {
                            self.events.push((
                                id,
                                ServerMessage::MaterialSound(sound.for_listeners_with_delay(
                                    std::iter::once(Vec3::from_array(listener)),
                                    cue.delay.is_none(),
                                )),
                            ));
                        }
                    }
                }
            }
            Effect::Notice { player, notice } => self
                .events
                .push((player, ServerMessage::WeaponNotice(notice))),
            Effect::Noise {
                position,
                loudness,
                range,
            } => self.make_noise(None, position, loudness, range),
            Effect::Smoke {
                player,
                position,
                direction,
            } => {
                let serial = self.blast.next_debris;
                self.blast.next_debris += 1;
                self.emit_blast(crate::blast::Effect::GunSmoke {
                    serial,
                    position: position.to_array(),
                    direction: direction.to_array(),
                    seed: self.tick as u32 ^ player as u32,
                });
            }
            Effect::Moan { position, pitch } => self.emit_blast(crate::blast::Effect::Sound {
                directory: "Audio/Creatures/MaleMoan".into(),
                pitch,
                position: position.to_array(),
                minimum: 4.,
            }),
        }
    }
}
