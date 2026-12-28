//! Held chips reference immutable program images. Placed chips have independent writable memory.
use super::*;
use crate::simulation::{circuits::Runtime, interactions::ParameterEdit};
use sc_world::electric_parameter::program_size;

const MAX_PROGRAMS: usize = (1 << 18) - 1;

impl Runtime {
    pub(super) fn restore_programs(
        &mut self,
        programs: Vec<([i32; 3], Vec<u8>)>,
        items: Vec<Vec<u8>>,
    ) -> Result<(), String> {
        let valid = |data: &[u8]| matches!(data.len(), 16 | 256) && data.iter().all(|v| *v <= 15);
        if items.len() > MAX_PROGRAMS || items.iter().any(|data| !valid(data)) {
            return Err("Invalid item program".into());
        }
        for (cell, data) in programs {
            if !valid(&data) || self.state.programs.insert(cell, data).is_some() {
                return Err("Invalid placed program".into());
            }
        }
        self.item_programs = items;
        Ok(())
    }

    pub(crate) fn item_program(&self, value: u32) -> Result<&[u8], String> {
        let index = (value >> 14) as usize;
        if index == 0 {
            return Ok(&[]);
        }
        self.item_programs
            .get(index - 1)
            .filter(|data| Some(data.len()) == program_size(value))
            .map(Vec::as_slice)
            .ok_or_else(|| "program:invalid".into())
    }

    pub(crate) fn store_program(&mut self, data: Vec<u8>) -> Result<u32, String> {
        if data.iter().all(|v| *v == 0) {
            return Ok(0);
        }
        if let Some(index) = self.item_programs.iter().position(|p| *p == data) {
            return Ok(index as u32 + 1);
        }
        if self.item_programs.len() >= MAX_PROGRAMS {
            return Err("program:full".into());
        }
        self.item_programs.push(data);
        Ok(self.item_programs.len() as u32)
    }
}

impl Core {
    pub(super) fn read_program(
        &self,
        player: PlayerId,
        target: &EditTarget,
    ) -> Result<Vec<u8>, String> {
        let size = program_size(target.value()).ok_or("program:invalid")?;
        let circuit = self.simulation.circuit();
        let data = match target {
            EditTarget::Block(target) => {
                self.simulation.check_block_parameter(&ParameterEdit {
                    player,
                    target,
                    parameter: Parameter::Program(0),
                })?;
                circuit
                    .state
                    .programs
                    .get(&target.cell)
                    .map_or(&[][..], Vec::as_slice)
            }
            EditTarget::Item { slot, expected } => {
                let inventory = self.player(player).ok_or("Unknown player")?.view.inventory;
                if usize::from(*slot) >= sc_world::inventory::SLOTS
                    || expected.count == 0
                    || inventory.slot(usize::from(*slot)) != *expected
                {
                    return Err("program:changed".into());
                }
                circuit.item_program(expected.value)?
            }
        };
        match data.len() {
            0 => Ok(vec![0; size]),
            n if n == size => Ok(data.to_vec()),
            _ => Err("program:invalid".into()),
        }
    }

    pub(super) fn edit_program(
        &mut self,
        player: PlayerId,
        target: EditTarget,
        expected: Vec<u8>,
        data: Vec<u8>,
    ) -> Result<(), String> {
        if Some(data.len()) != program_size(target.value()) || data.iter().any(|v| *v > 15) {
            return Err("program:invalid".into());
        }
        if self.read_program(player, &target)? != expected {
            return Err("program:changed".into());
        }
        if expected == data {
            return Ok(());
        }
        match target {
            EditTarget::Item { .. } => {
                let index = self.simulation.circuit_mut().store_program(data)?;
                self.edit_parameter(player, target, Parameter::Program(index))
            }
            EditTarget::Block(target) => {
                use sc_electric::electricity::{CellFace, mounted_face};
                let mut circuit = self.simulation.circuit_mut();
                circuit.state.programs.insert(target.cell, data);
                circuit
                    .state
                    .queue_cell(CellFace::new(target.cell, mounted_face(target.value)));
                self.simulation.request_save(true);
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(directory: &tempfile::TempDir) -> Core {
        Core::open(
            Config {
                seed: 42,
                flat: true,
                survival: true,
                natural_spawning: false,
                save: directory.path().join("programs.json"),
                source: None,
            },
            Catalog::load(std::path::Path::new("assets")).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn sign_text_survives_reload_and_clears_when_removed() {
        let directory = tempfile::tempdir().unwrap();
        let mut core = open(&directory);
        let (id, _) = core.join("Owner".into(), None).unwrap();
        core.simulation
            .configure_player(id, |actor| {
                actor.view.position = [0.5, 80.5, 0.];
                actor.view.yaw = 0.;
                actor.view.pitch = 0.;
            })
            .unwrap();
        let cell = IVec3::new(0, 80, -2);
        core.edit(cell - IVec3::Z, 3);
        core.edit(cell, 98);
        let edit = |core: &mut Core, seq, text| {
            core.command(
                id,
                seq,
                core.tick(),
                Intent::EditSign {
                    target: Target {
                        cell: cell.to_array(),
                        value: 98,
                        revision: core.simulation.chunk_revisions()[&key(cell)],
                    },
                    expected: Default::default(),
                    text: Box::new(text),
                },
            )
        };
        let mut text = sc_world::sign::SignData {
            lines: ["向前".into(), String::new(), "North".into(), "北".into()],
            colors: [[0, 0, 0], [0, 0, 0], [0, 0, 128], [128, 0, 0]],
            url: "https://example.org/".into(),
        };
        text.lines[1] = "过".repeat(17);
        assert_eq!(edit(&mut core, 1, text.clone()).unwrap_err(), "sign:invalid");
        text.lines[1].clear();
        edit(&mut core, 2, text.clone()).unwrap();
        assert_eq!(edit(&mut core, 3, Default::default()).unwrap_err(), "sign:changed");
        core.save().unwrap();
        drop(core);
        let mut core = open(&directory);
        assert_eq!(
            core.simulation.terrain().nearby_signs(cell.as_vec3()),
            vec![(cell.to_array(), text)]
        );
        core.destroy(cell, 0);
        assert!(core.simulation.terrain().signs.is_empty());
    }

    #[test]
    fn dispenser_actions_use_the_open_container_and_latest_settings() {
        use DispenserAction::{Dispense, Shoot, ToggleDrops};
        let directory = tempfile::tempdir().unwrap();
        let mut core = open(&directory);
        let (id, _) = core.join("Owner".into(), None).unwrap();
        let cell = IVec3::new(0, 80, -5);
        let value = 216 | (5 << 14);
        core.edit(cell, value);
        assert!(core.add_chest(cell).unwrap().add(0, 3, 4));
        let target = BenchTarget {
            cell: cell.to_array(),
            identity: core.simulation.chest(&cell.to_array()).unwrap().identity,
        };
        let revision = core.simulation.chunk_revisions()[&key(cell)];
        core.simulation
            .configure_player(id, |actor| {
                actor.view.position = [0.5, 80.5, 0.];
                actor.view.yaw = 0.;
                actor.view.pitch = 0.;
                actor.view.inventory = Inventory::default();
                actor.input = Input {
                    active: true,
                    use_item: true,
                    target: Some(Target {
                        cell: cell.to_array(),
                        value,
                        revision,
                    }),
                    ..Default::default()
                };
            })
            .unwrap();
        let edit = |core: &mut Core, seq, target, action| {
            core.command(
                id,
                seq,
                core.tick(),
                Intent::EditDispenser { target, action },
            )
        };
        assert!(edit(&mut core, 1, target.clone(), Shoot).is_err());
        assert!(core.interact_player(id).unwrap());
        let mut stale = target.clone();
        stale.identity += 1;
        assert!(edit(&mut core, 2, stale, Shoot).is_err());
        for (seq, action, flags) in [
            (3, Shoot, 8),
            (4, ToggleDrops, 24),
            (5, Dispense, 16),
            (6, ToggleDrops, 0),
        ] {
            edit(&mut core, seq, target.clone(), action).unwrap();
            assert_eq!(core.simulation.terrain().value(cell), value | (flags << 14));
        }
        let chest = core.simulation.chest(&target.cell).unwrap();
        assert_eq!(chest.identity, target.identity);
        assert_eq!(chest.slot(0).count, 4);
        core.edit(cell + IVec3::Z, 3);
        assert!(edit(&mut core, 7, target, Shoot).is_err());
        core.edit(cell + IVec3::Z, 0);
        core.edit(cell, 45);
        let chest = BenchTarget {
            cell: cell.to_array(),
            identity: core.simulation.chest(&cell.to_array()).unwrap().identity,
        };
        core.simulation
            .configure_player(id, |actor| actor.open_bench = Some(chest.cell))
            .unwrap();
        assert_eq!(
            edit(&mut core, 8, chest, Shoot).unwrap_err(),
            "dispenser:invalid"
        );
        assert_eq!(core.simulation.terrain().value(cell), 45);
    }

    #[test]
    fn program_edits_are_validated_independent_and_persistent() {
        let directory = tempfile::tempdir().unwrap();
        let mut core = open(&directory);
        let (id, _) = core.join("Owner".into(), None).unwrap();
        core.simulation
            .configure_player(id, |actor| {
                actor.view.position = [0.5, 80.5, 0.];
                actor.view.yaw = 0.;
                actor.view.pitch = 0.;
                actor.view.inventory = Inventory::default();
                assert!(actor.view.inventory.add_slot(0, 186, 2));
            })
            .unwrap();
        let slot = |core: &Core| EditTarget::Item {
            slot: 0,
            expected: core.player(id).unwrap().view.inventory.slot(0),
        };
        let blank = slot(&core);
        let zeros = vec![0; 256];
        core.command(
            id,
            1,
            core.tick(),
            Intent::ReadProgram {
                target: blank.clone(),
            },
        )
        .unwrap();
        assert!(core.simulation.outbox().iter().any(|(recipient, message)| {
            *recipient == id
                && matches!(message, ServerMessage::Program { target, data }
                if *target == blank && *data == zeros)
        }));
        for invalid in [vec![0; 16], vec![16; 256]] {
            assert_eq!(
                core.edit_program(id, blank.clone(), zeros.clone(), invalid)
                    .unwrap_err(),
                "program:invalid"
            );
        }
        let mut data = zeros.clone();
        data[255] = 11;
        core.command(
            id,
            2,
            core.tick(),
            Intent::EditProgram {
                target: blank.clone(),
                expected: zeros,
                data: data.clone(),
            },
        )
        .unwrap();
        assert_eq!(
            core.read_program(id, &blank).unwrap_err(),
            "program:changed"
        );
        let held = slot(&core);
        assert_eq!(core.player(id).unwrap().view.inventory.slot(0).count, 2);
        assert_eq!(core.read_program(id, &held).unwrap(), data);
        let cell = IVec3::new(0, 80, -2);
        core.edit(cell - IVec3::Z, 3);
        core.edit(cell, 188);
        let placed = EditTarget::Block(Target {
            cell: cell.to_array(),
            value: 188,
            revision: core.simulation.chunk_revisions()[&key(cell)],
        });
        let table = vec![15; 16];
        core.edit_program(id, placed.clone(), vec![0; 16], table.clone())
            .unwrap();
        assert_eq!(
            core.edit_program(id, placed, vec![0; 16], vec![1; 16])
                .unwrap_err(),
            "program:changed"
        );
        core.save().unwrap();
        drop(core);
        let mut core = open(&directory);
        assert_eq!(
            core.simulation
                .circuit()
                .item_program(held.value())
                .unwrap(),
            data
        );
        assert_eq!(
            core.simulation.circuit().state.programs[&cell.to_array()],
            table
        );
        core.destroy(cell, 0);
        let drop = core
            .simulation
            .pickables()
            .find(|drop| drop.value & 1023 == 188)
            .unwrap();
        assert_eq!(
            core.simulation.circuit().item_program(drop.value).unwrap(),
            table
        );
        assert!(
            !core
                .simulation
                .circuit()
                .state
                .programs
                .contains_key(&cell.to_array())
        );
    }
}
