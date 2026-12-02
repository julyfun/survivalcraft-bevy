//! NPC Miner.Hit uses the same original attack kernel and authoritative health.
use crate::{
    authority::Core,
    combat::{self, Attacker, Hit, Strike, Target},
    creature_chase,
    locomotion::BodyId,
    material_audio,
    protocol::ServerMessage,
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
            BodyId::Player(id) => self.players[&id].view.health,
            BodyId::Creature(id) => {
                self.creatures
                    .iter()
                    .find(|c| c.view.id == id)
                    .unwrap()
                    .view
                    .health
            }
        }
    }
    pub(crate) fn set_death_side(&mut self, id: BodyId, attacker_center: Vec3) {
        let BodyId::Creature(id) = id else { return };
        let c = self.creatures.iter_mut().find(|c| c.view.id == id).unwrap();
        let Some(body) = c.body.as_ref() else { return };
        if !crate::quadruped::data()
            .profiles
            .contains_key(&c.view.model)
            && !crate::flightless::data()
                .profiles
                .contains_key(&c.view.model)
        {
            return;
        }
        let model = c.model_state.get_or_insert_with(|| {
            crate::quadruped::State::new(
                self.config.seed ^ id as u32 ^ 0x51475044,
                self.elapsed - 2.,
            )
        });
        if model.view.death == 0. {
            let (min, max) = body.bounds();
            let offset = attacker_center - (min + max) / 2.;
            let right = c.navigation.as_ref().map_or_else(
                || crate::creature_motion::Rotation::yaw(c.view.yaw).right(),
                |n| n.rotation.right(),
            );
            model.view.death_side = if crate::navigation::dot(right, offset) > 0. {
                1.
            } else {
                -1.
            };
        }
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
        let position = Vec3::from_array(body.position);
        let mass = body.profile.mass;
        let profile = &combat::data().profiles[source.template];
        let Some(swing) = miner.hit(&Hit {
            time: self.calendar.game_time,
            item: 0,
            power: profile.power,
            strength: 1.,
            target_velocity: velocity,
            player: false,
            sufficient: true,
        }) else {
            return self.body_health(id);
        };
        let mut power = swing.power;
        if power > 0.
            && let BodyId::Player(player) = id
        {
            power = self.armor_power(player, power);
            power /= self.players[&player]
                .level_factors(self.mode() as u8)
                .resilience;
        }
        let resilience = match id {
            BodyId::Player(_) => self.simulation.health_profile("Player").attack,
            BodyId::Creature(id) => {
                self.simulation
                    .health_profile(
                        &self
                            .creatures
                            .iter()
                            .find(|c| c.view.id == id)
                            .unwrap()
                            .view
                            .model,
                    )
                    .attack
            }
        };
        let body = self.body(id).unwrap();
        let mut target = Target {
            health: self.body_health(id),
            invulnerable: matches!(id, BodyId::Player(_)) && !self.config.survival,
            resilience,
            mass,
            impulse: Vec3::from_array(body.total_impulse),
            stun: body.stun_time,
            cause: None,
        };
        let state = self
            .combat
            .get_or_insert_with(|| combat::Shared::new(self.config.seed));
        let result = combat::attack(
            &mut state.random,
            &mut target,
            &Strike {
                power,
                melee: true,
                direction,
                attacker: Some(Attacker {
                    mass: source.mass,
                    name: &profile.name,
                    verbs: &profile.verbs,
                }),
                friendly_disabled: false,
            },
        );
        self.injure_body(
            id,
            power / resilience,
            false,
            target.cause.as_deref().unwrap_or(""),
        );
        if result.attacked {
            self.sleep_attacked(id);
        }
        if result.attacked
            && let BodyId::Creature(target) = id
        {
            self.creature_attacked_by(
                target,
                source.body.id,
                source.body.position,
                Some(source.body),
            );
        }
        let body = match id {
            BodyId::Player(id) => self.players.get_mut(&id).unwrap().body.as_mut().unwrap(),
            BodyId::Creature(id) => self
                .creatures
                .iter_mut()
                .find(|c| c.view.id == id)
                .unwrap()
                .body
                .as_mut()
                .unwrap(),
        };
        body.total_impulse = target.impulse.to_array();
        body.stun_time = target.stun;
        if let Some(pitch) = result.body_pitch {
            let audio = self.blast.material_audio.get_or_insert_with(|| {
                material_audio::State::new(
                    self.config.seed ^ 0x534d5049,
                    self.config.seed ^ 0x534d434c,
                )
            });
            if let Some(sound) = audio.select_paths(
                &combat::data().body_sounds,
                1.,
                pitch,
                position,
                4.,
                self.calendar.game_time,
            ) {
                for &id in &self.connected {
                    if let Some(a) = self.players.get(&id) {
                        self.events.push((
                            id,
                            ServerMessage::MaterialSound(sound.for_listeners_with_delay(
                                std::iter::once(Vec3::from_array(a.view.position)),
                                false,
                            )),
                        ));
                    }
                }
            }
        }
        if result.killed {
            self.set_death_side(id, source.body.center());
        }
        self.save_requested = true;
        self.body_health(id)
    }
}
