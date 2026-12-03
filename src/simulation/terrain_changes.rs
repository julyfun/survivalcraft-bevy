//! Dense fluid queues and ordered terrain emissions share authoritative resources.
use super::*;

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
    pub debris: Vec<crate::block_debris::Request>,
    pub writes: Vec<[i32; 3]>,
    pub magma: Vec<[i32; 3]>,
}

pub fn configure(app: &mut App) {
    app.init_resource::<Status>()
        .init_resource::<Emissions>()
        .init_schedule(FluidStep)
        .init_schedule(EmissionStep)
        .add_systems(FluidStep, advance)
        .add_systems(EmissionStep, materialize)
        .add_systems(
            AuthorityStep,
            (advance, materialize).chain().in_set(Phase::Terrain),
        );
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
fn materialize(
    mut state: ResMut<items::SpreadState>,
    mut pool: ResMut<items::Pool>,
    frame: Res<Frame>,
    mut emissions: ResMut<Emissions>,
    mut registry: ResMut<items::Registry>,
    existing: Query<&items::DroppedItem>,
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
    for (order, drop) in (start..).zip(drops) {
        let state = pool
            .0
            .create(drop.value, drop.count, drop.position, None, None, frame.age);
        registry.0.insert(
            order,
            commands.spawn(items::DroppedItem { state, order }).id(),
        );
    }
}

impl AuthorityWorld {
    pub fn spread_state(&self) -> &crate::spread::Spread {
        &self.world.resource::<items::SpreadState>().0
    }
    pub fn spread_state_mut(&mut self) -> Mut<'_, crate::spread::Spread> {
        self.world
            .resource_mut::<items::SpreadState>()
            .map_unchanged(|state| &mut state.0)
    }
    pub fn fluid_samples(&self) -> &Fluids {
        &self.world.resource::<FluidState>().0
    }
    pub fn fluid_samples_mut(&mut self) -> Mut<'_, Fluids> {
        self.world
            .resource_mut::<FluidState>()
            .map_unchanged(|state| &mut state.0)
    }

    pub fn spread(
        &mut self,
        frame: Frame,
        terrain: &mut Terrain,
        catalog: &mut Catalog,
    ) -> Result<(), String> {
        validate(&frame)?;
        if !self.spread_state().has_work() {
            return Ok(());
        }
        self.world.insert_resource(frame);
        std::mem::swap(terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(catalog, &mut self.world.resource_mut::<Catalog>());
        self.world.run_schedule(FluidStep);
        std::mem::swap(terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(catalog, &mut self.world.resource_mut::<Catalog>());
        if let Some(error) = self.world.resource_mut::<Status>().error.take() {
            return Err(error);
        }
        Ok(())
    }
    pub fn terrain_emissions(&mut self, frame: Frame) -> Result<Emissions, String> {
        if !frame.age.is_finite() {
            return Err("Terrain emission time must be finite".into());
        }
        self.world.insert_resource(frame);
        self.world.run_schedule(EmissionStep);
        Ok(std::mem::take(&mut *self.world.resource_mut::<Emissions>()))
    }
}

#[cfg(test)]
#[path = "terrain_changes_tests.rs"]
mod tests;
