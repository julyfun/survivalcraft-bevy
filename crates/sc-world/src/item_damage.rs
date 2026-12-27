//! Item durability damage encoding and bit layouts.
use sc_core::builtin::Json;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Properties {
    pub durability: i32,
    pub shift: u32,
    pub mask: u32,
    pub preserve: u32,
    pub wrap: bool,
    pub replacement: u32,
    pub replacement_mask: u32,
}
#[derive(Deserialize)]
struct Table {
    items: Vec<Properties>,
}
static TABLE: Json<Table> = Json::new(
    "item-damage metadata",
    include_bytes!("../../../data/item-damage24.json"),
)
.checked(|table| {
    if table.items.len() != 1024 || table.items.iter().any(|item| item.shift >= 18) {
        return Err("Invalid packed block table");
    }
    Ok(())
});

pub fn validate_metadata() -> Result<(), &'static str> {
    TABLE.validate()
}

pub fn properties(value: u32) -> &'static Properties {
    static DEFAULT: Properties = Properties {
        durability: -1,
        shift: 0,
        mask: 0,
        preserve: 0x3ffff,
        wrap: false,
        replacement: 0,
        replacement_mask: 0,
    };
    let id = (value & 1023) as u16;
    if let Some(custom) = crate::plugin_items::damage_properties(id) {
        return custom;
    }
    TABLE
        .get()
        .ok()
        .and_then(|table| table.items.get(usize::from(id)))
        .unwrap_or(&DEFAULT)
}
pub fn get(value: u32) -> u32 {
    let p = properties(value);
    (value >> (14 + p.shift)) & p.mask
}
/// Only clear damage on items that use it. Other blocks store variants in those bits.
pub fn without_wear(value: u32) -> u32 {
    if properties(value).durability >= 0 || crate::food::rot_period(value) > 0 {
        set(value, 0)
    } else {
        value
    }
}
pub fn set(value: u32, damage: u32) -> u32 {
    let p = properties(value);
    let damage = if p.wrap {
        damage & p.mask
    } else {
        damage.min(p.mask)
    };
    (value & 0x3fff) | ((((value >> 14) & p.preserve) | (damage << p.shift)) << 14)
}
pub fn damage_with_limit(value: u32, count: u32, durability: i32) -> u32 {
    if durability < 0 {
        return value;
    }
    let p = properties(value);
    let next = get(value).saturating_add(count);
    if next <= durability as u32 {
        set(value, next)
    } else {
        p.replacement | (value & (p.replacement_mask << 14))
    }
}
pub fn damage(value: u32, count: u32) -> u32 {
    damage_with_limit(value, count, properties(value).durability)
}
#[derive(bevy::prelude::Resource, Clone, Default)]
pub struct Profiles {
    pub break_probability: std::collections::BTreeMap<u16, f32>,
    pub durability: std::collections::BTreeMap<u16, i32>,
}

impl Profiles {
    pub fn durability(&self, id: u16) -> i32 {
        self.durability
            .get(&id)
            .copied()
            .unwrap_or_else(|| properties(u32::from(id)).durability)
    }

    pub fn break_probability(&self, id: u16) -> f32 {
        self.break_probability.get(&id).copied().unwrap_or(0.)
    }
}

pub fn active(inventory: &mut crate::inventory::Inventory, slot: usize, count: u32) -> Option<u32> {
    active_inner(inventory, slot, count, &Profiles::default(), None)
}

pub fn active_with(
    inventory: &mut crate::inventory::Inventory,
    slot: usize,
    count: u32,
    profiles: &Profiles,
    random: &mut sc_core::noise::Random,
) -> Option<u32> {
    active_inner(inventory, slot, count, profiles, Some(random))
}

/// Returns `Some(broken_value)` whenever the item breaks (via probability or wear limit).
fn active_inner(
    inventory: &mut crate::inventory::Inventory,
    slot: usize,
    count: u32,
    profiles: &Profiles,
    random: Option<&mut sc_core::noise::Random>,
) -> Option<u32> {
    let previous = inventory.slot(slot);
    if previous.count == 0 {
        return None;
    }
    let id = (previous.value & 1023) as u16;
    let prob = profiles.break_probability(id);
    if prob > 0.
        && let Some(random) = random
    {
        for _ in 0..count {
            if random.unit() < prob {
                inventory.remove_slot(slot, 1);
                return Some(previous.value);
            }
        }
    }
    let next = damage_with_limit(previous.value, count, profiles.durability(id));
    if next != 0 {
        inventory.remove_slot(slot, previous.count);
        inventory.add_slot(slot, next, previous.count);
        None
    } else {
        inventory.remove_slot(slot, 1);
        Some(previous.value)
    }
}
