//! Sample world inputs once per simulation step and apply edge-triggered effects
//! after the electrical graph releases its terrain borrow.
use super::*;
use kernel::Trigger;

fn pressure_level(mass: f32) -> u8 {
    if mass <= 0. {
        return 0;
    }
    8 + [1., 2., 5., 25., 100., 250., 500.].partition_point(|&threshold| mass >= threshold) as u8
}

pub(super) fn sample(
    terrain: Res<Terrain>,
    mut runtime: ResMut<Runtime>,
    bodies: Query<&PhysicalBody, Without<entities::BodyPending>>,
) {
    let state = &mut runtime.state;
    if state.sensors.is_empty() {
        return;
    }
    let ticks = (terrain.environment.day * 4096.) as u32;
    let changed = ticks != state.clock_ticks;
    state.clock_ticks = ticks;
    let sensors = std::mem::take(&mut state.sensors);
    for (&cf, &id) in &sensors {
        if id == 187 {
            if changed {
                state.queue_cell(cf);
            }
            continue;
        }
        let p = IVec3::from_array(cf.cell);
        let normal = NORMALS[cf.face as usize];
        let n = normal.as_vec3();
        let front = p.as_vec3() + Vec3::splat(0.5) - n * 0.375;
        let level = match id {
            151 => terrain.light_at(p).max(terrain.light_at(p + normal)),
            144 => {
                let half = Vec3::splat(0.49) - n.abs() * 0.35;
                let mass = bodies
                    .iter()
                    .filter_map(|body| {
                        let (min, max) = body.body.bounds();
                        (min.cmple(front + half).all() && max.cmpge(front - half).all())
                            .then_some(body.body.profile.mass)
                    })
                    .fold(0., f32::max);
                pressure_level(mass)
            }
            179 => bodies
                .iter()
                .filter_map(|body| {
                    if Vec3::from_array(body.body.velocity).length_squared() < 0.0625 {
                        return None;
                    }
                    let (min, max) = body.body.bounds();
                    let center = (min + max) * 0.5;
                    let ray = center - front;
                    let distance = ray.length();
                    if distance > 8.
                        || ray.dot(n) < 0.5 * distance
                        || sc_world::raycast::segment(&terrain, front + n * 0.1, center).is_some()
                    {
                        return None;
                    }
                    Some(15 - distance.min(7.) as u8)
                })
                .max()
                .unwrap_or(0),
            _ => continue,
        };
        if id != 144 || level != 0 {
            state.drive(cf, level, if id == 144 { 10 } else { 0 });
        }
    }
    state.sensors = sensors;
}

pub(super) fn trigger(world: &mut World, trigger: Trigger) -> Result<(), String> {
    match trigger {
        Trigger::PressurePlate { cell, pressed } => {
            let seed = world.resource::<Rules>().seed;
            let clock = world.resource::<Frame>().game_time;
            let (volume, pitch) = if pressed { (1., 0.3) } else { (0.6, -0.1) };
            let sound = effects::material_state(world, seed).fixed(
                "Audio/BlockPlaced".into(),
                volume,
                pitch,
                IVec3::from_array(cell).as_vec3(),
                2.5,
                clock,
            );
            effects::publish_material(world, sound, true)?;
        }
        Trigger::Detonate(cell) => {
            let value = world.resource::<Terrain>().value(IVec3::from_array(cell));
            if value & 1023 == 147 {
                let props = sc_world::explosions::properties(value);
                world.resource_mut::<exploding::DeferredBlasts>().0.push(
                    sc_world::furnace::ExplosionRequest {
                        cell,
                        pressure: props.pressure[((value >> 14) & 15) as usize],
                        incendiary: props.incendiary,
                    },
                );
            }
        }
        Trigger::Dispense(cell) => {
            let p = IVec3::from_array(cell);
            let value = world.resource::<Terrain>().value(p);
            let Some(dispenser) = sc_world::chest::Dispenser::read(value) else {
                return Ok(());
            };
            let Some(&normal) = NORMALS.get(((value >> 14) & 7) as usize) else {
                return Ok(());
            };
            let seed = world.resource::<Rules>().seed;
            let mut chest = stores::ensure_chest(world, p, seed)?;
            let Some(index) = chest.slots.iter().position(|s| s.count > 0) else {
                return Ok(());
            };
            let item = chest.slots[index].value;
            chest.remove(index, 1);
            let n = normal.as_vec3();
            let position = (p.as_vec3() + Vec3::splat(0.5) + n * 0.6).to_array();
            let time = world.resource::<Frame>().age;
            if !dispenser.shoot {
                items::spawn_pickable(
                    world,
                    item,
                    1,
                    position,
                    Some((n * 2.).to_array()),
                    None,
                    time,
                );
            } else {
                flight::add_projectile(
                    world,
                    sc_world::explosions::Debris {
                        value: item,
                        position,
                        velocity: (n * 20.).to_array(),
                        angular: [0.; 3],
                        stop: 0,
                        incendiary: false,
                        trail: None,
                    },
                    time,
                    None,
                )?;
            }
            world.resource_mut::<SaveRequest>().record(true);
            publish_click(world, seed, p)?;
        }
        Trigger::Sound(cell, [note, octave, volume, tone]) => {
            if note == 15 || volume == 0 {
                return Ok(());
            }
            let (sample, pitch) = if tone == 9 {
                let drums = [
                    "Snare",
                    "BassDrum",
                    "ClosedHiHat",
                    "PedalHiHat",
                    "OpenHiHat",
                    "LowTom",
                    "HighTom",
                    "CrashCymbal",
                    "RideCymbal",
                    "HandClap",
                ];
                let Some(drum) = drums.get(note as usize) else {
                    return Ok(());
                };
                (format!("Drums{drum}"), 0.)
            } else {
                let names = [
                    "",
                    "Bell",
                    "Organ",
                    "Ping",
                    "String",
                    "Trumpet",
                    "Voice",
                    "Piano",
                    "PianoLong",
                    "",
                    "Bass",
                ];
                let Some(name) = names.get(if tone == 15 { 7 } else { tone as usize }) else {
                    return Ok(());
                };
                let shift = f32::from(octave) + f32::from(note) / 12. - 1.;
                let base = ((shift + 1.) as u8).min(if tone == 2 { 1 } else { 2 });
                (
                    format!("{name}C{}", base + 4),
                    (shift - f32::from(base)).clamp(-1., 1.),
                )
            };
            let seed = world.resource::<Rules>().seed;
            let clock = world.resource::<Frame>().game_time;
            let sound = effects::material_state(world, seed).fixed(
                format!("Audio/SoundGenerator/{sample}"),
                f32::from(volume) / 15.,
                pitch,
                IVec3::from_array(cell).as_vec3(),
                3.,
                clock,
            );
            effects::publish_material(world, sound, true)?;
            reactions::publish_resident(
                world,
                reactions::Operation::Noise {
                    source: None,
                    position: IVec3::from_array(cell).as_vec3(),
                    loudness: if volume < 8 { 0.25 } else { 0.5 },
                    range: 0.5 + 18. * f32::from(volume) / 15.,
                },
            )?;
        }
    }
    Ok(())
}
