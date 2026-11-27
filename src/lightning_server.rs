//! Server-only natural strikes. No client intent can choose a strike or a body.
use crate::{authority::Core, lightning, locomotion::BodyId, protocol::ServerMessage};
use bevy::math::{IVec2, IVec3, Vec3};
fn encoded(id: BodyId) -> u64 {
    match id {
        BodyId::Player(i) => i << 1,
        BodyId::Creature(i) => (i << 1) | 1,
    }
}
fn decoded(id: u64) -> BodyId {
    if id & 1 == 0 {
        BodyId::Player(id >> 1)
    } else {
        BodyId::Creature(id >> 1)
    }
}
impl Core {
    pub(crate) fn update_lightning(&mut self) {
        if self.weather.precipitation != 1.
            || !crate::spread::periodic(self.calendar.game_time, crate::protocol::DT, 1.)
        {
            return;
        }
        // Stable server residency order replaces the source runtime HashSet order.
        // Neither view rendering nor client requests advance this RNG.
        let mut chunks: Vec<_> = self
            .world
            .chunks
            .keys()
            .map(|k| (k.to_array(), true))
            .collect();
        chunks.sort_by_key(|(k, _)| *k);
        let world = &self.world;
        let target = lightning::select(
            &mut self.weather.random,
            self.weather.precipitation,
            self.weather.lightning,
            self.calendar.game_time,
            crate::protocol::DT,
            &chunks,
            |x, z| {
                let key = IVec2::new(x >> 4, z >> 4);
                if world.chunks.contains_key(&key) {
                    world
                        .column(key, x & 15, z & 15)
                        .iter()
                        .rposition(|v| v & 1023 != 0)
                        .unwrap_or(0) as i32
                } else {
                    0
                }
            },
        );
        let Some(target) = target else {
            return;
        };
        self.initialize_blast_bodies();
        let p = Vec3::from_array(target);
        let bodies: Vec<_> = self
            .body_space
            .nearby(p)
            .into_iter()
            .filter_map(|id| {
                self.body(id).map(|b| lightning::Body {
                    id: encoded(id),
                    position: b.position,
                    fire: self.lightning_can_burn(id),
                    player: matches!(id, BodyId::Player(_)),
                })
            })
            .collect();
        let cell = p.floor().as_ivec3();
        let mut leaves = false;
        for x in -1..=1 {
            for y in -1..=1 {
                for z in -1..=1 {
                    leaves |= matches!(
                        self.world.value(cell + IVec3::new(x, y, z)) & 1023,
                        12 | 13 | 14 | 225 | 263
                    );
                }
            }
        }
        let listener_distance = lightning::listener_distance(
            target,
            self.connected
                .iter()
                .map(|id| self.players[id].view.position),
        );
        let Some(out) = self.lightning.make(lightning::Context {
            time: self.calendar.game_time,
            target,
            manual: false,
            listener_distance,
            bodies: &bodies,
            leaves,
            value: self.world.value(cell),
        }) else {
            return;
        };
        for (id, duration) in out.burns {
            self.lightning_burn(decoded(id), duration);
        }
        for id in out.stats {
            if let BodyId::Player(id) = decoded(id)
                && let Some(a) = self.players.get_mut(&id)
            {
                a.view.lightning_strikes += 1;
            }
        }
        if let Some(pressure) = out.pressure {
            self.queue_explosion(crate::explosions::Request {
                cell: (cell + IVec3::Y).to_array(),
                pressure,
                incendiary: false,
                silent: true,
            });
        }
        if out.debris {
            self.emit_blast(crate::blast::Effect::Debris {
                value: self.world.value(cell),
                position: (cell.as_vec3() + Vec3::new(0.5, 1.5, 0.5)).to_array(),
            });
        }
        for &id in &self.connected {
            self.events
                .push((id, ServerMessage::Lightning(out.view.clone())));
        }
        self.save_requested = true;
    }
}

/// Explicit CLI course initial state, called before Runtime takes ownership.
/// All subsequent ticks/actions use the ordinary simulation and transports.
pub fn prepare_course(core: &mut Core, delay: f64, leaves: bool) -> Result<u32, String> {
    if !core.config.flat {
        return Err("Lightning course requires flat terrain".into());
    }
    core.spawn = [0.5, 65. + crate::locomotion::EYE, 0.5];
    core.creatures.clear();
    for x in -5..=5 {
        for z in -5..=5 {
            core.world.ensure(IVec2::new(x, z));
        }
    }
    // Retire the generator's initial spawn-search cache before choosing the
    // isolated residency manifest. Ordinary Runtime culling keeps this same area.
    core.world
        .chunks
        .retain(|k, _| k.x.abs() <= 5 && k.y.abs() <= 5);
    let target = IVec3::new(2, 65, 0);
    // Fragile glass makes actual explosion destruction observable; leaves suppress it.
    core.edit(target, 15);
    if leaves {
        core.edit(IVec3::new(3, 65, 0), 12);
    }
    let mut chunks: Vec<_> = core
        .world
        .chunks
        .keys()
        .map(|k| (k.to_array(), true))
        .collect();
    chunks.sort_by_key(|(k, _)| *k);
    let seed = (0..200_000)
        .find(|&seed| {
            lightning::select(
                &mut crate::noise::Random::new(seed),
                1.,
                1.,
                2.,
                crate::protocol::DT,
                &chunks,
                |x, z| {
                    let k = IVec2::new(x >> 4, z >> 4);
                    if core.world.chunks.contains_key(&k) {
                        core.world
                            .column(k, x & 15, z & 15)
                            .iter()
                            .rposition(|v| *v != 0)
                            .unwrap_or(0) as i32
                    } else {
                        0
                    }
                },
            ) == Some(target.as_vec3().to_array())
        })
        .ok_or("No lightning course seed")?;
    core.weather = crate::weather::State::new(seed);
    core.weather.precipitation = if delay > 0. { 0. } else { 1. };
    core.weather.lightning = 1.;
    core.weather.precipitation_start = if delay > 0. { delay } else { -10. };
    core.weather.precipitation_end = None;
    core.weather.precipitation_ramp = 1.;
    core.weather.fog_start = 1e6;
    core.weather.fog_end = None;
    core.calendar.mode = 2;
    Ok(seed)
}
