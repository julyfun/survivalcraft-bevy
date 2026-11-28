//! Shared authoritative world throw. Observed source, container identity and direction are validated.
use crate::{authority::Core, inventory::Slot, protocol::WorldDropSource};
impl Core {
    pub(crate) fn world_drop(
        &mut self,
        id: u64,
        inventory: WorldDropSource,
        index: u16,
        expected: Slot,
        single: bool,
        direction: [f32; 3],
    ) -> Result<(), String> {
        let square =
            direction[0] * direction[0] + direction[1] * direction[1] + direction[2] * direction[2];
        if direction.iter().any(|x| !x.is_finite())
            || (square - 1.).abs() > 0.00001
            || expected.count == 0
            || expected.value & 1023 == 0
        {
            return Err("Invalid world drop request".into());
        }
        let index = usize::from(index);
        let level = if let WorldDropSource::Container(ref bench) = inventory {
            self.validate_bench(id, bench)?
        } else {
            self.players.get(&id).ok_or("Unknown player")?.view.level
        };
        let actor = self.players.get_mut(&id).ok_or("Unknown player")?;
        let count = crate::world_drop::count(expected.count, single, false);
        let removed = match inventory {
            WorldDropSource::Bag | WorldDropSource::Creative => {
                let creative = matches!(inventory, WorldDropSource::Creative);
                let inv = &mut actor.view.inventory;
                if (creative
                    && (self.config.survival || !inv.creative || actor.open_bench.is_some()))
                    || index
                        >= if creative {
                            inv.slots_count()
                        } else {
                            crate::inventory::SLOTS
                        }
                    || (index < 10 && index >= usize::from(inv.visible))
                    || inv.slot(index) != expected
                {
                    return Err("Inventory source changed or hidden".into());
                }
                inv.remove_slot(index, count)
            }
            WorldDropSource::Clothing => {
                if actor.open_bench.is_some() || index >= 4 {
                    return Err("Clothing unavailable".into());
                }
                let state = actor.clothing.as_mut().ok_or("Clothing unavailable")?;
                if state.slot(index) != expected {
                    return Err("Clothing source changed".into());
                }
                let count = state.remove(index, count);
                actor.view.clothes = (&*state).into();
                count
            }
            WorldDropSource::PersonalCrafting => {
                let table = &mut actor.view.personal_crafting;
                if actor.open_bench.is_some()
                    || index >= table.slots.len()
                    || table.slot(index) != expected
                {
                    return Err("Personal crafting source changed".into());
                }
                table.remove(index, count, &self.catalog, level)
            }
            WorldDropSource::Container(bench) => {
                let (table, length): (&mut dyn crate::crafting_table::Container, usize) =
                    if let Some(chest) = self.chests.get_mut(&bench.cell) {
                        let n = chest.slots.len();
                        (chest, n)
                    } else if let Some(furnace) = self.furnaces.get_mut(&bench.cell) {
                        let n = furnace.slots.len();
                        (furnace, n)
                    } else {
                        let t = self
                            .tables
                            .get_mut(&bench.cell)
                            .ok_or("Missing container")?;
                        let n = t.slots.len();
                        (t, n)
                    };
                if index >= length || table.slot(index) != expected {
                    return Err("Container source changed".into());
                }
                table.remove(index, count, &self.catalog, level)
            }
        };
        if removed == 0 {
            return Err("No complete item batch to drop".into());
        }
        let position = actor.view.position;
        self.pickables.add(
            expected.value,
            removed,
            position,
            Some(crate::world_drop::velocity(direction)),
            None,
            self.elapsed,
        );
        self.save_requested = true;
        Ok(())
    }
}
