//! Replays reference explosion grids, destruction, debris and impulse samples.
use sc_world::{
    block_drops::Drops,
    explosions::{Kernel, World},
    inventory::Slot,
};
use bevy::math::{IVec3, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Deserialize)]
struct Data {
    cases: Vec<Case>,
}
#[derive(Deserialize)]
struct Case {
    name: String,
    center: [i32; 3],
    pressure: f32,
    incendiary: bool,
    boxes: Vec<[i32; 7]>,
    pressures: Vec<(i32, i32, i32, f32)>,
    surrounding: Vec<(i32, i32, i32, f32, bool)>,
    changes: Vec<(i32, i32, i32, i32)>,
    projectiles: Vec<Projectile>,
    queued: Vec<Queued>,
    impulses: Vec<Impulse>,
    random: u64,
    post: Post,
    drop_random: Vec<(u16, u64, u64)>,
}
#[derive(Deserialize)]
struct Post {
    random: u64,
    changes: Vec<(i32, i32, i32, i32)>,
    fires: Vec<(i32, i32, i32, f32)>,
    particles: Option<Vec<(i32, i32, i32, f32)>>,
    sound: Vec<Sound>,
    listener: [f32; 3],
}
#[derive(Deserialize)]
struct Sound {
    name: String,
    pitch: f32,
    time: f64,
    volume: f32,
}
#[derive(Deserialize)]
struct Projectile {
    value: i32,
    position: [f32; 3],
    velocity: [f32; 3],
    angular: [f32; 3],
    stop: u8,
    incendiary: bool,
    trail: bool,
    trail_data: Option<[f32; 2]>,
}
#[derive(Deserialize)]
struct Queued {
    cell: [i32; 3],
    pressure: f32,
    incendiary: bool,
}
#[derive(Deserialize)]
struct Impulse {
    position: [f32; 3],
    mass: f32,
    impulse: [f32; 3],
    damage: f32,
}
struct Space {
    cells: BTreeMap<[i32; 3], u32>,
    changes: Vec<[i32; 3]>,
    drops: Drops,
    fires: Vec<(IVec3, f32)>,
    sync: Vec<IVec3>,
}
impl World for Space {
    fn refresh_dynamics(&mut self, _dynamics: &mut sc_world::explosions::Dynamics) {}
    fn value(&self, p: IVec3) -> u32 {
        self.cells.get(&p.to_array()).copied().unwrap_or(0)
    }
    fn change(&mut self, p: IVec3, value: u32) {
        if !(0..256).contains(&p.y) || self.value(p) == value {
            return;
        }
        self.cells.insert(p.to_array(), value);
        self.sync.push(p);
        if !self.changes.contains(&p.to_array()) {
            self.changes.push(p.to_array());
        }
    }
    fn drops(&mut self, value: u32, next: u32, tool: u32) -> Vec<Slot> {
        self.drops.get(value, next, tool).drops
    }
    fn on_explosion(&mut self, _p: IVec3, _pressure: f32) {}
    fn ignite(&mut self, p: IVec3, expandability: f32) {
        if sc_world::explosions::properties(self.value(p)).fire_duration == 0. {
            return;
        }
        for (d, opposite) in [
            (IVec3::Z, 2),
            (IVec3::X, 3),
            (IVec3::NEG_Z, 0),
            (IVec3::NEG_X, 1),
            (IVec3::Y, 5),
        ] {
            let q = p + d;
            let value = self.value(q);
            if matches!(value & 1023, 0 | 104 | 61) {
                let data = if value & 1023 == 104 { value >> 14 } else { 0 };
                if !self.fires.iter().any(|(p, _)| *p == q) {
                    self.fires.push((q, expandability));
                }
                self.change(q, 104 | ((data | ((1 << opposite) & 15)) << 14));
            }
        }
    }
}
/// Source adapter: both runners use the same sparse fixture values. The ECS
/// solver samples real Terrain; callback writes are transferred before resuming.
fn ecs_update(
    simulation: &mut sc_sim::simulation::AuthorityWorld,
    state: &mut sc_world::explosions::State,
    world: &mut Space,
    dynamics: &mut sc_world::explosions::Dynamics,
    listener: Vec3,
) -> Result<Option<sc_sim::simulation::exploding::Output>, String> {
    let mut terrain = sc_world::terrain::Terrain::new(42, true);
    for (&point, &value) in &world.cells {
        let point = IVec3::from_array(point);
        terrain
            .chunks
            .entry(sc_world::terrain::key(point))
            .or_insert_with(sc_world::terrain::Chunk::empty);
        terrain.edit(point, value);
    }
    simulation.set_terrain(terrain);
    world.sync.clear();
    sc_sim::simulation::exploding::seed_reference(
        simulation,
        std::mem::replace(state, sc_world::explosions::State::new(0)),
    );
    simulation.explosion_begin(dynamics, listener)?;
    let mut resume = None;
    while let Some(call) = simulation.explosion_step(resume.take())? {
        resume = Some(sc_sim::simulation::exploding::dispatch(call, world)?);
        for point in std::mem::take(&mut world.sync) {
            let value = world.value(point);
            let terrain = simulation.terrain_mut();
            terrain
                .chunks
                .entry(sc_world::terrain::key(point))
                .or_insert_with(sc_world::terrain::Chunk::empty);
            terrain.edit(point, value);
        }
    }
    let mut output = simulation.explosion_finish()?;
    if let Some(output) = &mut output {
        *dynamics = std::mem::take(&mut output.dynamics);
    }
    *state = simulation.explosion_state().clone();
    Ok(output)
}
#[derive(Serialize)]
pub struct Report {
    pub cases: usize,
    pub pressure_cells: usize,
    pub destroyed_cells: usize,
    pub projectiles: usize,
    pub impulse_probes: usize,
    pub postprocess_cases: usize,
    pub particle_strengths: usize,
    pub fire_cells: usize,
    pub max_vector_error: f32,
    pub differences: Vec<String>,
}
impl Report {
    pub fn matches(&self) -> bool {
        self.differences.is_empty()
    }
}
pub fn verify() -> Result<Report, String> {
    let data: Data = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../tests/fixtures/explosion24/reference.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    let mut report = Report {
        cases: data.cases.len(),
        pressure_cells: 0,
        destroyed_cells: 0,
        projectiles: 0,
        impulse_probes: 0,
        postprocess_cases: 0,
        particle_strengths: 0,
        fire_cells: 0,
        max_vector_error: 0.,
        differences: Vec::new(),
    };
    for c in data.cases {
        let mut world = Space {
            cells: BTreeMap::new(),
            changes: Vec::new(),
            drops: Drops::new(9217),
            fires: Vec::new(),
            sync: Vec::new(),
        };
        for [x0, y0, z0, x1, y1, z1, value] in c.boxes {
            for x in x0..=x1 {
                for y in y0..=y1 {
                    for z in z0..=z1 {
                        world.cells.insert([x, y, z], value as u32);
                    }
                }
            }
        }
        let mut kernel = Kernel::new(IVec3::from_array(c.center), 42);
        kernel.simulate(
            &mut world,
            IVec3::from_array(c.center),
            c.pressure,
            c.incendiary,
        );
        let pressures: Vec<_> = kernel
            .pressures
            .ordered()
            .into_iter()
            .map(|(p, v)| (p.x, p.y, p.z, v))
            .collect();
        let surrounding: Vec<_> = kernel
            .surrounding
            .ordered()
            .into_iter()
            .map(|(p, v)| (p.x, p.y, p.z, v.pressure, v.incendiary))
            .collect();
        let changes: Vec<_> = world
            .changes
            .iter()
            .map(|&p| (p[0], p[1], p[2], world.value(IVec3::from_array(p)) as i32))
            .collect();
        let mut differences = Vec::new();
        if pressures != c.pressures {
            differences.push(format!(
                "pressure grid {}/{} first mismatch {:?}",
                pressures.len(),
                c.pressures.len(),
                pressures.iter().zip(&c.pressures).find(|(a, b)| a != b)
            ));
        }
        if surrounding != c.surrounding {
            differences.push(format!(
                "surrounding grid {}/{} first mismatch {:?}",
                surrounding.len(),
                c.surrounding.len(),
                surrounding.iter().zip(&c.surrounding).find(|(a, b)| a != b)
            ));
        }
        if changes != c.changes {
            differences.push(format!(
                "changes {}/{} first mismatch {:?}",
                changes.len(),
                c.changes.len(),
                changes.iter().zip(&c.changes).find(|(a, b)| a != b)
            ));
        }
        if kernel.random.state() != c.random {
            differences.push(format!("RNG {}/{}", kernel.random.state(), c.random));
        }
        if kernel.debris.len() != c.projectiles.len() {
            differences.push(format!(
                "projectiles {}/{}",
                kernel.debris.len(),
                c.projectiles.len()
            ));
        }
        for (i, (a, b)) in kernel.debris.iter().zip(&c.projectiles).enumerate() {
            for (x, y) in a
                .velocity
                .iter()
                .zip(&b.velocity)
                .chain(a.angular.iter().zip(&b.angular))
            {
                report.max_vector_error = report.max_vector_error.max((x - y).abs());
            }
            if a.value != b.value as u32
                || a.position != b.position
                || a.velocity != b.velocity
                || a.angular != b.angular
                || a.stop != b.stop
                || a.incendiary != b.incendiary
                || a.trail.is_some() != b.trail
                || a.trail.as_ref().map(|t| [t.size, t.duration]) != b.trail_data
            {
                differences.push(format!(
                    "projectile {i}: value {}:{}, velocity {:?}:{:?}, angular {:?}:{:?}",
                    a.value, b.value, a.velocity, b.velocity, a.angular, b.angular
                ));
                break;
            }
        }
        if kernel.queued.len() != c.queued.len()
            || kernel.queued.iter().zip(&c.queued).any(|(a, b)| {
                a.cell != b.cell || a.pressure != b.pressure || a.incendiary != b.incendiary
            })
        {
            differences.push("queued chain explosions".into());
        }
        for (i, p) in c.impulses.iter().enumerate() {
            let (v, damage) = kernel.impulse(&world, Vec3::from_array(p.position), p.mass, None);
            report.max_vector_error = report
                .max_vector_error
                .max((v - Vec3::from_array(p.impulse)).abs().max_element());
            if v.to_array() != p.impulse || damage != p.damage {
                differences.push(format!(
                    "impulse {i}: {:?}/{} vs {:?}/{}",
                    v.to_array(),
                    damage,
                    p.impulse,
                    p.damage
                ));
                break;
            }
        }
        let post = kernel.post_static(&mut world, Vec3::from_array(c.post.listener), true);
        report.postprocess_cases += 1;
        report.fire_cells += c.post.fires.len();
        if kernel.random.state() != c.post.random {
            differences.push(format!(
                "post RNG {}/{}",
                kernel.random.state(),
                c.post.random
            ));
        }
        let changes: Vec<_> = world
            .changes
            .iter()
            .map(|&p| (p[0], p[1], p[2], world.value(IVec3::from_array(p)) as i32))
            .collect();
        let fires: Vec<_> = world
            .fires
            .iter()
            .map(|(p, v)| (p.x, p.y, p.z, *v))
            .collect();
        if changes != c.post.changes {
            differences.push("post terrain changes".into());
        }
        if fires != c.post.fires {
            differences.push(format!("fire data {}/{}", fires.len(), c.post.fires.len()));
        }
        if let Some(expected) = c.post.particles {
            let particles: Vec<_> = post
                .particles
                .iter()
                .map(|(p, v)| (p[0], p[1], p[2], *v))
                .collect();
            report.particle_strengths += expected.len();
            if particles != expected {
                differences.push("particle strengths".into());
            }
        }
        if c.post.sound.len() != 1 {
            differences.push("original queued sound count".into());
        } else {
            let sound = &c.post.sound[0];
            let distance = (Vec3::from_array(c.post.listener)
                - IVec3::from_array(post.sound_position).as_vec3())
            .length();
            let delay = (distance / 120.).min(3.);
            let minimum = [0., 20., 23., 27., 32., 38., 45., 53.][post.sound as usize];
            let volume = if distance > minimum {
                minimum / (minimum + (2. * (distance - minimum)).max(0.))
            } else {
                1.
            };
            if sound.name != format!("Audio/Explosion{}", post.sound)
                || Some(sound.pitch) != post.pitch
                || sound.time != f64::from(delay)
                || sound.volume != volume
            {
                differences.push(format!(
                    "sound {:?}/{:?} delay {}:{} volume {}:{}",
                    post.pitch, sound.pitch, delay, sound.time, volume, sound.volume
                ));
            }
        }
        for (id, base, leaf) in c.drop_random {
            let state = world.drops.state(id);
            if state.0 != base || (leaf != 0 && state.1 != leaf) {
                differences.push(format!("drop RNG {id}: {state:?} vs {base}/{leaf}"));
                break;
            }
        }
        report.pressure_cells += c.pressures.len();
        report.destroyed_cells += c.changes.len();
        report.projectiles += c.projectiles.len();
        report.impulse_probes += c.impulses.len();
        for diff in differences {
            if report.differences.len() < 20 {
                report.differences.push(format!("{}: {diff}", c.name));
            }
        }
    }
    Ok(report)
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_explosion_queue_batches_and_chains() {
        let report = super::verify_batches().unwrap();
        std::fs::write(
            "validation/explosion24-batch-report.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
        assert!(report.differences.is_empty(), "{:?}", report.differences);
    }
    #[test]
    fn original_explosion_bodies_items_and_projectiles() {
        let report = super::verify_dynamics().unwrap();
        std::fs::write(
            "validation/explosion24-dynamics-report.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
        assert!(report.differences.is_empty(), "{:?}", report.differences);
    }
    #[test]
    fn original_explosion_pressure_destruction_debris_and_impulse() {
        let report = super::verify().unwrap();
        std::fs::write(
            "validation/explosion24-reference-report.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
        assert!(report.matches(), "{:?}", report.differences);
    }
}

#[derive(Deserialize)]
struct BatchData {
    cases: Vec<BatchCase>,
}
#[derive(Deserialize)]
struct BatchCase {
    name: String,
    requests: Vec<[i32; 6]>,
    boxes: Vec<[i32; 7]>,
    initial_projectiles: Vec<sc_world::explosions::Debris>,
    frames: Vec<BatchFrame>,
}
#[derive(Deserialize)]
struct BatchFrame {
    active: bool,
    pressures: Vec<(i32, i32, i32, f32)>,
    surrounding: Vec<(i32, i32, i32, f32, bool)>,
    changes: Vec<(i32, i32, i32, i32)>,
    projectiles: Vec<sc_world::explosions::Debris>,
    queued: Vec<sc_world::explosions::Request>,
    random: u64,
    sound: Vec<Sound>,
}
#[derive(Serialize, Default)]
pub struct BatchReport {
    pub cases: usize,
    pub updates: usize,
    pub processed_batches: usize,
    pub pressure_cells: usize,
    pub projectile_states: usize,
    pub differences: Vec<String>,
}
pub fn verify_batches() -> Result<BatchReport, String> {
    use sc_world::explosions::{Dynamics, Request, State};
    let data: BatchData = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../tests/fixtures/explosion24/batch.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    let mut report = BatchReport::default();
    let mut simulation = sc_sim::simulation::AuthorityWorld::new()?;
    for c in data.cases {
        report.cases += 1;
        let mut world = Space {
            cells: BTreeMap::new(),
            changes: Vec::new(),
            drops: Drops::new(9217),
            fires: Vec::new(),
            sync: Vec::new(),
        };
        for [x0, y0, z0, x1, y1, z1, value] in c.boxes {
            for x in x0..=x1 {
                for y in y0..=y1 {
                    for z in z0..=z1 {
                        world.cells.insert([x, y, z], value as u32);
                    }
                }
            }
        }
        let mut dynamics = Dynamics {
            projectiles: c.initial_projectiles,
            ..Default::default()
        };
        let mut state = State::new(42);
        for [x, y, z, pressure, incendiary, silent] in c.requests {
            state.add(
                Request {
                    cell: [x, y, z],
                    pressure: pressure as f32,
                    incendiary: incendiary != 0,
                    silent: silent != 0,
                },
                &mut dynamics,
            );
        }
        for (i, frame) in c.frames.into_iter().enumerate() {
            report.updates += 1;
            // Save continuation must preserve queued order and explosion RNG between batches.
            state = serde_json::from_value(serde_json::to_value(&state).unwrap()).unwrap();
            let batch = ecs_update(
                &mut simulation,
                &mut state,
                &mut world,
                &mut dynamics,
                Vec3::new(17., 73., -11.),
            )?;
            let mut differences = Vec::new();
            if batch.is_some() != frame.active {
                differences.push("active batch".into());
            }
            if let Some(batch) = batch {
                report.processed_batches += 1;
                let pressures: Vec<_> = batch
                    .kernel
                    .pressures
                    .ordered()
                    .into_iter()
                    .map(|(p, v)| (p.x, p.y, p.z, v))
                    .collect();
                let surrounding: Vec<_> = batch
                    .kernel
                    .surrounding
                    .ordered()
                    .into_iter()
                    .map(|(p, v)| (p.x, p.y, p.z, v.pressure, v.incendiary))
                    .collect();
                report.pressure_cells += pressures.len();
                if pressures != frame.pressures {
                    differences.push("pressure cells".into());
                }
                if surrounding != frame.surrounding {
                    differences.push("surrounding exposure".into());
                }
                if batch.processed.is_empty() {
                    differences.push("empty processed batch".into());
                }
                if frame.sound.len() != usize::from(batch.post.pitch.is_some())
                    || frame.sound.first().map(|s| s.pitch) != batch.post.pitch
                {
                    differences.push("batch sound/RNG".into());
                }
            }
            let changes: Vec<_> = world
                .changes
                .iter()
                .map(|&p| (p[0], p[1], p[2], world.value(IVec3::from_array(p)) as i32))
                .collect();
            if changes != frame.changes {
                differences.push("terrain changes".into());
            }
            if dynamics.projectiles != frame.projectiles {
                differences.push(format!(
                    "projectiles {}/{} first {:?}",
                    dynamics.projectiles.len(),
                    frame.projectiles.len(),
                    dynamics
                        .projectiles
                        .iter()
                        .zip(&frame.projectiles)
                        .enumerate()
                        .find(|(_, (a, b))| a != b)
                ));
            }
            if state.queued != frame.queued {
                differences.push("pending requests/order".into());
            }
            if state.random.state() != frame.random {
                differences.push(format!("RNG {} vs {}", state.random.state(), frame.random));
            }
            report.projectile_states += frame.projectiles.len();
            for d in differences {
                report
                    .differences
                    .push(format!("{} update {i}: {d}", c.name));
            }
        }
    }
    Ok(report)
}

#[derive(Deserialize)]
struct DynamicData {
    cases: Vec<DynamicCase>,
}
#[derive(Deserialize)]
struct DynamicCase {
    name: String,
    pressure: f32,
    seed: u32,
    wall: bool,
    wall_value: u32,
    sound: bool,
    before: sc_world::explosions::Dynamics,
    after: sc_world::explosions::Dynamics,
    queued: Vec<sc_world::explosions::Request>,
    random: u64,
    audio: Vec<Sound>,
    generated: usize,
}
#[derive(Serialize, Default)]
pub struct DynamicReport {
    pub cases: usize,
    pub bodies: usize,
    pub pickables: usize,
    pub existing_projectiles: usize,
    pub converted_pickables: usize,
    pub generated_debris: usize,
    pub differences: Vec<String>,
}
pub fn verify_dynamics() -> Result<DynamicReport, String> {
    let data: DynamicData = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../tests/fixtures/explosion24/dynamics.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    let mut report = DynamicReport::default();
    let mut simulation = sc_sim::simulation::AuthorityWorld::new()?;
    for c in data.cases {
        let mut world = Space {
            cells: BTreeMap::new(),
            changes: Vec::new(),
            drops: Drops::new(9217),
            fires: Vec::new(),
            sync: Vec::new(),
        };
        if c.wall {
            for y in 55..=80 {
                for z in -12..=12 {
                    world.cells.insert([2, y, z], c.wall_value);
                }
            }
        }
        let mut state = sc_world::explosions::State::new(c.seed);
        state.queued.push(sc_world::explosions::Request {
            cell: [0, 65, 0],
            pressure: c.pressure,
            incendiary: false,
            silent: !c.sound,
        });
        let mut dynamics = c.before;
        let existing = dynamics.projectiles.len();
        report.cases += 1;
        report.bodies += dynamics.bodies.len();
        report.pickables += dynamics.pickables.len();
        report.existing_projectiles += existing;
        let batch = ecs_update(
            &mut simulation,
            &mut state,
            &mut world,
            &mut dynamics,
            Vec3::new(17., 73., -11.),
        )?
        .ok_or("Expected dynamic explosion batch")?;
        let kernel = batch.kernel;
        let post = batch.post;
        report.generated_debris += kernel.debris.len();
        report.converted_pickables += dynamics.projectiles.len() - existing - kernel.debris.len();
        let mut differences = Vec::new();
        for (name, actual, expected) in [
            (
                "bodies",
                serde_json::to_value(&dynamics.bodies),
                serde_json::to_value(&c.after.bodies),
            ),
            (
                "pickables",
                serde_json::to_value(&dynamics.pickables),
                serde_json::to_value(&c.after.pickables),
            ),
            (
                "projectiles",
                serde_json::to_value(&dynamics.projectiles),
                serde_json::to_value(&c.after.projectiles),
            ),
        ] {
            let (actual, expected) = (actual.unwrap(), expected.unwrap());
            if actual != expected {
                let (actual, expected) = (actual.as_array().unwrap(), expected.as_array().unwrap());
                differences.push(format!(
                    "{name} {}/{} first {:?}",
                    actual.len(),
                    expected.len(),
                    actual
                        .iter()
                        .zip(expected)
                        .enumerate()
                        .find(|(_, (a, b))| a != b)
                ));
            }
        }
        if state.queued != c.queued {
            differences.push("queued chain explosions".into());
        }
        if kernel.random.state() != c.random {
            differences.push(format!("RNG {} vs {}", kernel.random.state(), c.random));
        }
        if kernel.debris.len() != c.generated {
            differences.push("generated debris count".into());
        }
        if c.audio.len() != usize::from(post.pitch.is_some())
            || c.audio.first().map(|s| s.pitch) != post.pitch
        {
            differences.push(format!(
                "audio pitch {:?} vs {:?}",
                post.pitch,
                c.audio.first().map(|s| s.pitch)
            ));
        }
        for d in differences {
            report.differences.push(format!("{}: {d}", c.name));
        }
    }
    Ok(report)
}

#[cfg(test)]
mod ecs_pressure_differential {
    use super::*;
    fn fixture(boxes: &[[i32; 7]]) -> Space {
        let mut world = Space {
            cells: BTreeMap::new(),
            changes: Vec::new(),
            drops: Drops::new(9217),
            fires: Vec::new(),
            sync: Vec::new(),
        };
        for &[x0, y0, z0, x1, y1, z1, value] in boxes {
            for x in x0..=x1 {
                for y in y0..=y1 {
                    for z in z0..=z1 {
                        world.cells.insert([x, y, z], value as u32);
                    }
                }
            }
        }
        world
    }
    #[test]
    fn ecs_explosions_match_scalar_pressure_traversal_callbacks_debris_and_rng_all_42_scenes() {
        let data: Data = serde_json::from_reader(flate2::read::GzDecoder::new(
            &include_bytes!("../../tests/fixtures/explosion24/reference.json.gz")[..],
        ))
        .unwrap();
        let mut simulation = sc_sim::simulation::AuthorityWorld::new().unwrap();
        for case in data.cases {
            let mut actual = fixture(&case.boxes);
            let mut expected = fixture(&case.boxes);
            let mut source = sc_world::explosions::State::new(42);
            source.queued.push(sc_world::explosions::Request {
                cell: case.center,
                pressure: case.pressure,
                incendiary: case.incendiary,
                silent: false,
            });
            let mut state = source.clone();
            let mut actual_dynamics = sc_world::explosions::Dynamics::default();
            let mut expected_dynamics = sc_world::explosions::Dynamics::default();
            let listener = Vec3::from_array(case.post.listener);
            let scalar = source
                .update(&mut expected, &mut expected_dynamics, listener)
                .unwrap();
            let ecs = ecs_update(
                &mut simulation,
                &mut state,
                &mut actual,
                &mut actual_dynamics,
                listener,
            )
            .unwrap()
            .unwrap();
            assert_eq!(
                ecs.kernel.pressures.ordered(),
                scalar.kernel.pressures.ordered(),
                "{} pressure",
                case.name
            );
            assert_eq!(
                ecs.kernel.surrounding.ordered(),
                scalar.kernel.surrounding.ordered(),
                "{} surrounding",
                case.name
            );
            assert_eq!(
                serde_json::to_vec(&ecs.kernel.debris).unwrap(),
                serde_json::to_vec(&scalar.kernel.debris).unwrap(),
                "{} debris",
                case.name
            );
            assert_eq!(
                serde_json::to_vec(&ecs.post).unwrap(),
                serde_json::to_vec(&scalar.post).unwrap(),
                "{} post",
                case.name
            );
            assert_eq!(ecs.processed, scalar.processed);
            assert_eq!(state.queued, source.queued);
            assert_eq!(state.random.state(), source.random.state());
            assert_eq!(actual.changes, expected.changes);
            assert_eq!(actual.cells, expected.cells);
            assert_eq!(actual.fires, expected.fires);
            assert_eq!(actual_dynamics, expected_dynamics);
            for id in 0..1024 {
                assert_eq!(
                    actual.drops.state(id),
                    expected.drops.state(id),
                    "{} drop RNG {id}",
                    case.name
                );
            }
        }
    }
}
