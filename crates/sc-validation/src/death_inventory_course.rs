//! Declared private save state before Runtime. Subsequent damage, drops, saves
//! and respawn use the ordinary authority protocol without state injection.
use sc_sim::authority::Core;
use sc_world::{
    inventory::Inventory,
    inventory_modes::Inactive,
    locomotion::Body,
};
use bevy::math::{IVec3, Vec3};
pub fn prepare(core: &mut Core) -> Result<(), String> {
    if !core.simulation.flat() || core.storage.save.exists() {
        return Err("Death inventory course requires a fresh private flat world".into());
    }
    let (id, _) = core.join("Owner".into(), None)?;
    core.disconnect(id);
    core.local_owner = Some(id);
    core.simulation.time_mut().elapsed = 100.;
    core.simulation.clear_creatures();
    *core.simulation.body_space_mut() = Default::default();
    core.simulation.time_mut().weather.enabled = false;
    core.simulation
        .set_spawn_point([0.5, 65. + sc_world::locomotion::EYE, 0.5]);
    let course_spawn = core.simulation.spawn_point();
    let survival = core.simulation.survival();
    for x in -5..=5 {
        for z in -5..=5 {
            core.edit(IVec3::new(x, 64, z), 2);
            for y in 65..=71 {
                core.edit(IVec3::new(x, y, z), 0);
            }
        }
    }
    core.simulation
        .configure_player_with_catalog(id, |actor, catalog| {
            actor.view.position = course_spawn;
            actor.view.yaw = 0.;
            actor.view.pitch = 0.;
            actor.view.health = 0.05;
            actor.view.level = 10.75;
            actor.life = None;
            let mut body = Body::from_eye(Vec3::from_array(course_spawn));
            body.standing = Some(2);
            actor.body = Some(body);
            let mut normal = Inventory::default();
            for (i, v, n) in [(0, 9, 7), (10, 3, 4), (25, 37 | (7 << 14), 1)] {
                assert!(normal.add_slot(i, v, n));
            }
            let mut creative = Inventory::creative();
            assert!(creative.add_slot(0, 3, 1));
            assert!(creative.add_slot(5, 89, 1));
            let (active, inactive, selected, other_selected) = if survival {
                (normal, creative, 0, 5)
            } else {
                (creative, normal, 5, 0)
            };
            actor.view.inventory = active;
            actor.view.selected = selected;
            actor.inactive_inventory = Some(Inactive {
                inventory: inactive,
                selected: other_selected,
            });
            actor.view.personal_crafting = sc_world::crafting_table::Table::new(2, 0, 77);
            actor.view.personal_crafting.slots[0] = sc_world::inventory::Slot { value: 9, count: 5 };
            actor.view.personal_crafting.slots[5] = sc_world::inventory::Slot {
                value: 90,
                count: 1,
            };
            actor.view.personal_crafting.refresh(catalog, 1.);
            let mut clothes = sc_world::clothing::State::new(42);
            for (i, values) in [vec![32, 30], vec![37, 1], vec![0], vec![26, 27]]
                .into_iter()
                .enumerate()
            {
                clothes.set(i, values.into_iter().map(|v| 203 | (v << 14)).collect());
            }
            actor.view.clothes = (&clothes).into();
            actor.clothing = Some(clothes);
        })?;
    core.save()
}
