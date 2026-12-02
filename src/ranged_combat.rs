//! Owned projectile hits use the same combat rule kernel as melee.
use crate::{
    authority::Core,
    combat::{self, Attacker, Strike, Target},
    locomotion::BodyId,
    noise::Random,
    protocol::ServerMessage,
};
use bevy::math::Vec3;
impl Core {
    pub(crate) fn ranged_attack(
        &mut self,
        target_id: BodyId,
        owner: BodyId,
        point: Vec3,
        direction: Vec3,
        mut power: f32,
    ) {
        let (name, verbs, source_body) = match owner {
            BodyId::Player(id) => {
                let Some(a) = self.players.get(&id) else {
                    return;
                };
                let Some(body) = a.body.clone() else {
                    return;
                };
                (
                    a.view.name.clone(),
                    combat::data().profiles["Player"].verbs.clone(),
                    body,
                )
            }
            BodyId::Creature(id) => {
                let Some(c) = self.creatures.iter().find(|c| c.view.id == id) else {
                    return;
                };
                let Some(body) = c.body.clone() else {
                    return;
                };
                let profile = &combat::data().profiles[&c.view.model];
                (c.view.model.clone(), profile.verbs.clone(), body)
            }
        };
        // Original RangedHits counts an actual fast body collision even if PVP/invulnerability blocks damage.
        if let BodyId::Player(id) = owner {
            self.players
                .get_mut(&id)
                .unwrap()
                .ranged
                .get_or_insert_default()
                .hits += 1;
        }
        let shared = self
            .combat
            .get_or_insert_with(|| combat::Shared::new(self.config.seed));
        if matches!((owner, target_id), (BodyId::Player(_), BodyId::Player(_)))
            && (!shared.friendly_fire
                || self.world_rules.as_ref().is_some_and(|r| !r.friendly_fire))
        {
            if let BodyId::Player(id) = owner {
                self.events.push((
                    id,
                    ServerMessage::WeaponNotice(crate::weapon_aim::Notice::PvpDisabled),
                ));
            }
            return;
        }
        if power > 0.
            && let BodyId::Player(id) = target_id
        {
            power = self.armor_power(id, power);
            power /= self.players[&id]
                .level_factors(self.mode() as u8)
                .resilience;
        }
        let (health, resilience, invulnerable) = match target_id {
            BodyId::Player(id) => (
                self.players[&id].view.health,
                self.simulation.health_profile("Player").attack,
                !self.config.survival,
            ),
            BodyId::Creature(id) => {
                let c = self.creatures.iter().find(|c| c.view.id == id).unwrap();
                (
                    c.view.health,
                    self.simulation.health_profile(&c.view.model).attack,
                    false,
                )
            }
        };
        let body = self.body(target_id).unwrap();
        let position = Vec3::from_array(body.position);
        let mut target = Target {
            health,
            resilience,
            invulnerable,
            mass: body.profile.mass,
            impulse: Vec3::from_array(body.total_impulse),
            stun: body.stun_time,
            cause: None,
        };
        let result = combat::attack(
            &mut self.combat.as_mut().unwrap().random,
            &mut target,
            &Strike {
                power,
                melee: false,
                direction,
                attacker: Some(Attacker {
                    mass: source_body.profile.mass,
                    name: &name,
                    verbs: &verbs,
                }),
                friendly_disabled: false,
            },
        );
        self.injure_body(
            target_id,
            power / resilience,
            false,
            target.cause.as_deref().unwrap_or(""),
        );
        if result.attacked {
            self.sleep_attacked(target_id);
            if let BodyId::Creature(id) = target_id {
                let frame = match owner {
                    BodyId::Player(player) => self.actor_chase_frame(&self.players[&player]),
                    BodyId::Creature(creature) => self
                        .creatures
                        .iter()
                        .find(|c| c.view.id == creature)
                        .and_then(|c| self.creature_chase_frame(c)),
                };
                self.creature_attacked_by(
                    id,
                    owner,
                    Vec3::from_array(source_body.position),
                    frame.as_ref(),
                );
            }
        }
        match target_id {
            BodyId::Player(id) => {
                let b = self.players.get_mut(&id).unwrap().body.as_mut().unwrap();
                b.total_impulse = target.impulse.to_array();
                b.stun_time = target.stun;
            }
            BodyId::Creature(id) => {
                let b = self
                    .creatures
                    .iter_mut()
                    .find(|c| c.view.id == id)
                    .unwrap()
                    .body
                    .as_mut()
                    .unwrap();
                b.total_impulse = target.impulse.to_array();
                b.stun_time = target.stun;
            }
        }
        if let Some(pitch) = result.body_pitch
            && let Some(sound) = self
                .blast
                .material_audio
                .get_or_insert_with(|| {
                    crate::material_audio::State::new(
                        self.config.seed ^ 0x534d5049,
                        self.config.seed ^ 0x534d434c,
                    )
                })
                .select_paths(
                    &combat::data().body_sounds,
                    1.,
                    pitch,
                    position,
                    4.,
                    self.calendar.game_time,
                )
        {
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
        if matches!(owner, BodyId::Player(_)) && result.damage > 0. {
            self.hit_value(
                point + 0.75 * direction,
                direction + Vec3::from_array(source_body.velocity),
                format!("{:.0}", -result.damage),
            );
        }
        if result.killed
            && let BodyId::Player(id) = owner
        {
            self.players
                .get_mut(&id)
                .unwrap()
                .ranged
                .get_or_insert_default()
                .kills += 1;
            let (min, max) = source_body.bounds();
            self.set_death_side(target_id, (min + max) / 2.);
            let encoded = match target_id {
                BodyId::Player(id) => id << 1,
                BodyId::Creature(id) => (id << 1) | 1,
            };
            let seed = self.config.seed ^ encoded as u32 ^ self.tick as u32 ^ 0x44454144;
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
            let random = life.drop_random.get_or_insert_with(|| Random::new(seed));
            let experience = combat::experience(random, resilience);
            for velocity in experience {
                self.pickables.add(
                    248,
                    1,
                    position.to_array(),
                    Some(velocity.to_array()),
                    None,
                    self.elapsed,
                );
            }
        }
        self.save_requested = true;
    }
}
