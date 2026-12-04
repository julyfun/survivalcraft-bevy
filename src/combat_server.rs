//! Server-owned melee selection and presentation; ECS owns damage transactions.
use crate::{
    authority::{Actor, Core},
    locomotion::BodyId,
    material_audio,
    protocol::ServerMessage,
    simulation::{Frame, Rules, melee, strikes},
};
use bevy::math::Vec3;
impl Core {
    pub(crate) fn combat_sound(&mut self, sound: material_audio::Sound, detached: Option<&Actor>) {
        for &id in &self.connected {
            if let Some(a) = self.player(id).map(|a| a.view.position).or_else(|| {
                detached
                    .filter(|actor| actor.view.id == id)
                    .map(|a| a.view.position)
            }) {
                self.events.push((
                    id,
                    ServerMessage::MaterialSound(
                        sound.for_listeners_with_delay(std::iter::once(Vec3::from_array(a)), false),
                    ),
                ));
            }
        }
    }
    pub(crate) fn hit_value(&mut self, position: Vec3, velocity: Vec3, text: String) {
        let value = match self
            .simulation
            .hit_value(self.config.seed, position, velocity, text)
        {
            Ok(value) => value,
            Err(error) => {
                self.simulation_error = Some(error);
                return;
            }
        };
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
        if let Some(sound) = audio.select_paths(
            paths,
            1.,
            pitch,
            position,
            4.,
            self.simulation.time().calendar.game_time,
        ) {
            self.combat_sound(sound, detached);
        }
    }
    pub(crate) fn player_melee(
        &mut self,
        actor: Actor,
        request: melee::Request,
    ) -> Result<Actor, String> {
        let id = actor.view.id;
        if let Some(error) = &self.simulation_error {
            let error = error.clone();
            self.put_player(id, actor);
            return Err(error);
        }
        if request.target == BodyId::Player(id) || self.body(request.target).is_none() {
            return Ok(actor);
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
        self.simulation
            .return_player(actor, self.connected.contains(&id))?;
        let mut ids = vec![id];
        match request.target {
            BodyId::Player(target) => {
                if self.player(target).is_none() {
                    return Err("Melee target disappeared".into());
                }
                ids.push(target);
            }
            BodyId::Creature(target) => {
                if self.simulation.creature(target).is_none() {
                    return Err("Melee creature disappeared".into());
                }
            }
        }
        let players = crate::simulation::players::Input::active(ids);
        let output = self.simulation.melee(
            rules,
            frame,
            melee::Batch {
                requests: vec![request],
                players,
                creatures: crate::simulation::residents::CreatureInput::Residents,
                policy: strikes::Policy {
                    friendly_fire: self.world_rules.as_ref().is_none_or(|r| r.friendly_fire),
                },
            },
        )?;
        let actor = self
            .simulation
            .detach_player(id)?
            .ok_or("Melee source result is missing")?;
        self.simulation.sort_creatures();
        let report = output
            .events
            .results
            .into_iter()
            .next()
            .ok_or_else(|| "Melee result is missing".to_owned())
            .and_then(|r| r);
        let mut report = match report {
            Ok(report) => report,
            Err(error) => {
                self.put_player(id, actor);
                return Err(error);
            }
        };
        let request = report.request;
        let Some(attempt) = report.attempt else {
            return Ok(actor);
        };
        if attempt.swing.insufficient {
            let name = self
                .catalog
                .blocks
                .get(&((attempt.item & 1023) as u16))
                .map_or("tool", |b| b.name.as_str());
            self.events.push((
                id,
                ServerMessage::VitalNotice {
                    text: format!("Must be level {} to use {name}", attempt.required_level),
                    blinking: true,
                    notify: true,
                },
            ));
            return Ok(actor);
        }
        if let Some(pitch) = attempt.swing.swoosh {
            let seed = self.config.seed;
            let audio = self.blast.material_audio.get_or_insert_with(|| {
                material_audio::State::new(seed ^ 0x534d5049, seed ^ 0x534d434c)
            });
            let sound = audio.fixed(
                self.simulation.combat_profiles().data().swoosh.clone(),
                1.,
                pitch,
                attempt.target_position,
                3.,
                self.simulation.time().calendar.game_time,
            );
            self.combat_sound(sound, Some(&actor));
        }
        if !attempt.swing.hit {
            self.hit_value(
                request.point + 0.75 * request.direction,
                request.direction + attempt.source_velocity,
                "Miss".into(),
            );
            return Ok(actor);
        }
        let Some(mut damage) = report.damage.take() else {
            return Ok(actor);
        };
        self.strike_effects(&mut damage);
        if damage.blocked {
            self.events.push((
                id,
                ServerMessage::VitalNotice {
                    text: "Player-on-player attacks are disabled".into(),
                    blinking: true,
                    notify: true,
                },
            ));
        } else {
            debug_assert!(!damage.outcome.killed || damage.outcome.attacked);
            if damage.outcome.attacked
                && let BodyId::Creature(target) = request.target
            {
                let frame = self.actor_chase_frame(&actor);
                self.creature_attacked_by(
                    target,
                    BodyId::Player(id),
                    attempt.source_position,
                    frame.as_ref(),
                );
            }
            if let Some(pitch) = damage.outcome.body_pitch {
                self.body_hit_sound(pitch, attempt.target_position, Some(&actor));
            }
            if damage.outcome.damage > 0. {
                self.hit_value(
                    request.point + 0.75 * request.direction,
                    request.direction + attempt.source_velocity,
                    format!("{:.0}", -damage.outcome.damage),
                );
            }
            if damage.outcome.killed {
                self.set_death_side(request.target, attempt.source_center);
                for velocity in damage.experience {
                    self.simulation.add_pickable(
                        248,
                        1,
                        attempt.target_position.to_array(),
                        Some(velocity.to_array()),
                        None,
                        self.simulation.time().elapsed,
                    );
                }
            }
        }
        self.save_requested = true;
        Ok(actor)
    }
}
