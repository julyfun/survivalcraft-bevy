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
        self.deliver_material_sound(actor, sound);
    }
    pub(crate) fn footstep_sound(&mut self, actor: &mut Actor) {
        let body = actor.body.as_ref().expect("integrated body");
        if !actor.footsteps.advance(crate::footsteps::Motion {
            velocity: Vec3::from_array(body.velocity),
            standing_velocity: Vec3::from_array(body.standing_velocity),
            ladder: false, // The production locomotion has no ladder state yet.
            flying: actor.view.flying,
            slip: None,  // SlipSpeed integration remains part of locomotion work.
            speed: 0.48, // Original Player HumanModel template, cycles per metre.
            dt: crate::protocol::DT,
        }) {
            return;
        }
        let position = Vec3::from_array(body.position);
        let sample = (position + Vec3::Y * 0.1).floor().as_ivec3();
        let name = crate::footsteps::material(
            self.world.value(sample),
            body.standing,
            body.immersion_depth,
            body.immersion_fluid == Some(18),
            None,
        );
        if name.is_empty() {
            actor.footsteps.completed(false);
            return;
        }
        let seed = self.config.seed;
        let audio = self
            .blast
            .material_audio
            .get_or_insert_with(|| State::new(seed ^ 0x534d5049, seed ^ 0x534d434c));
        let (accepted, sounds) = audio.footstep(crate::material_audio::Footstep {
            material: name,
            custom: None,
            wetness: Some(actor.vitals.wetness),
            position,
            loudness: 1.,
            clock: self.calendar.game_time,
        });
        actor.footsteps.completed(accepted);
        self.save_requested = true;
        for sound in sounds {
            self.deliver_material_sound(actor, sound);
        }
    }
    fn deliver_material_sound(&mut self, actor: &Actor, sound: crate::material_audio::Sound) {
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
