//! Block.GetDamage/SetDamage and BlocksManager.DamageItem, including subclass bit layouts.
use crate::builtin::Json;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Properties {
    pub durability: i32,
    shift: u32,
    mask: u32,
    preserve: u32,
    wrap: bool,
    replacement: u32,
    replacement_mask: u32,
}
#[derive(Deserialize)]
struct Table {
    items: Vec<Properties>,
}
static TABLE: Json<Table> = Json::new(
    "item-damage metadata",
    include_bytes!("data/item-damage24.json"),
)
.checked(|table| {
    if table.items.len() != 1024 || table.items.iter().any(|item| item.shift >= 18) {
        return Err("Invalid packed block table");
    }
    Ok(())
});

pub(crate) fn validate_metadata() -> Result<(), &'static str> {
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
    TABLE
        .get()
        .ok()
        .and_then(|table| table.items.get((value & 1023) as usize))
        .unwrap_or(&DEFAULT)
}
pub fn get(value: u32) -> u32 {
    let p = properties(value);
    (value >> (14 + p.shift)) & p.mask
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
pub fn damage(value: u32, count: u32) -> u32 {
    let p = properties(value);
    if p.durability < 0 {
        return value;
    }
    let next = get(value).saturating_add(count);
    if next <= p.durability as u32 {
        set(value, next)
    } else {
        p.replacement | (value & (p.replacement_mask << 14))
    }
}
pub fn active(inventory: &mut crate::inventory::Inventory, slot: usize, count: u32) {
    let previous = inventory.slot(slot);
    if previous.count == 0 {
        return;
    }
    let next = damage(previous.value, count);
    if next != 0 {
        inventory.remove_slot(slot, previous.count);
        inventory.add_slot(slot, next, previous.count);
    } else {
        inventory.remove_slot(slot, 1);
    }
}
