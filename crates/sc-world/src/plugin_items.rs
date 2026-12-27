//! Compile-time plugin item and weapon-attachment registry.
//!
//! Only registered once during process startup before world/catalog creation.
use crate::{
    catalog::{Block, InHand, Recipe},
    creative,
    inventory::Slot,
    item_damage,
    pickables,
};
use std::sync::OnceLock;

/// One optional compile-time item definition provided by a downstream plugin crate.
pub struct ItemDef {
    pub id: u16,
    pub name: &'static str,
    pub crafting_id: &'static str,
    pub category: &'static str,
    pub in_hand: InHand,
    pub pickable: pickables::Properties,
    pub damage: item_damage::Properties,
    pub recipes: &'static [RecipeDef],
    pub attachment: Option<AttachmentDef>,
}

pub struct RecipeDef {
    pub pattern: &'static [&'static str; 9],
    pub count: u32,
    pub level: f32,
}

/// Pure bit-level attachment codec mounted onto a host weapon item (e.g. scope on musket).
pub struct AttachmentDef {
    pub host_id: u16,
    pub max_uses: u8,
    pub shift: u32,
    pub mask: u32,
}

impl AttachmentDef {
    pub fn remaining(&self, host_value: u32) -> u8 {
        (((host_value >> (14 + self.shift)) & self.mask) as u8).min(self.max_uses)
    }

    pub fn set_remaining(&self, host_value: u32, remaining: u8) -> u32 {
        let clamped = u32::from(remaining.min(self.max_uses));
        let shifted = self.mask << (14 + self.shift);
        (host_value & !0x3c00 & !shifted) | (clamped << (14 + self.shift))
    }

    pub fn install(&self, host: Slot, attachment_value: u32, attachment_id: u16) -> Option<u32> {
        if host.count == 0
            || (host.value & 1023) as u16 != self.host_id
            || (attachment_value & 1023) as u16 != attachment_id
            || self.remaining(host.value) > 0
        {
            return None;
        }
        let used = item_damage::get(attachment_value);
        let remaining = u32::from(self.max_uses).saturating_sub(used);
        if remaining == 0 {
            return None;
        }
        Some(self.set_remaining(host.value, remaining as u8))
    }

    /// Returns `(host_without_attachment, detached_attachment_item_value)` when mounted.
    pub fn detach(&self, host_value: u32, attachment_id: u16) -> Option<(u32, u32)> {
        if (host_value & 1023) as u16 != self.host_id {
            return None;
        }
        let remaining = self.remaining(host_value);
        if remaining == 0 {
            return None;
        }
        let damage = u32::from(self.max_uses - remaining);
        let detached = item_damage::set(u32::from(attachment_id), damage);
        Some((self.set_remaining(host_value, 0), detached))
    }
}

static ITEMS: OnceLock<&'static [ItemDef]> = OnceLock::new();

pub fn register(items: &'static [ItemDef]) {
    let registered = ITEMS.get_or_init(|| {
        for (i, item) in items.iter().enumerate() {
            assert!(item.id >= 264 && item.id < 1024, "plugin item id out of range");
            assert!(!items[..i].iter().any(|other| other.id == item.id));
            if let Some(att) = &item.attachment {
                assert!(att.max_uses > 0 && u32::from(att.max_uses) <= att.mask);
                let host_dmg = item_damage::properties(u32::from(att.host_id));
                let att_bits = u64::from(att.mask) << att.shift;
                let host_bits = u64::from(host_dmg.mask) << host_dmg.shift;
                assert!(att_bits <= 0x3ffff, "attachment bits exceed 18-bit item data");
                assert!(
                    att_bits & host_bits == 0,
                    "attachment bits overlap host damage bits"
                );
            }
        }
        items
    });
    assert!(
        std::ptr::eq(*registered, items),
        "plugin_items::register called with a different slice"
    );
}

pub fn items() -> &'static [ItemDef] {
    ITEMS.get().copied().unwrap_or(&[])
}

pub fn get(id: u16) -> Option<&'static ItemDef> {
    items().iter().find(|item| item.id == id)
}

pub fn pickable_properties(id: u16) -> Option<&'static pickables::Properties> {
    get(id).map(|item| &item.pickable)
}

pub fn damage_properties(id: u16) -> Option<&'static item_damage::Properties> {
    get(id).map(|item| &item.damage)
}

pub fn append_catalog(
    blocks: &mut std::collections::HashMap<u16, Block>,
    recipes: &mut Vec<Recipe>,
) {
    for item in items() {
        blocks.insert(
            item.id,
            Block {
                name: item.name.into(),
                drop_id: item.id,
                crafting: item.crafting_id.into(),
                tile: 0,
                collidable: false,
                friction: 1.,
                no_smooth_rise: false,
                fluid_blocker: false,
                drop_count: 1.,
                experience_count: 0.,
                required_tool: 0,
                tool_level: 0,
                ray_flags: 0,
                placeable: false,
                dig: 3,
                resilience: 1.,
                power: [1.; 3],
                in_hand: item.in_hand,
            },
        );
        for recipe in item.recipes {
            let identity = recipes.len();
            recipes.push(Recipe {
                identity: Some(identity),
                pattern: recipe
                    .pattern
                    .chunks(3)
                    .map(|row| row.iter().map(|s| (*s).to_owned()).collect())
                    .collect(),
                result: u32::from(item.id),
                count: recipe.count,
                remains: None,
                heat: 0.,
                level: recipe.level,
                message: None,
            });
        }
    }
}

pub fn creative_entries() -> impl Iterator<Item = creative::Entry> {
    items().iter().map(|item| creative::Entry {
        value: u32::from(item.id),
        category: item.category.into(),
        name: item.name.into(),
        texture_slot: 0,
        tint: [255, 255, 255, 255],
    })
}

pub fn install_attachment(target: Slot, incoming: u32) -> Option<u32> {
    let incoming_id = (incoming & 1023) as u16;
    let item = get(incoming_id)?;
    item.attachment.as_ref()?.install(target, incoming, item.id)
}

fn host_attachment(host_value: u32) -> Option<(&'static ItemDef, &'static AttachmentDef)> {
    let host_id = (host_value & 1023) as u16;
    items().iter().find_map(|item| {
        let att = item.attachment.as_ref()?;
        (att.host_id == host_id).then_some((item, att))
    })
}

pub fn detach_attachment(host_value: u32) -> Option<(u32, u32)> {
    let (item, att) = host_attachment(host_value)?;
    att.detach(host_value, item.id)
}

/// Returns `(remaining_uses, max_uses)` if `host_value` currently carries a registered attachment.
pub fn attachment_wear(host_value: u32) -> Option<(u32, u32)> {
    let (_, att) = host_attachment(host_value)?;
    let rem = att.remaining(host_value);
    (rem > 0).then_some((u32::from(rem), u32::from(att.max_uses)))
}

pub fn has_attachment(host_value: u32) -> bool {
    attachment_wear(host_value).is_some()
}

/// Consumes one use of the mounted attachment (leaving `0` = broken/removed when depleted).
pub fn consume_attachment_use(host_value: u32) -> u32 {
    if let Some((_, att)) = host_attachment(host_value) {
        let rem = att.remaining(host_value);
        if rem > 0 {
            return att.set_remaining(host_value, rem - 1);
        }
    }
    host_value
}
