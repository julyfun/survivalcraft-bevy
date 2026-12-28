use crate::simulation::{AuthorityWorld, entities::Equipment};
use bevy::prelude::Entity;
use sc_world::{
    catalog::Catalog,
    creative,
    inventory::{HOT_SLOTS, Inventory, SLOTS},
};

// Ordered crafting ingredients. A trailing '?' allows an absent plugin item.
const KITS: &[(&str, &[&str])] = &[(
    "gun",
    &[
        "gunpowder",
        "cottonwad",
        "musket",
        "bullet:0",
        "bullet:1",
        "sniperscope?",
    ],
)];

fn creative_value(catalog: &Catalog, item: &str) -> Option<u32> {
    let (id, data) = match item.split_once(':') {
        Some((id, data)) => (id, data.parse().ok()?),
        None => (item, 0),
    };
    creative::catalog()
        .entries
        .iter()
        .map(|e| e.value)
        .find(|&value| {
            value >> 14 == data
                && !id.is_empty()
                && catalog
                    .blocks
                    .get(&((value & 1023) as u16))
                    .is_some_and(|block| block.crafting == id)
        })
}

impl AuthorityWorld {
    pub(crate) fn give_kit(&mut self, entity: Entity, name: &str) -> Result<String, String> {
        let (_, items) = KITS
            .iter()
            .find(|(key, _)| *key == name)
            .ok_or_else(|| format!("Unknown kit '{name}'"))?;
        let mut values = Vec::with_capacity(items.len());
        let mut feedback = format!("Received kit '{name}'");
        for &item in *items {
            let ingredient = item.strip_suffix('?').unwrap_or(item);
            if let Some(value) = creative_value(self.catalog(), ingredient) {
                values.push(value);
            } else if ingredient != item {
                feedback.push_str(&format!(" (missing {ingredient})"));
            } else {
                return Err(format!("Unknown kit item '{item}'"));
            }
        }
        let mut equipment = self
            .world
            .get_mut::<Equipment>(entity)
            .ok_or("Missing equipment")?;
        replace(&mut equipment.inventory, &values)?;
        Ok(feedback)
    }
}

fn replace(inventory: &mut Inventory, values: &[u32]) -> Result<(), String> {
    let visible = usize::from(inventory.visible);
    if !inventory.creative || values.len() > visible + SLOTS - HOT_SLOTS {
        return Err("Kit does not fit in creative inventory".into());
    }
    for (slot, &value) in (0..visible).chain(HOT_SLOTS..SLOTS).zip(values) {
        inventory.add_slot(slot, value, 1);
    }
    Ok(())
}

#[test]
fn overflow_skips_hidden_slots_and_never_partially_applies() {
    let mut inventory = Inventory::creative();
    inventory.visible = 7;
    inventory.slots.fill(sc_world::inventory::Slot {
        value: 3,
        count: creative::COUNT,
    });
    replace(&mut inventory, &[1, 2, 3, 4, 5, 6, 7, 8, 9]).unwrap();
    assert_eq!(
        inventory.slots[..13]
            .iter()
            .map(|s| s.value)
            .collect::<Vec<_>>(),
        [1, 2, 3, 4, 5, 6, 7, 3, 3, 3, 8, 9, 3]
    );
    let before = inventory.clone();
    assert!(replace(&mut inventory, &[1; SLOTS]).is_err());
    assert_eq!(inventory, before);
}
