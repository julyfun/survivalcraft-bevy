//! Explosive lifetimes are authoritative ECS components, independent of rendering.
//! Expiration is collected before any terrain callback, preserving source batch order.
use super::weapons::ProjectileBody;
use super::*;
use crate::blast::Fuse;
use sc_world::projectiles::Projectile;
use sc_core::noise::Random;
use bevy::ecs::schedule::SingleThreadedExecutor;

#[derive(Component)]
struct FuseBody(Fuse);
#[derive(Resource, Default)]
struct Fuses {
    order: Vec<Entity>,
    cells: BTreeMap<[i32; 3], Vec<Entity>>,
}
#[derive(Resource, Default)]
struct Bombs {
    order: Vec<Entity>,
}
#[derive(Resource)]
struct FuseRandom(Random);
impl Default for FuseRandom {
    fn default() -> Self {
        Self(Random::new(0))
    }
}
#[derive(Clone, Copy)]
pub struct Clock {
    pub elapsed: f64,
    pub time: f64,
    pub dt: f32,
}
impl Clock {
    fn validate(self) -> Result<(), String> {
        if !self.elapsed.is_finite()
            || !self.time.is_finite()
            || !self.dt.is_finite()
            || self.dt < 0.
        {
            return Err("Invalid munition clock".into());
        }
        Ok(())
    }
}
enum Operation {
    Ignite { cell: [i32; 3], value: u32 },
    Tick(f32),
    Bombs(Option<Clock>),
}
#[derive(Resource, Default)]
struct Request(Option<Operation>);
#[derive(Resource, Default)]
struct Reply(Option<Result<Events, String>>);
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BombExpiry {
    pub position: [f32; 3],
    pub value: u32,
}
#[derive(Default)]
struct Events {
    ignited: bool,
    fuses: Vec<[i32; 3]>,
    bombs: Vec<BombExpiry>,
}
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct MunitionStep;
pub fn configure(app: &mut App) {
    app.init_resource::<super::weapons::Launcher>()
        .init_resource::<Fuses>()
        .init_resource::<Bombs>()
        .init_resource::<FuseRandom>()
        .init_resource::<Request>()
        .init_resource::<Reply>()
        .init_schedule(MunitionStep)
        .add_systems(MunitionStep, advance)
        .edit_schedule(MunitionStep, |schedule| {
            schedule.set_executor(SingleThreadedExecutor::new());
        });
}
fn insert_fuse(world: &mut World, fuse: Fuse) {
    let cell = fuse.cell;
    let entity = world.spawn(FuseBody(fuse)).id();
    let mut registry = world.resource_mut::<Fuses>();
    registry.order.push(entity);
    registry.cells.entry(cell).or_default().push(entity);
}
fn execute(world: &mut World, operation: Operation) -> Result<Events, String> {
    let mut events = Events::default();
    match operation {
        Operation::Ignite { cell, value } => {
            let props = sc_world::explosions::properties(value);
            let remaining = if props.keg {
                6. + world.resource_mut::<FuseRandom>().0.unit()
            } else if props.detonator {
                0.8 + 0.4 * world.resource_mut::<FuseRandom>().0.unit()
            } else {
                return Ok(events);
            };
            // Repeated matches consume the original random draw, but never reset a fuse.
            if !world.resource::<Fuses>().cells.contains_key(&cell) {
                insert_fuse(world, Fuse { cell, remaining });
            }
            events.ignited = true;
        }
        Operation::Tick(dt) => {
            if !dt.is_finite() || dt < 0. {
                return Err("Invalid fuse delta".into());
            }
            let order = world.resource::<Fuses>().order.clone();
            if order.iter().any(|&e| world.get::<FuseBody>(e).is_none()) {
                return Err("Fuse entity is missing".into());
            }
            for entity in order {
                let mut fuse = world
                    .get_mut::<FuseBody>(entity)
                    .ok_or("Fuse component is missing")?;
                fuse.0.remaining -= dt;
                if fuse.0.remaining <= 0. {
                    events.fuses.push(fuse.0.cell);
                }
            }
        }
        Operation::Bombs(clock) => {
            if let Some(clock) = clock {
                clock.validate()?;
            }
            let order = world.resource::<Bombs>().order.clone();
            let periodic = clock.is_some_and(|c| sc_world::spread::periodic(c.time, c.dt, 0.1));
            for entity in order {
                let projectile = world
                    .get::<ProjectileBody>(entity)
                    .ok_or("Bomb projectile component is missing")?;
                let (id, value) = (projectile.state.id, projectile.state.value);
                if sc_world::fireworks::is_timed(value)
                    && world
                        .resource_mut::<super::weapons::Launcher>()
                        .bombs
                        .insert(id)
                {
                    let mut projectile = world
                        .get_mut::<ProjectileBody>(entity)
                        .ok_or("Bomb projectile component is missing")?;
                    sc_world::fireworks::register_timed(&mut projectile.state);
                }
                if let Some(clock) = clock {
                    let mut projectile = world
                        .get_mut::<ProjectileBody>(entity)
                        .ok_or("Bomb projectile component is missing")?;
                    let expired = (periodic
                        && sc_world::bomb::expired(&projectile.state, clock.elapsed))
                        || sc_world::fireworks::expired(&projectile.state, clock.elapsed);
                    if expired {
                        projectile.state.removed = true;
                        events.bombs.push(BombExpiry {
                            position: projectile.state.position,
                            value: projectile.state.value,
                        });
                    }
                }
            }
        }
    }
    Ok(events)
}
fn advance(world: &mut World) {
    let Some(operation) = world.resource_mut::<Request>().0.take() else {
        return;
    };
    let result = execute(world, operation);
    world.resource_mut::<Reply>().0 = Some(result);
}
fn run_step(world: &mut World, operation: Operation) -> Result<Events, String> {
    world.resource_mut::<Request>().0 = Some(operation);
    world.run_schedule(MunitionStep);
    world
        .resource_mut::<Reply>()
        .0
        .take()
        .ok_or("Munition step produced no result")?
}

pub(super) fn ignite_fuse(world: &mut World, cell: [i32; 3], value: u32) -> Result<bool, String> {
    run_step(world, Operation::Ignite { cell, value }).map(|events| events.ignited)
}

pub(super) fn remove_fuse(world: &mut World, cell: [i32; 3]) {
    if let Some(removed) = world.resource_mut::<Fuses>().cells.remove(&cell) {
        for &entity in &removed {
            world.despawn(entity);
        }
        world
            .resource_mut::<Fuses>()
            .order
            .retain(|e| !removed.contains(e));
    }
}

pub(super) fn has_fuses(world: &World) -> bool {
    !world.resource::<Fuses>().order.is_empty()
}

pub(super) fn fuse_random_mut(world: &mut World) -> &mut Random {
    &mut world.resource_mut::<FuseRandom>().into_inner().0
}

pub(super) fn tick_fuses(world: &mut World, dt: f32) -> Result<Vec<[i32; 3]>, String> {
    run_step(world, Operation::Tick(dt)).map(|events| events.fuses)
}

pub(super) fn poll_projectile_bombs(
    world: &mut World,
    clock: Option<Clock>,
) -> Result<Vec<BombExpiry>, String> {
    if let Some(clock) = clock {
        clock.validate()?;
    }
    world.resource_mut::<Bombs>().order = world.resource::<flight::Registry>().order.clone();
    let result = run_step(world, Operation::Bombs(clock));
    world.resource_mut::<Bombs>().order.clear();
    result.map(|events| events.bombs)
}

impl AuthorityWorld {
    fn munition_step(&mut self, operation: Operation) -> Result<Events, String> {
        run_step(&mut self.world, operation)
    }
    pub fn has_fuses(&self) -> bool {
        has_fuses(&self.world)
    }
    /// Save/UI projection only. Simulation mutates the resident components directly.
    pub fn fuses(&self) -> Vec<Fuse> {
        self.world
            .resource::<Fuses>()
            .order
            .iter()
            .filter_map(|&e| self.world.get::<FuseBody>(e).map(|f| f.0.clone()))
            .collect()
    }
    pub fn remove_fuse(&mut self, cell: [i32; 3]) {
        remove_fuse(&mut self.world, cell);
    }
    pub fn clear_fuses(&mut self) {
        let registry = std::mem::take(&mut *self.world.resource_mut::<Fuses>());
        for entity in registry.order {
            self.world.despawn(entity);
        }
    }
    pub fn restore_fuses(&mut self, fuses: Vec<Fuse>) -> Result<(), String> {
        if fuses
            .iter()
            .any(|f| !f.remaining.is_finite() || !sc_core::is_valid_y(f.cell[1]))
        {
            return Err("Invalid saved explosive fuse".into());
        }
        self.clear_fuses();
        for fuse in fuses {
            insert_fuse(&mut self.world, fuse);
        }
        Ok(())
    }
    pub fn fuse_random(&self) -> &Random {
        &self.world.resource::<FuseRandom>().0
    }
    pub fn fuse_random_mut(&mut self) -> &mut Random {
        fuse_random_mut(&mut self.world)
    }
    pub fn ignite_fuse(&mut self, cell: [i32; 3], value: u32) -> Result<bool, String> {
        ignite_fuse(&mut self.world, cell, value)
    }
    pub fn tick_fuses(&mut self, dt: f32) -> Result<Vec<[i32; 3]>, String> {
        tick_fuses(&mut self.world, dt)
    }
    pub fn poll_projectile_bombs(
        &mut self,
        clock: Option<Clock>,
    ) -> Result<Vec<BombExpiry>, String> {
        poll_projectile_bombs(&mut self.world, clock)
    }
    /// Save import/reference adapter. Live simulation uses resident entities.
    /// Uses the same ProjectileBody component as weapons; the adapter moves bodies
    /// while the remaining legacy explosion/collision phases are being migrated.
    pub fn munition_bombs(
        &mut self,
        items: &mut Vec<Projectile>,
        registered: &mut BTreeSet<u64>,
        clock: Option<Clock>,
    ) -> Result<Vec<BombExpiry>, String> {
        if let Some(clock) = clock {
            clock.validate()?;
        }
        if !items.iter().any(|p| sc_world::fireworks::is_timed(p.value)) {
            return Ok(Vec::new());
        }
        let mut order = Vec::with_capacity(items.len());
        for (order_index, state) in std::mem::take(items).into_iter().enumerate() {
            order.push(
                self.world
                    .spawn(ProjectileBody {
                        state,
                        order: order_index,
                    })
                    .id(),
            );
        }
        self.world.resource_mut::<Bombs>().order = order.clone();
        std::mem::swap(
            registered,
            &mut self.world.resource_mut::<super::weapons::Launcher>().bombs,
        );
        let result = self.munition_step(Operation::Bombs(clock));
        std::mem::swap(
            registered,
            &mut self.world.resource_mut::<super::weapons::Launcher>().bombs,
        );
        self.world.resource_mut::<Bombs>().order.clear();
        for entity in order {
            let body = self
                .world
                .entity_mut(entity)
                .take::<ProjectileBody>()
                .ok_or("Bomb projectile component is missing")?;
            items.push(body.state);
            self.world.despawn(entity);
        }
        result.map(|e| e.bombs)
    }
}
/// Standalone save decoding also uses the shared registration systems. This runs
/// only at import; live simulation reuses its existing AuthorityWorld schedule.
pub fn register_loaded_bombs(
    items: &mut Vec<Projectile>,
    registered: &mut BTreeSet<u64>,
) -> Result<(), String> {
    if !items.iter().any(|p| sc_world::bomb::supported(p.value)) {
        return Ok(());
    }
    let mut app = App::new();
    configure(&mut app);
    let mut authority = AuthorityWorld {
        world: std::mem::take(app.world_mut()),
    };
    authority
        .munition_bombs(items, registered, None)
        .map(|_| ())
}

#[cfg(test)]
#[path = "munitions_tests.rs"]
mod tests;
