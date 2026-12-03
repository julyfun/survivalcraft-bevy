//! NPC source geometry and the native death-pose publication boundary.
use crate::{authority::Core, creature_chase, locomotion::BodyId};
use bevy::math::Vec3;
pub(crate) struct Source<'a> {
    pub body: &'a creature_chase::Body,
    pub mass: f32,
    pub template: &'a str,
}
impl Core {
    pub(crate) fn set_death_side(&mut self, id: BodyId, attacker_center: Vec3) {
        let BodyId::Creature(creature) = id else {
            return;
        };
        self.update_models(crate::simulation::models::Pass::DeathSide {
            creature,
            attacker: attacker_center,
        });
    }
}
