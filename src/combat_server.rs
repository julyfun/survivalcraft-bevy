//! Server-owned melee selection and presentation; ECS owns damage transactions.
use crate::{
    authority::{Actor, Core},
    combat::{self, Hit},
    locomotion::BodyId,
    material_audio,
    protocol::ServerMessage,
    simulation::strikes,
};
use bevy::math::Vec3;
impl Core {
    pub(crate) fn combat_sound(&mut self, sound: material_audio::Sound, detached: Option<&Actor>) {
        for &id in &self.connected {
            if let Some(a) = self
                .players
                .get(&id)
                .or_else(|| detached.filter(|actor| actor.view.id == id))
            {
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
    pub(crate) fn hit_value(&mut self, position: Vec3, velocity: Vec3, text: String) {
        let state = self
            .combat
            .get_or_insert_with(|| combat::Shared::new(self.config.seed));
        let value = crate::hit_values::Emission::new(
            position,
            velocity,
            text,
            self.calendar.game_time,
            &mut state.particles,
        );
        for &id in &self.connected {
            self.events
                .push((id, ServerMessage::HitValue(value.clone())));
        }
    }
    pub(crate) fn body_hit_sound(&mut self, pitch: f32, position: Vec3, detached: Option<&Actor>) {
        let paths = &self.simulation.combat_profiles().data().body_sounds;
        let seed = self.config.seed;
        let audio = self.blast.material_audio.get_or_insert_with(|| {
            material_audio::State::new(seed ^ 0x534d5049, seed ^ 0x534d434c)
        });
        if let Some(sound) =
            audio.select_paths(paths, 1., pitch, position, 4., self.calendar.game_time)
        {
            self.combat_sound(sound, detached);
        }
    }
    pub(crate) fn player_melee(
        &mut self,
        a: &mut Actor,
        target_id: BodyId,
        hit_point: Vec3,
        direction: Vec3,
    ) {
        let Some(body) = self.body(target_id) else {
            return;
        };
        let target_velocity = Vec3::from_array(body.velocity);
        let target_position = Vec3::from_array(body.position);
        let Some(attacker) = a.body.as_ref() else {
            return;
        };
        let attacker_velocity = Vec3::from_array(attacker.velocity);
        let attacker_position = Vec3::from_array(attacker.position);
        let attacker_mass = attacker.profile.mass;
        let (min, max) = attacker.bounds();
        let attacker_center = (min + max) / 2.;
        let item = a.view.inventory.item(a.view.selected as usize).unwrap_or(0);
        let profiles = self.simulation.combat_profiles().clone();
        let profile = &profiles.data().profiles["Player"];
        let strength = a.level_factors(self.mode() as u8).strength;
        let sufficient = crate::miner::level_sufficient(
            (item & 1023) as u16,
            a.view.level,
            !self.config.survival,
            self.mechanics(),
        );
        let Some(swing) = a
            .combat
            .get_or_insert_with(|| {
                combat::Miner::new(self.config.seed ^ a.view.id as u32 ^ 0x4d454c45)
            })
            .hit_with(
                profiles.data(),
                &Hit {
                    time: self.calendar.game_time,
                    item,
                    power: profile.power,
                    strength,
                    target_velocity,
                    player: true,
                    sufficient,
                },
            )
        else {
            return;
        };
        a.miner.poke(false);
        if swing.insufficient {
            let name = self
                .catalog
                .blocks
                .get(&((item & 1023) as u16))
                .map_or("tool", |b| b.name.as_str());
            let level = crate::miner::profiles()
                .get(&((item & 1023) as u16))
                .map_or(1, |p| p.level);
            self.events.push((
                a.view.id,
                ServerMessage::VitalNotice {
                    text: format!("Must be level {level} to use {name}"),
                    blinking: true,
                    notify: true,
                },
            ));
            return;
        }
        if let Some(pitch) = swing.swoosh {
            let seed = self.config.seed;
            let audio = self.blast.material_audio.get_or_insert_with(|| {
                material_audio::State::new(seed ^ 0x534d5049, seed ^ 0x534d434c)
            });
            let sound = audio.fixed(
                profiles.data().swoosh.clone(),
                1.,
                pitch,
                target_position,
                3.,
                self.calendar.game_time,
            );
            self.combat_sound(sound, Some(a));
        }
        if !swing.hit {
            self.hit_value(
                hit_point + 0.75 * direction,
                direction + attacker_velocity,
                "Miss".into(),
            );
            return;
        }
        let Some(report) = self.attack_target(strikes::Request {
            target: target_id,
            source: Some(strikes::Source {
                id: BodyId::Player(a.view.id),
                mass: attacker_mass,
                name: a.view.name.clone(),
                verbs: profile.verbs.clone(),
            }),
            power: swing.power,
            direction,
            melee: true,
            experience: true,
        }) else {
            return;
        };
        let result = report.outcome;
        if report.blocked {
            self.events.push((
                a.view.id,
                ServerMessage::VitalNotice {
                    text: "Player-on-player attacks are disabled".into(),
                    blinking: true,
                    notify: true,
                },
            ));
        } else {
            debug_assert!(!result.killed || result.attacked);
            if result.attacked
                && let BodyId::Creature(id) = target_id
            {
                let frame = self.actor_chase_frame(a);
                self.creature_attacked_by(
                    id,
                    BodyId::Player(a.view.id),
                    attacker_position,
                    frame.as_ref(),
                );
            }
            if let Some(pitch) = result.body_pitch {
                self.body_hit_sound(pitch, target_position, Some(a));
            }
            if result.damage > 0. {
                self.hit_value(
                    hit_point + 0.75 * direction,
                    direction + attacker_velocity,
                    format!("{:.0}", -result.damage),
                );
            }
            if result.killed {
                let Some(miner) = a.combat.as_mut() else {
                    self.simulation_error = Some("Melee attacker statistics are missing".into());
                    return;
                };
                miner.kills += 1;
                self.set_death_side(target_id, attacker_center);
                for velocity in report.experience {
                    self.pickables.add(
                        248,
                        1,
                        target_position.to_array(),
                        Some(velocity.to_array()),
                        None,
                        self.elapsed,
                    );
                }
            }
        }
        if self.config.survival {
            crate::item_damage::active(&mut a.view.inventory, a.view.selected as usize, 1);
        }
        self.save_requested = true;
    }
}
