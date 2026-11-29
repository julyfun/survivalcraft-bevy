//! Server-only bucket/udder and health-event herd callbacks.
use crate::{
    authority::{Actor, Core},
    creature_chase, creature_navigation,
    creature_reactions::VoiceCall,
    locomotion::BodyId,
    material_audio, milking,
    protocol::ServerMessage,
};
use bevy::math::Vec3;

impl Core {
    pub(crate) fn call_herd_help(
        &mut self,
        caller: u64,
        target: &creature_chase::Body,
        time: f32,
        persistent: bool,
    ) {
        let Some(group) = self
            .creatures
            .iter()
            .find(|a| a.view.id == caller)
            .and_then(|a| milking::profile(&a.view.model))
            .and_then(|p| p.herd.as_ref())
        else {
            return;
        };
        // Spawn registration order, no RNG and no per-frame scan. The original
        // does not filter dead bodies here; their brain handles health later.
        for a in &mut self.creatures {
            let Some(herd) = milking::profile(&a.view.model).and_then(|p| p.herd.as_ref()) else {
                continue;
            };
            let position = a.body.as_ref().map_or(a.view.position, |b| b.position);
            let busy = a
                .navigation
                .as_ref()
                .and_then(|n| n.chase.as_ref())
                .is_some_and(|c| c.target.is_some());
            if !milking::recruit(
                &group.name,
                herd,
                crate::chase_server::chase_profile(&a.view.model).is_some(),
                busy,
                (Vec3::from_array(position) - target.position).to_array(),
            ) {
                continue;
            }
            let seed = self.config.seed ^ a.view.id as u32;
            a.navigation
                .get_or_insert_with(|| {
                    creature_navigation::State::new(
                        seed ^ 0x50494c54,
                        seed ^ 0x4c4f434f,
                        a.view.yaw,
                    )
                })
                .chase
                .get_or_insert_with(|| creature_chase::State::new(seed ^ 0x43484153))
                .attack(target, 20., time, persistent);
            self.save_requested = true;
        }
    }
    pub(crate) fn milk_body(&mut self, actor: &mut Actor, id: BodyId, item: u32) {
        let BodyId::Creature(id) = id else { return };
        let Some(udder) = self
            .creatures
            .iter()
            .find(|a| a.view.id == id)
            .and_then(|a| milking::profile(&a.view.model))
            .and_then(|p| p.udder.as_ref())
        else {
            return;
        };
        if let Some(target) = self.actor_chase_frame(actor) {
            self.call_herd_help(id, &target, 20., true);
        }
        let a = self.creatures.iter_mut().find(|a| a.view.id == id).unwrap();
        let mut state = a
            .udder
            .clone()
            .unwrap_or(milking::State { last: udder.last });
        let success = state.milk(udder, self.elapsed);
        if success {
            a.udder = Some(state);
            self.save_requested = true;
        }
        let listener = Some((actor.view.id, Vec3::from_array(actor.view.position)));
        self.creature_voice_with_listener(
            id,
            if success {
                VoiceCall::Idle
            } else {
                VoiceCall::Pain
            },
            listener,
        );
        if success
            && crate::bucket::replace_active(
                &mut actor.view.inventory,
                actor.view.selected as usize,
                item,
                (item & !1023) | 110,
            )
        {
            let position = Vec3::from_array(actor.view.position);
            let sound = self
                .blast
                .material_audio
                .get_or_insert_with(|| {
                    material_audio::State::new(
                        self.config.seed ^ 0x534d5049,
                        self.config.seed ^ 0x534d434c,
                    )
                })
                .fixed(
                    "Audio/Milked".into(),
                    1.,
                    0.,
                    position,
                    2.,
                    self.calendar.game_time,
                );
            for &id in &self.connected {
                let at = self
                    .players
                    .get(&id)
                    .map(|p| Vec3::from_array(p.view.position))
                    .or_else(|| (id == actor.view.id).then_some(position));
                if let Some(at) = at {
                    self.events.push((
                        id,
                        ServerMessage::MaterialSound(
                            sound.for_listeners_with_delay(std::iter::once(at), true),
                        ),
                    ));
                }
            }
        }
    }
}
