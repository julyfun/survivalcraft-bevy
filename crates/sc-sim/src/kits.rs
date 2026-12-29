use crate::{
    authority::Core,
    simulation::{entities::Equipment, interactions::eye_forward, placement},
};
use bevy::math::{IVec3, Vec3};
use sc_world::{
    catalog::Catalog,
    chest::Chest,
    creative,
    inventory::{HOT_SLOTS, Inventory, SLOTS},
    protocol::PlayerId,
    shapes,
};

// Crafting IDs accept an optional data suffix. '?' skips an unavailable plugin item.
const GUN: &[&str] = &[
    "gunpowder",
    "cottonwad",
    "musket",
    "bullet:0",
    "bullet:1",
    "sniperscope?",
];

// Counts are totals. The chest splits them into legal stacks.
pub(crate) const GUNKIT: &[(&str, u32)] = &[
    ("bullet:0", 48),
    ("cottonwad", 48),
    ("gunpowder", 48),
    ("musket", 1),
    ("sniperscope?", 1),
    ("clothing:10", 1), // Iron helmet
    ("clothing:3", 1),  // Iron chest plate
    ("clothing:4", 1),  // Iron leggings
    ("clothing:9", 1),  // Iron boots
];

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

impl Core {
    pub(crate) fn give_kit(&mut self, id: PlayerId, name: &str) -> Result<String, String> {
        let player = self.player(id).ok_or("Unknown player")?;
        let mut feedback = format!("Received kit '{name}'");
        let mut resolve = |item: &str| {
            let ingredient = item.strip_suffix('?').unwrap_or(item);
            if let Some(value) = creative_value(self.simulation.catalog(), ingredient) {
                Ok(Some(value))
            } else if ingredient != item {
                feedback.push_str(&format!(" (missing {ingredient})"));
                Ok(None)
            } else {
                Err(format!("Unknown kit item '{item}'"))
            }
        };
        match name {
            "gun" => {
                let values = GUN
                    .iter()
                    .filter_map(|item| resolve(item).transpose())
                    .collect::<Result<Vec<_>, _>>()?;
                let mut equipment = self
                    .simulation
                    .world
                    .get_mut::<Equipment>(player.entity)
                    .ok_or("Missing equipment")?;
                replace(&mut equipment.inventory, &values)?;
            }
            "gunkit" => {
                let mut chest = Chest::default();
                for &(item, count) in GUNKIT {
                    if let Some(value) = resolve(item)?
                        && chest.acquire(value, count) != 0
                    {
                        return Err("Kit does not fit in a chest".into());
                    }
                }
                let feet = Vec3::from_array(player.view.position).with_y(player.bounds(0.).0.y);
                let forward = eye_forward(player.view.yaw, 0.);
                let cell = self
                    .kit_chest_cell(feet, forward)
                    .ok_or("No room for a chest nearby")?;
                let (value, _) =
                    shapes::placement(45, 0, 4, 1., cell.as_vec3() + Vec3::splat(0.5) - feet);
                self.edit(cell, value);
                if let Some(error) = &self.simulation_error {
                    return Err(error.clone());
                }
                self.add_chest(cell)?.slots = chest.slots;
            }
            _ => return Err(format!("Unknown kit '{name}'")),
        }
        Ok(feedback)
    }

    fn kit_chest_cell(&self, feet: Vec3, forward: Vec3) -> Option<IVec3> {
        let origin = feet.floor().as_ivec3();
        let terrain = self.simulation.terrain();
        let mut cells = (-1..=1)
            .flat_map(|x| (-1..=1).map(move |z| origin + IVec3::new(x, 0, z)))
            .filter(|&p| p != origin)
            .collect::<Vec<_>>();
        let aim = feet + forward * 1.25 - Vec3::splat(0.5);
        let distance = |p: &IVec3| p.as_vec3().distance_squared(aim);
        cells.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
        let empty = |p| terrain.loaded_value(p).is_some_and(|v| v & 1023 == 0);
        cells.into_iter().find(|&p| {
            p.y > 0
                && empty(p)
                && empty(p + IVec3::Y)
                && self.simulation.store(&p.to_array()).is_none()
                && !placement::occupied(
                    &self.simulation.world,
                    p.as_vec3(),
                    p.as_vec3() + Vec3::ONE,
                )
        })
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
