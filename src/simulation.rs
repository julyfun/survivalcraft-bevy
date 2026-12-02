//! Shared, headless authority schedules. Rendering and transport are consumers,
//! not dependencies of the simulation. Dense terrain remains a resource.
pub mod entities;

use crate::{
    body_space::BodySpace,
    catalog::Catalog,
    fluids::Fluids,
    locomotion::{BodyId, Control, Outcome},
    protocol::{DT, Input, PlayerId},
    terrain::Terrain,
};
use bevy::{ecs::schedule::ScheduleLabel, prelude::*};
use entities::{CharacterValues, Conditions, Controller, Identity, PhysicalBody};
use std::collections::{BTreeMap, BTreeSet};

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct AuthorityStep;

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct IntegrationStep;

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    Input,
    Drive,
    Spatial,
    Integrate,
    Act,
    Project,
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
    pub survival: bool,
    pub mode: u8,
}
impl Default for Rules {
    fn default() -> Self {
        Self {
            survival: true,
            mode: 2,
        }
    }
}

/// Offline residents remain saved, but do not take part in simulation queries.
#[derive(Component)]
pub struct Simulated;

#[derive(Component, Default)]
pub struct MotorControl(pub Control);

#[derive(Component, Default)]
pub struct IntegrationResult(pub Outcome);

#[derive(Resource, Default)]
pub struct FluidState(pub Fluids);

#[derive(Resource, Default)]
pub struct SpatialIndex(pub BodySpace);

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
            .init_resource::<InputQueue>()
            .init_resource::<InputResults>()
            .init_resource::<entities::Identities>()
            .init_schedule(AuthorityStep)
            .init_schedule(IntegrationStep)
            .configure_sets(
                AuthorityStep,
                (
                    Phase::Input,
                    Phase::Drive,
                    Phase::Spatial,
                    Phase::Integrate,
                    Phase::Act,
                    Phase::Project,
                    Phase::Finish,
                )
                    .chain(),
            )
            .add_systems(AuthorityStep, ingest_inputs.in_set(Phase::Input))
            .add_systems(AuthorityStep, drive_players.in_set(Phase::Drive))
            .add_systems(AuthorityStep, register_bodies.in_set(Phase::Spatial))
            .add_systems(AuthorityStep, integrate_bodies.in_set(Phase::Integrate))
            .add_systems(AuthorityStep, project_players.in_set(Phase::Project))
            .add_systems(AuthorityStep, consume_edges.in_set(Phase::Finish));
        app.add_systems(IntegrationStep, (register_bodies, integrate_bodies).chain());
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
            let (mut controller, values, conditions, equipment) = players
                .get_mut(*entity)
                .map_err(|_| "Player is not connected")?;
            if command.sequence <= controller.acknowledged {
                return Err("Stale input sequence".into());
            }
            let mut input = command.input;
            validate_input(&input, rules.survival)?;
            if values.health <= 0. || conditions.sleep_blocked() {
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
    &'static mut Conditions,
    &'static mut Controller,
    &'static mut entities::Equipment,
    &'static mut MotorControl,
);

type PlayerProjectionData = (
    &'static Identity,
    &'static PhysicalBody,
    &'static mut CharacterValues,
    &'static Conditions,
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
    events.footfalls.clear();
    for (
        identity,
        mut physical,
        mut values,
        mut conditions,
        mut controller,
        mut equipment,
        mut motor,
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
            body.profile.density = if let Some(state) = conditions.metabolism.as_mut() {
                state.sync_clothing(clothing.density);
                state.density
            } else {
                clothing.density
            };
        }
        if input.toggle_flight && values.flying {
            body.target_crouch = 0.;
        }
        let factors = conditions.level_factors(&values, &equipment, rules.mode);
        let control = Control {
            speed_factor: factors.speed,
            axes: input.axes,
            yaw: input.yaw,
            pitch: values.pitch,
            jump: input.jump || conditions.metabolism.as_ref().is_some_and(|s| s.auto_jump),
            flying: values.flying,
            toggle_crouch: input.toggle_crouch && !input.toggle_flight,
            fluid_phase: match identity.id {
                BodyId::Player(id) | BodyId::Creature(id) => (id % 1000) as f64,
            },
            game_time: frame.game_time,
            ..Default::default()
        };
        if values.health > 0. {
            body.drive(&terrain, &control, frame.dt);
        } else {
            body.motion.gravity = true;
            body.motion.ground_drag = true;
            body.motion.water_drag = true;
        }
        if let Some(state) = conditions.metabolism.as_mut() {
            let axes = Vec3::from_array(input.axes).clamp_length_max(1.);
            let crouch = if body.crouch > 0. { 0.66 } else { 1. };
            state.last_walk = [axes.x * crouch, -axes.z * crouch];
            state.last_jump = if control.jump { 1. } else { 0. };
            state.auto_jump = false;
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
        result.0 = outcome;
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
        conditions,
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
        view.health = values.health;
        view.food = values.food;
        view.air = values.air;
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
        view.metabolism = conditions
            .metabolism
            .as_ref()
            .and_then(|s| s.factors.map(|f| s.view(f)));
        view.sleep = conditions.sleep_view(frame.age);
        view.life = conditions.life.as_ref().map(|state| {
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

/// Transitional boundary for domains still owned by Core. Only physical bodies
/// cross it, by move; terrain and fluid resources are swapped in and back.
/// The integrator is the same ECS system used by AuthorityStep.
pub struct BodyIntegrator {
    world: World,
}
impl Default for BodyIntegrator {
    fn default() -> Self {
        let mut app = App::new();
        app.add_plugins(AuthorityPlugin)
            .insert_resource(Terrain::new(0, true));
        Self {
            world: std::mem::take(app.world_mut()),
        }
    }
}
impl BodyIntegrator {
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
        let initial: BTreeMap<_, _> = bodies
            .iter()
            .map(|(id, body, _)| (*id, body.position))
            .collect();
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
                    initial: initial[&identity.id],
                    body: std::mem::take(&mut physical.body),
                    control: std::mem::take(&mut motor.0),
                    outcome: std::mem::take(&mut result.0),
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
