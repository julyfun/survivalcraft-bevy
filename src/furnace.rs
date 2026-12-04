//! ComponentFurnace's ordered float32 update, storage and save/load semantics.
use crate::builtin::Json;
use crate::{
    catalog::{Catalog, Recipe},
    crafting_table::{Container, REMAINS, RESULT},
    inventory::Slot,
    noise::Random,
};
use serde::{Deserialize, Serialize};

pub const FUEL: usize = 37;
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Fuel {
    pub heat: f32,
    pub duration: f32,
    pub pressure: f32,
    pub incendiary: bool,
}
pub struct Tick {
    pub explosion: Option<Fuel>,
    /// Matches the original slot/heat save trigger without cloning the inventory.
    pub changed: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExplosionRequest {
    pub cell: [i32; 3],
    pub pressure: f32,
    pub incendiary: bool,
}
#[derive(Deserialize)]
struct Clothing {
    index: usize,
    can_dye: bool,
}
#[derive(Deserialize)]
struct Metadata {
    fuels: Vec<Fuel>,
    clothing: Vec<Clothing>,
}
static DATA: Json<Metadata> = Json::new("furnace metadata", include_bytes!("data/furnace24.json"))
    .checked(|data: &Metadata| {
        if data.fuels.len() != 1024 {
            return Err("Invalid packed fuel table");
        }
        Ok(())
    });

pub(crate) fn validate_metadata() -> Result<(), &'static str> {
    DATA.validate()
}
pub fn fuel(value: u32) -> Fuel {
    DATA.get()
        .ok()
        .and_then(|data| data.fuels.get((value & 1023) as usize))
        .copied()
        .unwrap_or_default()
}

/// Both heated GetAdHocCraftingRecipe overrides, in original block-index order.
/// Furniture's world-dependent override only applies at zero heat.
pub fn dye_recipe(cat: &Catalog, grid: &[Option<u32>; 9], heat: f32) -> Option<Recipe> {
    if heat < 1. {
        return None;
    }
    let items: Vec<_> = grid.iter().flatten().copied().collect();
    if items.len() != 2 {
        return None;
    }
    let ingredient = |id: u16| {
        items.iter().find_map(|&v| {
            (cat.blocks.get(&((v & 1023) as u16))?.crafting == cat.blocks.get(&id)?.crafting)
                .then_some(u32::from(id) | ((v >> 14) << 14))
        })
    };
    let target = ingredient(203).or_else(|| ingredient(208))?;
    let clothes = target & 1023 == 203;
    let data = target >> 14;
    if clothes
        && !DATA
            .get()
            .ok()?
            .clothing
            .iter()
            .any(|c| c.index == (data & 255) as usize && c.can_dye)
    {
        return None;
    }
    let color = if clothes { (data >> 12) & 15 } else { data };
    let paint = ingredient(129);
    let bleach = ingredient(128);
    let (next, bucket, bucket_color) = if let Some(paint) = paint {
        let c = (paint >> 14) & 15;
        // ColorToCmyk addition: two black components overflow to color 15.
        let next = if color & c & 8 != 0 {
            15
        } else {
            (color | c) & 15
        };
        (next, paint, c)
    } else {
        (0, bleach?, 0)
    };
    if next == color {
        return None;
    }
    let result = if clothes {
        crate::item_damage::set(
            203 | (((data & 255) | (next << 12)) << 14),
            crate::item_damage::get(target),
        )
    } else {
        208 | (next << 14)
    };
    let wear = (crate::item_damage::properties(bucket).durability / 4).max(1) as u32;
    let remains = crate::item_damage::damage(
        (bucket & 1023) | (bucket_color << 14),
        crate::item_damage::get(bucket) + wear,
    );
    Some(Recipe {
        pattern: grid
            .chunks(3)
            .map(|row| {
                row.iter()
                    .map(|v| {
                        v.map_or_else(String::new, |v| {
                            format!("{}:{}", cat.blocks[&((v & 1023) as u16)].crafting, v >> 14)
                        })
                    })
                    .collect()
            })
            .collect(),
        result,
        count: 1,
        remains: (remains != 0).then_some((remains, 1)),
        heat: 1.,
        ..Recipe::default()
    })
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Furnace {
    pub size: u8,
    pub slots: Vec<Slot>,
    pub identity: u64,
    pub fire: f32,
    pub heat: f32,
    pub progress: f32,
    pub message: Option<String>,
    random: Random,
    #[serde(skip)]
    pub(crate) matched: Option<Recipe>,
    #[serde(skip)]
    pub(crate) update_recipe: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedFurnace {
    size: u8,
    slots: Vec<Slot>,
    identity: u64,
    fire: f32,
    heat: f32,
    random: Random,
}
impl Default for Furnace {
    fn default() -> Self {
        Self::new(2, 0, 42)
    }
}
impl Furnace {
    pub fn new(size: u8, identity: u64, seed: u32) -> Self {
        Self {
            size,
            slots: vec![Slot::default(); usize::from(size) + 3],
            identity,
            fire: 0.,
            heat: 0.,
            progress: 0.,
            message: None,
            random: Random::new(seed),
            matched: None,
            update_recipe: true,
        }
    }
    pub fn fuel_index(&self) -> usize {
        usize::from(self.size)
    }
    pub fn result_index(&self) -> usize {
        usize::from(self.size) + 1
    }
    pub fn remains_index(&self) -> usize {
        usize::from(self.size) + 2
    }
    pub fn index(&self, address: usize) -> Option<usize> {
        match address {
            RESULT => Some(self.result_index()),
            REMAINS => Some(self.remains_index()),
            FUEL => Some(self.fuel_index()),
            26..=28 if address - 26 < self.size as usize => Some(address - 26),
            _ => None,
        }
    }
    pub fn address(&self, index: usize) -> usize {
        if index == self.fuel_index() {
            FUEL
        } else if index == self.result_index() {
            RESULT
        } else if index == self.remains_index() {
            REMAINS
        } else {
            26 + index
        }
    }
    pub fn slot(&self, index: usize) -> Slot {
        self.slots
            .get(index)
            .filter(|s| s.count > 0)
            .copied()
            .unwrap_or_default()
    }
    pub fn capacity(&self, index: usize, value: u32) -> u32 {
        if index >= self.slots.len() || (index == self.fuel_index() && fuel(value).heat <= 0.) {
            0
        } else {
            crate::pickables::properties(value).max_stack
        }
    }
    pub fn valid(&self) -> bool {
        (1..=3).contains(&self.size)
            && self.slots.len() == self.size as usize + 3
            && self.fire.is_finite()
            && self.fire >= 0.
            && self.heat.is_finite()
            && self.heat >= 0.
            && self.slots.iter().enumerate().all(|(i, s)| {
                s.count == 0 || (s.value & 1023 != 0 && s.count <= self.capacity(i, s.value))
            })
    }
    pub fn add(&mut self, index: usize, value: u32, count: u32) -> bool {
        self.update_recipe = true;
        if count > 0 && index < self.slots.len() {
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
        }
        true
    }
    pub fn remove(&mut self, index: usize, count: u32) -> u32 {
        self.update_recipe = true;
        if let Some(s) = self.slots.get_mut(index) {
            let n = s.count.min(count);
            s.count -= n;
            n
        } else {
            0
        }
    }
    pub fn save(&self) -> SavedFurnace {
        SavedFurnace {
            size: self.size,
            slots: self
                .slots
                .iter()
                .map(|s| if s.count > 0 { *s } else { Slot::default() })
                .collect(),
            identity: self.identity,
            fire: self.fire,
            heat: self.heat,
            random: self.random.clone(),
        }
    }
    pub fn load(saved: SavedFurnace) -> Self {
        Self {
            size: saved.size,
            slots: saved.slots,
            identity: saved.identity,
            fire: saved.fire,
            heat: saved.heat,
            progress: 0.,
            message: None,
            random: saved.random,
            matched: None,
            update_recipe: true,
        }
    }
    fn find(&self, cat: &Catalog, heat: f32, level: f32) -> Option<Recipe> {
        if heat <= 0. {
            return None;
        }
        let mut grid = [None; 9];
        for (i, g) in grid.iter_mut().enumerate().take(self.size as usize) {
            let s = self.slot(i);
            *g = (s.count > 0).then_some(s.value);
        }
        let r = cat.matching_recipe(&grid, heat, level)?;
        if r.result != 0 {
            if r.heat <= 0. {
                return None;
            }
            let s = self.slot(self.result_index());
            if s.count != 0
                && (s.value != r.result
                    || s.count + r.count > crate::pickables::properties(r.result).max_stack)
            {
                return None;
            }
            if let Some((value, count)) = r.remains
                && count > 0
            {
                let s = self.slot(self.remains_index());
                if (s.count > 0 && s.value != value)
                    || crate::pickables::properties(value)
                        .max_stack
                        .saturating_sub(s.count)
                        < count
                {
                    return None;
                }
            }
        }
        Some(r)
    }
    /// Returns an explosion request, to be processed by SubsystemExplosions after this update.
    pub fn tick(&mut self, cat: &Catalog, level: f32, dt: f32) -> Tick {
        let previous_heat = self.heat;
        let mut slots_changed = false;
        if self.heat > 0. {
            self.fire = (self.fire - dt).max(0.);
            if self.fire == 0. {
                self.heat = 0.;
            }
        }
        if self.update_recipe {
            self.update_recipe = false;
            let s = self.slot(self.fuel_index());
            let heat = if self.heat > 0. {
                self.heat
            } else if s.count > 0 {
                fuel(s.value).heat
            } else {
                0.
            };
            let next = self.find(cat, heat, level);
            self.message = next.as_ref().and_then(|r| r.message.clone());
            let same = match (&next, &self.matched) {
                (None, None) => true,
                (Some(a), Some(b)) => a.identity.is_some() && a.identity == b.identity,
                _ => false,
            };
            if !same {
                self.matched = next.filter(|r| r.result != 0);
                self.progress = 0.;
            }
        }
        if self.matched.is_none() {
            self.heat = 0.;
            self.fire = 0.;
        }
        let mut explosion = None;
        if self.matched.is_some() && self.fire <= 0. {
            let i = self.fuel_index();
            let s = self.slot(i);
            if s.count > 0 {
                let f = fuel(s.value);
                if f.pressure > 0. {
                    self.slots[i].count = 0;
                    slots_changed = true;
                    explosion = Some(f);
                } else if f.heat > 0. {
                    self.slots[i].count -= 1;
                    slots_changed = true;
                    self.fire = f.duration;
                    self.heat = f.heat;
                }
            }
        }
        if self.fire <= 0. {
            self.matched = None;
            self.progress = 0.;
        }
        if let Some(r) = &self.matched {
            self.progress = (self.progress + 0.15 * dt).min(1.);
            if self.progress >= 1. {
                for s in &mut self.slots[..self.size as usize] {
                    if s.count > 0 {
                        s.count -= 1;
                        slots_changed = true;
                    }
                }
                let i = self.result_index();
                let previous = self.slots[i];
                self.slots[i].value = r.result;
                self.slots[i].count += r.count;
                slots_changed |= self.slots[i] != previous;
                if let Some((value, count)) = r.remains
                    && count > 0
                {
                    let i = self.remains_index();
                    let previous = self.slots[i];
                    self.slots[i].value = value;
                    self.slots[i].count += count;
                    slots_changed |= self.slots[i] != previous;
                }
                self.matched = None;
                self.progress = 0.;
                self.update_recipe = true;
            }
        }
        Tick {
            explosion,
            changed: slots_changed || previous_heat != self.heat,
        }
    }
    pub fn drop_all(&mut self) -> Vec<(Slot, [f32; 3])> {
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
                self.remove(i, s.count);
                drops.push((s, velocity.to_array()));
            }
        }
        drops
    }
}
impl Container for Furnace {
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
