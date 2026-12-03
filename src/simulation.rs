//! Shared, headless authority schedules. Rendering and transport are consumers,
//! not dependencies of the simulation. Dense terrain remains a resource.
pub mod disease;
pub mod entities;
pub mod items;
pub mod life;
pub mod models;
pub mod physiology;
pub mod rest;
pub mod temperature;

use crate::{
    body_space::BodySpace,
    catalog::Catalog,
    fluids::Fluids,
    locomotion::{BodyId, Control, Outcome},
    protocol::{DT, Input, PlayerId},
    terrain::Terrain,
};
use bevy::{ecs::schedule::ScheduleLabel, prelude::*};
use entities::{CharacterValues, Conditions, Controller, Identity, Life, Metabolism, PhysicalBody};
use std::collections::{BTreeMap, BTreeSet};

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct AuthorityStep;

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct IntegrationStep;

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct PlayerDriveStep;

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct CreatureDriveStep;

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    Input,
    Sickness,
    Life,
    Metabolism,
    Fatigue,
    Vitals,
    Sleep,
    Clothing,
    Items,
    Prepare,
    Drive,
    Spatial,
    Integrate,
    Act,
    Project,
    Models,
    Finish,
}

/// Supplied by the world clock: several simulation steps can share a network
/// tick during sleep. Running this schedule does not advance wall-clock time.
#[derive(Resource)]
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
pub struct NavigationBodies(pub Vec<crate::navigation::BodyInfo>);

#[derive(Resource, Default)]
pub struct BodyEvents {
    pub footfalls: Vec<(BodyId, crate::locomotion_state::Footfall)>,
}

pub struct InputCommand {
    pub player: PlayerId,
    pub sequence: u64,
    pub input: Input,
}

#[derive(Resource, Default)]
pub struct InputQueue(pub Vec<InputCommand>);

#[derive(Resource, Default)]
pub struct InputResults(pub Vec<(PlayerId, u64, Result<(), String>)>);

pub struct AuthorityPlugin;
impl Plugin for AuthorityPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Frame>()
            .init_resource::<Rules>()
            .init_resource::<FluidState>()
            .init_resource::<SpatialIndex>()
            .init_resource::<BodyEvents>()
            .init_resource::<NavigationBodies>()
            .init_resource::<InputQueue>()
            .init_resource::<InputResults>()
            .init_resource::<entities::Identities>()
            .init_schedule(AuthorityStep)
            .init_schedule(IntegrationStep)
            .init_schedule(PlayerDriveStep)
            .init_schedule(CreatureDriveStep)
            .configure_sets(
                AuthorityStep,
                (
                    Phase::Input,
                    Phase::Sickness,
                    Phase::Life,
                    Phase::Metabolism,
                    Phase::Fatigue,
                    Phase::Vitals,
                    Phase::Sleep,
                    Phase::Clothing,
                    Phase::Items,
                    Phase::Prepare,
                    Phase::Drive,
                    Phase::Spatial,
                    Phase::Integrate,
                    Phase::Act,
                    Phase::Project,
                    Phase::Models,
                    Phase::Finish,
                )
                    .chain(),
            )
            .add_systems(
                AuthorityStep,
                (clear_body_events, ingest_inputs)
                    .chain()
                    .in_set(Phase::Input),
            )
            .add_systems(
                AuthorityStep,
                (prepare_body_profiles, register_bodies)
                    .chain()
                    .in_set(Phase::Prepare),
            )
            .add_systems(
                AuthorityStep,
                (drive_players, collect_navigation_bodies, drive_creatures)
                    .chain()
                    .in_set(Phase::Drive),
            )
            .add_systems(AuthorityStep, register_bodies.in_set(Phase::Spatial))
            .add_systems(AuthorityStep, integrate_bodies.in_set(Phase::Integrate))
            .add_systems(AuthorityStep, record_body_contacts.in_set(Phase::Act))
            .add_systems(
                AuthorityStep,
                (project_players, project_creatures).in_set(Phase::Project),
            )
            .add_systems(AuthorityStep, consume_edges.in_set(Phase::Finish));
        life::configure(app);
        physiology::configure(app);
        items::configure(app);
        models::configure(app);
        app.add_systems(IntegrationStep, (register_bodies, integrate_bodies).chain())
            .add_systems(PlayerDriveStep, (clear_body_events, drive_players).chain())
            .add_systems(
                CreatureDriveStep,
                (clear_body_events, drive_creatures).chain(),
            );
    }
}

fn ingest_inputs(
    mut queue: ResMut<InputQueue>,
    mut results: ResMut<InputResults>,
    identities: Res<entities::Identities>,
    frame: Res<Frame>,
    rules: Res<Rules>,
    mut players: Query<
        (
            &mut Controller,
            &CharacterValues,
            &Life,
            &Conditions,
            &entities::Equipment,
        ),
        With<Simulated>,
    >,
) {
    results.0.clear();
    for command in queue.0.drain(..) {
        let result = (|| {
            let entity = identities
                .players
                .get(&command.player)
                .ok_or("Unknown player")?;
            let (mut controller, values, life, conditions, equipment) = players
                .get_mut(*entity)
                .map_err(|_| "Player is not connected")?;
            if command.sequence <= controller.acknowledged {
                return Err("Stale input sequence".into());
            }
            let mut input = command.input;
            validate_input(&input, rules.survival)?;
            if life.health <= 0. || conditions.sleep_blocked() {
                input = Input {
                    active: input.active,
                    yaw: values.yaw,
                    pitch: values.pitch,
                    selected: values.selected,
                    ..Default::default()
                };
            }
            input.yaw = input.yaw.rem_euclid(std::f32::consts::TAU);
            input.pitch = input.pitch.clamp(-1.553, 1.553);
            input.selected =
                crate::hotbar::selected(i32::from(input.selected), equipment.inventory.visible)
                    as u8;
            merge_edges(&mut input, &controller.input);
            controller.input = input;
            controller.last_input = frame.tick;
            controller.acknowledged = command.sequence;
            Ok(())
        })();
        results.0.push((command.player, command.sequence, result));
    }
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
    if input.toggle_flight && survival {
        return Err("Flight is not allowed in survival".into());
    }
    Ok(())
}

pub fn merge_edges(next: &mut Input, previous: &Input) {
    next.aim_started |= previous.aim_started;
    next.cancel_aim |= previous.cancel_aim;
    next.jump |= previous.jump;
    next.use_item |= previous.use_item;
    next.toggle_flight |= previous.toggle_flight;
    next.toggle_crouch |= previous.toggle_crouch;
}

type PlayerDriveData = (
    &'static Identity,
    &'static mut PhysicalBody,
    &'static mut CharacterValues,
    &'static Life,
    &'static mut Conditions,
    &'static mut Metabolism,
    &'static mut Controller,
    &'static mut entities::Equipment,
    &'static mut MotorControl,
    &'static mut entities::PlayerProjection,
);

type PlayerProjectionData = (
    &'static Identity,
    &'static PhysicalBody,
    &'static mut CharacterValues,
    &'static Life,
    &'static Conditions,
    &'static Metabolism,
    &'static Controller,
    &'static entities::Equipment,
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
        mut equipment,
        mut motor,
        mut projection,
    ) in &mut players
    {
        if frame.tick.saturating_sub(controller.last_input) > 15
            || !controller.input.active
            || conditions.sleep_blocked()
        {
            controller.input = Input {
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
            (values.pitch + frame.dt * crate::body_profile::look_speed("Player") * order)
                .clamp(-1.553, 1.553)
        } else {
            input.pitch
        };
        values.selected = input.selected;
        if rules.survival {
            values.flying = false;
        } else if input.toggle_flight {
            values.flying = !values.flying;
        }
        let center =
            crate::terrain::key(Vec3::from_array(physical.body.position).floor().as_ivec3());
        for x in -1..=1 {
            for z in -1..=1 {
                terrain.ensure(center + IVec2::new(x, z));
            }
        }
        let body = &mut physical.body;
        body.profile = catalog.bodies.get("Player").copied().unwrap_or_default();
        if let Some(clothing) = &equipment.clothing {
            body.profile.density = if let Some(state) = metabolism.0.as_mut() {
                state.sync_clothing(clothing.density);
                state.density
            } else {
                clothing.density
            };
        }
        if input.toggle_flight && values.flying {
            body.target_crouch = 0.;
        }
        let factors = conditions.level_factors(&values, &equipment, &metabolism, rules.mode);
        let control = Control {
            speed_factor: factors.speed,
            axes: input.axes,
            yaw: input.yaw,
            pitch: values.pitch,
            jump: input.jump || metabolism.0.as_ref().is_some_and(|s| s.auto_jump),
            flying: values.flying,
            toggle_crouch: input.toggle_crouch && !input.toggle_flight,
            fluid_phase: match identity.id {
                BodyId::Player(id) | BodyId::Creature(id) => (id % 1000) as f64,
            },
            game_time: frame.game_time,
            ..Default::default()
        };
        if life.health > 0. {
            body.drive(&terrain, &control, frame.dt);
        } else {
            body.motion.gravity = true;
            body.motion.ground_drag = true;
            body.motion.water_drag = true;
        }
        if let Some(state) = metabolism.0.as_mut() {
            let axes = Vec3::from_array(input.axes).clamp_length_max(1.);
            let crouch = if body.crouch > 0. { 0.66 } else { 1. };
            state.last_walk = [axes.x * crouch, -axes.z * crouch];
            state.last_jump = if control.jump { 1. } else { 0. };
            state.auto_jump = false;
            if let Some(factors) = state.factors {
                projection.0.metabolism = Some(state.view(factors));
            }
        }
        equipment.clothing_motion = input.axes[0] != 0. || input.axes[2] != 0. || control.jump;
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
    mut events: ResMut<BodyEvents>,
    mut creatures: Query<CreatureDriveData, With<Simulated>>,
) {
    use crate::navigation::{BodyInfo, Context, JumpContext, Orders};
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
            water_rotation: crate::creature_roaming::profiles()
                .get(&creature.model)
                .map_or([0.; 2], |p| [p.water_turn, p.water_sway]),
            fluid_phase: (id % 1000) as f64,
            game_time: frame.game_time,
            ..Default::default()
        };
        if let Some(profile) = crate::navigation::data().profiles.get(&creature.model) {
            let seed = rules.seed ^ id as u32;
            let state = behavior.navigation.get_or_insert_with(|| {
                crate::creature_navigation::State::new(seed ^ 0x50494c54, seed ^ 0x4c4f434f, yaw)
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
                bodies: &navigation.0,
            };
            let mut orders = state.pilot.update(
                &mut state.pilot_random,
                &context,
                &terrain,
                &mut body.motion.smooth_rise,
                &Orders::default(),
            );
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
            state.motion.update(
                body,
                &terrain,
                &crate::creature_motion::Drive {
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
    mut bodies: Query<(Entity, &Identity, &mut PhysicalBody), With<Simulated>>,
) {
    for (entity, identity, mut physical) in &mut bodies {
        commands.entity(entity).remove::<entities::BodyPending>();
        let template = match identity.id {
            BodyId::Player(_) => "Player",
            BodyId::Creature(_) => &identity.name,
        };
        if let Some(profile) = catalog.bodies.get(template) {
            physical.body.profile = *profile;
        }
        let center =
            crate::terrain::key(Vec3::from_array(physical.body.position).floor().as_ivec3());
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
                crate::navigation::BodyInfo {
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
    &'static Identity,
    &'static entities::CreatureIdentity,
    &'static PhysicalBody,
    &'static MotorControl,
    &'static IntegrationResult,
    &'static Life,
    &'static mut entities::CreatureBehavior,
    &'static mut entities::CreatureFacing,
    &'static mut entities::CreatureProjection,
);
fn project_creatures(
    frame: Res<Frame>,
    mut creatures: Query<CreatureProjectionData, With<Simulated>>,
) {
    for (
        identity,
        creature,
        physical,
        motor,
        result,
        life,
        mut behavior,
        mut facing,
        mut projection,
    ) in &mut creatures
    {
        let outcome = &result.outcome;
        if let Some(state) = behavior.navigation.as_mut() {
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
        if let BodyId::Creature(id) = identity.id {
            projection.0.id = id;
        }
        projection.0.model.clone_from(&creature.model);
        projection.0.yaw = facing.0;
        projection.0.position = physical.body.position;
        projection.0.health = life.health;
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

fn integrate_bodies(
    terrain: Res<Terrain>,
    frame: Res<Frame>,
    mut fluids: ResMut<FluidState>,
    mut space: ResMut<SpatialIndex>,
    mut bodies: Query<
        (
            Entity,
            &Identity,
            &mut PhysicalBody,
            &MotorControl,
            &mut IntegrationResult,
        ),
        With<Simulated>,
    >,
) {
    let ordered: BTreeMap<_, _> = bodies.iter().map(|(e, id, _, _, _)| (id.id, e)).collect();
    for (&id, &entity) in &ordered {
        let Ok((_, _, physical, _, _)) = bodies.get(entity) else {
            continue;
        };
        let initial = Vec3::from_array(physical.body.position);
        let mut neighbors: Vec<_> = space
            .0
            .nearby(initial)
            .into_iter()
            .filter(|other| *other != id)
            .filter_map(|other| {
                let e = ordered.get(&other)?;
                let (_, _, physical, _, _) = bodies.get(*e).ok()?;
                Some(physical.body.neighbor(other))
            })
            .collect();
        let Ok((_, _, mut physical, motor, mut result)) = bodies.get_mut(entity) else {
            continue;
        };
        let outcome = physical.body.integrate(
            &terrain,
            &motor.0,
            frame.dt,
            &mut neighbors,
            &mut fluids.0,
            frame.age,
        );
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
            if let Some(&e) = ordered.get(&neighbor.id)
                && let Ok((_, _, mut physical, _, _)) = bodies.get_mut(e)
            {
                physical.body.velocity = neighbor.velocity.to_array();
            }
        }
    }
}

fn project_players(frame: Res<Frame>, mut players: Query<PlayerProjectionData>) {
    for (
        identity,
        physical,
        mut values,
        life,
        conditions,
        metabolism,
        controller,
        equipment,
        actions,
        mut projection,
    ) in &mut players
    {
        if physical.body.target_crouch > 0. {
            values.flying = false;
        }
        let view = &mut projection.0;
        if let BodyId::Player(id) = identity.id {
            view.id = id;
        }
        view.name.clone_from(&identity.name);
        view.position = physical.body.eye_with_yaw(values.yaw).to_array();
        view.crouch = physical.body.crouch;
        view.yaw = values.yaw;
        view.pitch = values.pitch;
        view.flying = values.flying;
        view.health = life.health;
        view.food = values.food;
        view.air = life.air;
        view.level = values.level;
        view.selected = values.selected;
        view.acknowledged = controller.acknowledged;
        view.inventory.clone_from(&equipment.inventory);
        view.personal_crafting
            .clone_from(&equipment.personal_crafting);
        view.clothes.clone_from(&equipment.clothes);
        view.aim.clone_from(&actions.weapon.view);
        view.ranged.clone_from(&actions.ranged);
        view.sickness = conditions
            .sickness
            .as_ref()
            .map(super::sickness::State::view);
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

fn consume_edges(rules: Res<Rules>, mut players: Query<&mut Controller, With<Simulated>>) {
    for mut controller in &mut players {
        let input = &mut controller.input;
        input.aim_started = false;
        input.cancel_aim = false;
        input.jump = false;
        input.use_item = false;
        input.toggle_flight = false;
        input.toggle_crouch = false;
        if !rules.survival {
            input.dig = false;
        }
    }
}

pub struct IntegratedBody {
    pub id: BodyId,
    pub body: crate::locomotion::Body,
    pub control: Control,
    pub outcome: Outcome,
    pub initial: [f32; 3],
}

pub struct DrivenPlayers {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub controls: BTreeMap<PlayerId, Control>,
    pub footfalls: Vec<(BodyId, crate::locomotion_state::Footfall)>,
}

pub struct DrivenCreatures {
    pub creatures: Vec<crate::authority::Creature>,
    pub controls: Vec<Control>,
    pub footfalls: Vec<(BodyId, crate::locomotion_state::Footfall)>,
}

/// Shared headless simulation world. Legacy domains temporarily move their
/// state through adapters; each migrated phase uses the AuthorityStep systems.
/// Terrain, catalog and fluids cross those boundaries by swap, never by clone.
pub struct AuthorityWorld {
    world: World,
}
impl AuthorityWorld {
    pub fn new() -> Result<Self, String> {
        let mut app = App::new();
        app.add_plugins(AuthorityPlugin)
            .insert_resource(crate::health::Profiles::load()?)
            .insert_resource(crate::loot::Profiles::load()?)
            .insert_resource(rest::Beds::load()?)
            .insert_resource(models::Profiles::load()?)
            .insert_resource(Terrain::new(0, true))
            .insert_resource(Catalog {
                blocks: Default::default(),
                recipes: Vec::new(),
                bodies: Default::default(),
            });
        Ok(Self {
            world: std::mem::take(app.world_mut()),
        })
    }
    pub fn health_profile(&self, name: &str) -> &crate::health::Profile {
        self.world.resource::<crate::health::Profiles>().get(name)
    }
}
impl AuthorityWorld {
    pub fn life(
        &mut self,
        terrain: &mut Terrain,
        catalog: &mut Catalog,
        rules: Rules,
        frame: Frame,
        batch: life::Batch,
    ) -> Result<life::Output, String> {
        let preserve_uninitialized = matches!(&batch.pass, life::Pass::Injury(_));
        let uninitialized: BTreeSet<_> = batch
            .players
            .iter()
            .filter_map(|(id, a)| a.body.is_none().then_some(BodyId::Player(*id)))
            .chain(
                batch
                    .creatures
                    .iter()
                    .filter_map(|c| c.body.is_none().then_some(BodyId::Creature(c.view.id))),
            )
            .collect();
        let player_ids: Vec<_> = batch.players.keys().copied().collect();
        for actor in batch.players.into_values() {
            entities::spawn_player(&mut self.world, actor, true)?;
        }
        for creature in batch.creatures {
            entities::spawn_creature(&mut self.world, creature)?;
        }
        std::mem::swap(terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(catalog, &mut self.world.resource_mut::<Catalog>());
        self.world.insert_resource(frame);
        self.world.insert_resource(rules);
        self.world.insert_resource(life::Burning(batch.burning));
        self.world
            .insert_resource(life::LootBurning(batch.burning_loot));
        match batch.pass {
            life::Pass::Update => self.world.run_schedule(life::LifeStep),
            life::Pass::Finalize => self.world.run_schedule(life::PendingDeathsStep),
            life::Pass::Injury(injury) => {
                self.world.resource_mut::<life::Injuries>().0.push(injury);
                self.world.run_schedule(life::InjuryStep);
            }
        }
        std::mem::swap(terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(catalog, &mut self.world.resource_mut::<Catalog>());
        let mut players = BTreeMap::new();
        for id in player_ids {
            let (mut actor, _) = entities::take_player(&mut self.world, id)?;
            if preserve_uninitialized && uninitialized.contains(&BodyId::Player(id)) {
                actor.body = None;
            }
            players.insert(id, actor);
        }
        let creature_ids: Vec<_> = self
            .world
            .resource::<entities::Identities>()
            .creatures
            .keys()
            .copied()
            .collect();
        let mut creatures = Vec::new();
        for id in creature_ids {
            let (mut creature, _) = entities::take_creature(&mut self.world, id)?;
            if preserve_uninitialized && uninitialized.contains(&BodyId::Creature(id)) {
                creature.body = None;
            }
            creatures.push(creature);
        }
        let events = std::mem::take(&mut *self.world.resource_mut::<life::Events>());
        Ok(life::Output {
            players,
            creatures,
            events,
        })
    }

    pub fn drive_creatures(
        &mut self,
        terrain: &mut Terrain,
        rules: Rules,
        frame: Frame,
        neighbors: Vec<crate::navigation::BodyInfo>,
        creatures: Vec<crate::authority::Creature>,
    ) -> Result<DrivenCreatures, String> {
        for creature in creatures {
            entities::spawn_creature(&mut self.world, creature)?;
        }
        std::mem::swap(terrain, &mut self.world.resource_mut::<Terrain>());
        self.world.insert_resource(rules);
        self.world.insert_resource(frame);
        self.world.insert_resource(NavigationBodies(neighbors));
        self.world.run_schedule(CreatureDriveStep);
        std::mem::swap(terrain, &mut self.world.resource_mut::<Terrain>());
        let ids: Vec<_> = self
            .world
            .resource::<entities::Identities>()
            .creatures
            .keys()
            .copied()
            .collect();
        let mut creatures = Vec::with_capacity(ids.len());
        let mut controls = Vec::with_capacity(ids.len());
        for id in ids {
            let (creature, motor) = entities::take_creature(&mut self.world, id)?;
            creatures.push(creature);
            controls.push(motor.0);
        }
        let mut footfalls = std::mem::take(&mut self.world.resource_mut::<BodyEvents>().footfalls);
        footfalls.sort_by_key(|(id, _)| *id);
        Ok(DrivenCreatures {
            creatures,
            controls,
            footfalls,
        })
    }

    pub fn drive_players(
        &mut self,
        terrain: &mut Terrain,
        catalog: &mut Catalog,
        rules: Rules,
        frame: Frame,
        players: BTreeMap<PlayerId, crate::authority::Actor>,
    ) -> Result<DrivenPlayers, String> {
        let ids: Vec<_> = players.keys().copied().collect();
        for actor in players.into_values() {
            entities::spawn_player(&mut self.world, actor, true)?;
        }
        std::mem::swap(terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(catalog, &mut self.world.resource_mut::<Catalog>());
        self.world.insert_resource(rules);
        self.world.insert_resource(frame);
        self.world.run_schedule(PlayerDriveStep);
        std::mem::swap(terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(catalog, &mut self.world.resource_mut::<Catalog>());
        let mut players = BTreeMap::new();
        let mut controls = BTreeMap::new();
        for id in ids {
            let (actor, motor) = entities::take_player(&mut self.world, id)?;
            players.insert(id, actor);
            controls.insert(id, motor.0);
        }
        let mut footfalls = std::mem::take(&mut self.world.resource_mut::<BodyEvents>().footfalls);
        footfalls.sort_by_key(|(id, _)| *id);
        Ok(DrivenPlayers {
            players,
            controls,
            footfalls,
        })
    }

    pub fn integrate(
        &mut self,
        terrain: &mut Terrain,
        fluids: &mut Fluids,
        space: &mut BodySpace,
        frame: Frame,
        bodies: Vec<(BodyId, crate::locomotion::Body, Control)>,
    ) -> Vec<IntegratedBody> {
        std::mem::swap(terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(fluids, &mut self.world.resource_mut::<FluidState>().0);
        std::mem::swap(space, &mut self.world.resource_mut::<SpatialIndex>().0);
        self.world.insert_resource(frame);
        for (id, body, control) in bodies {
            self.world.spawn((
                Identity {
                    id,
                    name: String::new(),
                    token: String::new(),
                },
                PhysicalBody {
                    body,
                    grounded: false,
                },
                MotorControl(control),
                IntegrationResult::default(),
                Simulated,
            ));
        }
        self.world.run_schedule(IntegrationStep);
        std::mem::swap(terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(fluids, &mut self.world.resource_mut::<FluidState>().0);
        std::mem::swap(space, &mut self.world.resource_mut::<SpatialIndex>().0);
        let mut query = self.world.query::<(
            Entity,
            &Identity,
            &mut PhysicalBody,
            &mut MotorControl,
            &mut IntegrationResult,
        )>();
        let mut entities = Vec::new();
        let output = query
            .iter_mut(&mut self.world)
            .map(|(entity, identity, mut physical, mut motor, mut result)| {
                entities.push(entity);
                IntegratedBody {
                    id: identity.id,
                    initial: result.initial,
                    body: std::mem::take(&mut physical.body),
                    control: std::mem::take(&mut motor.0),
                    outcome: std::mem::take(&mut result.outcome),
                }
            })
            .collect();
        for entity in entities {
            self.world.despawn(entity);
        }
        output
    }
}

#[cfg(test)]
mod tests;
