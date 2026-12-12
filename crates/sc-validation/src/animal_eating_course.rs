//! Declared fresh scene. Runtime owns all subsequent drops, movement and eating.
use sc_sim::authority::{Core, Creature};
use sc_world::{
    inventory::Inventory,
    locomotion::{Body, EYE},
    protocol::CreatureView,
};
use bevy::math::{IVec3, Vec3};
pub fn prepare(core: &mut Core) -> Result<(), String> {
    if core.storage.save.exists() || !(core.simulation.player_count() == 0) {
        return Err("Animal eating course requires a fresh private world".into());
    }
    let (owner, _) = core.join("Player".into(), None)?;
    let (other, _) = core.join("Food observer".into(), None)?;
    core.local_owner = Some(owner);
    crate::electric_course::prepare(core)?;
    for x in -10..=20 {
        for z in -10..=12 {
            for y in 65..=73 {
                core.edit(IVec3::new(x, y, z), 0);
            }
        }
    }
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
            id: 900,
            model: "Cow_Brown".into(),
            position: [0.5, 65., 0.5],
            yaw: 0.,
            phase: 0.,
            speed: 0.,
            health: 1.,
            pose: None,
        },
    });
    core.simulation.set_spawn_point([0.5, 65. + EYE, -4.5]);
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
            assert!(a.view.inventory.add_slot(0, 19, 1));
            a.view.selected = 0;
            a.view.position = [0.5 + 4. * i as f32, 65. + EYE, -4.5];
            a.view.yaw = std::f32::consts::PI;
            a.view.pitch = ((0.1 - EYE) / 5.).atan();
            a.body = Some(Body::from_eye(Vec3::from_array(a.view.position)));
            a.sleep = Some(Default::default());
        })?;
    }
    core.disconnect(owner);
    core.disconnect(other);
    core.save()
}
