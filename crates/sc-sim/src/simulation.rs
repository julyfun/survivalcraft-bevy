//! Shared, headless authority schedules. Rendering and transport are consumers,
//! not dependencies of the simulation. Dense terrain remains a resource.
pub mod actors;
pub mod blast_runtime;
mod blast_step;
mod boat;
pub mod brains;
pub mod campfires;
pub mod circuits;
pub mod contacts;
pub mod controls;
pub mod disease;
pub mod effects;
pub mod entities;
pub mod exploding;
pub mod fires;
pub mod flight;
pub mod footfalls;
pub mod gauges;
pub mod ignition;
pub mod interactions;
pub mod inventories;
pub mod items;
pub mod life;
pub mod melee;
pub mod mining;
pub mod mod_brains;
pub mod models;
pub mod motion;
pub mod moving;
pub mod munitions;
pub mod physiology;
pub mod placement;
pub mod player_actions;
pub mod players;
pub mod population;
pub mod ranged;
pub mod reactions;
pub mod residents;
pub mod rest;
pub mod riding;
pub mod spatial;
mod spawn;
mod spoilage;
pub mod stores;
pub mod storms;
pub mod strikes;
pub mod support;
pub mod temperature;
pub mod terrain_changes;
mod terrain_lighting;
pub mod tick;
pub mod timeflow;
pub mod villagers;
pub mod weapons;

use bevy::{ecs::schedule::ScheduleLabel, prelude::*};
use villagers::Villager;
use entities::{CharacterValues, Conditions, Controller, Identity, Life, Metabolism, PhysicalBody};
use sc_world::{
    body_space::BodySpace,
    catalog::Catalog,
    fluids::Fluids,
    locomotion::{BodyId, Control, Outcome},
    protocol::{DT, Input, PlayerId},
    terrain::Terrain,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct AuthorityStep;

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    Brains,
    Drive,
    Spatial,
    Integrate,
    Readback,
    Contacts,
    Footsteps,
    Models,
}

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
enum FixturePhase {
    Input,
    Inventory,
    Processing,
    Fire,
    Campfires,
    Ignition,
    Sickness,
    Life,
    Terrain,
    Moving,
    Gauges,
    Metabolism,
    Fatigue,
    Vitals,
    Sleep,
    Clothing,
    Items,
    Reactions,
    Population,
    Prepare,
    Brains,
    Drive,
    Spatial,
    Integrate,
    Act,
    Project,
    Contacts,
    Footsteps,
    Models,
    Ranged,
    /// Player actions follow model updates; AI uses StrikeStep earlier in its phase.
    Combat,
    Finish,
}

/// Supplied by the world clock: several simulation steps can share a network
/// tick during sleep. Running this schedule does not advance wall-clock time.
#[derive(Resource, Clone, Copy)]
pub struct Frame {
    pub tick: u64,
    pub age: f64,
    pub game_time: f64,
    pub dt: f32,
}
impl Default for Frame {
    fn default() -> Self {
        Self {
            tick: 0,
            age: 0.,
            game_time: 0.,
            dt: DT,
        }
    }
}

#[derive(Resource)]
pub struct Rules {
    pub seed: u32,
    pub survival: bool,
    pub mode: u8,
    pub mechanics: bool,
}
impl Default for Rules {
    fn default() -> Self {
        Self {
            seed: 0,
            survival: true,
            mode: 2,
            mechanics: true,
        }
    }
}

/// Offline residents remain saved, but do not take part in simulation queries.
#[derive(Component)]
pub struct Simulated;

#[derive(Resource, Default)]
struct ConnectedPlayers(BTreeSet<PlayerId>);

#[derive(Resource, Default)]
struct SaveRequest(bool);
impl SaveRequest {
    fn record(&mut self, changed: bool) {
        self.0 |= changed;
    }
}

#[derive(Resource, Default)]
struct AdventureRestart(bool);

pub(crate) fn seed_text(settings: Option<&sc_world::world_browser::Settings>, seed: u32) -> String {
    settings.map_or_else(|| seed.to_string(), |settings| settings.seed.clone())
}

#[derive(Resource)]
struct WorldConfiguration {
    settings: Option<sc_world::world_browser::Settings>,
    rules: Option<sc_world::world_rules::Rules>,
    natural_spawning: bool,
    survival: bool,
}
impl Default for WorldConfiguration {
    fn default() -> Self {
        Self {
            settings: None,
            rules: None,
            natural_spawning: false,
            survival: true,
        }
    }
}

#[derive(Component, Default)]
pub struct MotorControl(pub Control);

#[derive(Component, Default)]
pub struct IntegrationResult {
    pub outcome: Outcome,
    pub initial: [f32; 3],
}

#[derive(Resource, Default)]
pub struct FluidState(pub Fluids);

#[derive(Resource, Default)]
pub struct SpatialIndex(pub BodySpace);

#[derive(Resource, Default)]
pub struct NavigationBodies(pub Vec<sc_world::navigation::BodyInfo>);

#[derive(Resource, Default)]
pub struct BodyEvents {
    pub footfalls: Vec<(BodyId, sc_world::locomotion_state::Footfall)>,
}

// Only the installers are process-wide. Each world owns its plugin and mod state.
static AUTHORITY_PLUGINS: std::sync::OnceLock<fn(&mut App)> = std::sync::OnceLock::new();
pub type AuthorityModLoader = fn(
    &[sc_world::mods::LoadedMod],
    &sc_world::creatures::CreatureDefs,
    &mut mod_brains::BrainRegistry,
) -> Result<(), String>;
static AUTHORITY_MOD_LOADER: std::sync::OnceLock<AuthorityModLoader> = std::sync::OnceLock::new();

pub fn register_authority_plugins(
    options: &'static [sc_world::extensions::WorldOption],
    install: fn(&mut App),
) {
    sc_world::extensions::register(options);
    AUTHORITY_PLUGINS.get_or_init(|| install);
}

pub fn register_authority_mod_loader(loader: AuthorityModLoader) {
    AUTHORITY_MOD_LOADER.get_or_init(|| loader);
}

pub struct AuthorityPlugin;
impl Plugin for AuthorityPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Frame>()
            .init_resource::<Rules>()
            .init_resource::<spawn::WorldSpawn>()
            .init_resource::<WorldConfiguration>()
            .init_resource::<FluidState>()
            .init_resource::<SpatialIndex>()
            .init_resource::<BodyEvents>()
            .init_resource::<NavigationBodies>()
            .init_resource::<entities::Identities>()
            .init_resource::<residents::Registry>()
            .init_resource::<ConnectedPlayers>()
            .init_resource::<villagers::Population>()
            .init_resource::<SaveRequest>()
            .init_resource::<AdventureRestart>();
        {
            configure_fixture_schedule(app);
        }
        controls::configure(app);
        life::configure(app);
        physiology::configure(app);
        effects::configure(app);
        blast_runtime::configure(app);
        items::configure(app);
        models::configure(app);
        actors::configure(app);
        footfalls::configure(app);
        motion::configure(app);
        contacts::configure(app);
        strikes::configure(app);
        melee::configure(app);
        mining::configure(app);
        placement::configure(app);
        inventories::configure(app);
        terrain_changes::configure(app);
        support::configure(app);
        circuits::configure(app);
        munitions::configure(app);
        flight::configure(app);
        exploding::configure(app);
        campfires::configure(app);
        fires::configure(app);
        ignition::configure(app);
        moving::configure(app);
        gauges::configure(app);
        timeflow::configure(app);
        tick::configure(app);
        storms::configure(app);
        population::configure(app);
        reactions::configure(app);
        brains::configure(app);
        weapons::configure(app);
        player_actions::configure(app);
    }
}

fn configure_fixture_schedule(app: &mut App) {
    app.init_schedule(AuthorityStep)
        .configure_sets(
            AuthorityStep,
            (
                FixturePhase::Input,
                FixturePhase::Inventory,
                FixturePhase::Sickness,
                FixturePhase::Life,
                FixturePhase::Metabolism,
                FixturePhase::Fatigue,
                FixturePhase::Vitals,
                FixturePhase::Sleep,
                FixturePhase::Clothing,
                FixturePhase::Items,
                FixturePhase::Prepare,
                FixturePhase::Drive,
                FixturePhase::Spatial,
                FixturePhase::Integrate,
                FixturePhase::Act,
                FixturePhase::Project,
                FixturePhase::Contacts,
                FixturePhase::Models,
                FixturePhase::Combat,
                FixturePhase::Finish,
            )
                .chain(),
        )
        .configure_sets(
            AuthorityStep,
            FixturePhase::Footsteps
                .after(FixturePhase::Contacts)
                .before(FixturePhase::Models),
        )
        .configure_sets(
            AuthorityStep,
            FixturePhase::Ranged
                .after(FixturePhase::Models)
                .before(FixturePhase::Combat),
        )
        .configure_sets(
            AuthorityStep,
            FixturePhase::Population
                .after(FixturePhase::Items)
                .before(FixturePhase::Prepare),
        )
        .configure_sets(
            AuthorityStep,
            FixturePhase::Reactions
                .after(FixturePhase::Items)
                .before(FixturePhase::Population),
        )
        .configure_sets(
            AuthorityStep,
            FixturePhase::Brains
                .after(FixturePhase::Prepare)
                .before(FixturePhase::Drive),
        )
        .configure_sets(
            AuthorityStep,
            FixturePhase::Processing
                .after(FixturePhase::Inventory)
                .before(FixturePhase::Sickness),
        )
        .configure_sets(
            AuthorityStep,
            FixturePhase::Terrain
                .after(FixturePhase::Life)
                .before(FixturePhase::Metabolism),
        )
        .configure_sets(
            AuthorityStep,
            FixturePhase::Gauges
                .after(FixturePhase::Terrain)
                .before(FixturePhase::Moving),
        )
        .configure_sets(
            AuthorityStep,
            FixturePhase::Moving
                .after(FixturePhase::Terrain)
                .before(FixturePhase::Metabolism),
        )
        .configure_sets(
            AuthorityStep,
            FixturePhase::Campfires
                .after(FixturePhase::Processing)
                .before(FixturePhase::Sickness),
        )
        .configure_sets(
            AuthorityStep,
            FixturePhase::Fire
                .after(FixturePhase::Processing)
                .before(FixturePhase::Campfires),
        )
        .configure_sets(
            AuthorityStep,
            FixturePhase::Ignition
                .after(FixturePhase::Campfires)
                .before(FixturePhase::Sickness),
        )
        .add_systems(AuthorityStep, clear_body_events.in_set(FixturePhase::Input))
        .add_systems(
            AuthorityStep,
            (prepare_body_profiles, register_bodies)
                .chain()
                .in_set(FixturePhase::Prepare),
        )
        .add_systems(
            AuthorityStep,
            (
                drive_players,
                collect_navigation_bodies,
                drive_creatures,
                boat::drive,
                motion::capture_footfalls,
            )
                .chain()
                .in_set(FixturePhase::Drive),
        )
        .add_systems(AuthorityStep, register_bodies.in_set(FixturePhase::Spatial))
        .add_systems(
            AuthorityStep,
            integrate_bodies.in_set(FixturePhase::Integrate),
        )
        .add_systems(
            AuthorityStep,
            (record_body_contacts, motion::collect_outcomes)
                .chain()
                .in_set(FixturePhase::Act),
        )
        .add_systems(
            AuthorityStep,
            (project_players, project_creatures).in_set(FixturePhase::Project),
        )
        .add_systems(
            AuthorityStep,
            (riding::project, consume_edges).in_set(FixturePhase::Finish),
        );
}

/// The transport and the ECS input adapter use the same admission rules.
pub fn validate_input(input: &Input, survival: bool) -> Result<(), String> {
    if input.axes.iter().any(|v| !v.is_finite() || v.abs() > 1.)
        || !input.yaw.is_finite()
        || !input.pitch.is_finite()
        || input.selected >= 10
    {
        return Err("Invalid input".into());
    }
    if input.action_direction.is_some_and(|direction| {
        let direction = Vec3::from_array(direction);
        let forward = Quat::from_euler(
            bevy::math::EulerRot::YXZ,
            input.yaw,
            input.pitch.clamp(-1.553, 1.553),
            0.,
        ) * Vec3::NEG_Z;
        !direction.is_normalized() || direction.dot(forward) <= 0.
    }) {
        return Err("Invalid action direction".into());
    }
    if input.zoom_steps >= 3 {
        return Err("Invalid zoom steps".into());
    }
    if input.toggle_flight && survival {
        return Err("Flight is not allowed in survival".into());
    }
    Ok(())
}

pub fn merge_edges(next: &mut Input, previous: &Input) {
    next.aim_started |= previous.aim_started;
    next.cancel_aim |= previous.cancel_aim;
    next.zoom_steps = next.zoom_steps.saturating_add(previous.zoom_steps) % 3;
    next.fire_weapon |= previous.fire_weapon;
    next.jump |= previous.jump;
    if previous.use_item && !next.use_item && !next.dig && previous.action_direction.is_some() {
        next.action_direction = previous.action_direction;
        next.target = previous.target.clone();
    }
    next.use_item |= previous.use_item;
    next.toggle_flight ^= previous.toggle_flight;
    next.toggle_crouch ^= previous.toggle_crouch;
    next.toggle_mount ^= previous.toggle_mount;
}

type PlayerDriveData = (
    &'static Identity,
    &'static mut PhysicalBody,
    &'static mut CharacterValues,
    &'static Life,
    &'static mut Conditions,
    &'static mut Metabolism,
    &'static mut Controller,
    Has<riding::Rider>,
    Has<Villager>,
    &'static mut entities::Equipment,
    &'static mut MotorControl,
    &'static mut entities::PlayerProjection,
);

type PlayerProjectionData = (
    &'static PhysicalBody,
    &'static mut CharacterValues,
    &'static Life,
    &'static Conditions,
    &'static Metabolism,
    &'static entities::Actions,
    &'static mut entities::PlayerProjection,
);

fn drive_players(
    mut terrain: ResMut<Terrain>,
    catalog: Res<Catalog>,
    rules: Res<Rules>,
    frame: Res<Frame>,
    mut events: ResMut<BodyEvents>,
    mut players: Query<PlayerDriveData, With<Simulated>>,
) {
    for (
        identity,
        mut physical,
        mut values,
        life,
        conditions,
        mut metabolism,
        mut controller,
        riding,
        villager,
        mut equipment,
        mut motor,
        mut projection,
    ) in &mut players
    {
        if !controller.active(frame.tick) || conditions.sleep_blocked() {
            controller.input = Input {
                prediction_frame: controller.input.prediction_frame,
                active: controller.input.active,
                yaw: values.yaw,
                pitch: values.pitch,
                selected: values.selected,
                ..Default::default()
            };
            projection.0.mining = None;
        }
        let input = &controller.input;
        values.yaw = input.yaw;
        values.pitch = if let Some(order) = conditions.sickness.as_ref().and_then(|s| s.look_order)
        {
            (values.pitch + frame.dt * catalog.creatures.player_look_speed * order)
                .clamp(-1.553, 1.553)
        } else {
            input.pitch
        };
        values.selected = input.selected;
        if rules.survival || riding {
            values.flying = false;
        } else if input.toggle_flight {
            values.flying = !values.flying;
        }
        if !villager {
            let center =
                sc_world::terrain::key(Vec3::from_array(physical.body.position).floor().as_ivec3());
            for x in -1..=1 {
                for z in -1..=1 {
                    terrain.ensure(center + IVec2::new(x, z));
                }
            }
        }
        let body = &mut physical.body;
        body.profile = catalog
            .creatures
            .bodies
            .get("Player")
            .copied()
            .unwrap_or_default();
        if let Some(clothing) = &equipment.clothing {
            body.profile.density = if let Some(state) = metabolism.0.as_mut() {
                state.sync_clothing(clothing.density);
                state.density
            } else {
                clothing.density
            };
        }
        let takeoff = input.toggle_flight && values.flying;
        if takeoff || riding {
            body.target_crouch = 0.;
        }
        let factors = conditions.level_factors(&values, &equipment, &metabolism, rules.mode);
        let control = Control {
            speed_factor: factors.speed,
            axes: if riding { [0.; 3] } else { input.axes },
            yaw: input.yaw,
            pitch: values.pitch,
            jump: !riding
                && (takeoff || input.jump || metabolism.0.as_ref().is_some_and(|s| s.auto_jump)),
            flying: values.flying,
            flight_upward_bias: input.view_directed_flight,
            toggle_crouch: input.toggle_crouch && !input.toggle_flight && !riding,
            fluid_phase: match identity.id {
                BodyId::Player(id) | BodyId::Creature(id) => (id % 1000) as f64,
            },
            game_time: frame.game_time,
            ..Default::default()
        };
        if riding {
            body.motion.ladder = None;
            body.motion.footfalls.clear();
            body.stun_time = (body.stun_time - frame.dt).max(0.);
        } else if life.health > 0. {
            if body.drive(&terrain, &control, frame.dt) {
                values.statistics.jumps += 1;
            }
        } else {
            body.motion.gravity = true;
            body.motion.ground_drag = true;
            body.motion.water_drag = true;
        }
        if let Some(state) = metabolism.0.as_mut() {
            let axes = Vec3::from_array(control.axes).clamp_length_max(1.);
            let crouch = if body.crouch > 0. { 0.66 } else { 1. };
            state.last_walk = [axes.x * crouch, -axes.z * crouch];
            state.last_jump = if control.jump { 1. } else { 0. };
            state.auto_jump = false;
            if let Some(factors) = state.factors {
                projection.0.metabolism = Some(state.view(factors));
            }
        }
        equipment.clothing_motion = control.axes[0] != 0. || control.axes[2] != 0. || control.jump;
        events.footfalls.extend(
            std::mem::take(&mut body.motion.footfalls)
                .into_iter()
                .map(|f| (identity.id, f)),
        );
        motor.0 = control;
    }
}

type CreatureDriveData = (
    &'static Identity,
    &'static entities::CreatureIdentity,
    &'static mut PhysicalBody,
    &'static mut entities::CreatureBehavior,
    &'static mut entities::CreatureFacing,
    &'static Life,
    &'static mut MotorControl,
);

fn drive_creatures(
    terrain: Res<Terrain>,
    frame: Res<Frame>,
    rules: Res<Rules>,
    navigation: Res<NavigationBodies>,
    catalog: Res<Catalog>,
    mut events: ResMut<BodyEvents>,
    mut creatures: Query<CreatureDriveData, With<Simulated>>,
) {
    use sc_world::navigation::{BodyInfo, Context, JumpContext, Orders};
    for (identity, creature, mut physical, mut behavior, mut facing, life, mut motor) in
        &mut creatures
    {
        let BodyId::Creature(id) = identity.id else {
            continue;
        };
        let body = &mut physical.body;
        let behavior = &mut *behavior;
        let yaw = facing.0;
        let health = life.health;
        let position = Vec3::from_array(body.position);
        let control = Control {
            yaw,
            walk_order: false,
            water_rotation: catalog
                .creatures
                .roaming
                .get(&creature.model)
                .map_or([0.; 2], |p| [p.water_turn, p.water_sway]),
            fluid_phase: (id % 1000) as f64,
            game_time: frame.game_time,
            ..Default::default()
        };
        if let Some(profile) = catalog.creatures.navigation.get(&creature.model) {
            let seed = rules.seed ^ id as u32;
            let state = behavior.navigation.get_or_insert_with(|| {
                sc_world::creatures::navigation::State::new(seed ^ 0x50494c54, seed ^ 0x4c4f434f, yaw)
            });
            state.initialize(profile);
            body.profile.walk = state.motion.speeds[0];
            let context = Context {
                time: frame.game_time,
                me: BodyInfo {
                    id: BodyId::Creature(id),
                    position,
                    width: body.profile.size[0],
                },
                forward: state.motion.rotation.forward(),
                collision: Vec3::from_array(body.motion.collision),
                standing: body.standing.is_some(),
                immersion: body.immersion_factor,
                walk: state.motion.speeds[0],
                fly: state.motion.speeds[1],
                swim: state.motion.speeds[2],
                air_walk: profile.in_air_walk_factor,
                climb: profile.climb,
                bodies: &navigation.0,
            };
            let mut orders =
                if let Some((orders, factor)) = state.steed.as_mut().and_then(|s| s.drive.take()) {
                    body.profile.walk *= factor;
                    orders
                } else {
                    state.pilot.update(
                        &mut state.pilot_random,
                        &context,
                        &terrain,
                        &mut body.motion.smooth_rise,
                        &Orders::default(),
                    )
                };
            orders.jump = orders.jump.max(state.collision_jump);
            state.collision_jump = 0.;
            orders.jump = state.auto.update(
                &terrain,
                &JumpContext {
                    time: frame.game_time,
                    position,
                    right: state.motion.rotation.right(),
                    forward: state.motion.rotation.forward(),
                    collision: Vec3::from_array(body.motion.collision),
                    last_walk: state.motion.last_walk,
                    crouch: body.crouch,
                    enabled: profile.auto_jump,
                    strength: profile.jump_strength,
                    jump: orders.jump,
                },
            );
            state.motion.update_with_speed(
                body.profile.walk,
                body,
                &terrain,
                &sc_world::creatures::motion::Drive {
                    profile,
                    orders: &orders,
                    dt: frame.dt,
                    health,
                    embedded: body.embedded_in_ice(),
                },
            );
            state.rotation = state.motion.rotation;
            facing.0 = state.rotation.angle();
        } else if health > 0. {
            body.drive(&terrain, &control, frame.dt);
        } else {
            body.motion.gravity = true;
            body.motion.ground_drag = true;
            body.motion.water_drag = true;
        }
        for footfall in std::mem::take(&mut body.motion.footfalls) {
            events.footfalls.push((identity.id, footfall));
        }
        motor.0 = control;
    }
}

fn register_bodies(
    bodies: Query<(&Identity, &PhysicalBody), With<Simulated>>,
    mut space: ResMut<SpatialIndex>,
) {
    // Never let archetype/insertion order become a physics tie breaker.
    let mut ordered: Vec<_> = bodies
        .iter()
        .map(|(id, b)| (id.id, b.body.position))
        .collect();
    ordered.sort_by_key(|(id, _)| *id);
    let live: BTreeSet<_> = ordered.iter().map(|(id, _)| *id).collect();
    space.0.retain(|id| live.contains(&id));
    for (id, position) in ordered {
        space.0.update(id, Vec3::from_array(position));
    }
}

fn clear_body_events(mut events: ResMut<BodyEvents>) {
    events.footfalls.clear();
}

fn prepare_body_profiles(
    mut commands: Commands,
    mut terrain: ResMut<Terrain>,
    catalog: Res<Catalog>,
    mut bodies: Query<
        (
            Entity,
            &Identity,
            Option<&entities::CreatureIdentity>,
            &mut PhysicalBody,
        ),
        With<Simulated>,
    >,
) {
    for (entity, identity, creature, mut physical) in &mut bodies {
        commands.entity(entity).remove::<entities::BodyPending>();
        let template = match identity.id {
            BodyId::Player(_) => "Player",
            BodyId::Creature(_) => creature.map_or(identity.name.as_str(), |c| c.model.as_str()),
        };
        if let Some(profile) = catalog.creatures.bodies.get(template) {
            physical.body.profile = *profile;
        }
        let center =
            sc_world::terrain::key(Vec3::from_array(physical.body.position).floor().as_ivec3());
        for x in -1..=1 {
            for z in -1..=1 {
                terrain.ensure(center + IVec2::new(x, z));
            }
        }
    }
}

fn collect_navigation_bodies(
    space: Res<SpatialIndex>,
    bodies: Query<(&Identity, &PhysicalBody), With<Simulated>>,
    mut navigation: ResMut<NavigationBodies>,
) {
    let by_id: BTreeMap<_, _> = bodies
        .iter()
        .map(|(identity, physical)| {
            (
                identity.id,
                sc_world::navigation::BodyInfo {
                    id: identity.id,
                    position: Vec3::from_array(physical.body.position),
                    width: physical.body.profile.size[0],
                },
            )
        })
        .collect();
    navigation.0 = space
        .0
        .all_ids()
        .into_iter()
        .filter_map(|id| by_id.get(&id).cloned())
        .collect();
}

type CreatureProjectionData = (
    &'static PhysicalBody,
    &'static IntegrationResult,
    &'static mut entities::CreatureProjection,
);
fn project_creatures(
    frame: Res<Frame>,
    mut creatures: Query<CreatureProjectionData, With<Simulated>>,
) {
    for (physical, result, mut projection) in &mut creatures {
        projection.0.position = physical.body.position;
        let delta = Vec3::from_array(physical.body.position) - Vec3::from_array(result.initial);
        projection.0.speed = Vec2::new(delta.x, delta.z).length() / frame.dt;
    }
}

fn record_body_contacts(
    identities: Res<entities::Identities>,
    results: Query<(&Identity, &IntegrationResult), With<Simulated>>,
    mut creatures: Query<&mut entities::CreatureBehavior>,
) {
    for (identity, result) in &results {
        for &other in &result.outcome.contacts {
            for id in [identity.id, other] {
                if let BodyId::Creature(id) = id
                    && let Some(&entity) = identities.creatures.get(&id)
                    && let Ok(mut behavior) = creatures.get_mut(entity)
                    && let Some(navigation) = behavior.navigation.as_mut()
                {
                    navigation.auto.collided = true;
                }
            }
        }
    }
}

type CreatureFacingData = (
    Option<&'static mut entities::CreatureBehavior>,
    &'static mut entities::CreatureFacing,
);
type RiderFollowData = (
    &'static mut riding::Rider,
    &'static mut CharacterValues,
    &'static mut Controller,
);
type BodyIntegrationData = (
    Entity,
    &'static Identity,
    &'static mut PhysicalBody,
    &'static mut MotorControl,
    &'static mut IntegrationResult,
);

fn integrate_bodies(
    mut commands: Commands,
    terrain: Res<Terrain>,
    (mut creatures, mut riders): (Query<CreatureFacingData>, Query<RiderFollowData>),
    frame: Res<Frame>,
    mut fluids: ResMut<FluidState>,
    mut space: ResMut<SpatialIndex>,
    mut bodies: Query<BodyIntegrationData, With<Simulated>>,
) {
    let ordered: BTreeMap<_, _> = bodies
        .iter()
        .map(|(e, id, _, _, _)| {
            let parent = riders.get(e).ok().map(|(r, ..)| BodyId::Creature(r.mount));
            (id.id, (e, parent))
        })
        .collect();
    let roots = ordered.iter().filter(|(_, (_, parent))| parent.is_none());
    let children = ordered.iter().filter(|(_, (_, parent))| parent.is_some());
    for (&id, &(entity, parent)) in roots.chain(children) {
        let Ok((_, _, physical, _, _)) = bodies.get(entity) else {
            continue;
        };
        let initial = Vec3::from_array(physical.body.position);
        let mut neighbors: Vec<_> = space
            .0
            .nearby(initial)
            .into_iter()
            .filter(|&other| other != id && Some(other) != parent)
            .filter_map(|other| {
                let &(e, other_parent) = ordered.get(&other)?;
                if other_parent == Some(id) {
                    return None;
                }
                Some(bodies.get(e).ok()?.2.body.neighbor(other))
            })
            .collect();
        let follow = parent.and_then(|id| {
            let e = ordered.get(&id)?.0;
            let (_, facing) = creatures.get(e).ok()?;
            let body = &bodies.get(e).ok()?.2.body;
            let (mut rider, mut values, mut controller) = riders.get_mut(entity).ok()?;
            let offset = rider.target(&mut values, facing.0, frame.dt);
            controller.input.yaw = values.yaw;
            controller.input.pitch = values.pitch;
            Some((
                rider,
                Vec3::from_array(body.position) + offset,
                body.velocity,
            ))
        });
        let Ok((_, _, mut physical, mut motor, mut result)) = bodies.get_mut(entity) else {
            continue;
        };
        motor.0.parent_target = follow.as_ref().map(|(_, target, _)| *target);
        let outcome = physical.body.integrate(
            &terrain,
            &motor.0,
            frame.dt,
            &mut neighbors,
            &mut fluids.0,
            frame.age,
        );
        if let Ok((Some(mut behavior), mut facing)) = creatures.get_mut(entity)
            && let Some(state) = behavior.navigation.as_mut()
        {
            state.rotation = state.rotation.water(
                outcome.water_angles,
                [
                    outcome.water_rotation && motor.0.water_rotation[0] > 0.,
                    outcome.water_rotation && motor.0.water_rotation[1] > 0.,
                ],
            );
            state.motion.rotation = state.rotation;
            facing.0 = state.rotation.angle();
        }
        if let Some((mut rider, target, velocity)) = follow {
            let error = Vec3::from_array(physical.body.position).distance(target);
            if rider.finished(error, frame.dt) {
                physical.body.velocity = velocity;
                commands.entity(entity).remove::<riding::Rider>();
            }
        }
        physical.grounded = physical.body.standing.is_some();
        for position in &outcome.positions {
            space.0.update(id, Vec3::from_array(*position));
        }
        // The original player path also refreshes membership after integration.
        if matches!(id, BodyId::Player(_)) {
            space.0.update(id, Vec3::from_array(physical.body.position));
        }
        result.outcome = outcome;
        result.initial = initial.to_array();
        for neighbor in neighbors {
            if let Some(&(e, _)) = ordered.get(&neighbor.id)
                && let Ok((_, _, mut physical, _, _)) = bodies.get_mut(e)
            {
                physical.body.velocity = neighbor.velocity.to_array();
            }
        }
    }
}

fn project_players(frame: Res<Frame>, mut players: Query<PlayerProjectionData>) {
    for (physical, mut values, life, conditions, metabolism, actions, mut projection) in
        &mut players
    {
        if physical.body.target_crouch > 0. {
            values.flying = false;
        }
        let view = &mut projection.0;
        view.position = physical.body.eye_with_yaw(values.yaw).to_array();
        view.crouch = physical.body.crouch;
        view.aim.clone_from(&actions.weapon.view);
        view.scope = actions.weapon.scope;
        view.ranged.clone_from(&actions.ranged);
        view.sickness = conditions
            .sickness
            .as_ref()
            .map(sc_world::sickness::State::view);
        view.metabolism = metabolism
            .0
            .as_ref()
            .and_then(|s| s.factors.map(|f| s.view(f)));
        view.sleep = conditions.sleep_view(frame.age);
        view.life = life.state.as_ref().map(|state| {
            let mut life = state.view(frame.tick);
            let (min, max) = physical.body.bounds();
            life.center = ((min + max) / 2.).to_array();
            life
        });
    }
}

fn consume_edges(mut players: Query<&mut Controller, With<Simulated>>) {
    for mut controller in &mut players {
        clear_input_edges(&mut controller.input);
    }
}

fn clear_input_edges(input: &mut Input) {
    input.aim_started = false;
    input.cancel_aim = false;
    input.zoom_steps = 0;
    input.fire_weapon = false;
    input.jump = false;
    input.use_item = false;
    input.toggle_flight = false;
    input.toggle_crouch = false;
    input.toggle_mount = false;
}

/// Headless authority with resident game state and the shared server tick schedules.
pub struct AuthorityWorld {
    pub world: World,
}
impl AuthorityWorld {
    pub fn world_settings(&self) -> Option<&sc_world::world_browser::Settings> {
        self.world
            .resource::<WorldConfiguration>()
            .settings
            .as_ref()
    }

    pub fn seed_text(&self) -> String {
        seed_text(self.world_settings(), self.seed())
    }

    pub fn set_world_settings(&mut self, settings: Option<sc_world::world_browser::Settings>) {
        self.world.resource_mut::<WorldConfiguration>().settings = settings;
    }

    pub fn world_rules(&self) -> Option<&sc_world::world_rules::Rules> {
        self.world.resource::<WorldConfiguration>().rules.as_ref()
    }

    pub fn set_world_rules(&mut self, mut rules: Option<sc_world::world_rules::Rules>) -> Result<(), String> {
        if let Some(rules) = &mut rules {
            rules.continent = crate::authority::terrain_settings(rules.continent, self.flat())?;
            rules.check_continent(self.terrain().continent())?;
        }
        let balance = rules
            .as_ref()
            .map(|r| r.balance.clone())
            .unwrap_or_default();
        let resolved = balance.resolve(&self.world.resource::<Catalog>().creatures)?;
        crate::extensions::configure(&mut self.world, rules.as_ref());
        self.world.resource_mut::<WorldConfiguration>().rules = rules;
        self.world.resource_mut::<Catalog>().creatures = resolved.creatures;
        self.world.insert_resource(resolved.preset);
        self.world.insert_resource(resolved.combat);
        self.world.insert_resource(resolved.miner);
        self.world.insert_resource(resolved.item_damage);
        self.world.insert_resource(resolved.propagation);
        Ok(())
    }

    pub fn natural_spawning(&self) -> bool {
        self.world.resource::<WorldConfiguration>().natural_spawning
    }

    pub fn set_natural_spawning(&mut self, enabled: bool) {
        self.world
            .resource_mut::<WorldConfiguration>()
            .natural_spawning = enabled;
    }

    pub fn survival(&self) -> bool {
        self.world.resource::<WorldConfiguration>().survival
    }

    pub fn set_survival(&mut self, survival: bool) {
        self.world.resource_mut::<WorldConfiguration>().survival = survival;
    }

    pub fn seed(&self) -> u32 {
        self.terrain().seed
    }

    pub fn flat(&self) -> bool {
        self.terrain().flat
    }

    pub fn request_save(&mut self, changed: bool) {
        self.world.resource_mut::<SaveRequest>().record(changed);
    }

    pub fn save_requested(&self) -> bool {
        self.world.resource::<SaveRequest>().0
    }

    pub fn acknowledge_save(&mut self) {
        self.world.resource_mut::<SaveRequest>().0 = false;
    }

    pub fn restart_requested(&self) -> bool {
        self.world.resource::<AdventureRestart>().0
    }

    pub fn set_restart_requested(&mut self, requested: bool) {
        self.world.resource_mut::<AdventureRestart>().0 = requested;
    }

    pub fn new() -> Result<Self, String> {
        #[cfg(target_arch = "wasm32")]
        {
            return Err("AuthorityWorld::new requires explicit catalog on wasm32".into());
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let creatures = sc_world::creatures::test_defs()?.clone();
            Self::with_catalog(Catalog {
                blocks: Default::default(),
                recipes: Vec::new(),
                creatures,
            })
        }
    }

    pub fn with_catalog(catalog: Catalog) -> Result<Self, String> {
        sc_world::validate_authority()?;
        let mut app = Self::app_with_catalog(catalog)?;
        if let Some(install) = AUTHORITY_PLUGINS.get() {
            install(&mut app);
        }
        Ok(Self {
            world: std::mem::take(app.world_mut()),
        })
    }

    fn app_with_catalog(catalog: Catalog) -> Result<App, String> {
        let mut app = App::new();
        app.add_plugins(AuthorityPlugin)
            .insert_resource(sc_world::balance::Preset::default())
            .insert_resource(sc_world::combat::Profiles::load()?)
            .insert_resource(sc_world::miner::Profiles::load()?)
            .insert_resource(sc_world::item_damage::Profiles::default())
            .insert_resource(sc_world::explosions::Propagation::default())
            .insert_resource(sc_world::throwable::Profiles::load()?)
            .insert_resource(sc_world::projectiles::Profiles::load()?)
            .insert_resource(sc_world::campfire::Profiles::load()?)
            .insert_resource(sc_world::fire::Profiles::load()?)
            .insert_resource(rest::Beds::load()?)
            .insert_resource(Terrain::new(0, true))
            .insert_resource(catalog);
        Ok(app)
    }
    pub fn connected(&self) -> &BTreeSet<PlayerId> {
        &self.world.resource::<ConnectedPlayers>().0
    }
    pub fn set_terrain(&mut self, terrain: Terrain) {
        self.world.insert_resource(terrain);
    }
    pub fn terrain(&self) -> &Terrain {
        self.world.resource::<Terrain>()
    }
    pub fn terrain_mut(&mut self) -> &mut Terrain {
        self.world.resource_mut::<Terrain>().into_inner()
    }
    pub fn set_catalog(&mut self, mut catalog: Catalog) {
        if let Some(rules) = self.world_rules().cloned() {
            catalog.creatures.apply_balance(&rules.balance);
        }
        self.world.insert_resource(catalog);
    }
    pub fn catalog(&self) -> &Catalog {
        self.world.resource::<Catalog>()
    }
    pub fn catalog_mut(&mut self) -> &mut Catalog {
        self.world.resource_mut::<Catalog>().into_inner()
    }
    pub fn combat_profiles(&self) -> &sc_world::combat::Profiles {
        self.world.resource::<sc_world::combat::Profiles>()
    }
    pub fn brain_registry(&self) -> &mod_brains::BrainRegistry {
        self.world.resource::<mod_brains::BrainRegistry>()
    }
    pub fn brain_registry_mut(&mut self) -> &mut mod_brains::BrainRegistry {
        self.world
            .resource_mut::<mod_brains::BrainRegistry>()
            .into_inner()
    }
    pub fn install_mods(&mut self, mods: &[sc_world::mods::LoadedMod]) -> Result<(), String> {
        if !mods.iter().any(|m| m.wasm.is_some()) {
            return Ok(());
        }
        let Some(loader) = AUTHORITY_MOD_LOADER.get() else {
            return Err("Server mod contains WASM logic, but no mod host is registered".into());
        };
        let creatures = self.world.resource::<Catalog>().creatures.clone();
        loader(mods, &creatures, self.brain_registry_mut())
    }
}
#[cfg(test)]
mod tests;
