//! Inventory removals and their world objects form one ordered authority step.
use super::*;
use sc_world::protocol::WorldDropSource;

pub struct Request {
    pub source: WorldDropSource,
    pub index: usize,
    pub expected: Slot,
    pub single: bool,
    pub direction: [f32; 3],
}
pub(crate) fn validate_direction(direction: [f32; 3]) -> Result<(), String> {
    let square = direction[0] * direction[0]
        + direction[1] * direction[1]
        + direction[2] * direction[2];
    if direction.iter().any(|x| !x.is_finite()) || (square - 1.).abs() > 0.00001 {
        return Err("Invalid world drop direction".into());
    }
    Ok(())
}
impl Request {
    pub fn validate(&self) -> Result<(), String> {
        validate_direction(self.direction)?;
        if self.expected.count == 0 || self.expected.value & 1023 == 0 {
            return Err("Invalid world drop request".into());
        }
        Ok(())
    }
    pub fn bench(&self) -> Option<&BenchTarget> {
        match &self.source {
            WorldDropSource::Container(bench) => Some(bench),
            _ => None,
        }
    }
}
pub(super) struct Player<'a> {
    pub equipment: &'a mut Equipment,
    pub actions: &'a Actions,
    pub values: &'a mut CharacterValues,
    pub body: &'a sc_world::locomotion::Body,
    pub controller: &'a mut Controller,
    pub pending: bool,
}
pub(super) struct Emission {
    pub(super) value: u32,
    pub(super) count: u32,
    pub(super) position: [f32; 3],
    pub(super) velocity: [f32; 3],
    pub(super) animate_spawn: bool,
}
#[derive(Resource, Default)]
pub(super) struct Pending(pub Vec<Emission>);

pub(super) fn apply(
    player: &mut Player<'_>,
    operation: Operation,
    rules: &Rules,
    catalog: &Catalog,
    store: Option<&mut Store>,
    pending: &mut Vec<Emission>,
) -> Result<bool, String> {
    match operation {
        Operation::ActiveDrop { slot, expected } => {
            pending.push(active(player, slot, expected)?);
            Ok(true)
        }
        Operation::WorldDrop(request) => {
            pending.push(world(player, request, rules, catalog, store)?);
            Ok(true)
        }
        Operation::HotbarSize(count) => hotbar(player, count, rules, pending),
        Operation::AdoptHotbar => {
            let count = if rules.survival {
                sc_world::hotbar::MIN_VISIBLE
            } else {
                player
                    .equipment
                    .inventory
                    .visible
                    .clamp(sc_world::hotbar::MIN_VISIBLE, 10)
            };
            hotbar(player, count, rules, pending)
        }
        _ => Err("Unsupported inventory drop operation".into()),
    }
}

pub(super) fn detach_drop(eye: Vec3, value: u32, direction: [f32; 3]) -> Emission {
    Emission {
        value,
        count: 1,
        position: eye.to_array(),
        velocity: sc_core::world_drop::velocity(direction),
        animate_spawn: false,
    }
}
pub(super) fn active(
    player: &mut Player<'_>,
    slot: usize,
    expected: Slot,
) -> Result<Emission, String> {
    let inventory = &mut player.equipment.inventory;
    if slot >= sc_world::inventory::HOT_SLOTS
        || slot != usize::from(player.controller.input.selected)
        || expected.count == 0
        || inventory.slot(slot) != expected
    {
        return Err("Active inventory slot changed".into());
    }
    let height = if player.pending {
        sc_world::locomotion::HEIGHT
    } else {
        player.body.height()
    };
    let feet = Vec3::from_array(player.body.position);
    let forward = Quat::from_rotation_y(player.values.yaw) * Vec3::NEG_Z;
    let position = feet + Vec3::Y * (height * 0.66) + forward * 0.25;
    let velocity = Quat::from_euler(EulerRot::YXZ, player.values.yaw, player.values.pitch, 0.)
        * Vec3::NEG_Z
        * 8.;
    let count = inventory.remove_slot(slot, expected.count);
    Ok(Emission {
        value: expected.value,
        count,
        position: position.to_array(),
        velocity: velocity.to_array(),
        animate_spawn: false,
    })
}
pub(super) fn hotbar(
    player: &mut Player<'_>,
    count: u8,
    rules: &Rules,
    drops: &mut Vec<Emission>,
) -> Result<bool, String> {
    if !(sc_world::hotbar::MIN_VISIBLE..=10).contains(&count)
        || (rules.survival && count != sc_world::hotbar::MIN_VISIBLE)
    {
        return Err("Invalid hotbar capacity for this game mode".into());
    }
    let inventory = &mut player.equipment.inventory;
    let before = inventory.visible;
    let mut selected = i32::from(player.values.selected);
    let hidden = inventory.set_visible(i32::from(count), &mut selected, true);
    player.values.selected = selected as u8;
    player.controller.input.selected = player.values.selected;
    let position = (Vec3::from_array(player.body.position) + Vec3::Y * 0.5).to_array();
    let velocity = sc_world::hotbar::forward(player.values.yaw);
    drops.extend(hidden.into_iter().map(|slot| Emission {
        value: slot.value,
        count: slot.count,
        position,
        velocity,
        animate_spawn: true,
    }));
    Ok(before != count)
}
pub(super) fn world(
    player: &mut Player<'_>,
    request: Request,
    rules: &Rules,
    catalog: &Catalog,
    store: Option<&mut Store>,
) -> Result<Emission, String> {
    let index = request.index;
    let expected = request.expected;
    let count = sc_core::world_drop::count(expected.count, request.single, false);
    let removed = match request.source {
        WorldDropSource::Bag | WorldDropSource::Creative => {
            let creative = matches!(request.source, WorldDropSource::Creative);
            let inv = &mut player.equipment.inventory;
            if (creative
                && (rules.survival || !inv.creative || player.actions.open_bench.is_some()))
                || index
                    >= if creative {
                        inv.slots_count()
                    } else {
                        sc_world::inventory::SLOTS
                    }
                || (index < 10 && index >= usize::from(inv.visible))
                || inv.slot(index) != expected
            {
                return Err("Inventory source changed or hidden".into());
            }
            inv.remove_slot(index, count)
        }
        WorldDropSource::Clothing => {
            if player.actions.open_bench.is_some() || index >= 4 {
                return Err("Clothing unavailable".into());
            }
            let state = player
                .equipment
                .clothing
                .as_mut()
                .ok_or("Clothing unavailable")?;
            if state.slot(index) != expected {
                return Err("Clothing source changed".into());
            }
            let count = state.remove(index, count);
            player.equipment.clothes = (&*state).into();
            count
        }
        WorldDropSource::PersonalCrafting => {
            let table = &mut player.equipment.personal_crafting;
            if player.actions.open_bench.is_some()
                || index >= table.slots.len()
                || table.slot(index) != expected
            {
                return Err("Personal crafting source changed".into());
            }
            table.remove(index, count, catalog, player.values.level)
        }
        WorldDropSource::Container(bench) => {
            let store = store
                .filter(|_| player.actions.open_bench == Some(bench.cell))
                .ok_or(CLOSED)?;
            let length = store.len();
            let level = store.level;
            let table = store.container();
            if index >= length || table.slot(index) != expected {
                return Err("Container source changed".into());
            }
            table.remove(index, count, catalog, level)
        }
    };
    if removed == 0 {
        return Err("No complete item batch to drop".into());
    }
    Ok(Emission {
        value: expected.value,
        count: removed,
        position: player.body.eye_with_yaw(player.values.yaw).to_array(),
        velocity: sc_core::world_drop::velocity(request.direction),
        animate_spawn: false,
    })
}

pub(super) fn materialize(
    mut pending: ResMut<Pending>,
    mut registry: ResMut<items::Registry>,
    mut pool: ResMut<items::Pool>,
    frame: Res<Frame>,
    existing: Query<&items::DroppedItem>,
    mut commands: Commands,
) {
    let start_order = existing
        .iter()
        .map(|i| i.order)
        .max()
        .map_or(pool.0.items.len(), |i| i + 1);
    for (order, drop) in (start_order..).zip(std::mem::take(&mut pending.0)) {
        let mut state = pool.0.create(
            drop.value,
            drop.count,
            drop.position,
            Some(drop.velocity),
            None,
            frame.age,
        );
        state.animate_spawn = drop.animate_spawn;
        registry.0.insert(
            order,
            commands.spawn(items::DroppedItem { state, order }).id(),
        );
    }
}

#[cfg(test)]
#[path = "inventory_drops_tests.rs"]
mod tests;
