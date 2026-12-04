//! Unmodified original pickable output, compared frame by frame.
use crate::pickables::Pickables;
#[cfg(test)]
use crate::{
    catalog::Catalog, craft::Inventory, fluids::Fluids, pickables, pickables::Collector,
    pickables::Pickable, terrain::Chunk, terrain::Terrain, terrain::key,
};
use bevy::math::IVec3;
#[cfg(test)]
use bevy::math::{IVec2, Vec3};
#[cfg(test)]
use serde::{Deserialize, Serialize};
#[derive(Deserialize)]
#[cfg(test)]
struct Reference {
    format: String,
    version: String,
    dt: f32,
    metadata: Vec<pickables::Properties>,
    random_samples: Vec<RandomSample>,
    cases: Vec<Case>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct RandomSample {
    seed: i32,
    index: u32,
    value: u32,
    velocity: [f32; 3],
    state: u64,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Case {
    name: String,
    ticks: u32,
    start_time: f64,
    unloaded: bool,
    invalid: bool,
    crowd: u32,
    boxes: Vec<[i32; 7]>,
    remove_at: u32,
    players: Vec<Player>,
    initial: Pickable,
    generated_velocity: bool,
    random_state: u64,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Player {
    position: [f32; 3],
    velocity: [f32; 3],
    full: bool,
    dead: bool,
    partial: bool,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Frame {
    tick: u32,
    time: f64,
    present: bool,
    active_count: usize,
    item: Pickable,
    inventories: Vec<ExpectedInventory>,
    particles: u32,
}
#[derive(Deserialize)]
#[cfg(test)]
struct ExpectedInventory {
    slots: Vec<[u32; 2]>,
    level: f32,
}
#[cfg(test)]
struct Actor {
    inventory: Inventory,
    level: f32,
}
#[derive(Serialize)]
#[cfg(test)]
pub struct Report {
    pub cases: usize,
    pub frames: usize,
    pub random_samples: usize,
    pub max_position_error: f32,
    pub max_velocity_error: f32,
    pub differences: Vec<String>,
}
#[cfg(test)]
impl Report {
    #[cfg(test)]
    pub fn matches(&self) -> bool {
        self.differences.is_empty()
    }
}
#[cfg(test)]
fn difference(a: &Pickable, b: &Pickable) -> (f32, f32, Option<String>) {
    let position = Vec3::from_array(a.position).distance(Vec3::from_array(b.position));
    let velocity = Vec3::from_array(a.velocity).distance(Vec3::from_array(b.velocity));
    let fly = match (a.fly_to, b.fly_to) {
        (Some(a), Some(b)) => Vec3::from_array(a).distance(Vec3::from_array(b)) < 0.00002,
        (None, None) => true,
        _ => false,
    };
    let fields = a.value == b.value
        && a.count == b.count
        && a.creation_time == b.creation_time
        && a.stuck == b.stuck
        && a.splash == b.splash
        && a.removed == b.removed
        && fly;
    (
        position,
        velocity,
        if fields && position <= 0.00002 && velocity <= 0.00002 {
            None
        } else {
            Some(format!("actual {a:?}, original {b:?}"))
        },
    )
}
#[cfg(test)]
pub fn verify() -> Result<Report, String> {
    let data: Reference = serde_json::from_slice(include_bytes!(
        "../tests/fixtures/pickables24/reference.json"
    ))
    .map_err(|e| e.to_string())?;
    if data.format != "P24/1" || data.version != "2.4.40.8" {
        return Err("Wrong original pickable reference".into());
    }
    let mut report = Report {
        cases: data.cases.len(),
        frames: 0,
        random_samples: data.random_samples.len(),
        max_position_error: 0.,
        max_velocity_error: 0.,
        differences: Vec::new(),
    };
    for p in data.metadata {
        if *pickables::properties(u32::from(p.id)) != p {
            return Err(format!("Pickable properties {} differ", p.id));
        }
    }
    let mut state = Pickables::default();
    for sample in data.random_samples {
        if sample.index == 0 {
            state = Pickables::new(sample.seed as u32);
        }
        state.add(sample.value, 1, [0., 70., 0.], None, None, 0.);
        let v = state.items.last().unwrap().velocity;
        if Vec3::from_array(v).distance(Vec3::from_array(sample.velocity)) > 0.000001
            || state.random_state() != sample.state
        {
            report.differences.push(format!(
                "spawn RNG seed {} index {}: {v:?}/{:?}, state {}/{}",
                sample.seed,
                sample.index,
                sample.velocity,
                state.random_state(),
                sample.state
            ));
        }
    }
    let catalog = Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?;
    for case in data.cases {
        let mut world = Terrain::new(42, true);
        // This cache only stores fully built chunks. An original unfinished chunk is unavailable here.
        if !case.unloaded && !case.invalid {
            for x in -2..=2 {
                for z in -2..=2 {
                    world.chunks.insert(IVec2::new(x, z), Chunk::empty());
                }
            }
        }
        for (&id, b) in &catalog.blocks {
            world.collidable[id as usize] = b.collidable;
        }
        for [x0, y0, z0, x1, y1, z1, v] in &case.boxes {
            for x in *x0..=*x1 {
                for y in *y0..=*y1 {
                    for z in *z0..=*z1 {
                        let p = IVec3::new(x, y, z);
                        if world.chunks.contains_key(&key(p)) {
                            world.edit(p, *v as u32);
                        }
                    }
                }
            }
        }
        let mut state = Pickables::new(42);
        let mut fluids = Fluids::default();
        state.add(
            case.initial.value,
            case.initial.count,
            case.initial.position,
            if case.generated_velocity {
                None
            } else {
                Some(case.initial.velocity)
            },
            case.initial.stuck,
            case.initial.creation_time,
        );
        state.items[0].fly_to = case.initial.fly_to;
        for _ in 0..case.crowd {
            state.add(
                case.initial.value,
                1,
                [10.5, 65.5, 10.5],
                Some([0.; 3]),
                None,
                case.start_time,
            );
        }
        let mut actors: Vec<_> = case
            .players
            .iter()
            .map(|p| {
                let mut inventory = Inventory::default();
                for i in 0..26 {
                    if p.full && (!p.partial || i != 0) {
                        inventory.add_slot(i, 3, pickables::properties(3).max_stack);
                    }
                }
                if p.partial {
                    inventory.add_slot(
                        0,
                        case.initial.value,
                        pickables::properties(case.initial.value).max_stack - 1,
                    );
                }
                Actor {
                    inventory,
                    level: 1.,
                }
            })
            .collect();
        let mut last = state.items[0].clone();
        let mut particles = 0;
        for frame in case.frames {
            report.frames += 1;
            if frame.tick == case.remove_at {
                world.edit(IVec3::new(0, 64, 0), 0);
            }
            let mut collectors: Vec<_> = actors
                .iter_mut()
                .zip(&case.players)
                .enumerate()
                .map(|(index, (a, p))| Collector {
                    id: index as u64 + 1,
                    position: Vec3::from_array(std::array::from_fn(|i| {
                        (f64::from(p.position[i]) + f64::from(p.velocity[i]) * frame.time) as f32
                    })),
                    velocity: Vec3::from_array(p.velocity),
                    alive: !p.dead,
                    inventory: &mut a.inventory,
                    level: &mut a.level,
                })
                .collect();
            state.update(
                &mut world,
                &mut fluids,
                &mut collectors,
                frame.time,
                data.dt,
            );
            let present = state.items.iter().any(|p| p.id == 1);
            if let Some(p) = state.items.iter().find(|p| p.id == 1) {
                last = p.clone();
            }
            particles += state
                .effects
                .iter()
                .filter(|e| matches!(e.kind, "water_splash" | "magma_splash"))
                .count() as u32;
            let (pos, vel, fields) = difference(&last, &frame.item);
            report.max_position_error = report.max_position_error.max(pos);
            report.max_velocity_error = report.max_velocity_error.max(vel);
            let mut problems = Vec::new();
            if let Some(fields) = fields {
                problems.push(fields);
            }
            if present != frame.present || state.items.len() != frame.active_count {
                problems.push(format!(
                    "present/population {present}:{}/{}:{}",
                    state.items.len(),
                    frame.present,
                    frame.active_count
                ));
            }
            if particles != frame.particles {
                problems.push(format!("splash count {particles}/{}", frame.particles));
            }
            for (a, expected) in actors.iter().zip(frame.inventories) {
                let slots: Vec<_> = (0..26)
                    .map(|i| {
                        let s = a.inventory.slot(i);
                        [s.value, s.count]
                    })
                    .collect();
                if slots != expected.slots || (a.level - expected.level).abs() > 0.000001 {
                    problems.push(format!(
                        "acquired slots/level {slots:?}:{}/{:?}:{}",
                        a.level, expected.slots, expected.level
                    ));
                }
            }
            if !problems.is_empty() && report.differences.len() < 12 {
                report.differences.push(format!(
                    "{} tick {}: {}",
                    case.name,
                    frame.tick,
                    problems.join("; ")
                ));
                break;
            }
        }
        if state.random_state() != case.random_state && report.differences.len() < 12 {
            report.differences.push(format!(
                "{} final RNG {}/{} (after {} intended ticks)",
                case.name,
                state.random_state(),
                case.random_state,
                case.ticks
            ));
        }
    }
    Ok(report)
}
pub fn prepare_course(core: &mut crate::authority::Core) -> Result<(), String> {
    crate::movement_parity::prepare_course(core);
    for x in -8..=18 {
        for z in -8..=8 {
            core.edit(IVec3::new(x, 64, z), 3);
            for y in 65..=72 {
                core.edit(IVec3::new(x, y, z), 0);
            }
        }
    }
    core.simulation.time_mut().elapsed = 0.;
    core.simulation
        .set_spawn_point([0.5, 65. + crate::locomotion::EYE, 4.5]);
    for x in [0, 6] {
        for dx in -2i32..=2 {
            for dz in -2i32..=2 {
                if dx.abs() == 2 || dz.abs() == 2 {
                    core.edit(IVec3::new(x + dx, 65, dz - 4), 3);
                }
            }
        }
    }
    *core.simulation.spread_state_mut() = Default::default();
    for x in -1..=1 {
        for z in -5..=-3 {
            core.edit(IVec3::new(x, 65, z), 18);
            core.edit(IVec3::new(x + 6, 65, z), 92);
        }
    }
    core.simulation
        .restore_pickables(Pickables::new(core.simulation.seed()))?;
    for (index, value) in [3, 9, 52, 49, 90, 91, 93, 19, 232, 248]
        .into_iter()
        .enumerate()
    {
        let x = -2.5 + (index % 5) as f32 * 1.5;
        let z = if index < 5 { 1.0 } else { -0.5 };
        core.simulation
            .add_pickable(value, 1, [x, 65.3, z], Some([0.; 3]), None, 0.);
    }
    core.simulation
        .add_pickable(9, 2, [0.5, 67., -3.5], Some([0.; 3]), None, 0.);
    core.simulation
        .add_pickable(3, 1, [1., 67., -3.5], Some([0.; 3]), None, 0.);
    core.simulation
        .add_pickable(9, 1, [6.5, 69., -3.5], Some([0., -1., 0.]), None, 0.);
    core.edit(IVec3::new(0, 66, 1), 9);
    if core.simulation.player_count() == 0 {
        let (id, _) = core.join("Player".into(), None)?;
        core.disconnect(id);
        core.local_owner = Some(id);
    }
    let course_spawn = core.simulation.spawn_point();
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |a| {
            a.view.position = course_spawn;
            a.view.yaw = 0.;
            a.view.pitch = -0.3;
            a.body = None;
        })?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "requires imported original block metadata"]
    fn original_pickable_trajectories_collection_and_removal() {
        let report = super::verify().unwrap();
        std::fs::write(
            "validation/pickables24-report.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
        assert!(
            report.matches(),
            "{}",
            serde_json::to_string_pretty(&report).unwrap()
        );
    }
}
