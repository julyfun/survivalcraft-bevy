//! Native callback boundary and original per-creature voice selection.
use crate::{
    authority::Core,
    creature_behavior::Voice,
    creature_fear,
    locomotion::BodyId,
    protocol::ServerMessage,
    simulation::{
        Frame, Rules,
        reactions::{self, Operation},
    },
};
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
    pub(crate) fn reaction_request(
        &mut self,
        operation: Operation,
        listener: Option<(crate::protocol::PlayerId, Vec3)>,
    ) {
        if let Err(error) = self.run_reaction(operation, listener) {
            self.simulation_error = Some(error);
        }
    }
    fn run_reaction(
        &mut self,
        operation: Operation,
        listener: Option<(crate::protocol::PlayerId, Vec3)>,
    ) -> Result<(), String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        let frame = Frame {
            tick: self.tick,
            age: self.elapsed,
            game_time: self.calendar.game_time,
            dt: self.sim_dt,
        };
        let rules = Rules {
            seed: self.config.seed,
            survival: self.config.survival,
            mode: self.mode() as u8,
            mechanics: self.mechanics(),
        };
        let audience = self
            .connected
            .iter()
            .filter_map(|&id| {
                self.players
                    .get(&id)
                    .map(|p| Vec3::from_array(p.view.position))
                    .or_else(|| listener.filter(|(owner, _)| *owner == id).map(|(_, at)| at))
                    .map(|at| (id, at))
            })
            .collect();
        enum Scope {
            All,
            One(usize),
            Audio,
        }
        let (scope, creatures) = match &operation {
            Operation::Voice { creature, .. } => {
                let Some(index) = self.creatures.iter().position(|c| c.view.id == *creature) else {
                    return Ok(());
                };
                (Scope::One(index), vec![self.creatures.remove(index)])
            }
            Operation::Tone { .. } | Operation::Wings { .. } => (Scope::Audio, Vec::new()),
            _ => (Scope::All, std::mem::take(&mut self.creatures)),
        };
        let mut output = self.simulation.reactions(
            frame,
            rules,
            &mut self.body_space,
            reactions::Batch {
                operations: vec![operation],
                creatures,
                audio: self.blast.material_audio.take(),
                audience,
            },
        )?;
        match scope {
            Scope::All => self.creatures = output.creatures,
            Scope::One(index) => {
                let creature = output
                    .creatures
                    .pop()
                    .ok_or("Reaction creature result is missing")?;
                if !output.creatures.is_empty() || index > self.creatures.len() {
                    return Err("Reaction changed resident order".into());
                }
                self.creatures.insert(index, creature);
            }
            Scope::Audio => {}
        }
        self.blast.material_audio = output.audio;
        self.save_requested |= output.events.save;
        for (id, sound) in output.events.sounds {
            self.events.push((id, ServerMessage::MaterialSound(sound)));
        }
        if let Some(error) = output.events.error {
            return Err(error);
        }
        Ok(())
    }
    pub(crate) fn emit_creature_tone(
        &mut self,
        tone: Option<(&'static str, f32, f32)>,
        position: Vec3,
    ) {
        if tone.is_some() {
            self.reaction_request(Operation::Tone { tone, position }, None);
        }
    }
    pub(crate) fn creature_voice(&mut self, id: u64, call: VoiceCall) {
        self.creature_voice_with_listener(id, call, None);
    }
    pub(crate) fn creature_voice_with_listener(
        &mut self,
        id: u64,
        call: VoiceCall,
        listener: Option<(crate::protocol::PlayerId, Vec3)>,
    ) {
        self.reaction_request(Operation::Voice { creature: id, call }, listener);
    }
    pub(crate) fn creature_attacked_by(
        &mut self,
        id: u64,
        attacker: BodyId,
        position: Vec3,
        frame: Option<&crate::creature_chase::Body>,
    ) {
        self.reaction_request(
            Operation::Attacked {
                creature: id,
                attacker,
                position,
                frame: frame.cloned(),
            },
            None,
        );
    }
    pub(crate) fn remove_creature_attacker(&mut self, id: BodyId) {
        let last = self.chase_frame(id);
        self.reaction_request(Operation::Removed { id, last }, None);
    }
    pub(crate) fn creature_pain(&mut self, id: u64) {
        self.creature_voice(id, VoiceCall::Pain);
    }
    pub(crate) fn make_noise(
        &mut self,
        source: Option<BodyId>,
        position: Vec3,
        loudness: f32,
        range: f32,
    ) {
        if loudness >= 0.25 {
            self.reaction_request(
                Operation::Noise {
                    source,
                    position,
                    loudness,
                    range,
                },
                None,
            );
        }
    }
}
