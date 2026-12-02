//! ComponentInventoryBase / ComponentInventory: actual stacks, ordered acquisition and moves.
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
#[cfg(test)]
#[path = "pickup_inventory_tests.rs"]
mod pickup_tests;

pub const HOT_SLOTS: usize = 10;
pub const SLOTS: usize = 26;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    pub value: u32,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Inventory {
    pub slots: Vec<Slot>,
    pub visible: u8,
    pub creative: bool,
    pub category: usize,
    pub page: usize,
    // Old aggregate saves could exceed 26 slots. The authority spawns this excess on load.
    #[serde(skip)]
    pub overflow: Vec<Slot>,
}
impl Default for Inventory {
    fn default() -> Self {
        Self {
            slots: vec![Slot::default(); SLOTS],
            visible: 10,
            creative: false,
            category: 0,
            page: 0,
            overflow: Vec::new(),
        }
    }
}
impl<'de> Deserialize<'de> for Inventory {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Saved {
            slots: Option<Vec<Slot>>,
            visible: Option<u8>,
            bag: Option<BTreeMap<u32, u32>>,
            quick: Option<[Option<u32>; 9]>,
            #[serde(default)]
            creative: bool,
            #[serde(default)]
            category: usize,
            #[serde(default)]
            page: usize,
        }
        let saved = Saved::deserialize(d)?;
        match (saved.slots, saved.bag) {
            (Some(slots), None) => {
                let visible = saved
                    .visible
                    .ok_or_else(|| serde::de::Error::custom("Missing inventory visibility"))?;
                let result = Self {
                    slots,
                    visible,
                    creative: saved.creative,
                    category: saved.category,
                    page: saved.page,
                    overflow: Vec::new(),
                };
                if !result.valid() {
                    return Err(serde::de::Error::custom("Invalid inventory slots"));
                }
                Ok(result)
            }
            (None, Some(mut bag)) => {
                let quick = saved
                    .quick
                    .ok_or_else(|| serde::de::Error::custom("Missing legacy toolbar"))?;
                let mut result = Self::default();
                for (i, value) in quick.into_iter().enumerate() {
                    if let Some(value) = value
                        && let Some(count) = bag.get_mut(&value)
                    {
                        let n = (*count).min(result.capacity(i, value));
                        result.add_slot(i, value, n);
                        *count -= n;
                    }
                }
                for (value, count) in bag {
                    let count = result.add(value, count);
                    if count > 0 {
                        result.overflow.push(Slot { value, count });
                    }
                }
                Ok(result)
            }
            _ => Err(serde::de::Error::custom(
                "Missing or ambiguous inventory layout",
            )),
        }
    }
}
impl Inventory {
    pub fn creative() -> Self {
        Self {
            creative: true,
            ..Self::default()
        }
    }
    pub fn enable_creative(&mut self) {
        self.creative = true;
        for s in &mut self.slots {
            if s.count == 0 {
                s.value = 0;
            }
            s.count = if s.value == 0 {
                0
            } else {
                crate::creative::COUNT
            };
        }
    }
    pub fn slots_count(&self) -> usize {
        SLOTS
            + if self.creative {
                crate::creative::catalog().entries.len()
            } else {
                0
            }
    }
    pub fn valid(&self) -> bool {
        self.slots.len() == SLOTS
            && self.visible <= 10
            && self.slots.iter().all(|s| {
                s.count == 0
                    || (s.value & 1023 != 0
                        && if self.creative {
                            s.count == crate::creative::COUNT
                        } else {
                            s.count <= crate::pickables::properties(s.value).max_stack
                        })
            })
    }
    pub fn slot(&self, i: usize) -> Slot {
        if self.creative && i >= SLOTS {
            return crate::creative::catalog().entries.get(i - SLOTS).map_or(
                Slot::default(),
                |e| Slot {
                    value: e.value,
                    count: crate::creative::COUNT,
                },
            );
        }
        self.slots
            .get(i)
            .filter(|s| s.count > 0)
            .copied()
            .unwrap_or_default()
    }
    pub fn item(&self, i: usize) -> Option<u32> {
        let s = self.slot(i);
        (s.count > 0).then_some(s.value)
    }
    #[cfg(test)]
    pub fn count(&self, value: u32) -> u32 {
        self.slots
            .iter()
            .filter(|s| s.value == value)
            .map(|s| s.count)
            .sum()
    }
    pub fn counts(&self) -> BTreeMap<u32, u32> {
        let mut values = BTreeMap::new();
        for s in &self.slots {
            if s.count > 0 {
                *values.entry(s.value).or_default() += s.count;
            }
        }
        values
    }
    pub fn capacity(&self, i: usize, value: u32) -> u32 {
        if self.creative {
            if i >= self.visible as usize && i < HOT_SLOTS {
                return 0;
            }
            return if i < SLOTS || !crate::creative::non_duplicable(value) {
                crate::creative::CAPACITY
            } else {
                crate::creative::COUNT
            };
        }
        if i >= self.slots.len() || (i >= self.visible as usize && i < HOT_SLOTS) {
            return 0;
        }
        crate::pickables::properties(value).max_stack
    }
    pub fn acquire_capacity(&self, value: u32) -> u32 {
        if self.creative {
            return (0..SLOTS)
                .map(|i| {
                    let s = self.slot(i);
                    if s.count == 0 || s.value == value {
                        u64::from(self.capacity(i, value).saturating_sub(s.count))
                    } else {
                        0
                    }
                })
                .sum::<u64>()
                .min(u32::MAX as u64) as u32;
        }
        self.slots
            .iter()
            .enumerate()
            .map(|(i, s)| {
                if s.count == 0 || s.value == value {
                    self.capacity(i, value).saturating_sub(s.count)
                } else {
                    0
                }
            })
            .sum()
    }
    pub fn add_slot(&mut self, i: usize, value: u32, count: u32) -> bool {
        if self.creative {
            if let Some(s) = self.slots.get_mut(i) {
                *s = Slot {
                    value,
                    count: if value == 0 {
                        0
                    } else {
                        crate::creative::COUNT
                    },
                };
            }
            return true;
        }
        if count == 0 {
            return true;
        }
        let old = self.slot(i);
        if (old.count > 0 && old.value != value)
            || count > self.capacity(i, value).saturating_sub(old.count)
        {
            return false;
        }
        self.slots[i] = Slot {
            value,
            count: old.count + count,
        };
        true
    }
    pub fn remove_slot(&mut self, i: usize, count: u32) -> u32 {
        if self.creative {
            if let Some(s) = self.slots.get_mut(i)
                && (crate::creative::non_duplicable(s.value) || count >= crate::creative::COUNT)
            {
                *s = Slot::default();
            }
            return 1;
        }
        let Some(s) = self.slots.get_mut(i) else {
            return 0;
        };
        let n = s.count.min(count);
        s.count -= n;
        n
    }
    /// Returns the unacquired remainder, like ComponentInventoryBase.AcquireItems.
    pub fn add(&mut self, value: u32, mut count: u32) -> u32 {
        if count == 0 {
            return 0;
        }
        // Original first completes matching stacks, then visits empty slots, both in index order.
        // Catalog entries are virtual item sources/discard targets, not storage.
        // Automatic acquisition must put the item in a real slot before consuming its drop.
        for matching in [true, false] {
            for i in 0..SLOTS {
                let s = self.slot(i);
                if if matching {
                    s.count > 0 && s.value == value
                } else {
                    s.count == 0
                } {
                    let n = count.min(self.capacity(i, value).saturating_sub(s.count));
                    if n > 0 && self.add_slot(i, value, n) {
                        count -= n;
                    }
                    if count == 0 {
                        return 0;
                    }
                }
            }
        }
        count
    }
    /// HandleMoveItem. Split-mode clicks merge a single item and never swap unlike drags.
    pub fn move_items(&mut self, from: usize, to: usize, count: u32) -> bool {
        let source = self.slot(from);
        let target = self.slot(to);
        if target.count != 0 && target.value != source.value {
            return false;
        }
        let n = count
            .min(source.count)
            .min(self.capacity(to, source.value).saturating_sub(target.count));
        if n == 0 {
            return false;
        }
        self.remove_slot(from, n);
        self.add_slot(to, source.value, n)
    }
    /// HandleDragDrop: target processing precedes merge, swap and catalog discard.
    pub fn drag(&mut self, from: usize, to: usize, single: bool) -> bool {
        let source = self.slot(from);
        let target = self.slot(to);
        let count = source.count.min(if single { 1 } else { u32::MAX });
        if let Some(value) = crate::item_processing::replacement(target, source.value) {
            // An original AddSlotItems exception must not partially consume an
            // RPC. Writable normal weapon slots contain exactly one item.
            if !self.accepts_processing(to, value) {
                return false;
            }
            if self.remove_slot(from, count.min(1)) == 1 {
                self.remove_slot(to, 1);
                self.add_slot(to, value, 1);
            }
            return true;
        }
        // Original creative catalog slots process (discard) incoming items before merge/swap.
        if self.creative && to >= SLOTS {
            self.remove_slot(from, count.min(crate::creative::COUNT));
            return true;
        }
        if (target.count == 0 || source.value == target.value)
            && target.count < self.capacity(to, source.value)
        {
            return self.move_items(from, to, count);
        }
        if self.capacity(to, source.value) >= count
            && self.capacity(from, target.value) >= target.count
            && source.count == count
        {
            self.remove_slot(to, target.count);
            self.remove_slot(from, count);
            self.add_slot(to, source.value, count);
            self.add_slot(from, target.value, target.count);
            return true;
        }
        false
    }
    pub fn accepts_processing(&self, index: usize, replacement: u32) -> bool {
        self.creative || (self.slot(index).count == 1 && self.capacity(index, replacement) >= 1)
    }
    pub fn equip(&mut self, slot: usize, value: u32) -> bool {
        if slot >= HOT_SLOTS {
            return false;
        }
        if self.item(slot) == Some(value) {
            return true;
        }
        self.slots
            .iter()
            .position(|s| s.count > 0 && s.value == value)
            .is_some_and(|from| self.drag(from, slot, false))
    }
}
