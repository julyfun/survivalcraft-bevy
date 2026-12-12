//! Initial private ground-herd scene; no mutation once Runtime owns Core.
use sc_sim::authority::{Core, Creature};
use sc_world::{
    inventory::Inventory,
    locomotion::{Body, EYE},
    protocol::CreatureView,
};
use bevy::math::{IVec3, Vec3};
pub fn prepare(core: &mut Core) -> Result<(), String> {
    if core.storage.save.exists() || !(core.simulation.player_count() == 0) {
        return Err("Herding course needs a fresh private world".into());
    }
    let (owner, _) = core.join("Herd observer".into(), None)?;
    let (other, _) = core.join("Second observer".into(), None)?;
    core.local_owner = Some(owner);
    crate::electric_course::prepare(core)?;
    for x in -5..=44 {
        for z in -4..=5 {
            core.edit(IVec3::new(x, 64, z), 3);
            for y in 65..=69 {
                core.edit(IVec3::new(x, y, z), 0);
            }
        }
    }
    for (id, position) in [
        (900, [0.5, 65., 0.5]),
        (901, [30.5, 65., -0.5]),
        (902, [32.5, 65., 0.5]),
        (903, [34.5, 65., 1.5]),
    ] {
        core.import_creature(Creature {
            constant_spawn: false,
            udder: None,
            navigation: None,
            model_state: None,
            loot: None,
            life: None,
            body: None,
            home: [position[0], position[2]],
            view: CreatureView {
                id,
                model: "Cow_Brown".into(),
                position,
                yaw: 0.,
                phase: 0.,
                speed: 0.,
                health: 1.,
                pose: None,
            },
        });
    }
    core.simulation.set_spawn_point([15.5, 65. + EYE, 12.5]);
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
            a.view.position = [15.5 + 2. * i as f32, 65. + EYE, 12.5];
            a.body = Some(Body::from_eye(Vec3::from_array(a.view.position)));
            a.sleep = Some(Default::default());
            a.view.yaw = 0.;
            a.view.pitch = 0.;
        })?;
    }
    core.disconnect(owner);
    core.disconnect(other);
    core.save()
}
