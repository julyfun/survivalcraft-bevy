//! World-access validation and ownership handoff for ECS inventory transactions.
use crate::{
    authority::Core,
    protocol::{Intent, PlayerId},
    simulation::{
        Frame, Rules,
        inventories::{self, Contents, Operation, Store, Transfer},
    },
};
use std::collections::BTreeMap;

pub fn operation(intent: &Intent) -> Option<Operation> {
    let slots = |from, to, source, target, single, split| Transfer {
        from,
        to,
        source,
        target,
        single,
        split,
    };
    Some(match intent {
        Intent::Equip { slot, item } => Operation::Equip {
            slot: usize::from(*slot),
            item: *item,
        },
        Intent::InventoryMove {
            from,
            to,
            source,
            target,
            single,
            split,
        } => Operation::Move(slots(
            usize::from(*from),
            usize::from(*to),
            *source,
            *target,
            *single,
            *split,
        )),
        Intent::CreativeMove {
            from,
            to,
            source,
            target,
            single,
            split,
        } => Operation::CreativeMove(slots(
            usize::from(*from),
            usize::from(*to),
            *source,
            *target,
            *single,
            *split,
        )),
        Intent::ContainerMove {
            bench,
            from,
            to,
            source,
            target,
            single,
            split,
        } => Operation::Transfer {
            bench: bench.clone(),
            slots: slots(
                usize::from(*from),
                usize::from(*to),
                *source,
                *target,
                *single,
                *split,
            ),
        },
        Intent::CreativePage { category, page } => Operation::CreativePage {
            category: usize::from(*category),
            page: usize::from(*page),
        },
        Intent::CrossbowDraw {
            slot,
            expected,
            action,
        } => Operation::Crossbow {
            slot: usize::from(*slot),
            expected: *expected,
            action: *action,
        },
        Intent::CloseCrafting => Operation::Close,
        Intent::InspectStats => Operation::Inspect,
        Intent::Drop { slot, expected } => Operation::ActiveDrop {
            slot: usize::from(*slot),
            expected: *expected,
        },
        Intent::HotbarSize { slots } => Operation::HotbarSize(*slots),
        Intent::WorldDrop {
            inventory,
            slot,
            expected,
            single,
            direction,
        } => Operation::WorldDrop(inventories::drops::Request {
            source: inventory.clone(),
            index: usize::from(*slot),
            expected: *expected,
            single: *single,
            direction: *direction,
        }),
        _ => return None,
    })
}
impl Core {
    pub(crate) fn inventory_command(
        &mut self,
        id: PlayerId,
        operation: Operation,
    ) -> Result<(), String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        if let Operation::WorldDrop(request) = &operation {
            request.validate()?;
        }
        if !self.players.contains_key(&id) {
            return Err("Unknown player".into());
        }
        let mut stores = Vec::new();
        let bench = match &operation {
            Operation::Transfer { bench, .. } => bench.as_ref(),
            Operation::WorldDrop(request) => request.bench(),
            _ => None,
        };
        if let Some(bench) = bench {
            let level = self.validate_bench(id, bench)?;
            let contents = if let Some(chest) = self.chests.remove(&bench.cell) {
                Contents::Chest(chest)
            } else if let Some(furnace) = self.furnaces.remove(&bench.cell) {
                Contents::Furnace(furnace)
            } else {
                Contents::Table(
                    self.tables
                        .remove(&bench.cell)
                        .ok_or("Crafting table is missing")?,
                )
            };
            stores.push(Store {
                cell: bench.cell,
                level,
                contents,
            });
        }
        let actor = self.players.remove(&id).ok_or("Unknown player")?;
        let rules = Rules {
            seed: self.config.seed,
            survival: self.config.survival,
            mode: self.mode() as u8,
            mechanics: self.mechanics(),
        };
        let output = self.simulation.inventory_changes(
            rules,
            Frame {
                tick: self.tick,
                age: self.elapsed,
                game_time: self.calendar.game_time,
                dt: self.sim_dt,
            },
            inventories::Batch {
                requests: vec![inventories::Request {
                    player: id,
                    operation,
                }],
                players: BTreeMap::from([(id, actor)]),
                stores,
            },
            &mut self.catalog,
            &mut self.pickables,
        );
        let output = match output {
            Ok(output) => output,
            Err(error) => {
                self.simulation_error = Some(error.clone());
                return Err(error);
            }
        };
        self.players.extend(output.players);
        for store in output.stores {
            match store.contents {
                Contents::Chest(c) => {
                    self.chests.insert(store.cell, c);
                }
                Contents::Table(c) => {
                    self.tables.insert(store.cell, c);
                }
                Contents::Furnace(c) => {
                    self.furnaces.insert(store.cell, c);
                }
            }
        }
        let changed = output
            .events
            .0
            .into_iter()
            .next()
            .ok_or("Inventory transaction result is missing")??;
        self.save_requested |= changed;
        Ok(())
    }
    pub(crate) fn adopt_hotbar(&mut self, id: PlayerId) -> Result<(), String> {
        self.inventory_command(id, Operation::AdoptHotbar)
    }
}
