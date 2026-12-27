//! Inventory scans follow server ticks. Sleep can advance multiple world minutes per scan.
use super::{entities::Equipment, inventories::Contents, *};
use sc_world::{crafting_table::Table, food, inventory::Slot, world_rules::Mode};
use std::ops::Range;

const MINUTE: f64 = 60.;

fn enabled(rules: &Rules) -> bool {
    rules.mode != Mode::Creative as u8 && rules.mode != Mode::Adventure as u8
}

pub(super) fn scan_due(frame: Res<Frame>) -> bool {
    frame
        .tick
        .is_multiple_of((MINUTE * sc_world::protocol::HZ) as u64)
}

fn age(value: &mut u32, steps: &Range<u64>) -> bool {
    let next = food::advance_rot(*value, steps);
    let changed = next != *value;
    *value = next;
    changed
}

fn slots(slots: &mut [Slot], steps: &Range<u64>) -> bool {
    let mut changed = false;
    for slot in slots.iter_mut().filter(|s| s.count > 0) {
        changed |= age(&mut slot.value, steps);
    }
    changed
}

fn table(table: &mut Table, steps: &Range<u64>, catalog: &Catalog) -> bool {
    // The result is a recipe preview, not an owned stack.
    let result = table.result_index();
    let changed = slots(&mut table.slots[..result], steps);
    if changed {
        table.refresh(catalog, table.level);
    }
    changed
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Items<'w, 's> {
    players: Query<'w, 's, &'static mut Equipment, With<Simulated>>,
    stores: Query<'w, 's, &'static mut inventories::Store>,
    drops: Query<'w, 's, &'static mut items::DroppedItem>,
    projectiles: Query<'w, 's, &'static mut weapons::ProjectileBody>,
    moving: Query<'w, 's, &'static mut moving::MovingSet, Without<moving::Retired>>,
}

pub(super) fn scan(
    mut time: ResMut<timeflow::WorldTime>,
    rules: Res<Rules>,
    catalog: Res<Catalog>,
    mut items: Items,
    mut save: ResMut<SaveRequest>,
) {
    let steps = time.rot_step..time.elapsed_minutes();
    time.rot_step = steps.end;
    if !enabled(&rules) || steps.is_empty() {
        return;
    }
    let mut changed = false;
    for mut gear in &mut items.players {
        changed |= slots(&mut gear.inventory.slots, &steps);
        changed |= table(&mut gear.personal_crafting, &steps, &catalog);
    }
    for mut store in &mut items.stores {
        changed |= match &mut store.contents {
            Contents::Chest(c) => slots(&mut c.slots, &steps),
            Contents::Table(t) => table(t, &steps, &catalog),
            Contents::Furnace(f) => {
                let dirty = slots(&mut f.slots, &steps);
                f.update_recipe |= dirty;
                dirty
            }
        };
    }
    for mut drop in &mut items.drops {
        changed |= age(&mut drop.state.value, &steps);
    }
    for mut projectile in &mut items.projectiles {
        changed |= age(&mut projectile.state.value, &steps);
    }
    for mut set in &mut items.moving {
        for block in &mut set.0.blocks {
            changed |= age(&mut block.value, &steps);
        }
    }
    save.record(changed);
}

// Only pumpkins can spoil while placed. Skip the terrain walk on intervening passes.
pub(super) fn poll_due(frame: Res<Frame>, rules: Res<Rules>) -> bool {
    enabled(&rules)
        && frame.age >= MINUTE
        && sc_world::spread::periodic(frame.age, frame.dt, MINUTE)
        && ((frame.age / MINUTE) as u64 - 1).is_multiple_of(u64::from(food::PUMPKIN_ROT_PERIOD))
}

pub(super) fn poll_pumpkins(
    mut terrain: ResMut<Terrain>,
    mut spread: ResMut<items::SpreadState>,
    mut save: ResMut<SaveRequest>,
) {
    let mut changes = Vec::new();
    for (key, chunk) in &terrain.chunks {
        let origin = IVec3::new(key.x * 16, 0, key.y * 16);
        for (p, _) in chunk.positions_matching(|id| id == 131) {
            let value = chunk.value(p.x, p.y, p.z);
            if food::rot_period(value) > 0 {
                changes.push((
                    origin + p,
                    sc_world::item_damage::damage_with_limit(value, 1, 1),
                ));
            }
        }
    }
    changes.sort_unstable_by_key(|(p, _)| p.to_array());
    save.record(!changes.is_empty());
    for (cell, value) in changes {
        spread.0.change(&mut terrain, cell, value);
    }
}
