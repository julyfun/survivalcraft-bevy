//! Server-owned projectile selection and effects; ECS owns damage transactions.
use crate::{authority::Core, locomotion::BodyId, protocol::ServerMessage, simulation::strikes};
use bevy::math::Vec3;
impl Core {
    pub(crate) fn ranged_attack(
        &mut self,
        target_id: BodyId,
        owner: BodyId,
        point: Vec3,
        direction: Vec3,
        power: f32,
    ) {
        let profiles = self.simulation.combat_profiles().clone();
        let (name, verbs, body) = match owner {
            BodyId::Player(id) => {
                let Some(actor) = self.player(id) else {
                    return;
                };
                let Some(body) = actor.body.as_ref() else {
                    return;
                };
                (
                    actor.view.name.clone(),
                    profiles.data().profiles["Player"].verbs.clone(),
                    body,
                )
            }
            BodyId::Creature(id) => {
                let Some(creature) = self.creatures().find(|c| c.view.id == id) else {
                    return;
                };
                let Some(body) = creature.body.as_ref() else {
                    return;
                };
                let Some(profile) = profiles.data().profiles.get(creature.view.model) else {
                    self.simulation_error =
                        Some(format!("Unknown combat source {}", creature.view.model));
                    return;
                };
                (creature.view.model.clone(), profile.verbs.clone(), body)
            }
        };
        let mass = body.profile.mass;
        let position = Vec3::from_array(body.position);
        let velocity = Vec3::from_array(body.velocity);
        let (min, max) = body.bounds();
        let center = (min + max) / 2.;
        // A real fast collision counts even when PVP or invulnerability blocks damage.
        if let BodyId::Player(id) = owner
            && let Some(mut actor) = self.simulation.player_actions_mut(id)
        {
            actor.ranged.get_or_insert_default().hits += 1;
        }
        let Some(report) = self.attack_target(strikes::Request {
            target: target_id,
            source: Some(strikes::Source {
                id: owner,
                mass,
                name,
                verbs,
            }),
            power,
            direction,
            melee: false,
            experience: matches!(owner, BodyId::Player(_)),
        }) else {
            return;
        };
        if report.blocked {
            if let BodyId::Player(id) = owner {
                self.events.push((
                    id,
                    ServerMessage::WeaponNotice(crate::weapon_aim::Notice::PvpDisabled),
                ));
            }
            return;
        }
        if report.outcome.attacked
            && let BodyId::Creature(id) = target_id
        {
            let frame = self.chase_frame(owner);
            self.creature_attacked_by(id, owner, position, frame.as_ref());
        }
        let target_position = Vec3::from_array(report.position);
        if let Some(pitch) = report.outcome.body_pitch {
            self.body_hit_sound(pitch, target_position, None);
        }
        if matches!(owner, BodyId::Player(_)) && report.outcome.damage > 0. {
            self.hit_value(
                point + 0.75 * direction,
                direction + velocity,
                format!("{:.0}", -report.outcome.damage),
            );
        }
        if report.outcome.killed
            && let BodyId::Player(id) = owner
        {
            let Some(mut actor) = self.simulation.player_actions_mut(id) else {
                self.simulation_error = Some("Ranged attacker statistics are missing".into());
                return;
            };
            actor.ranged.get_or_insert_default().kills += 1;
            self.set_death_side(target_id, center);
            for velocity in report.experience {
                self.simulation.add_pickable(
                    248,
                    1,
                    report.position,
                    Some(velocity.to_array()),
                    None,
                    self.simulation.time().elapsed,
                );
            }
        }
        self.save_requested = true;
    }
}
