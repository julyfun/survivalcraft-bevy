//! Production melee selection and effects are owned by the shared Core.
use crate::{
    authority::{Actor, Core},
    combat::{self, Attacker, Hit, Strike, Target},
    locomotion::BodyId,
    material_audio,
    noise::Random,
    protocol::ServerMessage,
};
use bevy::math::Vec3;
impl Core {
    pub(crate) fn combat_sound(&mut self, sound: material_audio::Sound, detached: &Actor) {
        for &id in &self.connected {
            if let Some(a) = self
                .players
                .get(&id)
                .or_else(|| (id == detached.view.id).then_some(detached))
            {
                self.events.push((
                    id,
                    ServerMessage::MaterialSound(
                        sound.for_listeners(std::iter::once(Vec3::from_array(a.view.position))),
                    ),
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
        let item = a.view.inventory.item(a.view.selected as usize).unwrap_or(0);
        let profile = &combat::data().profiles["Player"];
        let strength = a.level_factors(self.config.survival).strength;
        let sufficient = crate::miner::level_sufficient(
            (item & 1023) as u16,
            a.view.level,
            !self.config.survival,
            true,
        );
        let Some(swing) = a
            .combat
            .get_or_insert_with(|| {
                combat::Miner::new(self.config.seed ^ a.view.id as u32 ^ 0x4d454c45)
            })
            .hit(&Hit {
                time: self.calendar.game_time,
                item,
                power: profile.power,
                strength,
                target_velocity,
                player: true,
                sufficient,
            })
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
            let audio = self.blast.material_audio.get_or_insert_with(|| {
                material_audio::State::new(
                    self.config.seed ^ 0x534d5049,
                    self.config.seed ^ 0x534d434c,
                )
            });
            let sound = audio.fixed(
                combat::data().swoosh.clone(),
                1.,
                pitch,
                target_position,
                3.,
                self.calendar.game_time,
            );
            self.combat_sound(sound, a);
        }
        let attacker_velocity = Vec3::from_array(a.body.as_ref().unwrap().velocity);
        if !swing.hit {
            self.hit_value(
                hit_point + 0.75 * direction,
                direction + attacker_velocity,
                "Miss".into(),
            );
            return;
        }
        let state = self
            .combat
            .get_or_insert_with(|| combat::Shared::new(self.config.seed));
        let friendly_disabled = matches!(target_id, BodyId::Player(_)) && !state.friendly_fire;
        if friendly_disabled {
            self.events.push((
                a.view.id,
                ServerMessage::VitalNotice {
                    text: "Player-on-player attacks are disabled".into(),
                    blinking: true,
                    notify: true,
                },
            ));
        } else {
            let mut power = swing.power;
            if power > 0.
                && let BodyId::Player(id) = target_id
            {
                power = self.armor_power(id, power);
                power /= self.players[&id]
                    .level_factors(self.config.survival)
                    .resilience;
            }
            let (health, resilience, invulnerable) = match target_id {
                BodyId::Player(id) => (
                    self.players[&id].view.health,
                    crate::health::profile("Player").attack,
                    !self.config.survival,
                ),
                BodyId::Creature(id) => {
                    let c = self.creatures.iter().find(|c| c.view.id == id).unwrap();
                    (
                        c.view.health,
                        crate::health::profile(&c.view.model).attack,
                        false,
                    )
                }
            };
            let body = self.body(target_id).unwrap();
            let mut target = Target {
                health,
                invulnerable,
                resilience,
                mass: body.profile.mass,
                impulse: Vec3::from_array(body.total_impulse),
                stun: body.stun_time,
                cause: None,
            };
            let state = self.combat.as_mut().unwrap();
            let result = combat::attack(
                &mut state.random,
                &mut target,
                &Strike {
                    power,
                    melee: true,
                    direction,
                    attacker: Some(Attacker {
                        mass: a.body.as_ref().unwrap().profile.mass,
                        name: &a.view.name,
                        verbs: &profile.verbs,
                    }),
                    friendly_disabled: false,
                },
            );
            debug_assert!(!result.killed || result.attacked);
            if result.attacked
                && let BodyId::Creature(id) = target_id
            {
                self.creature_attacked(
                    id,
                    BodyId::Player(a.view.id),
                    Vec3::from_array(a.body.as_ref().unwrap().position),
                );
            }
            self.injure_body(
                target_id,
                power / resilience,
                false,
                target.cause.as_deref().unwrap_or(""),
            );
            let body = match target_id {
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
                    target_position,
                    4.,
                    self.calendar.game_time,
                ) {
                    self.combat_sound(sound, a);
                }
            }
            if result.damage > 0. {
                self.hit_value(
                    hit_point + 0.75 * direction,
                    direction + attacker_velocity,
                    format!("{:.0}", -result.damage),
                );
            }
            if result.killed {
                a.combat.as_mut().unwrap().kills += 1;
                if let BodyId::Creature(id) = target_id {
                    let attacker = a.body.as_ref().unwrap();
                    let (min, max) = attacker.bounds();
                    let center = (min + max) / 2.;
                    let c = self.creatures.iter_mut().find(|c| c.view.id == id).unwrap();
                    if let Some(model) = c.model_state.as_mut()
                        && model.view.death == 0.
                    {
                        let (min, max) = c.body.as_ref().unwrap().bounds();
                        let offset = center - (min + max) / 2.;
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
                let encoded = match target_id {
                    BodyId::Player(id) => id << 1,
                    BodyId::Creature(id) => (id << 1) | 1,
                };
                let life = match target_id {
                    BodyId::Player(id) => self.players.get_mut(&id).unwrap().life.as_mut().unwrap(),
                    BodyId::Creature(id) => self
                        .creatures
                        .iter_mut()
                        .find(|c| c.view.id == id)
                        .unwrap()
                        .life
                        .as_mut()
                        .unwrap(),
                };
                let random = life.drop_random.get_or_insert_with(|| {
                    Random::new(self.config.seed ^ encoded as u32 ^ self.tick as u32 ^ 0x44454144)
                });
                for velocity in combat::experience(random, resilience) {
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
