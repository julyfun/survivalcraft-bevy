//! NPC hit timing and callbacks; shared ECS transactions own target state.
use crate::{
    authority::Core,
    combat::{self, Hit},
    creature_chase,
    locomotion::BodyId,
    simulation::strikes,
};
use bevy::math::Vec3;
pub(crate) struct Source<'a> {
    pub body: &'a creature_chase::Body,
    pub mass: f32,
    pub template: &'a str,
}
impl Core {
    pub(crate) fn body_health(&self, id: BodyId) -> f32 {
        match id {
            BodyId::Player(id) => self.players.get(&id).map_or(0., |p| p.view.health),
            BodyId::Creature(id) => self
                .creatures
                .iter()
                .find(|c| c.view.id == id)
                .map_or(0., |c| c.view.health),
        }
    }
    pub(crate) fn set_death_side(&mut self, id: BodyId, attacker_center: Vec3) {
        let BodyId::Creature(creature) = id else {
            return;
        };
        self.update_models(crate::simulation::models::Pass::DeathSide {
            creature,
            attacker: attacker_center,
        });
    }
    pub(crate) fn npc_melee(
        &mut self,
        source: &Source,
        miner: &mut combat::Miner,
        id: BodyId,
        _point: Vec3,
        direction: Vec3,
    ) -> f32 {
        let Some(body) = self.body(id) else { return 0. };
        let velocity = Vec3::from_array(body.velocity);
        let profiles = self.simulation.combat_profiles().clone();
        let Some(profile) = profiles.data().profiles.get(source.template) else {
            self.simulation_error = Some(format!("Unknown combat source {}", source.template));
            return self.body_health(id);
        };
        let Some(swing) = miner.hit_with(
            profiles.data(),
            &Hit {
                time: self.calendar.game_time,
                item: 0,
                power: profile.power,
                strength: 1.,
                target_velocity: velocity,
                player: false,
                sufficient: true,
            },
        ) else {
            return self.body_health(id);
        };
        let Some(report) = self.attack_target(strikes::Request {
            target: id,
            source: Some(strikes::Source {
                id: source.body.id,
                mass: source.mass,
                name: profile.name.clone(),
                verbs: profile.verbs.clone(),
            }),
            power: swing.power,
            direction,
            melee: true,
            experience: false,
        }) else {
            return self.body_health(id);
        };
        if report.outcome.attacked
            && let BodyId::Creature(target) = id
        {
            self.creature_attacked_by(
                target,
                source.body.id,
                source.body.position,
                Some(source.body),
            );
        }
        if let Some(pitch) = report.outcome.body_pitch {
            self.body_hit_sound(pitch, Vec3::from_array(report.position), None);
        }
        if report.outcome.killed {
            self.set_death_side(id, source.body.center());
        }
        self.save_requested = true;
        report.health
    }
}
