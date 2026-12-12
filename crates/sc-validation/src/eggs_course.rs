//! Fresh private mechanism scene; no writes after Runtime starts.
use sc_sim::authority::{Core, Creature};
use sc_world::{
    inventory::Inventory,
    locomotion::{Body, EYE},
    protocol::CreatureView,
};
use bevy::math::{IVec3, Vec3};
/// Declared ID selected offline so its normal first frequency draw succeeds.
/// Seed 42 ^ 1793469 ^ LayEgg stream salt: chance .00005357572 < .0025/30.
/// No live random, importance, phase, frequency or clock is modified.
pub const BIRD: u64 = 1793469;
pub fn prepare(core: &mut Core) -> Result<(), String> {
    if core.storage.save.exists() || !(core.simulation.player_count() == 0) {
        return Err("Egg course requires a fresh private world".into());
    }
    let (owner, _) = core.join("Player".into(), None)?;
    let (other, _) = core.join("Egg observer".into(), None)?;
    core.local_owner = Some(owner);
    crate::ranged_course::prepare(core)?;
    core.import_creature(Creature {
        constant_spawn: false,
        udder: None,
        navigation: None,
        model_state: None,
        loot: None,
        life: None,
        body: None,
        home: [0.5, -5.5],
        view: CreatureView {
            id: BIRD,
            model: "Ostrich".into(),
            position: [0.5, 65., -5.5],
            yaw: 0.,
            phase: 0.,
            speed: 0.,
            health: 1.,
            pose: None,
        },
    });
    let cell = IVec3::new(2, 65, -2);
    core.edit(cell, 64);
    core.simulation
        .set_furnace(
            cell.to_array(),
            sc_world::furnace::Furnace::new(2, core.revision(), 42),
        )
        .unwrap_or_else(|error| core.simulation_error = Some(error));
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
                (0, 118 | (35 << 18), 4),
                (1, 118 | (35 << 18) | (1 << 14), 3),
                (3, 79, 2),
                (4, 80, 1),
                (5, 201, 1),
                (6, 228, 1),
                (10, 22, 3),
                (11, 91, 1),
            ] {
                assert!(bag.add_slot(slot, value, count));
            }
            a.view.inventory = bag;
            a.view.selected = 0;
            a.view.position = [0.5 + 8. * i as f32, 65. + EYE, 0.5];
            a.view.yaw = 0.;
            a.view.pitch = -0.35;
            a.body = Some(Body::from_eye(Vec3::from_array(a.view.position)));
            a.sleep = Some(Default::default());
        })?;
    }
    core.disconnect(owner);
    core.disconnect(other);
    core.save()
}
