//! World-access validation and ownership handoff for ECS inventory transactions.
use crate::{
    authority::Core,
    simulation::{
        Rules,
        inventories::{self, Operation, Transfer},
    },
};
use sc_world::protocol::{Intent, PlayerId};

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
        Intent::DetachAttachment {
            slot,
            expected,
            target,
        } => Operation::DetachAttachment {
            slot: usize::from(*slot),
            expected: *expected,
            target: target.clone(),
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
    pub fn inventory_command(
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
        if let Operation::DetachAttachment {
            target: sc_world::protocol::DetachTarget::WorldDrop { direction },
            ..
        } = &operation
        {
            inventories::drops::validate_direction(*direction)?;
        }
        if !self.player(id).is_some() {
            return Err("Unknown player".into());
        }
        let bench = match &operation {
            Operation::Transfer { bench, .. } => bench.as_ref(),
            Operation::WorldDrop(request) => request.bench(),
            _ => None,
        };
        if let Some(bench) = bench {
            let level = self
                .simulation
                .validate_bench(id, bench, self.simulation.survival())?;
            self.simulation.set_store_level(&bench.cell, level)?;
        }
        let rules = Rules {
            seed: self.simulation.seed(),
            survival: self.simulation.survival(),
            mode: self.mode() as u8,
            mechanics: self.mechanics(),
        };
        let events = self.simulation.run_inventory(
            rules,
            self.simulation.phase_frame(),
            vec![inventories::Request {
                player: id,
                operation,
            }],
        );
        let changed = events
            .0
            .into_iter()
            .next()
            .ok_or("Inventory transaction result is missing")??;
        self.simulation.request_save(changed);
        Ok(())
    }
    pub fn adopt_hotbar(&mut self, id: PlayerId) -> Result<(), String> {
        self.inventory_command(id, Operation::AdoptHotbar)
    }
}
