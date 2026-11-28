//! CreatureModels phase, after all bodies: shared pose, footsteps and corpse fade.
use crate::{
    authority::Core,
    material_audio,
    protocol::{DT, ServerMessage},
    quadruped::{self, Context, State},
};
use bevy::math::{Quat, Vec3};
impl Core {
    pub(crate) fn creature_idle(&mut self, id: u64) {
        let Some(a) = self.creatures.iter_mut().find(|a| a.view.id == id) else {
            return;
        };
        let Some(profile) = crate::creature_behavior::data().profiles.get(&a.view.model) else {
            return;
        };
        let Some(navigation) = a.navigation.as_mut() else {
            return;
        };
        let voice = navigation.voice.get_or_insert_with(|| {
            crate::creature_behavior::Voice::new(self.config.seed ^ id as u32 ^ 0x564f4943)
        });
        let Some((directory, pitch, minimum)) = voice.idle(profile, false, self.calendar.game_time)
        else {
            return;
        };
        let Some(paths) = crate::creature_behavior::data().directories.get(directory) else {
            return;
        };
        let audio = self.blast.material_audio.get_or_insert_with(|| {
            material_audio::State::new(self.config.seed ^ 0x534d5049, self.config.seed ^ 0x534d434c)
        });
        let position = Vec3::from_array(a.view.position);
        if let Some(sound) =
            audio.select_paths(paths, 1., pitch, position, minimum, self.calendar.game_time)
        {
            self.save_requested = true;
            for &player_id in &self.connected {
                if let Some(player) = self.players.get(&player_id) {
                    self.events.push((
                        player_id,
                        ServerMessage::MaterialSound(sound.for_listeners(std::iter::once(
                            Vec3::from_array(player.view.position),
                        ))),
                    ));
                }
            }
        }
    }
    pub(crate) fn creature_footfall(&mut self, id: u64, loudness: f32) {
        let Some(a) = self.creatures.iter().find(|a| a.view.id == id) else {
            return;
        };
        let Some(body) = a.body.as_ref() else { return };
        let position = Vec3::from_array(body.position);
        let name = crate::footsteps::material(
            self.world
                .value((position + Vec3::Y * 0.1).floor().as_ivec3()),
            body.standing,
            body.immersion_depth,
            body.immersion_fluid == Some(18),
            body.motion.ladder,
        );
        if name.is_empty() {
            return;
        }
        let custom = quadruped::data()
            .profiles
            .get(&a.view.model)
            .and_then(|p| p.custom.get(name))
            .map(String::as_str);
        let seed = self.config.seed;
        let audio = self.blast.material_audio.get_or_insert_with(|| {
            material_audio::State::new(seed ^ 0x534d5049, seed ^ 0x534d434c)
        });
        let sounds = audio
            .footstep(material_audio::Footstep {
                material: name,
                custom,
                wetness: None,
                position,
                loudness,
                clock: self.calendar.game_time,
            })
            .1;
        self.save_requested = true;
        for sound in sounds {
            for &id in &self.connected {
                if let Some(player) = self.players.get(&id) {
                    self.events.push((
                        id,
                        ServerMessage::MaterialSound(sound.for_listeners(std::iter::once(
                            Vec3::from_array(player.view.position),
                        ))),
                    ));
                }
            }
        }
    }
    pub(crate) fn update_quadrupeds(&mut self) {
        for a in &mut self.creatures {
            let Some(profile) = quadruped::data().profiles.get(&a.view.model) else {
                continue;
            };
            let Some(neck) = profile.neck else { continue };
            let Some(body) = a.body.as_ref() else {
                continue;
            };
            let position = Vec3::from_array(body.position);
            if let Some(navigation) = a.navigation.as_mut()
                && let Some(behavior) = navigation.behavior.as_mut()
            {
                behavior.update_look(
                    position,
                    Vec3::from_array(body.profile.size),
                    &mut navigation.motion,
                    DT,
                );
            }
            let forward = Quat::from_rotation_y(a.view.yaw) * Vec3::NEG_Z;
            let v = body.velocity;
            let speed = v[0] * forward.x + v[1] * forward.y + v[2] * forward.z;
            // Legacy residents have already spawned. A real future spawn caller
            // can initialize State with its actual authoritative spawn time.
            let state = a.model_state.get_or_insert_with(|| {
                State::new(
                    self.config.seed ^ a.view.id as u32 ^ 0x51475044,
                    self.elapsed - 2.,
                )
            });
            let crossing = state.update(
                profile,
                &Context {
                    dt: DT,
                    time: self.calendar.game_time,
                    speed,
                    walk_speed: body.profile.walk,
                    slip: body.motion.slip,
                    standing: body.standing.is_some(),
                    immersion: body.immersion_factor,
                    feed: false,
                    attack: false,
                    health: a.view.health,
                    change: a.life.as_ref().map_or(0., |s| s.change),
                    despawn: a.life.as_ref().and_then(|s| s.despawn_time),
                    look: a
                        .navigation
                        .as_ref()
                        .map_or([0.; 2], |n| n.motion.look.to_array()),
                },
                neck,
                self.elapsed,
            );
            a.view.phase = state.view.phase;
            a.view.pose = Some(state.view.clone());
            if !crossing {
                continue;
            }
            let name = crate::footsteps::material(
                self.world
                    .value((position + Vec3::Y * 0.1).floor().as_ivec3()),
                body.standing,
                body.immersion_depth,
                body.immersion_fluid == Some(18),
                body.motion.ladder,
            );
            if name.is_empty() {
                continue;
            }
            let seed = self.config.seed;
            let audio = self.blast.material_audio.get_or_insert_with(|| {
                material_audio::State::new(seed ^ 0x534d5049, seed ^ 0x534d434c)
            });
            let sounds = if state.view.gait == 2 && profile.canter_sound {
                if name == "Water" {
                    continue;
                }
                let pitch = -0.25 + 0.25 * state.random.unit();
                audio
                    .canter(pitch, position, self.calendar.game_time)
                    .into_iter()
                    .collect()
            } else {
                audio
                    .footstep(material_audio::Footstep {
                        material: name,
                        custom: profile.custom.get(name).map(String::as_str),
                        wetness: None,
                        position,
                        loudness: 1.,
                        clock: self.calendar.game_time,
                    })
                    .1
            };
            self.save_requested = true;
            for sound in sounds {
                for &id in &self.connected {
                    if let Some(player) = self.players.get(&id) {
                        self.events.push((
                            id,
                            ServerMessage::MaterialSound(sound.for_listeners(std::iter::once(
                                Vec3::from_array(player.view.position),
                            ))),
                        ));
                    }
                }
            }
        }
    }
}
