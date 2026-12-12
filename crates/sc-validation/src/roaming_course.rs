//! Explicit fresh private initial scene; Runtime owns all subsequent gameplay.
use sc_sim::authority::Core;
use sc_world::locomotion::EYE;
use bevy::math::{IVec2, IVec3, Vec3};
pub fn prepare(c: &mut Core) -> Result<(), String> {
    prepare_scene(c, false)
}
pub fn prepare_escape(c: &mut Core) -> Result<(), String> {
    prepare_scene(c, true)
}
fn prepare_scene(c: &mut Core, escape: bool) -> Result<(), String> {
    if c.storage.save.exists() || !(c.simulation.player_count() == 0) || c.storage.source.is_some()
    {
        return Err("Roaming course requires a fresh private world".into());
    }
    c.simulation.set_natural_spawning(false);
    c.simulation.time_mut().calendar.mode = 1;
    c.simulation.time_mut().weather.enabled = false;
    c.simulation
        .set_spawn_point([0.5, 65. + EYE, if escape { 0.5 } else { 30.5 }]);
    for x in -1..=1 {
        for z in -1..=1 {
            c.simulation.terrain_mut().ensure(IVec2::new(x, z));
        }
    }
    for x in -25i32..=25 {
        for z in -37..=-7 {
            for y in 54..=76 {
                let value = if x.abs() == 25 || z == -37 || z == -7 || y == 54 {
                    3
                } else if y == 76 {
                    18 | (16 << 14)
                } else {
                    18
                };
                c.edit(IVec3::new(x, y, z), value);
            }
        }
    }
    let mut first = None;
    for (i, name) in ["Roaming player", "Roaming observer"]
        .into_iter()
        .enumerate()
    {
        let (id, _) = c.join(name.into(), None)?;
        first.get_or_insert(id);
        c.disconnect(id);
        if escape {
            c.simulation.configure_player(id, |a| {
                a.view.position = [0.5, 65. + EYE, if i == 0 { 0.5 } else { -20.5 }];
                a.body = None;
                a.view.inventory = sc_world::inventory::Inventory::default();
                a.view.selected = 0;
            })?;
        }
    }
    c.local_owner = first;
    c.spawn_creature("Seagull", Vec3::new(0.5, 65., 2.5), 0., 2.)?;
    if escape {
        c.spawn_creature(
            "Seagull",
            Vec3::new(0.5, 65., 7.5),
            std::f32::consts::PI,
            2.,
        )?;
    }
    c.spawn_creature(
        if escape {
            "Bass_Freshwater"
        } else {
            "Shark_Bull"
        },
        Vec3::new(0.5, 65., -22.5),
        0.,
        2.,
    )?;
    c.save()
}
