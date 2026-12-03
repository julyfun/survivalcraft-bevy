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
        #[cfg(test)]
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
impl AuthorityWorld {
    pub fn store(&self, cell: &[i32; 3]) -> Option<&Store> {
        self.world
            .get::<Store>(*self.world.resource::<Stores>().0.get(cell)?)
    }
    /// Cold import/replacement. Gameplay block changes reconcile contents and
    /// viewers before creating a new generation instead of replacing it here.
    pub fn set_store(&mut self, store: Store) -> Result<(), String> {
        let cell = store.cell;
        if let Some(&entity) = self.world.resource::<Stores>().0.get(&cell) {
            let furnace = matches!(store.contents, Contents::Furnace(_));
            let mut resident = self
                .world
                .get_entity_mut(entity)
                .map_err(|_| "Container entity is missing")?;
            resident.insert(store);
            if furnace {
                resident.insert(inventories::processing::FurnaceNode);
            } else {
                resident.remove::<inventories::processing::FurnaceNode>();
            }
            if furnace {
                self.world.resource_mut::<Stores>().1.insert(cell);
            } else {
                self.world.resource_mut::<Stores>().1.remove(&cell);
            }
            Ok(())
        } else {
            inventories::spawn_store(&mut self.world, store).map(|_| ())
        }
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
    pub fn has_furnaces(&self) -> bool {
        !self.world.resource::<Stores>().1.is_empty()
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
        crate::chest::Chest
    );
    access!(
        table,
        table_mut,
        tables,
        tables_snapshot,
        set_table,
        clear_tables,
        Table,
        crate::crafting_table::Table
    );
    access!(
        furnace,
        furnace_mut,
        furnaces,
        furnaces_snapshot,
        set_furnace,
        clear_furnaces,
        Furnace,
        crate::furnace::Furnace
    );
}

#[cfg(test)]
#[path = "stores_tests.rs"]
mod tests;
