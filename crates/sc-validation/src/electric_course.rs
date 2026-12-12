//! Fresh private initial scene. Runtime owns every subsequent action.
use sc_sim::authority::Core;
use sc_world::{
    inventory::Inventory,
    locomotion::{Body, EYE},
};
use bevy::math::{IVec2, IVec3, Vec3};
pub fn prepare(core: &mut Core) -> Result<(), String> {
    if core.simulation.player_count() == 0 {
        let (id, _) = core.join("Player".into(), None)?;
        core.disconnect(id);
        core.local_owner = Some(id)
    }
    core.simulation.clear_creatures();
    core.simulation.clear_chests();
    core.simulation.clear_furnaces();
    core.simulation.time_mut().weather.enabled = false;
    core.simulation.time_mut().calendar.game_time = 50.;
    core.simulation.time_mut().elapsed = 50.;
    core.simulation.time_mut().calendar.mode = 1;
    for x in -2..=2 {
        for z in -2..=2 {
            core.simulation.terrain_mut().ensure(IVec2::new(x, z));
        }
    }
    for x in -10..=20 {
        for z in -10..=12 {
            core.edit(IVec3::new(x, 64, z), 3);
            for y in 65..=73 {
                core.edit(IVec3::new(x, y, z), 0)
            }
        }
    }
    for (p, v) in [
        ([0, 65, 0], 141 | (8 << 14)),
        ([1, 65, 0], 133 | (16 << 14)),
        ([2, 65, 0], 133 | (16 << 14)),
        ([3, 65, 0], 139 | (4 << 14)),
        ([6, 65, 0], 142 | (4 << 14)),
        ([7, 65, 0], 133 | (16 << 14)),
        ([8, 65, 0], 139 | (4 << 14)),
    ] {
        core.edit(IVec3::from_array(p), v)
    }
    core.simulation.set_spawn_point([0.5, 65. + EYE, 3.5]);
    let course_survival = core.simulation.survival();
    for (i, player_id) in core
        .simulation
        .player_ids()
        .collect::<Vec<_>>()
        .into_iter()
        .enumerate()
    {
        core.simulation.configure_player(player_id, |a| {
            let mut inventory = if course_survival {
                Inventory::default()
            } else {
                Inventory::creative()
            };
            inventory.visible = 7;
            for (slot, value, count) in [
                (0, 133, 32),
                (1, 141, 8),
                (2, 142, 8),
                (3, 139, 8),
                (4, 138, 8),
                (5, 162, 1),
                (10, 3, 32),
            ] {
                assert!(inventory.add_slot(slot, value, count))
            }
            a.view.inventory = inventory;
            a.view.level = 100.;
            a.view.health = 1.;
            a.view.food = 0.9;
            a.view.selected = 0;
            a.view.position = [0.5 + i as f32 * 6., 65. + EYE, 3.5];
            a.view.yaw = 0.;
            a.view.pitch = ((0.1 - EYE) / 3.).atan();
            a.body = Some(Body::from_eye(Vec3::from_array(a.view.position)));
            a.fatigue = Some(sc_world::sleep::Fatigue::new(1.));
        })?;
    }
    core.save()
}
pub fn prepare_logic(core: &mut Core) -> Result<(), String> {
    prepare(core)?;
    core.edit(IVec3::new(2, 65, 0), 140 | (17 << 14));
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |actor| {
            actor.view.inventory.remove_slot(5, 1);
            for (slot, id) in [
                (5, 140),
                (6, 137),
                (11, 143),
                (12, 156),
                (13, 134),
                (14, 135),
            ] {
                assert!(actor.view.inventory.add_slot(slot, id, 8));
            }
        })?;
    }
    core.save()
}

/// Declared pre-Runtime scene inside the original editor's strict three-metre reach.
pub fn prepare_voltage(core: &mut Core) -> Result<(), String> {
    prepare(core)?;
    let mut spawn = core.simulation.spawn_point();
    spawn[2] = 2.5;
    core.simulation.set_spawn_point(spawn);
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |actor| {
            actor.view.position[2] = 2.5;
            actor.view.pitch = ((0.1 - EYE) / 2.).atan();
            actor.body = Some(Body::from_eye(Vec3::from_array(actor.view.position)));
        })?;
    }
    core.save()
}

pub fn prepare_delay(core: &mut Core) -> Result<(), String> {
    prepare_voltage(core)?;
    core.edit(IVec3::new(0, 65, 0), 141 | (9 << 14));
    core.edit(IVec3::new(2, 65, 0), 224 | ((17 | (20 << 5)) << 14));
    core.edit(IVec3::new(3, 65, 0), 133 | (16 << 14));
    core.edit(IVec3::new(4, 65, 0), 139 | (4 << 14));
    let mut spawn = core.simulation.spawn_point();
    spawn[0] = 2.5;
    core.simulation.set_spawn_point(spawn);
    for (i, player_id) in core
        .simulation
        .player_ids()
        .collect::<Vec<_>>()
        .into_iter()
        .enumerate()
    {
        core.simulation.configure_player(player_id, |actor| {
            actor.view.position = [2.5 + i as f32 * 6., 65. + EYE, 2.5];
            actor.view.pitch = ((0.025 - EYE) / 2.).atan();
            actor.body = Some(Body::from_eye(Vec3::from_array(actor.view.position)));
            actor.view.inventory.remove_slot(5, sc_world::creative::COUNT);
            assert!(actor.view.inventory.add_slot(5, 145, 8));
            assert!(actor.view.inventory.add_slot(6, 224, 8));
        })?;
    }
    core.save()
}

/// Two declared original circuits: a 14-count pulse counter and a clocked SR latch.
/// Seeded memory belongs to the fixture before Runtime starts; all play uses input.
pub fn prepare_stateful(core: &mut Core) -> Result<(), String> {
    prepare(core)?;
    for x in -3..=9 {
        for z in -3..=3 {
            core.edit(IVec3::new(x, 65, z), 0);
        }
    }
    let wire = 133 | (16 << 14);
    for (p, v) in [
        ([0, 65, 0], 184 | (16 << 14)),
        ([1, 65, 0], 142 | (4 << 14)),
        ([-1, 65, 0], 142 | (4 << 14)),
        ([0, 65, -1], wire),
        ([0, 65, -2], 139 | (4 << 14)),
        ([0, 65, 1], wire),
        ([0, 65, 2], 139 | (4 << 14)),
        ([6, 65, 0], 146 | (16 << 14)),
        ([5, 65, 0], 141 | (8 << 14)),
        ([7, 65, 0], 141 | (8 << 14)),
        ([6, 65, 1], wire),
        ([6, 65, 2], 141 | (8 << 14)),
        ([6, 65, -1], wire),
        ([6, 65, -2], 139 | (4 << 14)),
    ] {
        core.edit(IVec3::from_array(p), v);
    }
    core.simulation.set_spawn_point([3.5, 65. + EYE, 2.5]);
    // Pending terrain edits must run before fixture memory is seeded, matching
    // source generated-chunk initialization instead of clearing this declared seed.
    core.simulation.circuit_mut().state.drain_notifications();
    core.simulation
        .circuit_mut()
        .state
        .persistent
        .write([0, 65, 0], 14. / 15.);
    for (i, player_id) in core
        .simulation
        .player_ids()
        .collect::<Vec<_>>()
        .into_iter()
        .enumerate()
    {
        core.simulation.configure_player(player_id, |actor| {
            actor.view.position = [3.5 + i as f32 * 6., 65. + EYE, 2.5];
            actor.body = Some(Body::from_eye(Vec3::from_array(actor.view.position)));
            assert!(actor.view.inventory.add_slot(11, 162, 1));
            actor.view.inventory.remove_slot(5, sc_world::creative::COUNT);
            assert!(actor.view.inventory.add_slot(5, 184, 8));
            assert!(actor.view.inventory.add_slot(6, 146, 8));
        })?;
    }
    core.save()
}

/// A complete DAC -> opaque through-wire -> ADC wall rig, declared before Runtime.
pub fn prepare_converters(core: &mut Core, through: u32) -> Result<(), String> {
    if !sc_electric::wire_through::supported(through) {
        return Err("Invalid through-wire fixture".into());
    }
    prepare(core)?;
    for x in -3..=10 {
        for z in -3..=3 {
            for y in 65..=70 {
                core.edit(IVec3::new(x, y, z), 0);
            }
        }
    }
    for p in [[0, 67, 0], [1, 66, 0], [0, 65, 0], [-1, 66, 0]] {
        core.edit(IVec3::from_array(p), 3);
    }
    for (p, v) in [
        ([0, 66, 0], through),
        ([0, 66, 1], 180),
        ([0, 66, -1], 181 | (8 << 14)),
        ([0, 67, 1], 141),
        ([1, 66, 1], 141),
        ([0, 65, 1], 141),
        ([-1, 66, 1], 141),
        ([0, 67, -1], 139 | (2 << 14)),
        ([-1, 66, -1], 139 | (2 << 14)),
        ([0, 65, -1], 139 | (2 << 14)),
        ([1, 66, -1], 139 | (2 << 14)),
    ] {
        core.edit(IVec3::from_array(p), v);
    }
    core.simulation.set_spawn_point([2.5, 65. + EYE, 3.5]);
    for (i, player_id) in core
        .simulation
        .player_ids()
        .collect::<Vec<_>>()
        .into_iter()
        .enumerate()
    {
        core.simulation.configure_player(player_id, |a| {
            a.view.position = [2.5 + i as f32 * 6., 65. + EYE, 3.5];
            a.body = Some(Body::from_eye(Vec3::from_array(a.view.position)));
            a.view.inventory.remove_slot(5, sc_world::creative::COUNT);
            assert!(a.view.inventory.add_slot(5, 180, 8));
            assert!(a.view.inventory.add_slot(6, 181, 8));
            assert!(a.view.inventory.add_slot(11, 162, 1));
            for (i, id) in sc_electric::wire_through::IDS.into_iter().enumerate() {
                assert!(a.view.inventory.add_slot(12 + i, u32::from(id), 8));
            }
        })?;
    }
    core.save()
}
