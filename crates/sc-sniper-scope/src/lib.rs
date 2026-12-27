//! Optional compile-time Sniper Scope attachment for the vanilla Musket (ID 212).
use sc_world::{
    catalog::InHand,
    item_damage,
    pickables,
    plugin_items::{self, AttachmentDef, ItemDef, RecipeDef},
};

pub const SCOPE_ID: u16 = 264;
pub const MUSKET_ID: u16 = 212;
pub const MAX_SHOTS: u8 = 20;

#[cfg(feature = "client")]
mod client;
#[cfg(feature = "client")]
pub use client::client;

/// Data bits `13..18` in Musket's `value >> 14` hold `0` (detached) or `1..=20` remaining shots.
pub const ATTACHMENT: AttachmentDef = AttachmentDef {
    host_id: MUSKET_ID,
    max_uses: MAX_SHOTS,
    shift: 13,
    mask: 31,
};

#[cfg(feature = "client")]
pub const LOCALES: (&str, &str) = (
    include_str!("../locales/en-US.ftl"),
    include_str!("../locales/zh-CN.ftl"),
);

const RECIPES: &[RecipeDef] = &[RecipeDef {
    pattern: &["glass", "ironblock", "glass", "", "", "", "", "", ""],
    count: 1,
    level: 3.,
}];

static ITEMS: [ItemDef; 1] = [ItemDef {
    id: SCOPE_ID,
    name: "Sniper Scope",
    crafting_id: "sniperscope",
    category: "Tools",
    in_hand: InHand {
        scale: 0.45,
        offset: [0., 0.05, 0.],
        rotation: [0., 90., 0.],
    },
    pickable: pickables::Properties {
        id: SCOPE_ID,
        density: 2.5,
        category: String::new(),
        nutrition: 0.,
        egg: false,
        max_stack: 1,
        tip: 0.,
        category_mask: 0,
        non_food_mask: 0,
    },
    // `next <= durability` in item_damage yields `0..=19`, i.e., exactly 20 shots.
    damage: item_damage::Properties {
        durability: (MAX_SHOTS - 1) as i32,
        shift: 4,
        mask: 4095,
        preserve: 15,
        wrap: false,
        replacement: 0,
        replacement_mask: 0,
    },
    recipes: RECIPES,
    attachment: Some(ATTACHMENT),
}];

pub fn register() {
    plugin_items::register(&ITEMS);
}
