//! Shared authority adapter. Clock, queues and topology stay out of the client.
use crate::{
    authority::{Actor, Core},
    electricity::{self, CellFace, World},
    terrain::key,
};
use bevy::math::{IVec3, Vec3};
use std::collections::BTreeSet;
#[derive(Default)]
pub struct Runtime {
    pub state: electricity::State,
    chunks: BTreeSet<[i32; 2]>,
    pub indexed_cells: u64,
    pub evaluated: u64,
    pub detached: bool,
}
struct Environment<'a> {
    core: &'a mut Core,
}
pub(crate) fn supported_by(value: u32, support: u32, face: usize, valid_cell: bool) -> bool {
    let p = crate::thermal::properties(support);
    if matches!(value & 1023, 133 | 138) {
        // Wire domains and batteries use the block-wide IsTransparent field.
        p.collidable && !p.transparent
    } else {
        // Mounted elements query a face and allow the top of fences.
        !valid_cell
            || (p.collidable && !crate::ladders::face_transparent(support, face).unwrap_or(true))
            || (face == 4 && crate::electric_shapes::fence(support))
    }
}
impl World for Environment<'_> {
    fn value(&self, point: [i32; 3]) -> u32 {
        let p = IVec3::from_array(point);
        if !(0..256).contains(&p.y) || !self.core.world.chunks.contains_key(&key(p)) {
            return 0;
        }
        self.core.world.value(p)
    }
    fn loaded(&self, point: [i32; 3]) -> bool {
        self.core
            .world
            .chunks
            .contains_key(&key(IVec3::from_array(point)))
    }
    fn change(&mut self, point: [i32; 3], value: u32) {
        self.core.edit(IVec3::from_array(point), value)
    }
}
impl Core {
    pub(crate) fn electric_support_changed(&mut self, cell: IVec3, value: u32) -> bool {
        const NORMALS: [IVec3; 6] = [
            IVec3::Z,
            IVec3::X,
            IVec3::NEG_Z,
            IVec3::NEG_X,
            IVec3::Y,
            IVec3::NEG_Y,
        ];
        let valid = |face: usize| {
            let p = cell - NORMALS[face];
            let support = self.world.value(p);
            supported_by(value, support, face, (0..256).contains(&p.y))
        };
        let next = match value & 1023 {
            133 => {
                let old = value >> 14 & 63;
                let mut mask = old;
                for face in 0..6 {
                    if mask & (1 << face) != 0 && !valid(face) {
                        mask &= !(1 << face)
                    }
                }
                if old == mask {
                    return false;
                }
                if mask == 0 {
                    0
                } else {
                    electricity::set_data(value, ((value >> 14) & !63) | mask)
                }
            }
            id if matches!(id, 138 | 139 | 141 | 142)
                || crate::logic_gates::supported(value)
                || crate::delay_gates::supported(value)
                || crate::stateful_electric::supported(value)
                || crate::signal_converter::supported(value) =>
            {
                let face = electricity::mounted_face(value) as usize;
                if face > 5 || valid(face) {
                    return false;
                }
                0
            }
            _ => return false,
        };
        self.spread
            .destroy(&mut self.world, &self.catalog, cell, next);
        true
    }
    pub(crate) fn update_electricity(&mut self) {
        // Scan each loaded chunk once. Subsequent edits arrive through normal
        // terrain notifications; settled circuits never poll every element.
        let new: Vec<_> = self
            .world
            .chunks
            .keys()
            .filter(|k| !self.electricity.chunks.contains(&k.to_array()))
            .copied()
            .collect();
        for chunk in new {
            self.electricity.chunks.insert(chunk.to_array());
            for x in 0..16 {
                for z in 0..16 {
                    for (y, &id) in self.world.column(chunk, x, z).iter().enumerate() {
                        self.electricity.indexed_cells += 1;
                        if electricity::supported(u32::from(id)) {
                            self.electricity.state.changed([
                                chunk.x * 16 + x,
                                y as i32,
                                chunk.y * 16 + z,
                            ])
                        }
                    }
                }
            }
        }
        let mut runtime = std::mem::take(&mut self.electricity);
        self.electricity.detached = true;
        let dt = self.sim_dt;
        runtime.state.update(&mut Environment { core: self }, dt);
        runtime.evaluated += runtime.state.simulated as u64;
        // Normal ChangeCell callbacks executed while the state was detached.
        // Feed them to the next update, matching the terrain notification phase.
        for (p, reset) in self.electricity.state.drain_notifications() {
            runtime.state.notify(p, reset)
        }
        if runtime.state.persistent.take_dirty() {
            self.save_requested = true;
        }
        self.electricity = runtime;
    }
    pub(crate) fn discard_electricity(&mut self, retained: &BTreeSet<[i32; 2]>) {
        let removed: BTreeSet<_> = self
            .electricity
            .chunks
            .difference(retained)
            .copied()
            .collect();
        if removed.is_empty() {
            return;
        }
        self.electricity.chunks.retain(|k| retained.contains(k));
        let points: Vec<_> = self
            .electricity
            .state
            .by_face
            .keys()
            .filter(|cf| removed.contains(&[cf.cell[0] >> 4, cf.cell[2] >> 4]))
            .map(|cf| cf.cell)
            .collect();
        for point in points {
            self.electricity.state.changed(point)
        }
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
                self.electricity.state.press(cf)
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
                self.calendar.game_time,
            );
        for &id in &self.connected {
            if let Some(listener) = self
                .players
                .get(&id)
                .or_else(|| actor.filter(|a| id == a.view.id))
            {
                self.events.push((
                    id,
                    crate::protocol::ServerMessage::MaterialSound(sound.for_listeners_with_delay(
                        std::iter::once(Vec3::from_array(listener.view.position)),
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
            if self.electricity.state.press(cf) {
                self.electric_click(cell, None);
            }
        }
    }
}

#[cfg(test)]
#[path = "electric_memory_tests.rs"]
mod memory_tests;
