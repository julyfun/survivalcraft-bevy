//! Health/attack/noise callbacks for server-owned creature behaviors.
use crate::{
    authority::Core, creature_behavior::Voice, creature_fear, creature_navigation,
    locomotion::BodyId, material_audio, protocol::ServerMessage,
};
use bevy::math::Vec3;
#[derive(Clone, Copy)]
pub(crate) enum VoiceCall {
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
    pub(crate) fn emit_creature_tone(
        &mut self,
        tone: Option<(&'static str, f32, f32)>,
        position: Vec3,
    ) {
        self.emit_creature_tone_with_listener(tone, position, None);
    }
    fn emit_creature_tone_with_listener(
        &mut self,
        tone: Option<(&'static str, f32, f32)>,
        position: Vec3,
        listener: Option<(crate::protocol::PlayerId, Vec3)>,
    ) {
        let Some((directory, pitch, minimum)) = tone else {
            return;
        };
        let Some(paths) = creature_fear::data()
            .directories
            .get(directory)
            .or_else(|| crate::creature_behavior::data().directories.get(directory))
        else {
            return;
        };
        let audio = self.blast.material_audio.get_or_insert_with(|| {
            material_audio::State::new(self.config.seed ^ 0x534d5049, self.config.seed ^ 0x534d434c)
        });
        if let Some(sound) =
            audio.select_paths(paths, 1., pitch, position, minimum, self.calendar.game_time)
        {
            self.save_requested = true;
            for &id in &self.connected {
                if let Some(at) = self
                    .players
                    .get(&id)
                    .map(|p| Vec3::from_array(p.view.position))
                    .or_else(|| listener.filter(|(owner, _)| *owner == id).map(|(_, at)| at))
                {
                    self.events.push((
                        id,
                        ServerMessage::MaterialSound(
                            sound.for_listeners_with_delay(std::iter::once(at), false),
                        ),
                    ));
                }
            }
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
        let Some(a) = self.creatures.iter_mut().find(|a| a.view.id == id) else {
            return;
        };
        let seed = self.config.seed ^ id as u32;
        let n = a.navigation.get_or_insert_with(|| {
            creature_navigation::State::new(seed ^ 0x50494c54, seed ^ 0x4c4f434f, a.view.yaw)
        });
        let tone = select_voice(
            &mut n.voice,
            seed ^ 0x564f4943,
            &a.view.model,
            call,
            self.calendar.game_time,
        );
        let position = Vec3::from_array(a.view.position);
        self.emit_creature_tone_with_listener(tone, position, listener);
    }
    pub(crate) fn creature_attacked_by(
        &mut self,
        id: u64,
        attacker: BodyId,
        position: Vec3,
        frame: Option<&crate::creature_chase::Body>,
    ) {
        if let Some(frame) = frame {
            self.call_herd_help(id, frame, 30., false);
        }
        let Some(a) = self.creatures.iter_mut().find(|a| a.view.id == id) else {
            return;
        };
        let run = creature_fear::data()
            .profiles
            .get(&a.view.model)
            .is_some_and(|p| p.run);
        let chase = crate::chase_server::chase_profile(&a.view.model);
        let swim = crate::creature_escape::data()
            .profiles
            .get(&a.view.model)
            .is_some_and(|p| p.swim);
        if !run && chase.is_none() && !swim {
            return;
        }
        let seed = self.config.seed ^ id as u32;
        let navigation = a.navigation.get_or_insert_with(|| {
            creature_navigation::State::new(seed ^ 0x50494c54, seed ^ 0x4c4f434f, a.view.yaw)
        });
        if run {
            navigation
                .fear
                .get_or_insert_with(|| creature_fear::State::new(seed ^ 0x46454152))
                .attacked(attacker, position);
        }
        if swim {
            navigation
                .swim_escape
                .get_or_insert_with(|| crate::creature_escape::Swim::new(seed ^ 0x53574d41))
                .attacked(attacker, position);
        }
        if let (Some(profile), Some(frame)) = (chase, frame) {
            navigation
                .chase
                .get_or_insert_with(|| crate::creature_chase::State::new(seed ^ 0x43484153))
                .attacked(profile, frame);
        }
    }
    pub(crate) fn remove_creature_attacker(&mut self, id: BodyId) {
        let last = self.chase_frame(id);
        for c in &mut self.creatures {
            if let Some(fear) = c.navigation.as_mut().and_then(|n| n.fear.as_mut()) {
                fear.entity_removed(id);
            }
            if let Some(chase) = c.navigation.as_mut().and_then(|n| n.chase.as_mut()) {
                chase.entity_removed(id, last.as_ref());
            }
        }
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
        // Original FlyAway listens at 0.25; RunAway retains its own 1.0 threshold.
        if loudness < 0.25 {
            return;
        }
        // Original broad phase uses eight-metre areas; the final strict radius is 3D.
        let recipients: Vec<_> = self
            .body_space
            .around(position, range)
            .into_iter()
            .filter_map(|id| {
                if Some(id) == source {
                    return None;
                }
                let BodyId::Creature(id) = id else {
                    return None;
                };
                let a = self.creatures.iter().find(|a| a.view.id == id)?;
                let delta = Vec3::from_array(a.body.as_ref()?.position) - position;
                (crate::navigation::dot(delta, delta) < range * range).then_some(id)
            })
            .collect();
        for id in recipients {
            let a = self.creatures.iter_mut().find(|a| a.view.id == id).unwrap();
            let run = creature_fear::data()
                .profiles
                .get(&a.view.model)
                .is_some_and(|p| p.run);
            let fly = crate::creature_escape::data()
                .profiles
                .get(&a.view.model)
                .is_some_and(|p| p.fly);
            if !run && !fly {
                continue;
            }
            let seed = self.config.seed ^ id as u32;
            let n = a.navigation.get_or_insert_with(|| {
                creature_navigation::State::new(seed ^ 0x50494c54, seed ^ 0x4c4f434f, a.view.yaw)
            });
            if run {
                n.fear
                    .get_or_insert_with(|| creature_fear::State::new(seed ^ 0x46454152))
                    .hear(position, loudness);
            }
            if fly {
                n.fly_escape
                    .get_or_insert_with(|| crate::creature_escape::Fly::new(seed ^ 0x464c5941))
                    .hear(a.view.health, loudness);
            }
        }
    }
}
