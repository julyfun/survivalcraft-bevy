//! Transport-facing intents and effects for ECS-owned feeding and disease.
use crate::{authority::Core, inventory::Slot, protocol::ServerMessage};
use bevy::math::Vec3;
impl Core {
    pub(crate) fn physiology_sound(
        &mut self,
        directory: &str,
        pitch: f32,
        position: [f32; 3],
        minimum: f32,
    ) {
        let paths = match crate::feeding_audio::paths(directory) {
            Ok(Some(paths)) => paths,
            Ok(None) => {
                self.simulation_error =
                    Some(format!("Unknown physiology sound directory: {directory}"));
                return;
            }
            Err(error) => {
                self.simulation_error = Some(error);
                return;
            }
        };
        let audio = self.blast.material_audio.get_or_insert_with(|| {
            crate::material_audio::State::new(
                self.config.seed ^ 0x534d5049,
                self.config.seed ^ 0x534d434c,
            )
        });
        if let Some(sound) = audio.select_paths(
            paths,
            1.,
            pitch,
            Vec3::from_array(position),
            minimum,
            self.simulation.time().calendar.game_time,
        ) {
            for &id in &self.connected {
                if let Some(actor) = self.players.get(&id) {
                    self.events.push((
                        id,
                        ServerMessage::MaterialSound(sound.for_listeners_with_delay(
                            std::iter::once(Vec3::from_array(actor.view.position)),
                            false,
                        )),
                    ));
                }
            }
            self.save_requested = true;
        }
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "existing observed-slot clothing intent envelope"
    )]
    pub(crate) fn clothing_move(
        &mut self,
        id: u64,
        from: u8,
        to: u8,
        source: Slot,
        target: Slot,
        single: bool,
        split: bool,
    ) -> Result<(), String> {
        self.run_gear(crate::simulation::physiology::Request {
            player: id,
            operation: crate::simulation::physiology::Operation::Transfer(
                crate::simulation::physiology::Transfer {
                    from: usize::from(from),
                    to: usize::from(to),
                    source,
                    target,
                    single,
                    split,
                },
            ),
        })?;
        self.save_requested = true;
        Ok(())
    }
    pub(crate) fn update_sickness(&mut self) {
        if let Err(error) = self.run_player_update(crate::simulation::physiology::Pass::Sickness) {
            self.simulation_error = Some(error);
        }
    }
}
