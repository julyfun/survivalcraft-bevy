//! Whole-tick ordering and sleep substeps, independent of transport and rendering.
use super::*;
use bevy::ecs::{
    schedule::{ScheduleConfigs, SingleThreadedExecutor},
    system::ScheduleSystem,
};

#[derive(Resource, Clone, Copy)]
struct Policy {
    pub natural_spawning: bool,
    pub living_environment: bool,
    pub supernatural: bool,
    pub friendly_fire: bool,
}

#[derive(Resource, Default)]
struct TickState {
    error: Option<String>,
    active: bool,
    environment: Option<sc_world::calendar::View>,
    players: Vec<PlayerId>,
}

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct TickStep;

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct Substep;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum SubstepPhase {
    Environment,
    World,
    Characters,
    Changes,
}

/// Runs on each active simulation substep after world processing and before characters.
/// A paused tick has no substeps. Use Frame.dt for elapsed simulation time.
pub fn add_substep_systems<M>(app: &mut App, systems: impl IntoScheduleConfigs<ScheduleSystem, M>) {
    app.add_systems(
        Substep,
        systems
            .after(SubstepPhase::World)
            .before(SubstepPhase::Characters)
            .distributive_run_if(healthy),
    );
}

pub(crate) fn configure_effects(app: &mut App) {
    use crate::extensions::{Effects, apply_thermal, expire};

    add_substep_systems(app, apply_thermal.run_if(Effects::active));
    // Network time advances even without players, and only once across sleep substeps.
    app.add_systems(
        TickStep,
        expire.after(riding::project).run_if(Effects::active),
    );
}

pub fn configure(app: &mut App) {
    use SubstepPhase as Phase;

    app.init_resource::<TickState>()
        // Full ticks publish after actions and deaths. Standalone actor steps publish here.
        .add_systems(
            actors::ActorsStep,
            riding::project.after(super::Phase::Contacts).run_if(not(active)),
        )
        .init_schedule(TickStep)
        .edit_schedule(TickStep, |schedule| {
            schedule.set_executor(SingleThreadedExecutor::new());
        })
        .add_systems(
            TickStep,
            (
                stage(process_block_updates),
                stage(timeflow::advance_network_tick.pipe(cancel_weapon_aims)),
                stage(vital_notices),
                stage(synchronize_lightning),
                stage(finalize_deaths),
                villagers::retire.into_configs(),
                villagers::activate.into_configs(),
                stage(timeflow::activity.pipe(record_activity)),
                stage(run_substeps).run_if(active),
                spoilage::scan.run_if(spoilage::scan_due).into_configs(),
                stage(finish_lightning).run_if(active),
                riding::project.into_configs(),
                stage(discard_chunks),
                stage(terrain_lighting::update_logical_lighting),
            )
                .chain()
                .distributive_run_if(healthy),
        )
        .init_schedule(Substep)
        .edit_schedule(Substep, |schedule| {
            schedule.set_executor(SingleThreadedExecutor::new());
        })
        .configure_sets(
            Substep,
            (
                Phase::Environment,
                Phase::World,
                Phase::Characters,
                Phase::Changes,
            )
                .chain(),
        )
        .add_systems(
            Substep,
            (
                stage(begin_environment),
                stage(timeflow::prepare_environment.pipe(store_environment)),
                stage(sample_lightning),
                stage(environment_season.pipe(timeflow::finish_environment)),
                stage(take_environment.pipe(terrain_changes::publish_environment)),
            )
                .chain()
                .distributive_run_if(healthy)
                .in_set(Phase::Environment),
        )
        .add_systems(
            Substep,
            (
                spoilage::poll_pumpkins.run_if(spoilage::poll_due).into_configs(),
                stage(inventories::processing::update_furnaces),
                stage(update_explosions),
                stage(update_fire),
                stage(update_campfires),
                stage(ignition::update_body_fire),
                stage(update_sickness),
                stage(update_health),
                stage(terrain_changes::run_fluid_step),
                stage(publish_fluid_writes),
                stage(update_meters),
                stage(update_moving_blocks),
                stage(update_electricity),
                stage(update_pistons),
                stage(update_conditions),
            )
                .chain()
                .distributive_run_if(healthy)
                .in_set(Phase::World),
        )
        .add_systems(
            Substep,
            (
                stage(reactions::dispatch_food),
                stage(update_pickups),
                stage(update_villagers),
                villagers::drive.into_configs(),
                stage(prepare_players),
                stage(reactions::dispatch_food),
                stage(update_population),
                stage(update_actors),
                stage(run_player_actions),
            )
                .chain()
                .distributive_run_if(healthy)
                .in_set(Phase::Characters),
        )
        .add_systems(
            Substep,
            (
                stage(admit_explosions),
                stage(apply_explosion_changes),
                stage(apply_fire_changes),
                stage(apply_campfire_changes),
                stage(apply_meter_changes),
                stage(reactions::dispatch_food),
                stage(process_block_updates),
            )
                .chain()
                .distributive_run_if(healthy)
                .in_set(Phase::Changes),
        );
}

// Each stage publishes its error before the following stage evaluates its run condition.
// World mutations completed before an error remain authoritative.
fn stage<M>(system: impl IntoSystem<(), Result<(), String>, M>) -> ScheduleConfigs<ScheduleSystem> {
    system.pipe(record_error).into_configs()
}

fn record_error(In(result): In<Result<(), String>>, mut state: ResMut<TickState>) {
    if let Err(error) = result {
        state.error.get_or_insert(error);
    }
}

fn healthy(state: Res<TickState>) -> bool {
    state.error.is_none()
}

fn active(state: Res<TickState>) -> bool {
    state.active
}

fn process_block_updates(world: &mut World) -> Result<(), String> {
    let enabled = world.resource::<Policy>().living_environment;
    let mut fault = None;
    support::process_block_updates(world, enabled, &mut fault);
    fault.map_or(Ok(()), Err)
}

fn clock(world: &mut World, operation: timeflow::Operation) -> Result<timeflow::Events, String> {
    let mut events = timeflow::run_time_step(world, operation);
    match events.error.take() {
        Some(error) => Err(error),
        None => Ok(events),
    }
}

fn cancel_weapon_aims(
    In(players): In<Result<Vec<PlayerId>, String>>,
    world: &mut World,
) -> Result<(), String> {
    for player in players? {
        weapons::cancel_resident(world, player)?;
    }
    Ok(())
}

fn vital_notices(world: &mut World) -> Result<(), String> {
    physiology::update(world, physiology::Pass::VitalNotices).map(|_| ())
}

fn synchronize_lightning(world: &mut World) -> Result<(), String> {
    storms::update_storm(world, storms::Operation::Synchronize)
}

fn finalize_deaths(world: &mut World) -> Result<(), String> {
    life::update(world, life::Pass::Finalize)
}

fn record_activity(
    In(active): In<Result<bool, String>>,
    mut state: ResMut<TickState>,
) -> Result<(), String> {
    state.active = active?;
    Ok(())
}

fn run_substeps(world: &mut World) -> Result<(), String> {
    let mut completed = 0;
    // Readmission sees wakeups and changes in the sleep policy made by the last substep.
    while clock(world, timeflow::Operation::Next { completed })?.simulate {
        world.run_schedule(Substep);
        if let Some(error) = world.resource_mut::<TickState>().error.take() {
            return Err(error);
        }
        completed = completed
            .checked_add(1)
            .ok_or("Tick substep counter exhausted")?;
    }
    Ok(())
}

fn finish_lightning(world: &mut World) -> Result<(), String> {
    storms::update_storm(world, storms::Operation::Finish)
}

fn discard_chunks(world: &mut World) -> Result<(), String> {
    let enabled = world.resource::<Policy>().living_environment;
    terrain_changes::discard_distant_chunks(world, enabled)
}

fn begin_environment(world: &mut World) -> Result<(), String> {
    let result = reactions::dispatch_food(world);
    world.resource_mut::<motion::Events>().contacts.clear();
    result
}

fn store_environment(
    In(environment): In<Result<sc_world::calendar::View, String>>,
    mut state: ResMut<TickState>,
) -> Result<(), String> {
    state.environment = Some(environment?);
    Ok(())
}

fn sample_lightning(world: &mut World) -> Result<(), String> {
    storms::update_storm(world, storms::Operation::Sample)
}

fn environment_season(state: Res<TickState>) -> Result<u8, String> {
    state
        .environment
        .as_ref()
        .map(|view| view.season)
        .ok_or_else(|| "Tick environment is missing".into())
}

fn take_environment(mut state: ResMut<TickState>) -> Result<sc_world::calendar::View, String> {
    state
        .environment
        .take()
        .ok_or_else(|| "Tick environment is missing".into())
}

fn update_explosions(world: &mut World) -> Result<(), String> {
    let policy = *world.resource::<Policy>();
    blast_step::run(world, policy.living_environment, policy.friendly_fire)
}

fn update_fire(world: &mut World) -> Result<(), String> {
    let enabled = world.resource::<Policy>().living_environment;
    fires::run_action(world, enabled, fires::Operation::Update).map(|_| ())
}

fn update_campfires(world: &mut World) -> Result<(), String> {
    let enabled = world.resource::<Policy>().living_environment;
    campfires::run_action(world, enabled, campfires::Operation::Update).map(|_| ())
}

fn update_sickness(world: &mut World) -> Result<(), String> {
    physiology::update(world, physiology::Pass::Sickness).map(|_| ())
}

fn update_health(world: &mut World) -> Result<(), String> {
    life::update(world, life::Pass::Update)
}

fn publish_fluid_writes(world: &mut World) -> Result<(), String> {
    let enabled = world.resource::<Policy>().living_environment;
    terrain_changes::publish_shapes(world, enabled)
}

fn update_meters(world: &mut World) -> Result<(), String> {
    let enabled = world.resource::<Policy>().living_environment;
    gauges::run_action(world, enabled, gauges::Operation::Update)
}

fn update_moving_blocks(world: &mut World) -> Result<(), String> {
    let enabled = world.resource::<Policy>().living_environment;
    moving::run_action(world, enabled)
}

fn update_electricity(world: &mut World) -> Result<(), String> {
    let enabled = world.resource::<Policy>().living_environment;
    circuits::run_frame(world, enabled)
}

fn update_pistons(world: &mut World) -> Result<(), String> {
    let enabled = world.resource::<Policy>().living_environment;
    moving::run_pistons(world, enabled)
}

fn update_conditions(world: &mut World) -> Result<(), String> {
    physiology::update(world, physiology::Pass::Conditions).map(|_| ())
}

fn update_pickups(world: &mut World) -> Result<(), String> {
    let enabled = world.resource::<Policy>().living_environment;
    items::run_action(world, enabled)
}

fn prepare_players(
    identities: Res<entities::Identities>,
    bodies: Query<Has<entities::BodyPending>, (With<PhysicalBody>, With<Simulated>)>,
    mut commands: Commands,
    mut state: ResMut<TickState>,
) -> Result<(), String> {
    for (&id, &entity) in &identities.players {
        let Ok(pending) = bodies.get(entity) else { continue };
        if pending {
            commands.entity(entity).remove::<entities::BodyPending>();
        }
        state.players.push(id);
    }
    Ok(())
}

fn update_villagers(world: &mut World) -> Result<(), String> {
    let policy = *world.resource::<Policy>();
    villagers::update(world, policy.natural_spawning && policy.living_environment)
}

fn update_population(world: &mut World) -> Result<(), String> {
    let policy = *world.resource::<Policy>();
    population::update_resident_population(
        world,
        policy.natural_spawning,
        policy.living_environment,
    )?;
    population::update_shapeshifters(world, policy.supernatural)
}

fn update_actors(world: &mut World) -> Result<(), String> {
    let friendly_fire = world.resource::<Policy>().friendly_fire;
    actors::update_resident_actors(world, friendly_fire)
}

fn run_player_actions(world: &mut World) -> Result<(), String> {
    let policy = *world.resource::<Policy>();
    let mut players = std::mem::take(&mut world.resource_mut::<TickState>().players);
    let result = players.drain(..).try_for_each(|player| {
        player_actions::run_action(
            world,
            player,
            policy.living_environment,
            policy.friendly_fire,
        )
    });
    world.resource_mut::<TickState>().players = players;
    result
}

fn admit_explosions(world: &mut World) -> Result<(), String> {
    let survival = world.resource::<Rules>().survival;
    exploding::admit_deferred_blasts(world, Some(survival)).map(|_| ())
}

fn apply_explosion_changes(world: &mut World) -> Result<(), String> {
    let enabled = world.resource::<Policy>().living_environment;
    exploding::apply_terrain_changes(world, enabled)
}

fn apply_fire_changes(world: &mut World) -> Result<(), String> {
    let enabled = world.resource::<Policy>().living_environment;
    fires::run_action(world, enabled, fires::Operation::Modified).map(|_| ())
}

fn apply_campfire_changes(world: &mut World) -> Result<(), String> {
    let enabled = world.resource::<Policy>().living_environment;
    campfires::run_action(world, enabled, campfires::Operation::Modified).map(|_| ())
}

fn apply_meter_changes(world: &mut World) -> Result<(), String> {
    let enabled = world.resource::<Policy>().living_environment;
    gauges::run_action(world, enabled, gauges::Operation::Modified)
}

impl AuthorityWorld {
    pub fn active_rules(&self) -> Rules {
        Rules {
            seed: self.seed(),
            survival: self.survival(),
            mode: self.play_mode() as u8,
            mechanics: self.survival_mechanics(),
        }
    }

    pub fn play_mode(&self) -> sc_world::world_rules::Mode {
        self.world_rules().map_or_else(
            || sc_world::world_rules::Mode::legacy(self.survival()),
            |rules| rules.mode,
        )
    }

    pub fn survival_mechanics(&self) -> bool {
        self.world_rules()
            .is_none_or(|rules| rules.survival_mechanics)
    }

    pub fn living_environment(&self) -> bool {
        self.world_settings()
            .is_none_or(|settings| settings.environment == 0)
    }

    pub fn supernatural(&self) -> bool {
        self.world_rules().is_none_or(|rules| rules.supernatural)
    }

    pub fn friendly_fire(&self) -> bool {
        self.world_rules().is_none_or(|rules| rules.friendly_fire)
    }

    pub fn run_authority_tick(&mut self) -> Result<(), String> {
        let policy = Policy {
            natural_spawning: self.natural_spawning(),
            living_environment: self.living_environment(),
            supernatural: self.supernatural(),
            friendly_fire: self.friendly_fire(),
        };
        self.world.insert_resource(self.phase_frame());
        self.world.insert_resource(self.active_rules());
        self.world.insert_resource(policy);
        self.world.run_schedule(TickStep);
        let mut state = self.world.resource_mut::<TickState>();
        state.active = false;
        state.environment = None;
        state.players.clear();
        state.error.take().map_or(Ok(()), Err)
    }
}

#[cfg(test)]
#[path = "tick_tests.rs"]
mod tests;
