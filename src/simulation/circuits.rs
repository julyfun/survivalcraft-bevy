//! Persistent event-driven circuit graph and ordered, resumable electrical ticks.
//! Dense topology stays indexed; authoritative writes yield for synchronous terrain callbacks.
use super::*;
use crate::electricity::{self as kernel, ReadWorld};
use bevy::ecs::schedule::SingleThreadedExecutor;
use std::collections::VecDeque;

#[derive(Resource, Default)]
pub struct Runtime {
    pub state: kernel::State,
    chunks: BTreeSet<[i32; 2]>,
    pub indexed_cells: u64,
    pub evaluated: u64,
    pub detached: bool,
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
        let p = IVec3::from_array(cell);
        if !(0..256).contains(&p.y) || !self.0.chunks.contains_key(&crate::terrain::key(p)) {
            return 0;
        }
        self.0.value(p)
    }
    fn is_loaded(&self, cell: kernel::Point) -> bool {
        self.0
            .chunks
            .contains_key(&crate::terrain::key(IVec3::from_array(cell)))
    }
}
fn index(runtime: &mut Runtime, terrain: &Terrain) {
    let fresh: Vec<_> = terrain
        .chunks
        .keys()
        .filter(|key| !runtime.chunks.contains(&key.to_array()))
        .copied()
        .collect();
    for chunk in fresh {
        runtime.chunks.insert(chunk.to_array());
        for x in 0..16 {
            for z in 0..16 {
                for (y, &id) in terrain.column(chunk, x, z).iter().enumerate() {
                    runtime.indexed_cells += 1;
                    if kernel::supported(u32::from(id)) {
                        runtime
                            .state
                            .changed([chunk.x * 16 + x, y as i32, chunk.y * 16 + z]);
                    }
                }
            }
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
        if let Some(write) = runtime
            .state
            .next_write(&TerrainView(&terrain), &mut cursor.due)
        {
            return Ok(Signal::Write(write));
        }
        runtime.evaluated += runtime.state.simulated as u64;
        // Original native updates detached the graph until the entire frame ended.
        // Preserve that boundary, including the last-reset-wins notification order.
        for (cell, reset) in inbox.0.drain() {
            runtime.state.notify(cell, reset);
        }
        let save = runtime.state.persistent.take_dirty();
        runtime.detached = false;
        Ok(Signal::Complete { save })
    })());
}
impl AuthorityWorld {
    pub fn circuit(&self) -> &Runtime {
        self.world.resource::<Runtime>()
    }
    pub fn circuit_mut(&mut self) -> Mut<'_, Runtime> {
        self.world.resource_mut::<Runtime>()
    }
    pub fn circuit_modified(&mut self, cell: kernel::Point) {
        if self.world.resource::<Runtime>().detached {
            self.world.resource_mut::<Inbox>().0.notify(cell, true);
        } else {
            self.world.resource_mut::<Runtime>().state.modified(cell);
        }
    }
    pub fn discard_circuits(&mut self, retained: &BTreeSet<[i32; 2]>) {
        let mut runtime = self.world.resource_mut::<Runtime>();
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
            runtime.state.changed(point);
        }
    }
    pub fn circuit_step(
        &mut self,
        terrain: &mut Terrain,
        begin: Option<f32>,
    ) -> Result<Signal, String> {
        self.world.resource_mut::<Request>().0 =
            Some(begin.map_or(Operation::Resume, Operation::Begin));
        std::mem::swap(terrain, &mut self.world.resource_mut::<Terrain>());
        self.world.run_schedule(CircuitStep);
        std::mem::swap(terrain, &mut self.world.resource_mut::<Terrain>());
        self.world
            .resource_mut::<Reply>()
            .0
            .take()
            .ok_or("Circuit step produced no result")?
    }
}

#[cfg(test)]
#[path = "circuits_tests.rs"]
mod tests;
