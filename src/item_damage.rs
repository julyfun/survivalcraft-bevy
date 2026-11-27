//! Block.GetDamage/SetDamage and BlocksManager.DamageItem, including subclass bit layouts.
use serde::Deserialize;
use std::sync::OnceLock;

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
pub fn properties(value: u32) -> &'static Properties {
    static DATA: OnceLock<Vec<Properties>> = OnceLock::new();
    &DATA.get_or_init(|| {
        #[derive(Deserialize)]
        struct Data {
            items: Vec<Properties>,
        }
        serde_json::from_str::<Data>(include_str!("data/item-damage24.json"))
            .expect("original damage metadata")
            .items
    })[(value & 1023) as usize]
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
