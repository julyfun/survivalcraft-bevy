//! Resident placed containers. Save/network projections borrow canonical states;
//! ordinary transactions and furnace ticks retain the same entity and storage.
use super::*;
use inventories::{Contents, Store, Stores};

macro_rules! access {
    ($get:ident, $get_mut:ident, $all:ident, $snapshot:ident, $set:ident, $clear:ident, $kind:ident, $ty:ty) => {
        pub fn $get(&self, cell: &[i32; 3]) -> Option<&$ty> {
            match &self.store(cell)?.contents {
                Contents::$kind(value) => Some(value),
                _ => None,
            }
        }
        pub fn $get_mut(&mut self, cell: &[i32; 3]) -> Option<Mut<'_, $ty>> {
            let entity = *self.world.resource::<Stores>().0.get(cell)?;
            self.world
                .get_mut::<Store>(entity)?
                .filter_map_unchanged(|store| match &mut store.contents {
                    Contents::$kind(value) => Some(value),
                    _ => None,
                })
        }
        pub fn $all(&self) -> impl Iterator<Item = (&[i32; 3], &$ty)> {
            self.world
                .resource::<Stores>()
                .0
                .keys()
                .filter_map(|cell| self.$get(cell).map(|value| (cell, value)))
        }
        pub fn $snapshot(&self) -> BTreeMap<[i32; 3], $ty> {
            self.$all()
                .map(|(&cell, value)| (cell, value.clone()))
                .collect()
        }
        pub fn $set(&mut self, cell: [i32; 3], value: $ty) -> Result<(), String> {
            self.set_store(Store {
                cell,
                level: 1.,
                contents: Contents::$kind(value),
            })
        }
        pub fn $clear(&mut self) {
            let cells: Vec<_> = self.$all().map(|(&cell, _)| cell).collect();
            for cell in cells {
                if let Some(entity) = self.world.resource_mut::<Stores>().0.remove(&cell) {
                    self.world.resource_mut::<Stores>().1.remove(&cell);
                    self.world.despawn(entity);
                }
            }
        }
    };
}
pub(super) fn get<'w>(world: &'w World, cell: &[i32; 3]) -> Option<&'w Store> {
    world.get::<Store>(*world.resource::<Stores>().0.get(cell)?)
}

pub(super) fn ensure_chest(
    world: &mut World,
    cell: IVec3,
    seed: u32,
) -> Result<Mut<'_, sc_world::chest::Chest>, String> {
    let point = cell.to_array();
    if !matches!(
        get(world, &point).map(|store| &store.contents),
        Some(Contents::Chest(_))
    ) {
        let revision = world.resource::<terrain_changes::Revision>().0;
        let seed = seed ^ (cell.x as u32).wrapping_mul(397) ^ cell.z as u32;
        set(
            world,
            Store {
                cell: point,
                level: 1.,
                contents: Contents::Chest(sc_world::chest::Chest::for_block(world.resource::<Terrain>().get(cell), revision, seed)),
            },
        )?;
    }
    let entity = *world
        .resource::<Stores>()
        .0
        .get(&point)
        .ok_or("Chest component is missing")?;
    world
        .get_mut::<Store>(entity)
        .and_then(|store| {
            store.filter_map_unchanged(|store| match &mut store.contents {
                Contents::Chest(chest) => Some(chest),
                _ => None,
            })
        })
        .ok_or_else(|| "Chest component is missing".into())
}

pub(super) fn set(world: &mut World, store: Store) -> Result<(), String> {
    let cell = store.cell;
    if let Some(&entity) = world.resource::<Stores>().0.get(&cell) {
        let furnace = matches!(store.contents, Contents::Furnace(_));
        let mut resident = world
            .get_entity_mut(entity)
            .map_err(|_| "Container entity is missing")?;
        resident.insert(store);
        if furnace {
            resident.insert(inventories::processing::FurnaceNode);
            world.resource_mut::<Stores>().1.insert(cell);
        } else {
            resident.remove::<inventories::processing::FurnaceNode>();
            world.resource_mut::<Stores>().1.remove(&cell);
        }
        Ok(())
    } else {
        inventories::spawn_store(world, store).map(|_| ())
    }
}

impl AuthorityWorld {
    pub fn ensure_chest(
        &mut self,
        cell: IVec3,
        seed: u32,
    ) -> Result<Mut<'_, sc_world::chest::Chest>, String> {
        ensure_chest(&mut self.world, cell, seed)
    }
    pub fn store(&self, cell: &[i32; 3]) -> Option<&Store> {
        get(&self.world, cell)
    }
    /// Cold import/replacement. Gameplay block changes reconcile contents and
    /// viewers before creating a new generation instead of replacing it here.
    pub fn set_store(&mut self, store: Store) -> Result<(), String> {
        set(&mut self.world, store)
    }
    pub fn set_store_level(&mut self, cell: &[i32; 3], level: f32) -> Result<(), String> {
        let entity = *self
            .world
            .resource::<Stores>()
            .0
            .get(cell)
            .ok_or("Container is missing")?;
        self.world
            .get_mut::<Store>(entity)
            .ok_or("Container component is missing")?
            .level = level;
        Ok(())
    }
    pub fn reidentify_stores(&mut self, revision: u64) {
        for mut store in self.world.query::<&mut Store>().iter_mut(&mut self.world) {
            match &mut store.contents {
                Contents::Chest(value) => value.identity = revision,
                Contents::Table(value) => value.identity = revision,
                Contents::Furnace(value) => value.identity = revision,
            }
        }
    }
    access!(
        chest,
        chest_mut,
        chests,
        chests_snapshot,
        set_chest,
        clear_chests,
        Chest,
        sc_world::chest::Chest
    );
    access!(
        table,
        table_mut,
        tables,
        tables_snapshot,
        set_table,
        clear_tables,
        Table,
        sc_world::crafting_table::Table
    );
    access!(
        furnace,
        furnace_mut,
        furnaces,
        furnaces_snapshot,
        set_furnace,
        clear_furnaces,
        Furnace,
        sc_world::furnace::Furnace
    );
}

#[cfg(test)]
#[path = "stores_tests.rs"]
mod tests;
