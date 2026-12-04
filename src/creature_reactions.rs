//! Creature voice selection and attacker removal at the session boundary.
#[cfg(test)]
use crate::simulation::reactions::Operation;
use crate::{authority::Core, creature_behavior::Voice, creature_fear, locomotion::BodyId};
#[cfg(test)]
use bevy::math::Vec3;
#[derive(Clone, Copy)]
pub enum VoiceCall {
    Idle,
    IdleRecent,
    Pain,
    Attack,
}
pub(crate) fn select_voice(
    voice: &mut Option<Voice>,
    seed: u32,
    template: &str,
    call: VoiceCall,
    time: f64,
) -> Option<(&'static str, f32, f32)> {
    let voice = voice.get_or_insert_with(|| Voice::new(seed));
    match call {
        VoiceCall::Idle | VoiceCall::IdleRecent => voice.idle(
            crate::creature_behavior::data().profiles.get(template)?,
            matches!(call, VoiceCall::IdleRecent),
            time,
        ),
        VoiceCall::Pain | VoiceCall::Attack => {
            let p = creature_fear::data().profiles.get(template)?;
            let (directory, minimum) = if matches!(call, VoiceCall::Pain) {
                (p.pain.as_str(), p.pain_minimum)
            } else {
                (p.attack.as_str(), p.attack_minimum)
            };
            voice.call(directory, minimum, time)
        }
    }
}
impl Core {
    #[cfg(test)]
    fn reaction_request(&mut self, operation: Operation) {
        if self.simulation_error.is_none()
            && let Err(error) = self
                .simulation
                .publish_reaction(self.tick_rules(), operation)
        {
            self.simulation_error = Some(error);
        }
    }
    #[cfg(test)]
    pub(crate) fn creature_attacked_by(
        &mut self,
        id: u64,
        attacker: BodyId,
        position: Vec3,
        frame: Option<&crate::creature_chase::Body>,
    ) {
        self.reaction_request(Operation::Attacked {
            creature: id,
            attacker,
            position,
            frame: frame.cloned(),
        });
    }
    pub(crate) fn remove_creature_attacker(&mut self, id: BodyId) {
        if self.simulation_error.is_none()
            && let Err(error) = self.simulation.forget_attacker(self.tick_rules(), id)
        {
            self.simulation_error = Some(error);
        }
    }
    #[cfg(test)]
    pub(crate) fn make_noise(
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
