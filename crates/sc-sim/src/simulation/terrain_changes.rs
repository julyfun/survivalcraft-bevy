//! Dense fluid queues and ordered terrain emissions share authoritative resources.
use super::*;
use std::collections::{HashMap, HashSet};

#[derive(Resource, Default)]
struct ChunkRevisions(HashMap<IVec2, u64>);
#[derive(Resource, Default)]
struct SurfaceChanges(HashSet<IVec2>);
#[derive(Resource, Default)]
struct ChunkEditHistory(HashMap<IVec2, std::collections::VecDeque<(u64, u64, u32, u32)>>);
const MAX_CHUNK_EDIT_HISTORY: usize = 64;
const MAX_CHUNK_DELTA_EDITS: usize = 32;
#[derive(Default, Resource)]
struct TerrainViews(HashMap<sc_world::protocol::PlayerId, i32>);

pub(super) fn chunk_revision(world: &World, key: IVec2) -> u64 {
    world
        .resource::<ChunkRevisions>()
        .0
        .get(&key)
        .copied()
        .unwrap_or(0)
}

#[derive(Resource, Default)]
pub(super) struct Revision(pub u64);

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct FluidStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct EmissionStep;
#[derive(Resource, Default)]
pub struct Status {
    pub error: Option<String>,
}
#[derive(Resource, Default)]
pub struct Emissions {
    pub error: Option<String>,
    pub debris: Vec<sc_world::block_debris::Request>,
    pub writes: Vec<[i32; 3]>,
    pub magma: Vec<[i32; 3]>,
}

pub fn configure(app: &mut App) {
    app.init_resource::<ChunkRevisions>()
        .init_resource::<SurfaceChanges>()
        .init_resource::<ChunkEditHistory>()
        .init_resource::<TerrainViews>()
        .init_resource::<Revision>()
        .init_resource::<Status>()
        .init_resource::<Emissions>()
        .init_schedule(FluidStep)
        .init_schedule(EmissionStep)
        .add_systems(FluidStep, advance)
        .add_systems(EmissionStep, materialize);
    #[cfg(test)]
    app.add_systems(
        AuthorityStep,
        (advance, materialize).chain().in_set(FixturePhase::Terrain),
    );
}
pub(super) fn run_fluid_step(world: &mut World) -> Result<(), String> {
    validate(world.resource::<Frame>())?;
    if world.resource::<items::SpreadState>().0.has_work() {
        world.run_schedule(FluidStep);
        if let Some(error) = world.resource_mut::<Status>().error.take() {
            return Err(error);
        }
    }
    Ok(())
}

pub(super) fn chunks_synced(terrain: &Terrain, known: &BTreeSet<[i32; 2]>) -> bool {
    known.len() == terrain.chunks.len()
        && known
            .iter()
            .all(|&key| terrain.chunks.contains_key(&IVec2::from_array(key)))
}

pub(super) fn accelerated_valid_clock(world: &World) -> bool {
    let frame = world.resource::<Frame>();
    world.resource::<timeflow::WorldTime>().policy.updates > 1
        && frame.age.is_finite()
        && frame.dt.is_finite()
        && frame.dt >= 0.
}

fn validate(frame: &Frame) -> Result<(), String> {
    if !frame.age.is_finite() || !frame.dt.is_finite() || frame.dt < 0. {
        return Err("Fluid clock must be finite and delta nonnegative".into());
    }
    Ok(())
}
fn advance(
    mut state: ResMut<items::SpreadState>,
    mut terrain: ResMut<Terrain>,
    catalog: Res<Catalog>,
    frame: Res<Frame>,
    mut status: ResMut<Status>,
) {
    status.error = None;
    if let Err(error) = validate(&frame) {
        status.error = Some(error);
        return;
    }
    if state.0.has_work() {
        state.0.update(&mut terrain, &catalog, frame.age, frame.dt);
    }
}
#[expect(clippy::too_many_arguments, reason = "resolve device data before terrain notifications")]
fn materialize(
    mut state: ResMut<items::SpreadState>,
    mut pool: ResMut<items::Pool>,
    frame: Res<Frame>,
    mut emissions: ResMut<Emissions>,
    mut registry: ResMut<items::Registry>,
    existing: Query<&items::DroppedItem>,
    mut circuit: ResMut<circuits::Runtime>,
    mut commands: Commands,
) {
    *emissions = Emissions::default();
    if !frame.age.is_finite() {
        emissions.error = Some("Terrain emission time must be finite".into());
        return;
    }
    emissions.debris = std::mem::take(&mut state.0.debris);
    emissions.writes = state.0.take_writes();
    emissions.magma = state.0.take_added_magma();
    let drops = std::mem::take(&mut state.0.drops);
    if drops.is_empty() {
        return;
    }
    let start = existing
        .iter()
        .map(|item| item.order)
        .max()
        .map_or(pool.0.items.len(), |i| i + 1);
    for (order, mut drop) in (start..).zip(drops) {
        if sc_world::electric_parameter::program_size(drop.value).is_some() {
            let cell = Vec3::from_array(drop.position).floor().as_ivec3().to_array();
            if let Some(data) = circuit.state.programs.get(&cell).cloned() {
                match circuit.store_program(data) {
                    Ok(index) => drop.value = (drop.value & 1023) | (index << 14),
                    Err(error) => emissions.error = Some(error),
                }
            }
        }
        let state = pool
            .0
            .create(drop.value, drop.count, drop.position, None, None, frame.age);
        registry.0.insert(
            order,
            commands.spawn(items::DroppedItem { state, order }).id(),
        );
    }
}

pub(super) fn destroy_cell(
    In((cell, value, tool_level)): In<(IVec3, u32, u32)>,
    mut terrain: ResMut<Terrain>,
    catalog: Res<Catalog>,
    mut spread: ResMut<items::SpreadState>,
) {
    spread
        .0
        .destroy_with_tool(&mut terrain, &catalog, cell, value, tool_level);
}

pub(super) fn publish_environment(
    In(environment): In<Result<sc_world::calendar::View, String>>,
    time: Res<timeflow::WorldTime>,
    connected: Res<ConnectedPlayers>,
    identities: Res<entities::Identities>,
    players: Query<&entities::PlayerProjection>,
    mut terrain: ResMut<Terrain>,
) -> Result<(), String> {
    let environment = environment?;
    terrain.weather = time.weather_view();
    terrain.set_environment(environment);
    for id in &connected.0 {
        let entity = identities
            .players
            .get(id)
            .ok_or("Connected player is missing")?;
        let player = players
            .get(*entity)
            .map_err(|_| "Connected player position is missing")?;
        let center = sc_world::terrain::key(Vec3::from_array(player.0.position).floor().as_ivec3());
        for dx in -1..=1 {
            for dz in -1..=1 {
                terrain.ensure(center + IVec2::new(dx, dz));
            }
        }
    }
    Ok(())
}

fn drain_emissions(world: &mut World) -> Result<Emissions, String> {
    if !world.resource::<Frame>().age.is_finite() {
        return Err("Terrain emission time must be finite".into());
    }
    moving::process_removals(world)?;
    world.run_schedule(EmissionStep);
    let mut emissions = std::mem::take(&mut *world.resource_mut::<Emissions>());
    if let Some(error) = emissions.error.take() {
        return Err(error);
    }
    Ok(emissions)
}

pub(super) fn flush(
    world: &mut World,
    loose_enabled: bool,
    fault: &mut Option<String>,
) -> Vec<IVec3> {
    if !world.resource::<items::SpreadState>().0.has_emissions() {
        return Vec::new();
    }
    let emissions = match drain_emissions(world) {
        Ok(emissions) => emissions,
        Err(error) => {
            fault.get_or_insert(error);
            return Vec::new();
        }
    };
    let mut cells = Vec::with_capacity(emissions.writes.len());
    let seed = world.resource::<Rules>().seed;
    for debris in emissions.debris {
        let position = Vec3::from_array(debris.position);
        let request = effects::Debris {
            value: debris.value,
            position,
            strength: debris.strength,
            distance_origin: position.floor(),
            radius: 16.,
        };
        match world.run_system_cached_with(effects::debris, (request, seed)) {
            Ok(emitted) => world.resource_mut::<SaveRequest>().record(emitted),
            Err(error) => {
                fault.get_or_insert_with(|| format!("Debris publication failed: {error}"));
            }
        }
    }
    world
        .resource_mut::<support::Pending>()
        .magma(emissions.magma);
    for point in emissions.writes {
        let cell = IVec3::from_array(point);
        world.resource_mut::<support::Pending>().changed(point);
        moving::notify_loose_terrain(world, cell, loose_enabled);
        let value = world.resource::<Terrain>().value(cell);
        circuits::notify_terrain_changed(world, point, value);
        if fault.is_none()
            && let Err(error) = fires::notify_terrain_changed(world, cell)
        {
            *fault = Some(error);
        }
        campfires::notify_terrain_changed(world, cell, value);
        if fault.is_none()
            && let Err(error) = gauges::notify_terrain_changed(world, cell)
        {
            *fault = Some(error);
        }
        exploding::notify_terrain_changed(world, point);
        let props = sc_world::explosions::properties(value);
        if !props.keg && !props.detonator {
            munitions::remove_fuse(world, point);
        }
        let Some(revision) = world.resource::<Revision>().0.checked_add(1) else {
            fault.get_or_insert_with(|| "World revision space exhausted".into());
            break;
        };
        let value = world.resource::<Terrain>().value(cell);
        match inventories::lifecycle::reconcile_terrain_container(world, point, value, revision) {
            Ok(save) => world.resource_mut::<SaveRequest>().record(save),
            Err(error) => {
                fault.get_or_insert(error);
                break;
            }
        }
        world.resource_mut::<Revision>().0 = revision;
        let chunk_key = sc_world::terrain::key(cell);
        world.resource_mut::<SurfaceChanges>().0.insert(chunk_key);
        let prev_revision = world
            .resource_mut::<ChunkRevisions>()
            .0
            .insert(chunk_key, revision)
            .unwrap_or(0);
        let local_idx = sc_world::sections::cell_index(cell.x, cell.y, cell.z);
        let mut edit_history = world.resource_mut::<ChunkEditHistory>();
        let history = edit_history.0.entry(chunk_key).or_default();
        if history.len() == MAX_CHUNK_EDIT_HISTORY {
            history.pop_front();
        }
        history.push_back((prev_revision, revision, local_idx, value));
        cells.push(cell);
    }
    cells
}

pub(super) fn change_terrain(world: &mut World, cell: IVec3, value: u32) {
    world.resource_scope(|world, mut state: Mut<items::SpreadState>| {
        state
            .0
            .change(&mut world.resource_mut::<Terrain>(), cell, value);
    });
}

pub(super) fn drop_values(
    world: &mut World,
    value: u32,
    next: u32,
    tool: u32,
) -> Vec<sc_world::inventory::Slot> {
    world.resource_scope(|world, mut state: Mut<items::SpreadState>| {
        state.0.drop_values(
            world.resource::<Terrain>(),
            world.resource::<Catalog>(),
            value,
            next,
            tool,
        )
    })
}

pub(super) fn stage_edit(world: &mut World, cell: IVec3, value: u32) -> bool {
    if !sc_core::is_valid_y(cell.y) || world.resource::<Terrain>().value(cell) == value {
        return false;
    }
    world
        .resource_mut::<Terrain>()
        .ensure(sc_world::terrain::key(cell));
    change_terrain(world, cell, value);
    true
}

pub(super) fn publish_edit(
    world: &mut World,
    cell: IVec3,
    loose_enabled: bool,
    fault: &mut Option<String>,
) {
    flush(world, loose_enabled, fault);
    support::update_shapes(world, cell, loose_enabled, fault);
    support::process_block_updates(world, loose_enabled, fault);
}

pub(super) fn edit(
    world: &mut World,
    cell: IVec3,
    value: u32,
    loose_enabled: bool,
    fault: &mut Option<String>,
) {
    if stage_edit(world, cell, value) {
        publish_edit(world, cell, loose_enabled, fault);
    }
}

pub(super) fn publish_shapes(world: &mut World, loose_enabled: bool) -> Result<(), String> {
    let mut fault = None;
    flush_shapes(world, loose_enabled, &mut fault);
    fault.map_or(Ok(()), Err)
}

pub(super) fn flush_shapes(world: &mut World, loose_enabled: bool, fault: &mut Option<String>) {
    for cell in flush(world, loose_enabled, fault) {
        support::update_shapes(world, cell, loose_enabled, fault);
    }
}

/// Shared chunk-membership diff for block-discovery subsystems without allocating
/// a full copy of every loaded chunk key each tick. Callers commit processed keys
/// into `seen` so partial/fallible scans can safely retry.
pub(super) fn diff_loaded_chunks(
    terrain: &Terrain,
    seen: &mut BTreeSet<[i32; 2]>,
    track_removed: bool,
    sort_added: bool,
) -> (Vec<[i32; 2]>, Vec<[i32; 2]>) {
    let mut removed = Vec::new();
    if track_removed {
        seen.retain(|&key| {
            if terrain.chunks.contains_key(&IVec2::from_array(key)) {
                true
            } else {
                removed.push(key);
                false
            }
        });
    }
    let mut added = Vec::new();
    if seen.len() < terrain.chunks.len() || !track_removed {
        for &key in terrain.chunks.keys() {
            let arr = key.to_array();
            if !seen.contains(&arr) {
                added.push(arr);
            }
        }
        if sort_added && !added.is_empty() {
            added.sort_unstable();
        }
    }
    (added, removed)
}

pub(super) fn discard_distant_chunks(world: &mut World, loose_enabled: bool) -> Result<(), String> {
    if !world.resource::<Frame>().tick.is_multiple_of(300) {
        return Ok(());
    }
    let radii = &world.resource::<TerrainViews>().0;
    let centers: Vec<_> = world
        .resource::<ConnectedPlayers>()
        .0
        .iter()
        .filter_map(|&id| players::read(world, id))
        .map(|player| {
            let center =
                sc_world::terrain::key(Vec3::from_array(player.view.position).floor().as_ivec3());
            let radius = radii
                .get(&player.view.id)
                .copied()
                .unwrap_or(sc_world::protocol::VIEW_RADIUS);
            (center, radius.max(sc_world::protocol::VIEW_RADIUS) + 1)
        })
        .collect();
    let retained: BTreeSet<_> = world
        .resource::<Terrain>()
        .chunks
        .keys()
        .filter(|key| {
            centers.iter().any(|(center, radius)| {
                sc_world::terrain::in_radial_stream_range(*center, **key, *radius)
            })
        })
        .map(IVec2::to_array)
        .collect();
    moving::stop_unloading(world, &retained, loose_enabled)?;
    let mut result = campfires::run_action(
        world,
        loose_enabled,
        campfires::Operation::Discard {
            retained: retained.clone(),
        },
    )
    .map(|_| ());
    if result.is_ok() {
        result = gauges::run_action(
            world,
            loose_enabled,
            gauges::Operation::Discard(retained.clone()),
        );
    }
    circuits::discard_chunks(world, &retained);
    let keep = |key: &IVec2| retained.contains(&key.to_array());
    let mut terrain = world.resource_mut::<Terrain>();
    terrain.chunks.retain(|key, _| keep(key));
    terrain.dirty.retain(keep);
    terrain.light_dirty.retain(|k, _| keep(k));
    world
        .resource_mut::<ChunkRevisions>()
        .0
        .retain(|key, _| keep(key));
    world
        .resource_mut::<ChunkEditHistory>()
        .0
        .retain(|key, _| keep(key));
    if let Some(mut chunks) = world.get_resource_mut::<inventories::processing::Chunks>() {
        chunks.0.retain(|key| retained.contains(key));
    }
    result?;
    super::villagers::activate(world);
    fires::run_action(world, loose_enabled, fires::Operation::Sync).map(|_| ())
}

impl AuthorityWorld {
    pub fn drain_surface_changes(&mut self) -> impl Iterator<Item = IVec2> + '_ {
        self.world
            .resource_mut::<SurfaceChanges>()
            .into_inner()
            .0
            .drain()
    }
    pub fn set_terrain_views(
        &mut self,
        viewers: impl Iterator<Item = (sc_world::protocol::PlayerId, i32)>,
    ) {
        let radii = &mut self.world.resource_mut::<TerrainViews>().into_inner().0;
        radii.clear();
        radii.extend(viewers);
    }

    pub fn terrain_drop_values(
        &mut self,
        value: u32,
        next: u32,
        tool: u32,
    ) -> Vec<sc_world::inventory::Slot> {
        drop_values(&mut self.world, value, next, tool)
    }

    pub(super) fn prepare_terrain_actions(&mut self, rules: Rules) {
        self.world.insert_resource(self.phase_frame());
        self.world.insert_resource(rules);
    }

    pub fn flush_terrain_changes(
        &mut self,
        rules: Rules,
        loose_enabled: bool,
        fault: &mut Option<String>,
    ) -> Vec<IVec3> {
        if !self.spread_state().has_emissions() {
            return Vec::new();
        }
        self.prepare_terrain_actions(rules);
        flush(&mut self.world, loose_enabled, fault)
    }

    pub fn stage_terrain_edit(&mut self, cell: IVec3, value: u32) -> bool {
        stage_edit(&mut self.world, cell, value)
    }
    pub fn publish_direct_edit(
        &mut self,
        rules: Rules,
        cell: IVec3,
        loose_enabled: bool,
        fault: &mut Option<String>,
    ) {
        self.prepare_terrain_actions(rules);
        publish_edit(&mut self.world, cell, loose_enabled, fault);
    }
    pub fn revision(&self) -> u64 {
        self.world.resource::<Revision>().0
    }

    pub fn set_revision(&mut self, revision: u64) {
        self.world.resource_mut::<Revision>().0 = revision;
    }

    pub fn chunk_revisions(&self) -> &HashMap<IVec2, u64> {
        &self.world.resource::<ChunkRevisions>().0
    }
    pub fn chunk_revisions_mut(&mut self) -> &mut HashMap<IVec2, u64> {
        &mut self.world.resource_mut::<ChunkRevisions>().into_inner().0
    }
    pub fn reindex_chunk_revisions(&mut self) {
        let revision = self.revision();
        let revisions = self
            .terrain()
            .chunks
            .keys()
            .map(|&key| (key, revision))
            .collect();
        *self.chunk_revisions_mut() = revisions;
        self.world.resource_mut::<ChunkEditHistory>().0.clear();
    }

    pub fn chunk_delta(
        &self,
        key: IVec2,
        base_revision: u64,
        target_revision: u64,
    ) -> Option<Vec<(u32, u32)>> {
        if base_revision >= target_revision {
            return None;
        }
        let history = self.world.resource::<ChunkEditHistory>().0.get(&key)?;
        let start = history
            .iter()
            .position(|(prev, _, _, _)| *prev == base_revision)?;
        let mut expected = base_revision;
        let mut edits: Vec<(u32, u32)> = Vec::new();
        for &(prev, next, idx, value) in history.iter().skip(start) {
            if prev != expected {
                return None;
            }
            expected = next;
            if let Some(existing) = edits.iter_mut().find(|(i, _)| *i == idx) {
                existing.1 = value;
            } else {
                edits.push((idx, value));
                if edits.len() > MAX_CHUNK_DELTA_EDITS {
                    return None;
                }
            }
            if next == target_revision {
                return Some(edits);
            }
        }
        None
    }
    pub fn destroy_terrain(
        &mut self,
        cell: IVec3,
        value: u32,
        tool_level: u32,
    ) -> Result<(), String> {
        self.world
            .run_system_cached_with(destroy_cell, (cell, value, tool_level))
            .map_err(|e| format!("Terrain destruction system failed: {e}"))
    }
    pub fn change_terrain(&mut self, cell: IVec3, value: u32) {
        change_terrain(&mut self.world, cell, value);
    }
    pub fn spread_state(&self) -> &sc_world::spread::Spread {
        &self.world.resource::<items::SpreadState>().0
    }
    pub fn spread_state_mut(&mut self) -> Mut<'_, sc_world::spread::Spread> {
        self.world
            .resource_mut::<items::SpreadState>()
            .map_unchanged(|state| &mut state.0)
    }
    pub fn fluid_samples(&self) -> &Fluids {
        &self.world.resource::<FluidState>().0
    }
    fn sample_fluid_flow(&mut self, cell: IVec3, age: f64) -> Option<Vec2> {
        self.world
            .resource_scope(|world, mut samples: Mut<FluidState>| {
                samples.0.flow(world.resource::<Terrain>(), cell, age)
            })
    }
    pub fn fluid_samples_mut(&mut self) -> Mut<'_, Fluids> {
        self.world
            .resource_mut::<FluidState>()
            .map_unchanged(|state| &mut state.0)
    }

    pub fn spread(&mut self, frame: Frame) -> Result<(), String> {
        validate(&frame)?;
        if !self.spread_state().has_work() {
            return Ok(());
        }
        self.world.insert_resource(frame);
        run_fluid_step(&mut self.world)
    }
    pub fn terrain_emissions(&mut self, frame: Frame) -> Result<Emissions, String> {
        if !frame.age.is_finite() {
            return Err("Terrain emission time must be finite".into());
        }
        self.world.insert_resource(frame);
        drain_emissions(&mut self.world)
    }
}

#[cfg(test)]
#[path = "terrain_changes_tests.rs"]
mod tests;
