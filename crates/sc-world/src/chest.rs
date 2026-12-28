//! Persistent chest and dispenser inventories.
use crate::{catalog::Catalog, crafting_table::Container, inventory::Slot};
use sc_core::noise::Random;
use serde::{Deserialize, Serialize};
pub const SLOTS: usize = 16;
pub const FIRST: usize = 26;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dispenser {
    pub shoot: bool,
    pub accepts_drops: bool,
}

impl Dispenser {
    const SHOOT: u32 = 1 << 17;
    const DROPS: u32 = 1 << 18;

    pub fn read(value: u32) -> Option<Self> {
        (value & 1023 == 216).then_some(Self {
            shoot: value & Self::SHOOT != 0,
            accepts_drops: value & Self::DROPS != 0,
        })
    }

    pub fn apply(self, value: u32) -> u32 {
        (value & !(Self::SHOOT | Self::DROPS))
            | (u32::from(self.shoot) * Self::SHOOT)
            | (u32::from(self.accepts_drops) * Self::DROPS)
    }
}

pub fn accepts_drops(value: u32) -> bool {
    value & 1023 == 45 || Dispenser::read(value).is_some_and(|d| d.accepts_drops)
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Chest {
    pub identity: u64,
    pub slots: Vec<Slot>,
    random: Random,
}
impl Default for Chest {
    fn default() -> Self {
        Self::new(0, 42)
    }
}
impl Chest {
    pub fn new(identity: u64, seed: u32) -> Self {
        Self::for_block(45, identity, seed)
    }
    pub fn for_block(id: u16, identity: u64, seed: u32) -> Self {
        Self {
            identity,
            slots: vec![Slot::default(); if id == 216 { 8 } else { SLOTS }],
            random: Random::new(seed),
        }
    }
    pub fn block(&self) -> u16 {
        if self.slots.len() == 8 { 216 } else { 45 }
    }
    pub fn valid(&self) -> bool {
        matches!(self.slots.len(), 8 | SLOTS)
            && self.slots.iter().all(|s| {
                s.count == 0
                    || (s.value & 1023 != 0
                        && s.count <= crate::pickables::properties(s.value).max_stack)
            })
    }
    pub fn index(&self, address: usize) -> Option<usize> {
        address.checked_sub(FIRST).filter(|i| *i < self.slots.len())
    }
    pub fn slot(&self, index: usize) -> Slot {
        self.slots
            .get(index)
            .copied()
            .filter(|s| s.count > 0)
            .unwrap_or_default()
    }
    pub fn capacity(&self, index: usize, value: u32) -> u32 {
        if index < self.slots.len() {
            crate::pickables::properties(value).max_stack
        } else {
            0
        }
    }
    pub fn add(&mut self, index: usize, value: u32, count: u32) -> bool {
        if count == 0 || index >= self.slots.len() {
            return true;
        }
        let s = self.slot(index);
        if (s.count > 0 && s.value != value)
            || count > self.capacity(index, value).saturating_sub(s.count)
        {
            return false;
        }
        self.slots[index] = Slot {
            value,
            count: s.count + count,
        };
        true
    }
    pub fn remove(&mut self, index: usize, count: u32) -> u32 {
        let Some(s) = self.slots.get_mut(index) else {
            return 0;
        };
        let n = count.min(s.count);
        s.count -= n;
        n
    }
    pub fn acquire(&mut self, value: u32, mut count: u32) -> u32 {
        // Base slot insertion has no per-item callbacks: batch each stack while preserving slot priority.
        while count > 0 {
            let i = (0..self.slots.len())
                .find(|&i| {
                    let s = self.slot(i);
                    s.count > 0 && s.value == value && s.count < self.capacity(i, value)
                })
                .or_else(|| {
                    (0..self.slots.len())
                        .find(|&i| self.slot(i).count == 0 && self.capacity(i, value) > 0)
                });
            let Some(i) = i else {
                break;
            };
            let n = count.min(self.capacity(i, value) - self.slot(i).count);
            assert!(self.add(i, value, n));
            count -= n;
        }
        count
    }
    pub fn saved(&self) -> Self {
        let mut saved = self.clone();
        for s in &mut saved.slots {
            if s.count == 0 {
                *s = Slot::default();
            }
        }
        saved
    }
    pub fn drop_all(&mut self) -> Vec<(Slot, [f32; 3])> {
        use bevy::math::Vec3;
        let mut result = Vec::new();
        for i in 0..self.slots.len() {
            let speed = 5. + 5. * self.random.unit();
            let velocity = Vec3::new(
                -1. + 2. * self.random.unit(),
                1. + self.random.unit(),
                -1. + 2. * self.random.unit(),
            )
            .normalize()
                * speed;
            let slot = self.slot(i);
            if slot.count > 0 {
                let count = self.remove(i, slot.count);
                result.push((Slot { count, ..slot }, velocity.to_array()));
            }
        }
        result
    }
}
impl Container for Chest {
    fn index(&self, address: usize) -> Option<usize> {
        self.index(address)
    }
    fn slot(&self, index: usize) -> Slot {
        self.slot(index)
    }
    fn capacity(&self, index: usize, value: u32) -> u32 {
        self.capacity(index, value)
    }
    fn add(&mut self, index: usize, value: u32, count: u32, _cat: &Catalog, _level: f32) -> bool {
        self.add(index, value, count)
    }
    fn remove(&mut self, index: usize, count: u32, _cat: &Catalog, _level: f32) -> u32 {
        self.remove(index, count)
    }
}

impl PartialEq for Chest {
    fn eq(&self, other: &Self) -> bool {
        self.identity == other.identity
            && self.slots == other.slots
            && self.random.state() == other.random.state()
    }
}
/// Original Project.xml stores only occupied slots; runtime/own server saves remain separate.
pub fn import_world(path: &std::path::Path) -> Result<Vec<([i32; 3], Chest)>, String> {
    let xml = std::fs::read_to_string(path.join("Project.xml")).map_err(|e| e.to_string())?;
    let doc = roxmltree::Document::parse(&xml).map_err(|e| e.to_string())?;
    let mut result = Vec::new();
    for entity in doc.descendants().filter(|n| {
        n.has_tag_name("Entity") && matches!(n.attribute("Name"), Some("Chest" | "Dispenser"))
    }) {
        let component = |name| {
            entity
                .children()
                .find(|n| n.attribute("Name") == Some(name))
        };
        let coordinates = component("BlockEntity")
            .and_then(|n| {
                n.children()
                    .find(|n| n.attribute("Name") == Some("Coordinates"))
            })
            .and_then(|n| n.attribute("Value"))
            .ok_or("Source chest coordinates missing")?;
        let coordinates = coordinates
            .split(',')
            .map(|s| s.trim().parse::<i32>())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        let cell: [i32; 3] = coordinates
            .try_into()
            .map_err(|_| "Invalid source chest coordinates")?;
        if !sc_core::is_valid_y(cell[1])
            || cell[0].unsigned_abs() > 1_000_000
            || cell[2].unsigned_abs() > 1_000_000
        {
            return Err("Source chest out of bounds".into());
        }
        let kind = entity.attribute("Name").ok_or("Missing container type")?;
        let id = if kind == "Dispenser" { 216 } else { 45 };
        let mut chest = Chest::for_block(
            id,
            result.len() as u64,
            cell[0] as u32 ^ cell[2] as u32 ^ 42,
        );
        let component = component(kind).ok_or("Source container inventory missing")?;
        if let Some(slots) = component
            .children()
            .find(|n| n.attribute("Name") == Some("Slots"))
        {
            for slot in slots.children().filter(roxmltree::Node::is_element) {
                let index = slot
                    .attribute("Name")
                    .and_then(|n| n.strip_prefix("Slot"))
                    .and_then(|s| s.parse::<usize>().ok())
                    .filter(|i| *i < chest.slots.len())
                    .ok_or("Invalid source chest slot")?;
                let field = |name| {
                    slot.children()
                        .find(|n| n.attribute("Name") == Some(name))
                        .and_then(|n| n.attribute("Value"))
                };
                let value = field("Contents")
                    .ok_or("Source chest value missing")?
                    .parse::<i32>()
                    .map_err(|e| e.to_string())? as u32;
                let count = field("Count")
                    .ok_or("Source chest count missing")?
                    .parse::<u32>()
                    .map_err(|e| e.to_string())?;
                if chest.slots[index].count > 0 {
                    return Err("Duplicate source chest slot".into());
                }
                chest.slots[index] = Slot { value, count };
            }
        }
        if !chest.valid() || result.iter().any(|(p, _)| *p == cell) {
            return Err("Invalid source chest contents or duplicate block entity".into());
        }
        result.push((cell, chest));
    }
    Ok(result)
}

pub fn face_texture(value: u32, face: usize) -> u32 {
    if face >= 4 {
        return 42;
    }
    let front = match value >> 14 {
        0 => 0,
        1 => 1,
        2 => 2,
        _ => 3,
    };
    if face == front {
        27
    } else if face == (front + 2) % 4 {
        26
    } else {
        25
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn imports_actual_source_saved_sparse_chest_xml() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("Project.xml"),
            sc_core::test_fixtures::include_fixture_str!("chest24/source-project.xml"),
        )
        .unwrap();
        let entries = super::import_world(dir.path()).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].0, [0, 65, 1]);
        let c = &entries[0].1;
        assert_eq!(c.slot(0).count, 0);
        assert_eq!(
            c.slot(1),
            crate::inventory::Slot {
                value: 45,
                count: 1
            }
        );
        assert_eq!(
            c.slot(15),
            crate::inventory::Slot {
                value: 278531,
                count: 3
            }
        );
        assert!(c.valid());
    }
}
