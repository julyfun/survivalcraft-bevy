//! Event-driven terrain support jobs and the canonical changed-cell reaction queue.
//! Each write publishes its notifications before the next support check.
use super::*;
use sc_electric::electricity;
use bevy::ecs::schedule::SingleThreadedExecutor;
use std::collections::VecDeque;

const NEIGHBORS: [IVec3; 6] = [
    IVec3::Z,
    IVec3::X,
    IVec3::NEG_Z,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
];
const HEAT_NEIGHBORS: [IVec3; 7] = [
    IVec3::ZERO,
    IVec3::NEG_X,
    IVec3::X,
    IVec3::NEG_Y,
    IVec3::Y,
    IVec3::NEG_Z,
    IVec3::Z,
];
#[derive(Resource, Default)]
pub struct Pending {
    cells: VecDeque<[i32; 3]>,
    known: BTreeSet<[i32; 3]>,
    magma: VecDeque<[i32; 3]>,
    running: bool,
    heat: Option<(IVec3, usize)>,
}
impl Pending {
    pub fn changed(&mut self, cell: [i32; 3]) {
        if self.known.insert(cell) {
            self.cells.push_back(cell);
        }
    }
    pub fn magma(&mut self, cells: impl IntoIterator<Item = [i32; 3]>) {
        self.magma.extend(cells);
    }
    pub fn begin(&mut self) -> bool {
        if self.running || self.is_empty() {
            return false;
        }
        self.running = true;
        true
    }
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty() && self.magma.is_empty() && self.heat.is_none()
    }
}
#[derive(Component)]
struct Job {
    pending: VecDeque<(IVec3, bool)>,
    waiting: Option<After>,
}
#[derive(Clone, Copy)]
enum After {
    Stair(IVec3),
    Emissions,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handle(Entity);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Flush,
    Complete,
}
#[derive(Resource, Default)]
struct Request(Option<(Handle, Option<Vec<IVec3>>)>);
#[derive(Resource, Default)]
struct Reply(Option<Result<Signal, String>>);
#[derive(Debug, PartialEq)]
pub enum Reaction {
    Support(IVec3),
    Magma(Vec<IVec3>),
    Complete,
}
#[derive(Resource, Default)]
struct ReactionReply(Option<Result<Reaction, String>>);
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct SupportStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ReactionStep;
pub fn configure(app: &mut App) {
    app.init_resource::<Pending>()
        .init_resource::<Request>()
        .init_resource::<Reply>()
        .init_resource::<ReactionReply>()
        .init_schedule(SupportStep)
        .init_schedule(ReactionStep)
        .add_systems(SupportStep, advance)
        .add_systems(ReactionStep, reaction)
        // These synchronous, single-system schedules have no parallel work.
        .edit_schedule(SupportStep, |schedule| {
            schedule.set_executor(SingleThreadedExecutor::new());
        })
        .edit_schedule(ReactionStep, |schedule| {
            schedule.set_executor(SingleThreadedExecutor::new());
        });
}
fn extend(queue: &mut VecDeque<(IVec3, bool)>, cell: IVec3) {
    queue.extend(NEIGHBORS.map(|d| (cell + d, true)));
}
fn advance(
    mut request: ResMut<Request>,
    mut reply: ResMut<Reply>,
    mut terrain: ResMut<Terrain>,
    catalog: Res<Catalog>,
    mut spread: ResMut<items::SpreadState>,
    mut jobs: Query<&mut Job>,
    mut commands: Commands,
) {
    let Some((handle, completed)) = request.0.take() else {
        return;
    };
    reply.0 = Some((|| {
        let mut job = jobs
            .get_mut(handle.0)
            .map_err(|_| "Terrain support job is missing")?;
        match (job.waiting.take(), completed) {
            (None, None) => {}
            (Some(After::Stair(cell)), Some(_)) => extend(&mut job.pending, cell),
            (Some(After::Emissions), Some(cells)) => {
                for cell in cells {
                    extend(&mut job.pending, cell);
                }
            }
            (waiting, _) => {
                job.waiting = waiting;
                return Err("Terrain notifications must complete before support resumes".into());
            }
        }
        while let Some((cell, neighbor_changed)) = job.pending.pop_front() {
            let value = terrain.value(cell);
            if let Some(direction) = sc_world::shapes::stair_direction(value) {
                let next = sc_world::shapes::corner(
                    value,
                    terrain.value(cell + direction),
                    terrain.value(cell - direction),
                );
                if next != value {
                    terrain.ensure(sc_world::terrain::key(cell));
                    spread.0.change(&mut terrain, cell, next);
                    job.waiting = Some(After::Stair(cell));
                    return Ok(Signal::Flush);
                }
            } else if sc_world::shapes::is_fence(value) {
                let connects = |offset| {
                    let n = terrain.value(cell + offset);
                    let id = (n & 1023) as u16;
                    sc_world::shapes::is_fence(n)
                        || matches!(id, 166 | 194)
                        || (terrain.collidable[id as usize]
                            && !sc_world::lighting::block(n).transparent)
                };
                let next = sc_world::shapes::fence_connections(
                    value,
                    [
                        connects(IVec3::X),
                        connects(IVec3::NEG_X),
                        connects(IVec3::Z),
                        connects(IVec3::NEG_Z),
                    ],
                );
                if next != value {
                    terrain.ensure(sc_world::terrain::key(cell));
                    spread.0.change(&mut terrain, cell, next);
                    job.waiting = Some(After::Stair(cell));
                    return Ok(Signal::Flush);
                }
            } else if neighbor_changed
                && let Some(next) = electric_replacement(&terrain, cell, value)
            {
                spread.0.destroy(&mut terrain, &catalog, cell, next);
                job.waiting = Some(After::Emissions);
                return Ok(Signal::Flush);
            } else if neighbor_changed && let Some(face) = sc_core::torch::support_face(value) {
                let support = terrain.value(cell - NEIGHBORS[face]);
                if !terrain.collidable[(support & 1023) as usize] {
                    spread.0.destroy(&mut terrain, &catalog, cell, 0);
                    job.waiting = Some(After::Emissions);
                    return Ok(Signal::Flush);
                }
            } else if let Some(no_drop) = sc_world::block_updates::unsupported(&terrain, cell, value) {
                if no_drop {
                    spread.0.destroy_no_drop(&mut terrain, cell);
                } else {
                    spread.0.destroy(&mut terrain, &catalog, cell, 0);
                }
                job.waiting = Some(After::Emissions);
                return Ok(Signal::Flush);
            } else if neighbor_changed && sc_world::locomotion_state::is_ladder(value) {
                let face = (value >> 14 & 3) as usize;
                let support = terrain.value(cell - NEIGHBORS[face]);
                if sc_world::ladders::face_transparent(support, face).unwrap_or(true) {
                    spread.0.destroy(&mut terrain, &catalog, cell, 0);
                    job.waiting = Some(After::Emissions);
                    return Ok(Signal::Flush);
                }
            }
        }
        commands.entity(handle.0).despawn();
        Ok(Signal::Complete)
    })());
}
fn reaction(mut pending: ResMut<Pending>, terrain: Res<Terrain>, mut reply: ResMut<ReactionReply>) {
    reply.0 = Some((|| {
        if !pending.running {
            return Err("Block reactions were not started".into());
        }
        if let Some((cell, mut next)) = pending.heat.take() {
            while next < HEAT_NEIGHBORS.len() {
                let neighbor = cell + HEAT_NEIGHBORS[next];
                next += 1;
                if terrain.get(neighbor) == 92 {
                    pending.heat = Some((cell, next));
                    return Ok(Reaction::Magma(vec![cell]));
                }
            }
        }
        while let Some(cell) = pending.magma.pop_front() {
            let cell = IVec3::from_array(cell);
            if terrain.get(cell) != 92 {
                continue;
            }
            let mut cells = Vec::with_capacity(27);
            for x in -1..=1 {
                for y in -1..=1 {
                    for z in -1..=1 {
                        cells.push(cell + IVec3::new(x, y, z));
                    }
                }
            }
            return Ok(Reaction::Magma(cells));
        }
        let Some(cell) = pending.cells.pop_front() else {
            pending.running = false;
            return Ok(Reaction::Complete);
        };
        pending.known.remove(&cell);
        let cell = IVec3::from_array(cell);
        pending.heat = Some((cell, 0));
        Ok(Reaction::Support(cell))
    })());
}

pub fn supported_by(value: u32, support: u32, face: usize, valid_cell: bool) -> bool {
    let p = sc_world::thermal::properties(support);
    if matches!(value & 1023, 133 | 138) {
        // Wire domains and batteries use the block-wide IsTransparent field.
        p.collidable && !p.transparent
    } else {
        // Mounted elements query a face and allow the top of fences.
        !valid_cell
            || (p.collidable && !sc_world::ladders::face_transparent(support, face).unwrap_or(true))
            || (face == 4 && sc_world::electric_shapes::fence(support))
    }
}
fn electric_replacement(terrain: &Terrain, cell: IVec3, value: u32) -> Option<u32> {
    const NORMALS: [IVec3; 6] = [
        IVec3::Z,
        IVec3::X,
        IVec3::NEG_Z,
        IVec3::NEG_X,
        IVec3::Y,
        IVec3::NEG_Y,
    ];
    let valid = |face: usize| {
        let p = cell - NORMALS[face];
        let support = terrain.value(p);
        supported_by(value, support, face, (0..256).contains(&p.y))
    };
    let next = match value & 1023 {
        133 => {
            let old = value >> 14 & 63;
            let mut mask = old;
            for face in 0..6 {
                if mask & (1 << face) != 0 && !valid(face) {
                    mask &= !(1 << face)
                }
            }
            if old == mask {
                return None;
            }
            if mask == 0 {
                0
            } else {
                electricity::set_data(value, ((value >> 14) & !63) | mask)
            }
        }
        id if matches!(id, 138 | 139 | 141 | 142)
            || sc_electric::logic_gates::supported(value)
            || sc_electric::delay_gates::supported(value)
            || sc_electric::stateful_electric::supported(value)
            || sc_electric::signal_converter::supported(value) =>
        {
            let face = electricity::mounted_face(value) as usize;
            if face > 5 || valid(face) {
                return None;
            }
            0
        }
        _ => return None,
    };
    Some(next)
}

fn begin_support(world: &mut World, cell: IVec3) -> Handle {
    Handle(
        world
            .spawn(Job {
                pending: std::iter::once((cell, false))
                    .chain(NEIGHBORS.map(|d| (cell + d, true)))
                    .collect(),
                waiting: None,
            })
            .id(),
    )
}

fn cancel_support(world: &mut World, handle: Handle) {
    if world.get::<Job>(handle.0).is_some() {
        world.despawn(handle.0);
    }
}

fn support_step(
    world: &mut World,
    handle: Handle,
    completed: Option<Vec<IVec3>>,
) -> Result<Signal, String> {
    world.resource_mut::<Request>().0 = Some((handle, completed));
    world.run_schedule(SupportStep);
    world
        .resource_mut::<Reply>()
        .0
        .take()
        .ok_or("Support step produced no result")?
}

fn next_block_reaction(world: &mut World) -> Result<Reaction, String> {
    world.run_schedule(ReactionStep);
    world
        .resource_mut::<ReactionReply>()
        .0
        .take()
        .ok_or("Block reaction produced no result")?
}

pub(super) fn update_shapes(
    world: &mut World,
    cell: IVec3,
    loose_enabled: bool,
    fault: &mut Option<String>,
) {
    let handle = begin_support(world, cell);
    let mut completed = None;
    loop {
        match support_step(world, handle, completed.take()) {
            Ok(Signal::Flush) => {
                completed = Some(terrain_changes::flush(world, loose_enabled, fault))
            }
            Ok(Signal::Complete) => return,
            Err(error) => {
                cancel_support(world, handle);
                *fault = Some(error);
                return;
            }
        }
    }
}

fn magma_effect(world: &mut World, cell: IVec3, loose_enabled: bool, fault: &mut Option<String>) {
    if !(0..256).contains(&cell.y)
        || !world
            .resource::<Terrain>()
            .chunks
            .contains_key(&sc_world::terrain::key(cell))
    {
        return;
    }
    if fault.is_none()
        && let Err(error) = fires::run_action(
            world,
            loose_enabled,
            fires::Operation::Ignite { cell, expand: 1. },
        )
    {
        *fault = Some(error);
    }
    match world.resource::<Terrain>().get(cell) {
        61 | 62 => {
            if let Err(error) =
                world.run_system_cached_with(terrain_changes::destroy_cell, (cell, 0, 0))
            {
                *fault = Some(format!("Terrain destruction system failed: {error}"));
                return;
            }
        }
        8 => terrain_changes::change_terrain(world, cell, 2),
        _ => return,
    }
    terrain_changes::flush(world, loose_enabled, fault);
    let batch = (world.resource::<timeflow::WorldTime>().elapsed / 5.).floor() as u64;
    if let Err(error) = effects::publish_blast(
        world,
        sc_world::blast::Effect::BurntDebris {
            cell: cell.to_array(),
            batch,
        },
    ) {
        fault.get_or_insert(error);
    }
}

pub(super) fn process_block_updates(
    world: &mut World,
    loose_enabled: bool,
    fault: &mut Option<String>,
) {
    if !world.resource_mut::<Pending>().begin() {
        return;
    }
    loop {
        match next_block_reaction(world) {
            Ok(Reaction::Support(cell)) => update_shapes(world, cell, loose_enabled, fault),
            Ok(Reaction::Magma(cells)) => {
                for cell in cells {
                    magma_effect(world, cell, loose_enabled, fault);
                }
            }
            Ok(Reaction::Complete) => return,
            Err(error) => {
                let mut pending = world.resource_mut::<Pending>();
                pending.running = false;
                pending.heat = None;
                *fault = Some(error);
                return;
            }
        }
    }
}

impl AuthorityWorld {
    pub fn update_terrain_shapes(
        &mut self,
        rules: Rules,
        cell: IVec3,
        loose_enabled: bool,
        fault: &mut Option<String>,
    ) {
        self.prepare_terrain_actions(rules);
        update_shapes(&mut self.world, cell, loose_enabled, fault);
    }
    pub fn process_block_updates(
        &mut self,
        rules: Rules,
        loose_enabled: bool,
        fault: &mut Option<String>,
    ) {
        self.prepare_terrain_actions(rules);
        process_block_updates(&mut self.world, loose_enabled, fault);
    }
}

impl AuthorityWorld {
    pub fn begin_support(&mut self, cell: IVec3) -> Handle {
        begin_support(&mut self.world, cell)
    }
    pub fn support(
        &mut self,
        handle: Handle,
        completed: Option<Vec<IVec3>>,
    ) -> Result<Signal, String> {
        support_step(&mut self.world, handle, completed)
    }
    pub fn changed_block(&mut self, cell: [i32; 3]) {
        self.world.resource_mut::<Pending>().changed(cell);
    }
    pub fn added_magma(&mut self, cells: impl IntoIterator<Item = [i32; 3]>) {
        self.world.resource_mut::<Pending>().magma(cells);
    }
    pub fn begin_block_updates(&mut self) -> bool {
        self.world.resource_mut::<Pending>().begin()
    }
    pub fn block_updates(&self) -> &Pending {
        self.world.resource::<Pending>()
    }
    pub fn next_block_reaction(&mut self) -> Result<Reaction, String> {
        next_block_reaction(&mut self.world)
    }
}

#[cfg(test)]
#[path = "support_tests.rs"]
mod tests;
