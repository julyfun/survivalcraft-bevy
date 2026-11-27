//! Server-owned material/pitch/clip selection and authoritative listener resolution.
use crate::{
    authority::{Actor, Core},
    material_audio::State,
    protocol::ServerMessage,
};
use bevy::math::Vec3;
impl Core {
    pub(crate) fn impact_sound(
        &mut self,
        actor: &Actor,
        value: u32,
        position: Vec3,
        loudness: f32,
    ) {
        let seed = self.config.seed;
        let audio = self
            .blast
            .material_audio
            .get_or_insert_with(|| State::new(seed ^ 0x534d5049, seed ^ 0x534d434c));
        let sound = audio.impact(value, position, loudness, self.calendar.game_time);
        self.save_requested = true;
        let Some(sound) = sound else {
            return;
        };
        for &id in &self.connected {
            let player = self
                .players
                .get(&id)
                .or_else(|| (id == actor.view.id).then_some(actor));
            if let Some(player) = player {
                let resolved =
                    sound.for_listeners(std::iter::once(Vec3::from_array(player.view.position)));
                self.events
                    .push((id, ServerMessage::MaterialSound(resolved)));
            }
        }
    }
}
