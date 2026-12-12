//! Declared private scene; no state mutation after Runtime takes ownership.
use sc_sim::authority::{Core, Creature};
use sc_world::{
    inventory::Inventory,
    locomotion::{Body, EYE},
    protocol::CreatureView,
};
use bevy::math::{IVec3, Vec3};
pub fn prepare(core: &mut Core) -> Result<(), String> {
    if core.storage.save.exists() || !(core.simulation.player_count() == 0) {
        return Err("Milking course requires a fresh private world".into());
    }
    let (owner, _) = core.join("Player".into(), None)?;
    let (observer, _) = core.join("Milking observer".into(), None)?;
    core.local_owner = Some(owner);
    crate::electric_course::prepare(core)?;
    for x in -3..=9 {
        for z in -3..=3 {
            for y in 65..=68 {
                core.edit(IVec3::new(x, y, z), 0);
            }
        }
    }
    for x in -2i32..=2 {
        for z in -2i32..=2 {
            if x.abs() == 2 || z.abs() == 2 {
                for y in 65..=67 {
                    core.edit(IVec3::new(x, y, z), 3);
                }
            }
        }
    }
    core.edit(IVec3::new(0, 66, 2), 0);
    core.import_creature(Creature {
        constant_spawn: false,
        udder: None,
        navigation: None,
        model_state: None,
        loot: None,
        life: None,
        body: None,
        home: [0.5, 0.5],
        view: CreatureView {
            pose: None,
            id: 900,
            model: "Cow_Brown".into(),
            position: [0.5, 65., 0.5],
            yaw: 0.,
            phase: 0.,
            speed: 0.,
            health: 1.,
        },
    });
    let course_survival = core.simulation.survival();
    for (i, player_id) in core
        .simulation
        .player_ids()
        .collect::<Vec<_>>()
        .into_iter()
        .enumerate()
    {
        core.simulation.configure_player(player_id, |a| {
            a.view.inventory = if course_survival {
                Inventory::default()
            } else {
                Inventory::creative()
            };
            for slot in [0, 1, 2] {
                assert!(a.view.inventory.add_slot(slot, 90, 1));
            }
            a.sleep = Some(Default::default());
            a.view.selected = 0;
            a.view.food = 0.1;
            a.metabolism = None;
            a.view.position = [0.5 + 2. * i as f32, 65. + EYE, 3.5];
            a.view.yaw = 0.;
            a.view.pitch = ((0.9 - EYE) / 3.).atan();
            a.body = Some(Body::from_eye(Vec3::from_array(a.view.position)));
        })?;
    }
    core.simulation.set_spawn_point([0.5, 65. + EYE, 3.5]);
    core.disconnect(owner);
    core.disconnect(observer);
    core.save()
}
