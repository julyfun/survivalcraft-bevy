//! Shared authority adapter. Clock, queues and topology stay out of the client.
use crate::{
    authority::{Actor, Core},
    electricity::{self, CellFace},
};
use bevy::math::{IVec3, Vec3};
use std::collections::BTreeSet;
impl Core {
    pub(crate) fn update_electricity(&mut self) {
        use crate::simulation::circuits::Signal;
        let mut begin = Some(self.sim_dt);
        loop {
            match self.simulation.circuit_step(&mut self.world, begin.take()) {
                Ok(Signal::Write(write)) => self.edit(IVec3::from_array(write.cell), write.value),
                Ok(Signal::Complete { save }) => {
                    self.save_requested |= save;
                    return;
                }
                Err(error) => {
                    self.simulation_error = Some(error);
                    return;
                }
            }
        }
    }
    pub(crate) fn discard_electricity(&mut self, retained: &BTreeSet<[i32; 2]>) {
        self.simulation.discard_circuits(retained);
    }
    pub(crate) fn electric_interact(&mut self, a: &Actor, cell: IVec3) -> bool {
        let value = self.world.value(cell);
        let id = value & 1023;
        let pressed = match id {
            141 => {
                self.edit(cell, electricity::set_data(value, (value >> 14) ^ 1));
                true
            }
            142 => {
                let cf = CellFace::new(cell.to_array(), ((value >> 14) & 7) as u8);
                self.simulation.circuit_mut().state.press(cf)
            }
            _ if crate::logic_gates::supported(value)
                || crate::delay_gates::supported(value)
                || crate::stateful_electric::supported(value)
                || crate::signal_converter::supported(value) =>
            {
                self.edit(cell, crate::logic_gates::rotate(value));
                true
            }
            _ => return false,
        };
        if pressed {
            self.electric_click(cell, Some(a));
        }
        true
    }
    fn electric_click(&mut self, cell: IVec3, actor: Option<&Actor>) {
        let sound = self
            .blast
            .material_audio
            .get_or_insert_with(|| {
                crate::material_audio::State::new(
                    self.config.seed ^ 0x534d5049,
                    self.config.seed ^ 0x534d434c,
                )
            })
            .fixed(
                "Audio/Click".into(),
                1.,
                0.,
                cell.as_vec3(),
                2.,
                self.simulation.time().calendar.game_time,
            );
        for &id in &self.connected {
            if let Some(listener) = self
                .player(id)
                .map(|a| a.view.position)
                .or_else(|| actor.filter(|a| id == a.view.id).map(|a| a.view.position))
            {
                self.events.push((
                    id,
                    crate::protocol::ServerMessage::MaterialSound(sound.for_listeners_with_delay(
                        std::iter::once(Vec3::from_array(listener)),
                        true,
                    )),
                ));
            }
        }
    }
    pub(crate) fn electric_projectile_hit(&mut self, cell: IVec3) {
        let value = self.world.value(cell);
        if value & 1023 == 142 {
            let cf = CellFace::new(cell.to_array(), ((value >> 14) & 7) as u8);
            if self.simulation.circuit_mut().state.press(cf) {
                self.electric_click(cell, None);
            }
        }
    }
}

#[cfg(test)]
#[path = "electric_memory_tests.rs"]
mod memory_tests;
