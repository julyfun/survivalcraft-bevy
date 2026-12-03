//! Legacy selection/transport boundary for ECS damage transactions.
use crate::{
    authority::Core,
    locomotion::BodyId,
    simulation::{
        Frame, Rules,
        strikes::{self, Report, Request},
    },
};
use bevy::math::Vec3;
use std::collections::BTreeMap;

impl Core {
    pub(crate) fn attack_target(&mut self, request: Request) -> Option<Report> {
        match self.strike_target(request) {
            Ok(report) => report,
            Err(error) => {
                self.simulation_error = Some(error);
                None
            }
        }
    }

    fn strike_target(&mut self, request: Request) -> Result<Option<Report>, String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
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
        let mut players = BTreeMap::new();
        let mut creatures = Vec::new();
        match request.target {
            BodyId::Player(id) => {
                let Some(actor) = self.players.remove(&id) else {
                    return Ok(None);
                };
                players.insert(id, actor);
            }
            BodyId::Creature(id) => {
                let Some(index) = self.creatures.iter().position(|c| c.view.id == id) else {
                    return Ok(None);
                };
                creatures.push(self.creatures.remove(index));
            }
        }
        let output = self.simulation.strike(
            rules,
            frame,
            strikes::Batch {
                requests: vec![request],
                policy: strikes::Policy {
                    friendly_fire: self.world_rules.as_ref().is_none_or(|r| r.friendly_fire),
                },
                shared: self.combat.take(),
                players,
                creatures,
            },
        )?;
        self.players.extend(output.players);
        self.creatures.extend(output.creatures);
        self.creatures.sort_by_key(|c| c.view.id);
        self.combat = output.shared;
        let Some(mut report) = output
            .events
            .results
            .into_iter()
            .next()
            .ok_or("Strike result is missing")??
        else {
            return Ok(None);
        };
        self.strike_effects(&mut report);
        Ok(Some(report))
    }
    pub(crate) fn strike_effects(&mut self, report: &mut Report) {
        if let Some(clothing) = report.clothing.take() {
            self.clothing_effects(
                clothing.player,
                Vec3::from_array(clothing.position),
                clothing.effects,
            );
        }
        if let Some((player, random)) = report.clothing_random.take() {
            self.blast.clothing_random.insert(player, random);
        }
        self.save_requested |= report.save_requested;
    }
}
