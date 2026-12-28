//! Persistent event-driven circuit graph and ordered, resumable electrical ticks.
//! Dense topology stays indexed; authoritative writes yield for synchronous terrain callbacks.
use super::*;
use bevy::ecs::schedule::SingleThreadedExecutor;
use sc_electric::electricity::{self as kernel, ReadWorld};
use sc_world::block_updates::NORMALS;
use std::collections::VecDeque;

#[path = "circuit_devices.rs"]
mod devices;

#[derive(Resource, Default)]
pub struct Runtime {
    pub state: kernel::State,
    pub item_programs: Vec<Vec<u8>>,
    pub piston_requests: BTreeMap<kernel::Point, u8>,
    chunks: BTreeSet<[i32; 2]>,
    pub indexed_cells: u64,
    pub evaluated: u64,
    pub detached: bool,
}
impl Runtime {
    fn notify(&mut self, cell: kernel::Point, reset: bool) {
        self.piston_requests.remove(&cell);
        self.state.notify(cell, reset);
    }
}
#[derive(Resource, Default)]
struct Cursor {
    due: VecDeque<u64>,
}
#[derive(Resource, Default)]
struct Inbox(kernel::Notifications);
enum Operation {
    Begin(f32),
    Resume,
}
#[derive(Resource, Default)]
struct Request(Option<Operation>);
#[derive(Resource, Default)]
struct Reply(Option<Result<Signal, String>>);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Write(kernel::Write),
    Complete { save: bool },
}
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct CircuitStep;
pub fn configure(app: &mut App) {
    app.init_resource::<Runtime>()
        .init_resource::<Cursor>()
        .init_resource::<Inbox>()
        .init_resource::<Request>()
        .init_resource::<Reply>()
        .init_schedule(CircuitStep)
        .add_systems(CircuitStep, advance)
        .edit_schedule(CircuitStep, |schedule| {
            schedule.set_executor(SingleThreadedExecutor::new());
        });
}
struct TerrainView<'a>(&'a Terrain);
impl ReadWorld for TerrainView<'_> {
    fn read(&self, cell: kernel::Point) -> u32 {
        self.0.value(IVec3::from_array(cell))
    }
    fn is_loaded(&self, cell: kernel::Point) -> bool {
        self.0
            .chunks
            .contains_key(&sc_world::terrain::key(IVec3::from_array(cell)))
    }
}
fn index(runtime: &mut Runtime, terrain: &Terrain) {
    let (fresh, _) =
        terrain_changes::diff_loaded_chunks(terrain, &mut runtime.chunks, false, false);
    for key in fresh {
        runtime.chunks.insert(key);
        let chunk = IVec2::from_array(key);
        let origin = IVec3::new(chunk.x * 16, 0, chunk.y * 16);
        runtime.indexed_cells += 65_536;
        for (p, _) in
            terrain.chunks[&chunk].positions_matching(|id| kernel::supported(u32::from(id)))
        {
            runtime.state.changed((origin + p).to_array());
        }
    }
}
fn advance(
    mut request: ResMut<Request>,
    mut reply: ResMut<Reply>,
    terrain: Res<Terrain>,
    mut runtime: ResMut<Runtime>,
    mut cursor: ResMut<Cursor>,
    mut inbox: ResMut<Inbox>,
) {
    let Some(operation) = request.0.take() else {
        return;
    };
    reply.0 = Some((|| {
        match operation {
            Operation::Begin(dt) => {
                if !dt.is_finite() || dt < 0. {
                    return Err("Circuit delta must be finite and nonnegative".into());
                }
                if runtime.detached {
                    return Err("Circuit frame is already active".into());
                }
                index(&mut runtime, &terrain);
                runtime.detached = true;
                runtime.state.begin_frame(dt);
            }
            Operation::Resume => {
                if !runtime.detached {
                    return Err("No circuit frame to resume".into());
                }
            }
        }
        while let Some(effect) = runtime
            .state
            .next_effect(&TerrainView(&terrain), &mut cursor.due)
        {
            match effect {
                kernel::Effect::Write(write) => return Ok(Signal::Write(write)),
                kernel::Effect::AdjustPiston { cell, length } => {
                    runtime.piston_requests.insert(cell, length);
                }
            }
        }
        runtime.evaluated += runtime.state.simulated as u64;
        // Original native updates detached the graph until the entire frame ended.
        // Preserve that boundary, including the last-reset-wins notification order.
        for (cell, reset) in inbox.0.drain() {
            runtime.notify(cell, reset);
        }
        let save = runtime.state.persistent.take_dirty()
            | std::mem::take(&mut runtime.state.programs_dirty);
        runtime.detached = false;
        Ok(Signal::Complete { save })
    })());
}
fn mark_modified(world: &mut World, cell: kernel::Point) {
    let mut runtime = world.resource_mut::<Runtime>();
    if runtime.detached {
        world.resource_mut::<Inbox>().0.notify(cell, true);
    } else {
        runtime.notify(cell, true);
    }
}

pub(super) fn notify_terrain_changed(world: &mut World, cell: kernel::Point, value: u32) {
    if let Some(program) = world.resource::<Runtime>().state.programs.get(&cell)
        && sc_world::electric_parameter::program_size(value) != Some(program.len())
    {
        let mut runtime = world.resource_mut::<Runtime>();
        runtime.state.programs.remove(&cell);
        runtime.state.programs_dirty = true;
    }
    let circuit = world.resource::<Runtime>();
    if !circuit.detached && sc_electric::piston::valid(value) {
        // An extension flag write must not cancel a pending length change.
        world.resource_mut::<Runtime>().state.modified(cell);
    } else if circuit.detached
        || kernel::supported(value)
        || circuit.state.observes(cell)
        || circuit.state.persistent.get(cell).is_some()
    {
        mark_modified(world, cell);
    }
}

pub(super) fn discard_chunks(world: &mut World, retained: &BTreeSet<[i32; 2]>) {
    let mut runtime = world.resource_mut::<Runtime>();
    let removed: BTreeSet<_> = runtime.chunks.difference(retained).copied().collect();
    if removed.is_empty() {
        return;
    }
    runtime.chunks.retain(|k| retained.contains(k));
    let points: Vec<_> = runtime
        .state
        .by_face
        .keys()
        .filter(|cf| removed.contains(&[cf.cell[0] >> 4, cf.cell[2] >> 4]))
        .map(|cf| cf.cell)
        .collect();
    for point in points {
        runtime.notify(point, false);
    }
}

fn step(world: &mut World, begin: Option<f32>) -> Result<Signal, String> {
    world.resource_mut::<Request>().0 = Some(begin.map_or(Operation::Resume, Operation::Begin));
    world.run_schedule(CircuitStep);
    world
        .resource_mut::<Reply>()
        .0
        .take()
        .ok_or("Circuit step produced no result")?
}

pub(super) fn run_frame(world: &mut World, loose_enabled: bool) -> Result<(), String> {
    world
        .run_system_cached(devices::sample)
        .map_err(|error| format!("Circuit sampling failed: {error}"))?;
    let mut begin = Some(world.resource::<Frame>().dt);
    let mut fault = None;
    loop {
        match step(world, begin.take())? {
            Signal::Write(write) => {
                let cell = IVec3::from_array(write.cell);
                if matches!(write.value & 1023, 56..=58 | 166 | 194)
                    || sc_electric::trapdoor::is_trapdoor((write.value & 1023) as u16)
                {
                    if let Err(error) =
                        interactions::set_hinged(world, cell, write.value, loose_enabled)
                    {
                        fault.get_or_insert(error);
                    }
                } else {
                    terrain_changes::edit(world, cell, write.value, loose_enabled, &mut fault);
                }
            }
            Signal::Complete { save } => {
                for trigger in std::mem::take(&mut world.resource_mut::<Runtime>().state.triggers) {
                    if let Err(error) = devices::trigger(world, trigger) {
                        fault.get_or_insert(error);
                    }
                }
                world.resource_mut::<SaveRequest>().record(save);
                return fault.map_or(Ok(()), Err);
            }
        }
    }
}

pub(super) fn connected(terrain: &Terrain, cell: IVec3, value: u32) -> bool {
    let port = kernel::CellFace::new(cell.to_array(), kernel::mounted_face(value));
    !kernel::connection_paths(port, |p| TerrainView(terrain).read(p)).is_empty()
}

pub(super) fn publish_click(world: &mut World, seed: u32, cell: IVec3) -> Result<(), String> {
    let clock = world.resource::<timeflow::WorldTime>().calendar.game_time;
    let sound = effects::material_state(world, seed).fixed(
        "Audio/Click".into(),
        1.,
        0.,
        cell.as_vec3(),
        2.,
        clock,
    );
    effects::publish_material(world, sound, true)
}

pub(super) fn press_button(world: &mut World, cell: IVec3, value: u32) -> bool {
    let face = kernel::CellFace::new(cell.to_array(), ((value >> 14) & 7) as u8);
    world.resource_mut::<Runtime>().state.press(face)
}

pub(super) fn projectile_hit(
    world: &mut World,
    seed: u32,
    cell: IVec3,
    point: Vec3,
) -> Result<(), String> {
    let value = world.resource::<Terrain>().value(cell);
    if matches!(value & 1023, 144 | 199) {
        let cf = kernel::CellFace::new(cell.to_array(), kernel::mounted_face(value));
        let offset = point - cell.as_vec3() - Vec3::splat(0.5);
        let radius = offset
            .reject_from_normalized(NORMALS[cf.face as usize].as_vec3())
            .length();
        let level = if value & 1023 == 199 {
            15 - (radius * 16.).min(7.) as u8
        } else {
            8
        };
        world.resource_mut::<Runtime>().state.drive(cf, level, 10);
    }
    if value & 1023 == 142 && press_button(world, cell, value) {
        publish_click(world, seed, cell)?;
    }
    Ok(())
}

impl AuthorityWorld {
    pub fn circuit(&self) -> &Runtime {
        self.world.resource::<Runtime>()
    }
    pub fn circuit_mut(&mut self) -> Mut<'_, Runtime> {
        self.world.resource_mut::<Runtime>()
    }
    pub fn circuit_modified(&mut self, cell: kernel::Point) {
        mark_modified(&mut self.world, cell);
    }
    pub fn discard_circuits(&mut self, retained: &BTreeSet<[i32; 2]>) {
        discard_chunks(&mut self.world, retained);
    }
    pub fn circuit_step(&mut self, begin: Option<f32>) -> Result<Signal, String> {
        step(&mut self.world, begin)
    }

    pub fn run_circuit_frame(&mut self, rules: Rules, loose_enabled: bool) -> Result<(), String> {
        self.prepare_terrain_actions(rules);
        run_frame(&mut self.world, loose_enabled)
    }
}

#[cfg(test)]
#[path = "circuits_tests.rs"]
mod tests;
