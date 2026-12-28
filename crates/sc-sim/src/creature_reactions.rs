//! Creature voice selection and attacker removal at the session boundary.
use crate::simulation::reactions::Operation;
use crate::authority::Core;
use sc_world::{
    creatures::behavior::Voice,
    creatures::CreatureDefs,
    locomotion::BodyId,
};
use bevy::math::Vec3;
#[derive(Clone, Copy)]
pub enum VoiceCall {
    Idle,
    IdleRecent,
    Pain,
    Attack,
}
pub fn select_voice(
    defs: &CreatureDefs,
    voice: &mut Option<Voice>,
    seed: u32,
    template: &str,
    call: VoiceCall,
    time: f64,
) -> Option<(String, f32, f32)> {
    let voice = voice.get_or_insert_with(|| Voice::new(seed));
    let (directory, pitch, minimum) = match call {
        VoiceCall::Idle | VoiceCall::IdleRecent => voice.idle(
            defs.behavior.get(template)?,
            matches!(call, VoiceCall::IdleRecent),
            time,
        )?,
        VoiceCall::Pain | VoiceCall::Attack => {
            let p = defs.fear.get(template)?;
            let (directory, minimum) = if matches!(call, VoiceCall::Pain) {
                (p.pain.as_str(), p.pain_minimum)
            } else {
                (p.attack.as_str(), p.attack_minimum)
            };
            voice.call(directory, minimum, time)?
        }
    };
    Some((directory.to_owned(), pitch, minimum))
}
impl Core {
    fn reaction_request(&mut self, operation: Operation) {
        if self.simulation_error.is_none()
            && let Err(error) = self
                .simulation
                .publish_reaction(self.tick_rules(), operation)
        {
            self.simulation_error = Some(error);
        }
    }
    pub fn creature_attacked_by(
        &mut self,
        id: u64,
        attacker: BodyId,
        position: Vec3,
        frame: Option<&sc_world::creatures::chase::Body>,
    ) {
        self.reaction_request(Operation::Attacked {
            creature: id,
            attacker,
            position,
            frame: frame.cloned(),
        });
    }
    pub fn remove_creature_attacker(&mut self, id: BodyId) {
        if self.simulation_error.is_none()
            && let Err(error) = self.simulation.forget_attacker(self.tick_rules(), id)
        {
            self.simulation_error = Some(error);
        }
    }
    pub fn make_noise(
        &mut self,
        source: Option<BodyId>,
        position: Vec3,
        loudness: f32,
        range: f32,
    ) {
        if loudness >= 0.25 {
            self.reaction_request(Operation::Noise {
                source,
                position,
                loudness,
                range,
            });
        }
    }
}
