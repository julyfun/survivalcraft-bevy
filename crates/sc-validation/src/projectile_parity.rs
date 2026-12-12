//! Reference projectile trajectory replay with explicit no-op test callbacks.
use sc_world::{
    explosions,
    inventory::Slot,
    projectiles::{self, BodyHit, Effect, Projectile},
    terrain::{Chunk, RayHit, Terrain, key},
};
use bevy::math::{IVec2, IVec3, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Deserialize)]
struct Data {
    dt: f32,
    audio_choices: BTreeMap<String, Vec<String>>,
    cases: Vec<Case>,
}
#[derive(Deserialize)]
struct Case {
    name: String,
    unloaded: bool,
    invalid: bool,
    boxes: Vec<[i32; 7]>,
    initial: Vec<Projectile>,
    frames: Vec<Frame>,
    body: Option<Body>,
}
#[derive(Clone, Deserialize)]
struct Body {
    bounds_min: [f32; 3],
    bounds_max: [f32; 3],
    fire: Option<f32>,
}
#[derive(Deserialize)]
struct Frame {
    time: f64,
    items: Vec<Projectile>,
    pickables: Vec<Pickable>,
    changes: Vec<(i32, i32, i32, u32)>,
    queued: Vec<explosions::Request>,
    random: u64,
    particle_types: Vec<String>,
    body_fire: Option<f32>,
    audio: Vec<Sound>,
    removed_ids: Vec<u64>,
    audio_random: u64,
    reload: Option<Reload>,
}
#[derive(Deserialize)]
struct Reload {
    before: Vec<Projectile>,
    saved: Vec<projectiles::SavedProjectile>,
    after: Vec<Projectile>,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
struct Sound {
    name: String,
    pitch: f32,
    time: f64,
    volume: f32,
    pan: f32,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Pickable {
    value: u32,
    count: u32,
    position: [f32; 3],
    velocity: [f32; 3],
    creation_time: f64,
    stuck: Option<[f32; 16]>,
}
struct Space<'a> {
    world: &'a mut Terrain,
    effects: &'a mut Effects,
}
struct Effects {
    invalid: bool,
    changed: Vec<IVec3>,
    pickables: Vec<Pickable>,
    queued: Vec<explosions::Request>,
    particles: Vec<String>,
    trails: BTreeSet<u64>,
    time: f64,
    body: Option<Body>,
    audio_choices: BTreeMap<String, Vec<String>>,
    audio_random: sc_core::noise::Random,
    audio: Vec<Sound>,
    removed_ids: Vec<u64>,
}
impl explosions::World for Space<'_> {
    fn refresh_dynamics(&mut self, _dynamics: &mut explosions::Dynamics) {
        panic!("projectile fixture does not process explosions")
    }
    fn value(&self, p: IVec3) -> u32 {
        self.world.value(p)
    }
    fn change(&mut self, p: IVec3, value: u32) {
        if !(0..256).contains(&p.y)
            || !self.world.chunks.contains_key(&key(p))
            || self.world.value(p) == value
        {
            return;
        }
        self.world.edit(p, value);
        if !self.effects.changed.contains(&p) {
            self.effects.changed.push(p);
        }
    }
    fn drops(&mut self, _value: u32, _next: u32, _tool: u32) -> Vec<Slot> {
        panic!("projectile fixture never harvests")
    }
    fn on_explosion(&mut self, _p: IVec3, _pressure: f32) {
        panic!("projectile fixture never processes queued explosions")
    }
    fn ignite(&mut self, p: IVec3, _expand: f32) {
        if explosions::properties(self.world.value(p)).fire_duration == 0. {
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
            let value = self.world.value(q);
            if matches!(value & 1023, 0 | 104 | 61) {
                let data = if value & 1023 == 104 { value >> 14 } else { 0 };
                self.change(q, 104 | ((data | ((1 << opposite) & 15)) << 14));
            }
        }
    }
}
impl projectiles::World for Space<'_> {
    fn ready(&self, p: IVec3) -> bool {
        !self.effects.invalid && self.world.chunks.contains_key(&key(p))
    }
    fn ray(&self, start: Vec3, end: Vec3, collidable: bool) -> Option<RayHit> {
        sc_world::raycast::segment_matching(self.world, start, end, |v| {
            !collidable || self.world.collidable[(v & 1023) as usize]
        })
    }
    fn body_ray(&self, start: Vec3, end: Vec3) -> Option<BodyHit> {
        let body = self.effects.body.as_ref()?;
        let distance = explosions::length(end - start);
        let direction = if distance > 0. {
            (end - start) * (1. / distance)
        } else {
            Vec3::X
        };
        let min = Vec3::from_array(body.bounds_min) - Vec3::splat(0.2);
        let max = Vec3::from_array(body.bounds_max) + Vec3::splat(0.2);
        let hit = sc_world::raycast::box_distance(start, direction, min, max)?;
        (hit <= distance).then_some(BodyHit {
            id: 1,
            distance: hit,
            point: start + direction * hit,
        })
    }
    fn on_hit_as(
        &mut self,
        _terrain: Option<&RayHit>,
        _body: Option<&BodyHit>,
        _p: &mut Projectile,
    ) -> bool {
        false
    }
    fn on_hit_by(&mut self, _hit: &RayHit, _p: &mut Projectile) {}
    fn attack(&mut self, _id: u64, _point: Vec3, _dir: Vec3, _power: f32, _owner: Option<u64>) {
        panic!("fixture bodies have no high-speed attack encounters")
    }
    fn can_burn_body(&self, _id: u64) -> bool {
        self.effects.body.as_ref().is_some_and(|b| b.fire.is_some())
    }
    fn burn_body(&mut self, _id: u64, duration: f32, _owner: Option<u64>) {
        if let Some(fire) = self
            .effects
            .body
            .as_mut()
            .and_then(|body| body.fire.as_mut())
        {
            *fire = fire.max(duration);
        }
    }
    fn destroy(&mut self, p: IVec3) {
        use explosions::World;
        self.change(p, 0);
    }
    fn water_surface(&self, p: IVec3) -> Option<f32> {
        sc_world::fluids::surface(self.world, p).map(|v| v.0)
    }
    fn on_fire(&self, p: IVec3) -> bool {
        for (face, d) in [IVec3::Z, IVec3::X, IVec3::NEG_Z, IVec3::NEG_X]
            .into_iter()
            .enumerate()
        {
            let value = self.world.value(p + d);
            if value & 1023 == 104 && (value >> 14) & (1 << ((face + 2) % 4)) != 0 {
                return true;
            }
        }
        let above = self.world.value(p + IVec3::Y);
        above & 1023 == 104 && above >> 14 == 0
    }
    fn pickable(&mut self, value: u32, position: [f32; 3], stuck: Option<[f32; 16]>) {
        self.effects.pickables.push(Pickable {
            value,
            count: 1,
            position,
            velocity: [0.; 3],
            creation_time: self.effects.time,
            stuck,
        });
    }
    fn effect(&mut self, effect: Effect) {
        match effect {
            Effect::Removed { id } => self.effects.removed_ids.push(id),
            Effect::Debris { value, position } => {
                let _ = (value, position);
                self.effects
                    .particles
                    .push("BlockDebrisParticleSystem".into());
            }
            Effect::Splash { magma, position } => {
                let _ = position;
                self.effects.particles.push(
                    if magma {
                        "MagmaSplashParticleSystem"
                    } else {
                        "WaterSplashParticleSystem"
                    }
                    .into(),
                );
            }
            Effect::Explosion(r) => self.effects.queued.push(r),
            Effect::Trail { id, stopped } => {
                if !stopped && self.effects.trails.insert(id) {
                    self.effects
                        .particles
                        .push("SmokeTrailParticleSystem".into());
                }
            }
            Effect::Impact { value, position } => {
                let _ = (value, position);
            }
            Effect::Sound {
                kind,
                pitch,
                position,
            } => {
                let choices = &self.effects.audio_choices[kind];
                let name = choices
                    [self.effects.audio_random.range(0, choices.len() as i32 - 1) as usize]
                    .clone();
                let distance = explosions::length(position - Vec3::new(17., 73., -11.));
                let minimum = if kind == "splash" { 6. } else { 3. };
                let volume = if distance > minimum {
                    minimum / (minimum + (2. * (distance - minimum)).max(0.))
                } else {
                    1.
                };
                let delay = (distance / 120.).min(3.);
                self.effects.audio.push(Sound {
                    name,
                    pitch,
                    time: self.effects.time + f64::from(delay),
                    volume,
                    pan: 0.,
                });
            }
            Effect::Noise { position } => {
                let _ = position;
            }
        }
    }
}
fn space(
    case: &Case,
    audio_choices: &BTreeMap<String, Vec<String>>,
    catalog: &sc_world::catalog::Catalog,
) -> (Terrain, Effects) {
    let mut world = Terrain::new(42, true);
    if !case.unloaded {
        for x in -2..=2 {
            for z in -2..=2 {
                world.chunks.insert(IVec2::new(x, z), Chunk::empty());
            }
        }
    }
    for (&id, b) in &catalog.blocks {
        world.collidable[id as usize] = b.collidable;
    }
    for &[x0, y0, z0, x1, y1, z1, v] in &case.boxes {
        for x in x0..=x1 {
            for y in y0..=y1 {
                for z in z0..=z1 {
                    let p = IVec3::new(x, y, z);
                    if world.chunks.contains_key(&key(p)) {
                        world.edit(p, v as u32);
                    }
                }
            }
        }
    }
    let effects = Effects {
        invalid: case.invalid,
        changed: Vec::new(),
        pickables: Vec::new(),
        queued: Vec::new(),
        particles: Vec::new(),
        trails: BTreeSet::new(),
        time: 0.,
        body: case.body.clone(),
        audio_choices: audio_choices.clone(),
        audio_random: sc_core::noise::Random::new(31415),
        audio: Vec::new(),
        removed_ids: Vec::new(),
    };
    (world, effects)
}

#[derive(Default, Serialize)]
pub struct Report {
    pub cases: usize,
    pub frames: usize,
    pub projectile_states: usize,
    pub max_vector_error: f32,
    pub differences: Vec<String>,
}
pub fn verify() -> Result<Report, String> {
    let mut simulation = sc_sim::simulation::AuthorityWorld::new()?;
    let data: Data = serde_json::from_reader(flate2::read::GzDecoder::new(
        &sc_core::test_fixtures::include_fixture_bytes!("projectiles24/reference.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    let catalog =
        sc_world::catalog::Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?;
    let mut report = Report::default();
    for case in data.cases {
        report.cases += 1;
        let (terrain, mut space) = space(&case, &data.audio_choices, &catalog);
        simulation.set_terrain(terrain);
        let mut state = projectiles::State::new(42);
        for item in case.initial {
            state.add(
                &Space {
                    world: simulation.terrain_mut(),
                    effects: &mut space,
                },
                item.id,
                explosions::Debris {
                    value: item.value,
                    position: item.position,
                    velocity: item.velocity,
                    angular: item.angular,
                    stop: item.stop,
                    incendiary: item.incendiary,
                    trail: item.trail.as_ref().map(|_| explosions::Trail {
                        size: 1.,
                        duration: 2.,
                    }),
                },
                item.creation_time,
                item.owner,
            );
            let last = state
                .items
                .last_mut()
                .ok_or("Added projectile is missing")?;
            last.trail = item.trail.clone();
            if state.items.last() != Some(&item) {
                return Err(format!("{}: AddProjectile differs", case.name));
            }
        }
        let next = state
            .items
            .iter()
            .map(|p| p.id)
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or("Reference projectile ids exhausted")?;
        simulation.restore_projectiles(state, next, BTreeSet::new())?;
        let mut state = simulation.projectile_snapshot();
        for (i, expected) in case.frames.into_iter().enumerate() {
            report.frames += 1;
            if let Some(reload) = &expected.reload {
                if state.items != reload.before || state.save_entities() != reload.saved {
                    return Err(format!(
                        "{} tick {}: original Save differs",
                        case.name,
                        i + 1
                    ));
                }
                state = projectiles::State::load_entities(42, state.save_entities());
                if state.items != reload.after {
                    return Err(format!(
                        "{} tick {}: original Load reset differs",
                        case.name,
                        i + 1
                    ));
                }
            }
            if expected.reload.is_some() {
                simulation.restore_projectiles(state, next, BTreeSet::new())?;
            }
            space.time = expected.time;
            simulation.flight_begin(expected.time, data.dt)?;
            let mut resume = None;
            while let Some(call) = simulation.flight_step(resume.take())? {
                resume = Some(sc_sim::simulation::flight::dispatch(
                    call,
                    &mut Space {
                        world: simulation.terrain_mut(),
                        effects: &mut space,
                    },
                )?);
            }
            simulation.flight_finish()?;
            state = simulation.projectile_snapshot();
            let mut differences = Vec::new();
            if state.items != expected.items {
                differences.push(format!(
                    "items {}/{} first {:?}",
                    state.items.len(),
                    expected.items.len(),
                    state
                        .items
                        .iter()
                        .zip(&expected.items)
                        .enumerate()
                        .find(|(_, (a, b))| a != b)
                ));
            }
            for (a, b) in state.items.iter().zip(&expected.items) {
                for (x, y) in a
                    .position
                    .iter()
                    .zip(&b.position)
                    .chain(a.velocity.iter().zip(&b.velocity))
                    .chain(a.angular.iter().zip(&b.angular))
                {
                    report.max_vector_error = report.max_vector_error.max((x - y).abs());
                }
            }
            if space.pickables != expected.pickables {
                differences.push(format!(
                    "pickables {:?} vs {:?}",
                    space.pickables, expected.pickables
                ));
            }
            if space.body.as_ref().and_then(|b| b.fire) != expected.body_fire {
                differences.push("body fire duration".into());
            }
            if space.audio != expected.audio {
                differences.push(format!(
                    "queued audio {:?} vs {:?}",
                    space.audio, expected.audio
                ));
            }
            if space.audio_random.state() != expected.audio_random {
                differences.push("audio RNG".into());
            }
            if space.removed_ids != expected.removed_ids {
                differences.push("deferred removal events/order".into());
            }
            let changes: Vec<_> = space
                .changed
                .iter()
                .map(|&p| (p.x, p.y, p.z, simulation.terrain().value(p)))
                .collect();
            if changes != expected.changes {
                differences.push(format!(
                    "terrain changes {changes:?} vs {:?}",
                    expected.changes
                ));
            }
            if space.queued != expected.queued {
                differences.push("queued explosion requests".into());
            }
            if state.random.state() != expected.random {
                differences.push(format!(
                    "RNG {} vs {}",
                    state.random.state(),
                    expected.random
                ));
            }
            if space.particles != expected.particle_types {
                differences.push(format!(
                    "particle systems {:?} vs {:?}",
                    space.particles, expected.particle_types
                ));
            }
            report.projectile_states += expected.items.len();
            for d in differences {
                if report.differences.len() < 25 {
                    report
                        .differences
                        .push(format!("{} tick {}: {d}", case.name, i + 1));
                }
            }
            if !report.differences.is_empty() {
                break;
            }
        }
        if !report.differences.is_empty() {
            break;
        }
    }
    Ok(report)
}
#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "requires original imported block metadata"]
    fn original_projectile_trajectories_collision_and_stop() {
        let report = super::verify().unwrap();
        std::fs::write(
            sc_core::test_fixtures::workspace_path("validation/projectile24-reference-report.json"),
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
        assert!(report.differences.is_empty(), "{:?}", report.differences);
    }
}

#[cfg(test)]
mod ecs_differential {
    use super::*;
    #[test]
    fn ecs_flight_matches_scalar_source_runner_on_every_reference_frame_and_effect() {
        let data: Data = serde_json::from_reader(flate2::read::GzDecoder::new(
            &sc_core::test_fixtures::include_fixture_bytes!("projectiles24/reference.json.gz")[..],
        ))
        .unwrap();
        let catalog = sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap();
        let profiles = projectiles::Profiles::load().unwrap();
        let mut simulation = sc_sim::simulation::AuthorityWorld::new().unwrap();
        let mut frames = 0;
        for case in &data.cases {
            let (terrain, mut actual_space) = space(case, &data.audio_choices, &catalog);
            let (mut expected_terrain, mut expected_space) =
                space(case, &data.audio_choices, &catalog);
            simulation.set_terrain(terrain);
            let mut actual = projectiles::State::new(42);
            actual.items = case.initial.clone();
            let mut expected = projectiles::State::new(42);
            expected.items = case.initial.clone();
            let next = actual.items.iter().map(|p| p.id).max().unwrap_or(0) + 1;
            simulation
                .restore_projectiles(actual, next, BTreeSet::new())
                .unwrap();
            let mut actual = simulation.projectile_snapshot();
            for (index, frame) in case.frames.iter().enumerate() {
                if frame.reload.is_some() {
                    actual = projectiles::State::load_entities(42, actual.save_entities());
                    expected = projectiles::State::load_entities(42, expected.save_entities());
                    simulation
                        .restore_projectiles(actual, next, BTreeSet::new())
                        .unwrap();
                }
                actual_space.time = frame.time;
                expected_space.time = frame.time;
                expected.update(
                    &profiles,
                    &mut Space {
                        world: &mut expected_terrain,
                        effects: &mut expected_space,
                    },
                    frame.time,
                    data.dt,
                );
                simulation.flight_begin(frame.time, data.dt).unwrap();
                let mut resume = None;
                while let Some(call) = simulation.flight_step(resume.take()).unwrap() {
                    resume = Some(
                        sc_sim::simulation::flight::dispatch(
                            call,
                            &mut Space {
                                world: simulation.terrain_mut(),
                                effects: &mut actual_space,
                            },
                        )
                        .unwrap(),
                    )
                }
                simulation.flight_finish().unwrap();
                actual = simulation.projectile_snapshot();
                assert_eq!(
                    serde_json::to_vec(&actual.items).unwrap(),
                    serde_json::to_vec(&expected.items).unwrap(),
                    "{} frame {index}",
                    case.name
                );
                assert_eq!(
                    actual.random.state(),
                    expected.random.state(),
                    "{} frame {index}",
                    case.name
                );
                assert_eq!(actual_space.pickables, expected_space.pickables);
                assert_eq!(actual_space.queued, expected_space.queued);
                assert_eq!(actual_space.changed, expected_space.changed);
                for &point in &actual_space.changed {
                    assert_eq!(
                        simulation.terrain().value(point),
                        expected_terrain.value(point)
                    );
                }
                assert_eq!(actual_space.particles, expected_space.particles);
                assert_eq!(actual_space.trails, expected_space.trails);
                assert_eq!(actual_space.audio, expected_space.audio);
                assert_eq!(
                    actual_space.audio_random.state(),
                    expected_space.audio_random.state()
                );
                assert_eq!(actual_space.removed_ids, expected_space.removed_ids);
                assert_eq!(
                    actual_space
                        .body
                        .as_ref()
                        .and_then(|b| b.fire)
                        .map(f32::to_bits),
                    expected_space
                        .body
                        .as_ref()
                        .and_then(|b| b.fire)
                        .map(f32::to_bits)
                );
                frames += 1;
            }
        }
        assert!(
            frames > 100,
            "Fixture must exercise trajectories across many frames"
        );
    }
}
