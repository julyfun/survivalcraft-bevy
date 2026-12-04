//! Server-only bucket/udder and health-event herd callbacks.
use crate::{
    authority::Core, creature_chase, creature_reactions::VoiceCall, locomotion::BodyId,
    material_audio, milking, protocol::ServerMessage,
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
        self.reaction_request(
            crate::simulation::reactions::Operation::Herd {
                caller,
                target: target.clone(),
                time,
                persistent,
            },
            None,
        );
    }
    pub(crate) fn milk_body(&mut self, player: u64, id: BodyId, item: u32) {
        let BodyId::Creature(id) = id else { return };
        let Some(_) = self
            .creatures()
            .find(|a| a.view.id == id)
            .and_then(|a| milking::profile(a.view.model))
            .and_then(|p| p.udder.as_ref())
        else {
            return;
        };
        if let Some(target) = self.simulation.player_frame(player) {
            self.call_herd_help(id, &target, 20., true);
        }
        let success = match self.simulation.milk_creature(id) {
            Ok(Some(success)) => success,
            Ok(None) => return,
            Err(error) => {
                self.simulation_error = Some(error);
                return;
            }
        };
        self.save_requested |= success;
        let Some(position) = self
            .player(player)
            .map(|p| Vec3::from_array(p.view.position))
        else {
            self.simulation_error = Some("Milking player is missing".into());
            return;
        };
        let listener = None;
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
            && self.interaction_edit(
                player,
                crate::simulation::interactions::Edit::ReplaceSelected {
                    expected: item,
                    value: (item & !1023) | 110,
                },
            )
        {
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
                    self.simulation.time().calendar.game_time,
                );
            for &id in &self.connected {
                let at = self.player(id).map(|p| Vec3::from_array(p.view.position));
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
