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
            age: self.elapsed,
            game_time: self.calendar.game_time,
            dt: self.sim_dt,
        };
        let output = self.simulation.player_update(rules, frame, pass, players)?;
        self.players.extend(output.players);
        let events = output.events;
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
                crate::simulation::disease::Effect::Notice(player, notice) => self.events.push((
                    player,
                    crate::protocol::ServerMessage::PhysiologyNotice(notice),
                )),
                crate::simulation::disease::Effect::Noise { player, position } => self.make_noise(
                    Some(crate::locomotion::BodyId::Player(player)),
                    bevy::math::Vec3::from_array(position),
                    0.25,
                    10.,
                ),
            }
        }
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        Ok(events.results)
    }
    pub(crate) fn run_gear(&mut self, request: Request) -> Result<f32, String> {
        self.run_player_update(Pass::Gear(request))?
            .into_iter()
            .next()
            .ok_or_else(|| "Player gear result is missing".to_owned())?
    }
}
