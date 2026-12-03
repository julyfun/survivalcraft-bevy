//! Ordered world-write boundary for canonical ECS container lifecycles.
use crate::{
    authority::Core,
    simulation::{
        Frame, Rules,
        inventories::{Contents, Store, lifecycle, processing},
    },
};
use bevy::math::IVec3;
use std::collections::BTreeMap;

impl Core {
    pub(crate) fn update_furnaces(&mut self) -> Result<(), String> {
        if self.furnaces.is_empty()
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
                furnaces: &mut self.furnaces,
                rules,
                frame: Frame {
                    tick: self.tick,
                    age: self.elapsed,
                    game_time: self.calendar.game_time,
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
        let chest = self.chests.contains_key(&point);
        let table = self.tables.contains_key(&point);
        let furnace = self.furnaces.contains_key(&point);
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
        let mut stores = Vec::with_capacity(3);
        if let Some(c) = self.chests.remove(&point) {
            stores.push(Store {
                cell: point,
                level: 1.,
                contents: Contents::Chest(c),
            });
        }
        if let Some(c) = self.tables.remove(&point) {
            stores.push(Store {
                cell: point,
                level: 1.,
                contents: Contents::Table(c),
            });
        }
        if let Some(c) = self.furnaces.remove(&point) {
            stores.push(Store {
                cell: point,
                level: 1.,
                contents: Contents::Furnace(c),
            });
        }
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
                    age: self.elapsed,
                    game_time: self.calendar.game_time,
                    dt: self.sim_dt,
                },
                terrain: &mut self.world,
                catalog: &mut self.catalog,
                pickables: &mut self.pickables,
            },
            lifecycle::Batch {
                change: lifecycle::Change {
                    cell: point,
                    identity,
                },
                players,
                stores,
            },
        )?;
        self.players.extend(output.players);
        for store in output.stores {
            match store.contents {
                Contents::Chest(c) => {
                    self.chests.insert(point, c);
                }
                Contents::Table(c) => {
                    self.tables.insert(point, c);
                }
                Contents::Furnace(c) => {
                    self.furnaces.insert(point, c);
                }
            }
        }
        self.save_requested |= output.events.save_requested;
        for result in output.events.results {
            result?;
        }
        Ok(())
    }
}
