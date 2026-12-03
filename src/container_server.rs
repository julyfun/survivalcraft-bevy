//! Ordered world-write boundary for canonical ECS container lifecycles.
use crate::{
    authority::Core,
    simulation::{
        Frame, Rules,
        inventories::{lifecycle, processing},
    },
};
use bevy::math::IVec3;
use std::collections::BTreeMap;

impl Core {
    pub(crate) fn update_furnaces(&mut self) -> Result<(), String> {
        if !self.simulation.has_furnaces()
            && self
                .world
                .chunks
                .keys()
                .all(|key| self.furnace_chunks.contains(&key.to_array()))
        {
            return Ok(());
        }
        let rules = Rules {
            seed: self.config.seed,
            survival: self.config.survival,
            mode: self.mode() as u8,
            mechanics: self.mechanics(),
        };
        let mut players = BTreeMap::new();
        for id in &self.connected {
            if let Some(actor) = self.players.remove(id) {
                players.insert(*id, actor);
            }
        }
        let output = self.simulation.process_furnaces(
            processing::Context {
                terrain: &mut self.world,
                catalog: &mut self.catalog,
                spread: &mut self.spread,
                chunks: &mut self.furnace_chunks,
                rules,
                frame: Frame {
                    tick: self.tick,
                    age: self.simulation.time().elapsed,
                    game_time: self.simulation.time().calendar.game_time,
                    dt: self.sim_dt,
                },
                revision: self.revision,
            },
            players,
        )?;
        self.players.extend(output.players);
        self.pending_explosions.extend(output.events.explosions);
        self.save_requested |= output.events.save_requested;
        if let Some(error) = output.events.error {
            return Err(error);
        }
        Ok(())
    }
    pub(crate) fn reconcile_world_container(&mut self, cell: IVec3) -> Result<(), String> {
        let point = cell.to_array();
        let content = self.world.get(cell);
        let chest = self.simulation.chest(&point).is_some();
        let table = self.simulation.table(&point).is_some();
        let furnace = self.simulation.furnace(&point).is_some();
        let removes = (chest && content != 45)
            || (table && content != 27)
            || (furnace && !matches!(content, 64 | 65));
        let creates = (content == 45 && !chest) || (matches!(content, 64 | 65) && !furnace);
        if !removes && !creates {
            return Ok(());
        }
        let identity = self
            .revision
            .checked_add(1)
            .ok_or("World revision space exhausted")?;
        let rules = Rules {
            seed: self.config.seed,
            survival: self.config.survival,
            mode: self.mode() as u8,
            mechanics: self.mechanics(),
        };
        let viewers: Vec<_> = self
            .players
            .iter()
            .filter_map(|(&id, actor)| (actor.open_bench == Some(point)).then_some(id))
            .collect();
        let mut players = BTreeMap::new();
        for id in viewers {
            if let Some(actor) = self.players.remove(&id) {
                players.insert(id, actor);
            }
        }
        let output = self.simulation.reconcile_containers(
            lifecycle::Context {
                rules,
                frame: Frame {
                    tick: self.tick,
                    age: self.simulation.time().elapsed,
                    game_time: self.simulation.time().calendar.game_time,
                    dt: self.sim_dt,
                },
                terrain: &mut self.world,
                catalog: &mut self.catalog,
            },
            lifecycle::Batch {
                change: lifecycle::Change {
                    cell: point,
                    identity,
                },
                players,
                stores: Vec::new(),
            },
        )?;
        self.players.extend(output.players);
        self.save_requested |= output.events.save_requested;
        for result in output.events.results {
            result?;
        }
        Ok(())
    }
}
