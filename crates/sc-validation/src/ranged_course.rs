//! Isolated initial scene; no mutation is permitted after Runtime takes ownership.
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
        core.local_owner = Some(id);
    }
    core.simulation.clear_creatures();
    core.simulation.clear_furnaces();
    core.simulation.clear_chests();
    core.simulation.time_mut().weather.enabled = false;
    core.simulation.time_mut().calendar.mode = 1;
    core.simulation.time_mut().calendar.game_time = 50.;
    core.simulation.time_mut().elapsed = 50.;
    for x in -2..=2 {
        for z in -2..=2 {
            core.simulation.terrain_mut().ensure(IVec2::new(x, z));
        }
    }
    for x in -16..=16 {
        for z in -16..=16 {
            core.edit(IVec3::new(x, 64, z), 3);
            for y in 65..=74 {
                core.edit(IVec3::new(x, y, z), 0);
            }
        }
    }
    core.simulation.set_spawn_point([0.5, 65. + EYE, 0.5]);
    let course_survival = core.simulation.survival();
    for (i, player_id) in core
        .simulation
        .player_ids()
        .collect::<Vec<_>>()
        .into_iter()
        .enumerate()
    {
        core.simulation.configure_player(player_id, |a| {
            let mut bag = if course_survival {
                Inventory::default()
            } else {
                Inventory::creative()
            };
            bag.visible = 7;
            for (slot, value, count) in [
                (0, sc_world::item_damage::set(191 | (16 << 14), 37), 1),
                (1, sc_world::item_damage::set(200 | (111 << 14), 19), 1),
                (2, sc_world::item_damage::set(212 | (19 << 14), 23), 1),
                (3, sc_world::item_damage::set(212 | (35 << 14), 23), 1),
                (4, 191, 1),
                (5, 200 | (15 << 14), 1),
                (6, 212 | (1 << 14), 1),
                (10, 192, 5),
            ] {
                assert!(bag.add_slot(slot, value, count));
            }
            a.view.inventory = bag;
            a.view.selected = 0;
            a.view.yaw = 0.;
            a.view.pitch = 0.45;
            a.view.level = 100.;
            a.view.health = 1.;
            a.view.food = 0.9;
            a.view.position = [0.5 + i as f32 * 8., 65. + EYE, 0.5];
            a.body = Some(Body::from_eye(Vec3::from_array(a.view.position)));
            a.weapon = Default::default();
            a.ranged = None;
            a.fatigue = Some(sc_world::sleep::Fatigue::new(1.));
        })?;
    }
    core.save()
}
