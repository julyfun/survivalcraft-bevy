//! Source world flame lifecycle: campfires drain old pools, furnaces remove immediately.
use crate::campfire_particles::Pool;
use bevy::math::{IVec3, Vec3};
use std::collections::BTreeMap;
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Campfire(u32),
    Furnace,
    Torch(u32),
    Lantern,
}
pub struct Emitter {
    pub point: [i32; 3],
    pub kind: Kind,
    pub serial: u64,
    pub pool: Pool,
    pub drawable: bool,
}
#[derive(Default)]
pub struct Emitters {
    pub items: Vec<Emitter>,
    next: u64,
}
impl Emitters {
    pub fn sync(&mut self, cells: &BTreeMap<[i32; 3], Kind>) {
        self.items.retain_mut(|e| {
            if cells.get(&e.point) != Some(&e.kind) {
                if !matches!(e.kind, Kind::Campfire(_)) {
                    return false;
                }
                e.pool.stopped = true;
            }
            true
        });
        let active: std::collections::BTreeSet<_> = self
            .items
            .iter()
            .filter(|e| !e.pool.stopped)
            .map(|e| e.point)
            .collect();
        for (&point, &kind) in cells {
            if active.contains(&point) {
                continue;
            }
            let serial = self.next;
            self.next += 1;
            let (offset, size, distance) = match kind {
                Kind::Campfire(data) => (
                    Vec3::new(0.5, 0.15, 0.5),
                    0.2 + (0.5 - 0.2) * (data as f32 / 15.),
                    256.,
                ),
                Kind::Furnace => (Vec3::new(0.5, 0.2, 0.5), 0.15, 16.),
                Kind::Torch(data) => (
                    match data {
                        0 => Vec3::new(0.5, 0.58, 0.27),
                        1 => Vec3::new(0.27, 0.58, 0.5),
                        2 => Vec3::new(0.5, 0.58, 0.73),
                        3 => Vec3::new(0.73, 0.58, 0.5),
                        _ => Vec3::new(0.5, 0.53, 0.5),
                    },
                    0.15,
                    32.,
                ),
                Kind::Lantern => (Vec3::new(0.5, 0.1, 0.5), 0.1, 32.),
            };
            let mut pool = Pool::new(
                9217 ^ serial as u32,
                IVec3::from_array(point).as_vec3() + offset,
                size,
            );
            pool.distance = distance;
            self.items.push(Emitter {
                point,
                kind,
                serial,
                pool,
                drawable: false,
            });
        }
    }
}
pub fn prepare_course(core: &mut crate::authority::Core) -> Result<(), String> {
    crate::fire_parity::prepare_course(core)?;
    for x in -1..=1 {
        core.edit(IVec3::new(x, 65, 1), 0);
    }
    core.simulation.clear_tables();
    core.simulation
        .set_spawn_point([-0.5, 65. + crate::locomotion::EYE, 4.5]);
    let course_spawn = core.simulation.spawn_point();
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |a| {
            a.view.position = course_spawn;
            a.view.yaw = 0.;
            a.view.pitch = -0.3;
            a.body = None;
        })?;
    }
    for (x, rotation, hot) in [(-4, 0, false), (-1, 0, true), (2, 1, true), (5, 2, true)] {
        let p = IVec3::new(x, 65, 0);
        core.edit(p, 64 | (rotation << 14));
        if hot {
            let mut f = core
                .simulation
                .furnace_mut(&p.to_array())
                .ok_or("Fire course furnace is missing")?;
            assert!(f.add(0, 249, 16));
            let fuel = f.fuel_index();
            assert!(f.add(fuel, 22, 3));
        }
    }
    let wood = IVec3::new(-1, 65, 2);
    core.edit(wood, 9);
    core.edit(wood + IVec3::Y, 104);
    // Isolated nearly-burnt fixture: its already queued burn-away executes through
    // the normal five-second fire phase; no client-only terrain writes or effects.
    core.simulation
        .terrain_fire_mut()
        .state
        .as_mut()
        .ok_or("World-fire course state is missing")?
        .burn
        .push((wood.to_array(), 0.));
    core.simulation.time_mut().elapsed = 4.;
    core.save()
}
