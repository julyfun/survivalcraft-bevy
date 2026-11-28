pub use crate::inventory::Inventory;
use crate::{Page, Session};
#[derive(Default)]
pub struct Bench {
    pub position: Option<[i32; 3]>,
    pub target: Option<crate::protocol::BenchTarget>,
    pub furnace: bool,
    pub chest: bool,
}
impl Session {
    pub fn creative_inventory(&self) -> bool {
        !self.survival && self.bench.position.is_none() && !self.clothing_open
    }
    pub fn creative_slot(&self, index: usize) -> Option<usize> {
        if index < self.inventory.visible as usize {
            Some(index)
        } else if (64..96).contains(&index) {
            crate::creative::page_slots(self.inventory.category, self.inventory.page)
                .get(index - 64)
                .copied()
        } else {
            None
        }
    }
    pub fn open_bench(&mut self, size: usize) {
        self.clothing_open = false;
        self.page = Page::Craft;
        self.playing = false;
        self.bench = Bench::default();
        if size == 2 {
            self.crafting = self.personal_crafting.clone();
        }
    }
    pub fn inventory_slot(&self, index: usize) -> crate::inventory::Slot {
        if self.clothing_open {
            return if index < 26 {
                self.inventory.slot(index)
            } else {
                self.clothes
                    .slot(index.wrapping_sub(crate::clothing::FIRST))
            };
        }
        if self.creative_inventory() {
            return self
                .creative_slot(index)
                .map_or(Default::default(), |i| self.inventory.slot(i));
        }
        if index < 26 {
            self.inventory.slot(index)
        } else if self.bench.chest {
            self.chest
                .index(index)
                .map_or(Default::default(), |i| self.chest.slot(i))
        } else if self.bench.furnace {
            self.furnace
                .index(index)
                .map_or(Default::default(), |i| self.furnace.slot(i))
        } else {
            self.crafting
                .index(index)
                .map_or(Default::default(), |i| self.crafting.slot(i))
        }
    }
    pub fn slot_exists(&self, index: usize) -> bool {
        if index < 10 && index >= self.inventory.visible as usize {
            return false;
        }
        if self.clothing_open {
            return index < 26
                || (crate::clothing::FIRST..crate::clothing::FIRST + 4).contains(&index);
        }
        if self.creative_inventory() {
            return self.creative_slot(index).is_some();
        }
        index < 26
            || if self.bench.chest {
                self.chest.index(index).is_some()
            } else if self.bench.furnace {
                self.furnace.index(index).is_some()
            } else {
                self.crafting.index(index).is_some()
            }
    }
    pub fn acquire_other_slot(&self, source: usize) -> Option<usize> {
        // Catalog and toolbar share the same original inventory: no "other" target for special-click.
        if self.creative_inventory() {
            return None;
        }
        let value = self.inventory_slot(source).value;
        let indexes: Vec<_> = if source < 26 {
            if self.clothing_open {
                (crate::clothing::FIRST..crate::clothing::FIRST + 4).collect()
            } else if self.bench.chest {
                (crate::chest::FIRST..crate::chest::FIRST + crate::chest::SLOTS).collect()
            } else if self.bench.furnace {
                (0..self.furnace.slots.len())
                    .map(|i| self.furnace.address(i))
                    .collect()
            } else {
                (0..self.crafting.slots.len())
                    .map(|i| self.crafting.address(i))
                    .collect()
            }
        } else {
            (0..26).collect()
        };
        let capacity = |index: usize| {
            if index < 26 {
                self.inventory.capacity(index, value)
            } else if self.clothing_open {
                0
            } else if self.bench.chest {
                self.chest
                    .index(index)
                    .map_or(0, |i| self.chest.capacity(i, value))
            } else if self.bench.furnace {
                self.furnace
                    .index(index)
                    .map_or(0, |i| self.furnace.capacity(i, value))
            } else {
                self.crafting
                    .index(index)
                    .map_or(0, |i| self.crafting.capacity(i, value))
            }
        };
        indexes
            .iter()
            .copied()
            .find(|&i| {
                let s = self.inventory_slot(i);
                s.count > 0 && s.value == value && s.count < capacity(i)
            })
            .or_else(|| {
                indexes
                    .into_iter()
                    .find(|&i| self.inventory_slot(i).count == 0 && capacity(i) > 0)
            })
    }
}
