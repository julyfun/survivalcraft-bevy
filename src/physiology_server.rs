//! Protocol and legacy-world adapters for ECS player updates.
use crate::{
    authority::Core,
    protocol::PlayerId,
    simulation::{
        Frame, Rules,
        physiology::{Pass, Request},
    },
};
use std::collections::BTreeMap;

impl Core {
    pub(crate) fn run_player_update(
        &mut self,
        pass: Pass,
    ) -> Result<Vec<Result<f32, String>>, String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        let ids: Vec<PlayerId> = match &pass {
            Pass::Gear(request) => vec![request.player],
            Pass::Rest(request) => vec![request.player],
            _ => self.connected.iter().copied().collect(),
        };
        let players: BTreeMap<_, _> = ids
            .into_iter()
            .map(|id| {
                self.players
                    .remove(&id)
                    .map(|actor| (id, actor))
                    .ok_or("Player update target is missing")
            })
            .collect::<Result<_, _>>()?;
        let rules = Rules {
            seed: self.config.seed,
            survival: self.config.survival,
            mode: self.mode() as u8,
            mechanics: self.mechanics(),
        };
        let frame = Frame {
            tick: self.tick,
            age: self.simulation.time().elapsed,
            game_time: self.simulation.time().calendar.game_time,
            dt: self.sim_dt,
        };
        let sleep_clock = matches!(&pass, Pass::Conditions).then(|| {
            let day = self
                .simulation
                .time()
                .calendar
                .view(self.simulation.time().elapsed);
            crate::simulation::rest::Clock {
                fade_dt: if self.simulation.time().policy.updates > 1 {
                    (1. / crate::simulation::rest::REFERENCE_HZ) as f32
                } else {
                    crate::protocol::DT
                },
                day: day.time_of_day,
                day_start: day.starts[1],
                dusk_start: day.starts[2],
            }
        });
        let output = self.simulation.player_update(
            rules,
            frame,
            pass,
            players,
            crate::simulation::physiology::Context {
                world: &mut self.world,
                sleep_clock,
            },
        )?;
        self.players.extend(output.players);
        let mut results = Vec::new();
        for events in output.events {
            if let Some(error) = events.error {
                return Err(error);
            }
            self.events.extend(events.notices);
            for change in events.clothing {
                self.clothing_effects(
                    change.player,
                    bevy::math::Vec3::from_array(change.position),
                    change.effects,
                );
            }
            self.blast.clothing_random.extend(events.randoms);
            self.save_requested |= events.save_requested;
            for effect in events.blasts {
                self.emit_blast(effect);
            }
            for effect in events.disease {
                match effect {
                    crate::simulation::disease::Effect::Sound {
                        directory,
                        pitch,
                        position,
                        minimum,
                    } => {
                        self.physiology_sound(directory, pitch, position, minimum);
                    }
                    crate::simulation::disease::Effect::Notice(player, notice) => {
                        self.events.push((
                            player,
                            crate::protocol::ServerMessage::PhysiologyNotice(notice),
                        ))
                    }
                    crate::simulation::disease::Effect::Noise { player, position } => self
                        .make_noise(
                            Some(crate::locomotion::BodyId::Player(player)),
                            bevy::math::Vec3::from_array(position),
                            0.25,
                            10.,
                        ),
                }
            }
            results.extend(events.results);
            if let Some(error) = &self.simulation_error {
                return Err(error.clone());
            }
        }
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        Ok(results)
    }
    pub(crate) fn run_gear(&mut self, request: Request) -> Result<f32, String> {
        self.run_player_update(Pass::Gear(request))?
            .into_iter()
            .next()
            .ok_or_else(|| "Player gear result is missing".to_owned())?
    }
}
