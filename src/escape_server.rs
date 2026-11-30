//! Server-owned wing clip selection; clients receive ordinary scheduled sounds.
use crate::{authority::Core, material_audio, protocol::ServerMessage};
use bevy::math::Vec3;
impl Core {
    pub(crate) fn creature_wings(&mut self, position: Vec3, pitch: f32) {
        let audio = self.blast.material_audio.get_or_insert_with(|| {
            material_audio::State::new(self.config.seed ^ 0x534d5049, self.config.seed ^ 0x534d434c)
        });
        if let Some(sound) = audio.select_paths(
            &crate::creature_escape::data().wings,
            0.8,
            pitch,
            position,
            3.,
            self.calendar.game_time,
        ) {
            self.save_requested = true;
            for &id in &self.connected {
                if let Some(a) = self.players.get(&id) {
                    self.events.push((
                        id,
                        ServerMessage::MaterialSound(sound.for_listeners_with_delay(
                            std::iter::once(Vec3::from_array(a.view.position)),
                            true,
                        )),
                    ));
                }
            }
        }
    }
}
