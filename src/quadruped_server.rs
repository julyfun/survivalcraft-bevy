//! CreatureModels phase, after all bodies: shared pose, footsteps and corpse fade.
use crate::{authority::Core, material_audio, protocol::ServerMessage};
use bevy::math::Vec3;
impl Core {
    pub(crate) fn creature_idle(&mut self, id: u64) {
        self.creature_voice(id, crate::creature_reactions::VoiceCall::Idle);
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
        let custom = self
            .simulation
            .model_profiles()
            .quadrupeds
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
}
