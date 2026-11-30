//! Explicit fresh private initial scene; Runtime owns all subsequent gameplay.
use crate::{authority::Core, locomotion::EYE};
use bevy::math::{IVec2, IVec3, Vec3};
pub fn prepare(c: &mut Core) -> Result<(), String> {
    if c.config.save.exists() || !c.players.is_empty() || c.config.source.is_some() {
        return Err("Roaming course requires a fresh private world".into());
    }
    c.config.natural_spawning = false;
    c.calendar.mode = 1;
    c.weather.enabled = false;
    c.spawn = [0.5, 65. + EYE, 10.5];
    for x in -1..=1 {
        for z in -1..=1 {
            c.world.ensure(IVec2::new(x, z));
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
    for name in ["Roaming player", "Roaming observer"] {
        let (id, _) = c.join(name.into(), None)?;
        first.get_or_insert(id);
        c.disconnect(id);
    }
    c.local_owner = first;
    c.spawn_creature("Seagull", Vec3::new(0.5, 65., 2.5), 0., 2.)?;
    c.spawn_creature("Shark_Bull", Vec3::new(0.5, 65., -22.5), 0., 2.)?;
    c.save()
}
