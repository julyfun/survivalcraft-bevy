//! Persistent crafting table semantics and cross-inventory slot transfers.
use crate::{
    catalog::{Catalog, Recipe},
    inventory::{Inventory, Slot},
};
use sc_core::noise::Random;
use serde::{Deserialize, Serialize};

pub const RESULT: usize = 35;
pub const REMAINS: usize = 36;

#[derive(Clone, Serialize, Deserialize)]
pub struct Table {
    pub size: u8,
    pub slots: Vec<Slot>,
    pub identity: u64,
    pub level: f32,
    random: Random,
    #[serde(skip)]
    matched: Option<Recipe>,
    pub message: Option<String>,
}
impl std::fmt::Debug for Table {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CraftingTable")
            .field("size", &self.size)
            .field("slots", &self.slots)
            .field("identity", &self.identity)
            .finish()
    }
}
impl PartialEq for Table {
    fn eq(&self, other: &Self) -> bool {
        self.size == other.size
            && self.slots == other.slots
            && self.identity == other.identity
            && self.level == other.level
            && self.random.state() == other.random.state()
            && self.message == other.message
    }
}
impl Default for Table {
    fn default() -> Self {
        Self::new(2, 0, 42)
    }
}
impl Table {
    pub fn new(size: u8, identity: u64, seed: u32) -> Self {
        Self {
            size,
            slots: vec![Slot::default(); usize::from(size).pow(2) + 2],
            identity,
            level: 1.,
            random: Random::new(seed),
            matched: None,
            message: None,
        }
    }
    pub fn random_state(&self) -> u64 {
        self.random.state()
    }
    pub fn result_index(&self) -> usize {
        usize::from(self.size).pow(2)
    }
    pub fn remains_index(&self) -> usize {
        self.result_index() + 1
    }
    pub fn index(&self, address: usize) -> Option<usize> {
        match address {
            RESULT => Some(self.result_index()),
            REMAINS => Some(self.remains_index()),
            26..=34 => {
                let i = address - 26;
                let (x, y) = (i % 3, i / 3);
                (x < self.size as usize && y < self.size as usize)
                    .then_some(x + y * self.size as usize)
            }
            _ => None,
        }
    }
    pub fn address(&self, index: usize) -> usize {
        if index == self.result_index() {
            RESULT
        } else if index == self.remains_index() {
            REMAINS
        } else {
            26 + index % self.size as usize + index / self.size as usize * 3
        }
    }
    pub fn valid(&self) -> bool {
        (1..=3).contains(&self.size)
            && self.slots.len() == self.result_index() + 2
            && self.level.is_finite()
            && self.level >= 1.
            && self.slots.iter().enumerate().all(|(i, s)| {
                s.count == 0
                    || (s.value & 1023 != 0
                        && (i == self.result_index()
                            || s.count <= crate::pickables::properties(s.value).max_stack))
            })
    }
    pub fn slot(&self, index: usize) -> Slot {
        self.slots
            .get(index)
            .filter(|s| s.count > 0)
            .copied()
            .unwrap_or_default()
    }
    pub fn capacity(&self, index: usize, value: u32) -> u32 {
        if index < self.result_index() {
            crate::pickables::properties(value).max_stack
        } else {
            0
        }
    }
    pub fn refresh(&mut self, cat: &Catalog, level: f32) {
        self.level = level;
        let mut grid = [None; 9];
        let mut least = u32::MAX;
        for y in 0..self.size as usize {
            for x in 0..self.size as usize {
                let s = self.slot(x + y * self.size as usize);
                if s.count > 0 {
                    grid[x + y * 3] = Some(s.value);
                    least = least.min(s.count);
                }
            }
        }
        let recipe = cat.matching_recipe(&grid, 0., level);
        self.message = recipe.as_ref().and_then(|r| r.message.clone());
        self.matched = recipe.filter(|r| r.result != 0);
        let result = self.result_index();
        self.slots[result] = self.matched.as_ref().map_or(Slot::default(), |r| Slot {
            value: r.result,
            count: r.count.saturating_mul(least),
        });
    }
    pub fn add(&mut self, index: usize, value: u32, count: u32, cat: &Catalog, level: f32) -> bool {
        if count > 0 {
            let s = self.slot(index);
            if index >= self.slots.len()
                || (s.count > 0 && s.value != value)
                || count > self.capacity(index, value).saturating_sub(s.count)
            {
                return false;
            }
            self.slots[index] = Slot {
                value,
                count: s.count + count,
            };
        }
        self.refresh(cat, level);
        true
    }
    pub fn remove(&mut self, index: usize, mut count: u32, cat: &Catalog, level: f32) -> u32 {
        if index >= self.slots.len() {
            self.refresh(cat, level);
            return 0;
        }
        if index == self.result_index() {
            let Some(recipe) = self.matched.clone() else {
                self.refresh(cat, level);
                return 0;
            };
            if let Some((value, n)) = recipe.remains
                && n > 0
            {
                let remains = self.slot(self.remains_index());
                count = if remains.count == 0 || remains.value == value {
                    count.min(
                        crate::pickables::properties(value)
                            .max_stack
                            .saturating_sub(remains.count)
                            / n
                            * recipe.count,
                    )
                } else {
                    0
                };
            }
            count = count / recipe.count * recipe.count;
            let removed = count.min(self.slots[index].count);
            self.slots[index].count -= removed;
            if removed > 0 {
                for i in 0..self.result_index() {
                    self.slots[i].count =
                        self.slots[i].count.saturating_sub(removed / recipe.count);
                }
                if let Some((value, n)) = recipe.remains
                    && n > 0
                {
                    let i = self.remains_index();
                    self.slots[i].value = value;
                    self.slots[i].count += removed / recipe.count * n;
                }
            }
            self.refresh(cat, level);
            removed
        } else {
            let removed = count.min(self.slots[index].count);
            self.slots[index].count -= removed;
            self.refresh(cat, level);
            removed
        }
    }
    /// DropAllItems visits materials first, so the derived result is cleared before its turn.
    pub fn drop_all(&mut self, cat: &Catalog) -> Vec<(Slot, [f32; 3])> {
        use bevy::math::Vec3;
        let mut drops = Vec::new();
        for i in 0..self.slots.len() {
            let speed = 5. + 5. * self.random.unit();
            let velocity = Vec3::new(
                -1. + 2. * self.random.unit(),
                1. + self.random.unit(),
                -1. + 2. * self.random.unit(),
            )
            .normalize()
                * speed;
            let s = self.slot(i);
            if s.count > 0 {
                let count = self.remove(i, s.count, cat, self.level);
                if count > 0 {
                    drops.push((Slot { count, ..s }, velocity.to_array()));
                }
            }
        }
        drops
    }
}
/// Shared inventory transfer interface for both crafting tables and furnaces.
pub trait Container {
    fn index(&self, address: usize) -> Option<usize>;
    fn slot(&self, index: usize) -> Slot;
    fn capacity(&self, index: usize, value: u32) -> u32;
    fn add(&mut self, index: usize, value: u32, count: u32, cat: &Catalog, level: f32) -> bool;
    fn remove(&mut self, index: usize, count: u32, cat: &Catalog, level: f32) -> u32;
    fn accepts_processing(&self, index: usize, replacement: u32) -> bool {
        self.slot(index).count == 1 && self.capacity(index, replacement) >= 1
    }
}
impl Container for Table {
    fn index(&self, address: usize) -> Option<usize> {
        self.index(address)
    }
    fn slot(&self, index: usize) -> Slot {
        self.slot(index)
    }
    fn capacity(&self, index: usize, value: u32) -> u32 {
        self.capacity(index, value)
    }
    fn add(&mut self, index: usize, value: u32, count: u32, cat: &Catalog, level: f32) -> bool {
        self.add(index, value, count, cat, level)
    }
    fn remove(&mut self, index: usize, count: u32, cat: &Catalog, level: f32) -> u32 {
        self.remove(index, count, cat, level)
    }
}
pub struct Stores<'a> {
    pub bag: &'a mut Inventory,
    pub table: &'a mut dyn Container,
    pub catalog: &'a Catalog,
    pub level: f32,
}
impl Stores<'_> {
    pub fn valid(&self, index: usize) -> bool {
        index < 26 || self.table.index(index).is_some()
    }
    pub fn slot(&self, index: usize) -> Slot {
        if index < 26 {
            self.bag.slot(index)
        } else {
            self.table
                .index(index)
                .map_or(Slot::default(), |i| self.table.slot(i))
        }
    }
    fn capacity(&self, index: usize, value: u32) -> u32 {
        if index < 26 {
            self.bag.capacity(index, value)
        } else {
            self.table
                .index(index)
                .map_or(0, |i| self.table.capacity(i, value))
        }
    }
    fn remove(&mut self, index: usize, count: u32) -> u32 {
        if index < 26 {
            self.bag.remove_slot(index, count)
        } else {
            self.table
                .index(index)
                .map_or(0, |i| self.table.remove(i, count, self.catalog, self.level))
        }
    }
    fn add(&mut self, index: usize, value: u32, count: u32) -> bool {
        if index < 26 {
            self.bag.add_slot(index, value, count)
        } else {
            self.table
                .index(index)
                .is_some_and(|i| self.table.add(i, value, count, self.catalog, self.level))
        }
    }
    pub fn transfer(&mut self, from: usize, to: usize, single: bool, split: bool) -> bool {
        self.transfer_count(from, to, single, split).is_some()
    }

    pub fn transfer_count(
        &mut self,
        from: usize,
        to: usize,
        single: bool,
        split: bool,
    ) -> Option<u32> {
        if !self.valid(from) || !self.valid(to) {
            return None;
        }
        let (s, t) = (self.slot(from), self.slot(to));
        let count = s.count.min(if single { 1 } else { u32::MAX });
        if !split && let Some(value) = crate::item_processing::replacement(t, s.value) {
            // Virtual crafting outputs and invalid stacks cannot receive a
            // replacement. Reject before consuming either side on the server.
            let accepts = if to < 26 {
                self.bag.accepts_processing(to, value)
            } else {
                self.table
                    .index(to)
                    .is_some_and(|i| self.table.accepts_processing(i, value))
            };
            if !accepts {
                return None;
            }
            let removed = self.remove(from, count.min(1));
            if removed == 1 {
                self.remove(to, 1);
                self.add(to, value, 1);
            }
            return Some(removed);
        }
        let cap = self.capacity(to, s.value);
        if (t.count == 0 || s.value == t.value) && t.count < cap {
            let n = count.min(cap - t.count);
            if n == 0 {
                return None;
            }
            let removed = self.remove(from, n);
            self.add(to, s.value, removed);
            return Some(removed);
        }
        if !split && cap >= count && self.capacity(from, t.value) >= t.count && s.count == count {
            let target = self.remove(to, t.count);
            let source = self.remove(from, count);
            self.add(to, s.value, source);
            self.add(from, t.value, target);
            return Some(source);
        }
        None
    }
}
