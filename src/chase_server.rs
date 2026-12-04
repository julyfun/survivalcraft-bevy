//! Creature template aliases and chase profiles.
use crate::creature_chase;
#[cfg(test)]
use crate::{
    authority::{Actor, Core},
    creature_chase::Body,
    creature_motion::Rotation,
    locomotion::BodyId,
};
#[cfg(test)]
use bevy::math::Vec3;
#[cfg(test)]
impl Core {
    pub(crate) fn actor_chase_frame(&self, a: &Actor) -> Option<Body> {
        let body = a.body.as_ref()?;
        let (min, max) = body.bounds();
        let id = BodyId::Player(a.view.id);
        Some(Body {
            id,
            position: Vec3::from_array(body.position),
            velocity: Vec3::from_array(body.velocity),
            min,
            max,
            eye: body.eye_with_yaw(a.view.yaw),
            rotation: Rotation::yaw(a.view.yaw),
            category: self.simulation.combat_profiles().data().profiles["Player"].category,
            player: true,
            added: self.simulation.connected().contains(&a.view.id),
            health: a.view.health,
            immersion: body.immersion_depth,
            parent: None,
            standing: body.standing_body,
            hash: creature_chase::body_hash(id),
        })
    }
    pub(crate) fn creature_chase_frame(&self, a: &crate::authority::Creature) -> Option<Body> {
        let body = a.body.as_ref()?;
        let (min, max) = body.bounds();
        let id = BodyId::Creature(a.view.id);
        let position = Vec3::from_array(body.position);
        let rotation = a
            .navigation
            .as_ref()
            .map_or_else(|| Rotation::yaw(a.view.yaw), |n| n.rotation);
        let axes = rotation.axes();
        let eye = if self
            .simulation
            .model_profiles()
            .fish
            .contains_key(&a.view.model)
        {
            crate::fish_model::eye(position, axes[1], rotation.forward(), body.profile.size)
        } else {
            position
                + axes[1] * 0.95 * body.profile.size[1]
                + rotation.forward() * 0.45 * body.profile.size[2]
        };
        Some(Body {
            id,
            position,
            velocity: Vec3::from_array(body.velocity),
            min,
            max,
            eye,
            rotation,
            category: crate::creature_escape::data()
                .profiles
                .get(&a.view.model)
                .map_or(2, |p| p.category),
            player: false,
            added: true,
            health: a.view.health,
            immersion: body.immersion_depth,
            parent: None,
            standing: body.standing_body,
            hash: creature_chase::body_hash(id),
        })
    }
}
pub(crate) fn template(name: &str) -> &str {
    // Legacy residents used the baked model's default skin as their identity.
    // Convert those explicit aliases only when simulation resumes.
    match name {
        "Cow" => "Cow_Brown",
        "Bull" => "Bull_Brown",
        "Horse" => "Horse_Bay",
        "Wolf" => "Wolf_Gray",
        _ => name,
    }
}
pub(crate) fn chase_profile(name: &str) -> Option<&'static creature_chase::Profile> {
    creature_chase::profiles().get(name).filter(|p| p.chase)
}
