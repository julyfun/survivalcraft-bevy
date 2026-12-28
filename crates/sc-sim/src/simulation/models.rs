//! Authority-side rig controllers and hit timing, separate from render entities.
use super::{entities::*, *};
use bevy::{
    ecs::{batching::BatchingStrategy, query::QueryData},
    utils::Parallel,
};

use sc_world::creatures::CreatureDefs;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ModelsStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct FishStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct BirdsStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct DeathSideStep;
#[derive(Clone, Copy)]
pub enum Pass {
    // The full production update stays inside ActorsStep.
    All,
    Fish,
    Birds,
    DeathSide {
        creature: u64,
        attacker: Vec3,
    },
}
#[derive(Resource, Default)]
pub struct DeathSides(pub Vec<(u64, Vec3)>);
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Controllers;
#[derive(Resource, Default)]
pub struct Events {
    pub footsteps: Vec<Footstep>,
    pub error: Option<String>,
}
pub enum Footstep {
    Step {
        material: String,
        custom: Option<String>,
        position: [f32; 3],
    },
    Canter {
        pitch: f32,
        position: [f32; 3],
    },
}
pub struct Output {
    pub creatures: Vec<crate::authority::Creature>,
    pub events: Events,
}
pub fn configure(app: &mut App) {
    app.init_resource::<Events>()
        .init_resource::<DeathSides>()
        .init_schedule(ModelsStep)
        .init_schedule(FishStep)
        .init_schedule(BirdsStep)
        .init_schedule(DeathSideStep)
        .add_systems(
            ModelsStep,
            (
                clear_events,
                death_sides,
                update_rigs.run_if(healthy),
                fading.run_if(healthy),
            )
                .chain(),
        )
        .add_systems(FishStep, (clear_events, fish).chain())
        .add_systems(BirdsStep, (clear_events, birds).chain())
        .add_systems(DeathSideStep, (clear_events, death_sides).chain())
        .add_systems(
            actors::ActorsStep,
            (
                death_sides,
                update_rigs.run_if(healthy),
                fading.run_if(healthy),
            )
                .chain()
                .in_set(Phase::Models)
                .in_set(Controllers),
        );
    app.add_systems(
        AuthorityStep,
        (
            clear_events,
            death_sides,
            update_rigs.run_if(healthy),
            fading.run_if(healthy),
        )
            .chain()
            .in_set(FixturePhase::Models)
            .in_set(Controllers),
    );
}
fn healthy(events: Res<Events>) -> bool {
    events.error.is_none()
}

pub(super) fn apply_death_side(
    world: &mut World,
    creature: u64,
    attacker: Vec3,
) -> Result<(), String> {
    let pending = std::mem::take(&mut world.resource_mut::<DeathSides>().0);
    let previous = std::mem::take(&mut *world.resource_mut::<Events>());
    world
        .resource_mut::<DeathSides>()
        .0
        .push((creature, attacker));
    world.run_schedule(DeathSideStep);
    let events = std::mem::take(&mut *world.resource_mut::<Events>());
    world.resource_mut::<DeathSides>().0 = pending;
    *world.resource_mut::<Events>() = previous;
    events.error.map_or(Ok(()), Err)
}
fn clear_events(mut events: ResMut<Events>) {
    *events = Events::default();
}
type DeathData = (
    &'static CreatureIdentity,
    &'static PhysicalBody,
    &'static CreatureBehavior,
    &'static CreatureFacing,
    &'static mut CreatureModel,
    Option<&'static BodyPending>,
);
fn death_sides(
    mut requests: ResMut<DeathSides>,
    identities: Res<Identities>,
    catalog: Res<Catalog>,
    frame: Res<Frame>,
    rules: Res<Rules>,
    mut creatures: Query<DeathData>,
    mut events: ResMut<Events>,
) {
    let defs = &catalog.creatures;
    for (id, attacker) in requests.0.drain(..) {
        let Some(&entity) = identities.creatures.get(&id) else {
            events.error = Some(format!("Creature {id} model target is missing"));
            return;
        };
        let Ok((creature, body, behavior, facing, mut model, pending)) = creatures.get_mut(entity)
        else {
            events.error = Some(format!("Creature {id} model components are missing"));
            return;
        };
        if pending.is_some()
            || (!defs.quadrupeds.contains_key(&creature.model)
                && !defs.flightless.contains_key(&creature.model))
        {
            continue;
        }
        let model = model.state(rules.seed, id, frame.age);
        if model.view.death == 0. {
            let (min, max) = body.body.bounds();
            let offset = attacker - (min + max) / 2.;
            let right = behavior.navigation.as_ref().map_or_else(
                || sc_world::creature_motion::Rotation::yaw(facing.0).right(),
                |navigation| navigation.rotation.right(),
            );
            model.view.death_side = if sc_world::navigation::dot(right, offset) > 0. {
                1.
            } else {
                -1.
            };
        }
    }
}
impl CreatureModel {
    fn state(&mut self, seed: u32, id: u64, age: f64) -> &mut sc_world::creature_model::State {
        // Legacy residents without a saved model have already finished spawning.
        self.0.get_or_insert_with(|| {
            sc_world::creature_model::State::new(seed ^ id as u32 ^ 0x51475044, age - 2.)
        })
    }
}

#[derive(QueryData)]
#[query_data(mutable)]
struct RigBody {
    identity: &'static Identity,
    creature: &'static CreatureIdentity,
    physical: &'static PhysicalBody,
    life: &'static Life,
    order: &'static CreatureOrder,
    behavior: &'static mut CreatureBehavior,
    model: &'static mut CreatureModel,
    facing: &'static mut CreatureFacing,
    projection: &'static mut CreatureProjection,
}
type Ready = (With<Simulated>, Without<BodyPending>);
type OrderedFootstep = (u64, u64, Footstep);
#[derive(Default)]
struct RigFootsteps {
    threads: Parallel<Vec<OrderedFootstep>>,
    ordered: Vec<OrderedFootstep>,
}

fn update_rigs(
    frame: Res<Frame>,
    rules: Res<Rules>,
    catalog: Res<Catalog>,
    terrain: Res<Terrain>,
    mut creatures: Query<RigBody, Ready>,
    mut events: ResMut<Events>,
    mut footsteps: Local<RigFootsteps>,
) {
    let defs = &catalog.creatures;
    let footsteps = &mut *footsteps;
    let update = |mut body: RigBodyItem<'_, '_>| {
        let BodyId::Creature(id) = body.identity.id else {
            return None;
        };
        if let Some(human) = defs.humans.get(&body.creature.model) {
            let view = &mut body.model.state(rules.seed, id, frame.age).view;
            let motion = sc_world::footsteps::Motion::from_body(
                &body.physical.body,
                false,
                human.walk_animation_speed,
                frame.dt,
            );
            if body.life.health > 0. {
                motion.advance_walk(&mut view.phase);
            } else {
                view.phase = 0.;
            }
            let wave = (std::f32::consts::TAU * view.phase.fract()).sin();
            let leg = human.walk_legs_angle * wave;
            let arm = 0.5 * wave;
            view.legs = [leg, -leg, -arm, arm];
            let bob = human.walk_bob_height * wave * wave;
            view.bob += (12. * frame.dt).min(1.) * (bob - view.bob);
            // The shared fading pass publishes this generic pose, including shapeshifts.
            body.projection.0.phase = view.phase;
            return None;
        }
        // Look orders, controller state and RNG belong to this creature.
        // Preserve controller precedence if a template supplies multiple profiles.
        let footstep = update_ground_rig(&mut body, id, rules.seed, &frame, defs, &terrain);
        update_fish_rig(&mut body, id, rules.seed, &frame, defs);
        update_bird_rig(&mut body, id, rules.seed, &frame, defs);
        footstep.map(|step| (body.order.0, id, step))
    };
    if creatures.iter().len() < 16 {
        footsteps
            .ordered
            .extend(creatures.iter_mut().filter_map(update));
    } else {
        creatures
            .par_iter_mut()
            .batching_strategy(BatchingStrategy::new().min_batch_size(8))
            .for_each_init(
                || footsteps.threads.borrow_local_mut(),
                |steps, body| steps.extend(update(body)),
            );
        footsteps.threads.drain_into(&mut footsteps.ordered);
    }
    // Shared sound selection still consumes events in source creature order.
    footsteps
        .ordered
        .sort_unstable_by_key(|(order, id, _)| (*order, *id));
    events
        .footsteps
        .extend(footsteps.ordered.drain(..).map(|(_, _, step)| step));
}

fn update_ground_rig(
    body: &mut RigBodyItem<'_, '_>,
    id: u64,
    seed: u32,
    frame: &Frame,
    defs: &CreatureDefs,
    terrain: &Terrain,
) -> Option<Footstep> {
    let RigBodyItem {
        creature,
        physical,
        life,
        behavior,
        model,
        facing,
        projection,
        ..
    } = body;
    let behavior = &mut **behavior;
    let profile = defs.quadrupeds.get(&creature.model);
    let bird = defs.flightless.get(&creature.model);
    let neck = profile
        .and_then(|p| p.neck)
        .or_else(|| bird.and_then(|p| p.neck))?;
    let custom = profile
        .map(|p| &p.custom)
        .or_else(|| bird.map(|p| &p.custom))?;
    let body = &physical.body;
    let position = Vec3::from_array(body.position);
    if let Some(navigation) = behavior.navigation.as_mut()
        && let Some(behavior) = navigation.behavior.as_mut()
    {
        behavior.update_look_at(
            position,
            Vec3::from_array(body.profile.size),
            &mut navigation.motion,
            frame.dt,
            navigation.look_at.take(),
        );
    }
    let climbing_trunk = behavior
        .navigation
        .as_ref()
        .and_then(|n| n.motion.climbing);
    let climbing = climbing_trunk.is_some();
    let forward = Quat::from_rotation_y(facing.0) * Vec3::NEG_Z;
    let v = body.velocity;
    let speed = if climbing {
        Vec3::from_array(v).length()
    } else {
        v[0] * forward.x + v[1] * forward.y + v[2] * forward.z
    };
    let state = model.state(seed, id, frame.age);
    if let Some(shake) = behavior
        .navigation
        .as_ref()
        .and_then(|n| n.steed.as_ref())
        .map(|s| s.head_shake)
        .filter(|&s| s > 0. && state.head_shake <= 0.)
    {
        state.head_shake = shake;
    }
    let context = sc_world::quadruped::Context {
        dt: frame.dt,
        time: frame.game_time,
        speed,
        walk_speed: body.profile.walk,
        slip: body.motion.slip,
        standing: body.standing.is_some() || climbing,
        immersion: body.immersion_factor,
        feed: behavior
            .navigation
            .as_ref()
            .and_then(|n| n.eating.as_ref())
            .is_some_and(|e| e.feed)
            || behavior
                .navigation
                .as_ref()
                .and_then(|n| n.random_feed.as_ref())
                .is_some_and(|f| f.feed),
        attack: behavior.navigation.as_ref().is_some_and(|n| n.attack_order),
        health: life.health,
        change: life.state.as_ref().map_or(0., |s| s.change),
        despawn: life.state.as_ref().and_then(|s| s.despawn_time),
        look: behavior
            .navigation
            .as_ref()
            .map_or([0.; 2], |n| n.motion.look.to_array()),
    };
    let crossing = if let Some(bird) = bird {
        sc_world::flightless::update(state, bird, &context, frame.age, frame.dt)
    } else {
        state.update(profile?, &context, neck, frame.age)
    };
    let target_pitch = if climbing && life.health > 0. {
        std::f32::consts::FRAC_PI_2
    } else {
        0.
    };
    state.view.pitch += (12. * frame.dt).min(1.) * (target_pitch - state.view.pitch);
    if state.view.pitch.abs() < 1e-4 {
        state.view.pitch = 0.;
    }
    projection.0.phase = state.view.phase;
    projection.0.pose = Some(state.view.clone());
    if !crossing {
        return None;
    }
    let name = sc_world::footsteps::material(
        terrain.value((position + Vec3::Y * 0.1).floor().as_ivec3()),
        body.standing.or_else(|| {
            climbing_trunk.map(|t| terrain.value(IVec3::new(t.x, position.y.floor() as i32, t.y)))
        }),
        body.immersion_depth,
        body.immersion_fluid == Some(18),
        body.motion.ladder,
    );
    if name.is_empty() {
        return None;
    }
    let event = if state.view.gait == 2 && profile.is_some_and(|profile| profile.canter_sound) {
        if name == "Water" {
            return None;
        }
        Footstep::Canter {
            pitch: -0.25 + 0.25 * state.random.unit(),
            position: body.position,
        }
    } else {
        Footstep::Step {
            material: name.to_owned(),
            custom: custom.get(name).cloned(),
            position: body.position,
        }
    };
    Some(event)
}

fn fish(
    frame: Res<Frame>,
    rules: Res<Rules>,
    catalog: Res<Catalog>,
    mut creatures: Query<RigBody, Ready>,
) {
    for mut body in &mut creatures {
        if let BodyId::Creature(id) = body.identity.id {
            update_fish_rig(&mut body, id, rules.seed, &frame, &catalog.creatures);
        }
    }
}

fn update_fish_rig(
    body: &mut RigBodyItem<'_, '_>,
    id: u64,
    seed: u32,
    frame: &Frame,
    defs: &CreatureDefs,
) {
    let RigBodyItem {
        creature,
        physical,
        life,
        behavior,
        model,
        projection,
        ..
    } = body;
    let behavior = &mut **behavior;
    let Some(profile) = defs.fish.get(&creature.model) else {
        return;
    };
    let body = &physical.body;
    if let Some(navigation) = behavior.navigation.as_mut()
        && let Some(behavior) = navigation.behavior.as_mut()
    {
        let axes = navigation.motion.rotation.axes();
        let eye = sc_world::fish_model::eye(
            Vec3::from_array(body.position),
            axes[1],
            -axes[2],
            body.profile.size,
        );
        behavior.update_look_at_eye(
            eye,
            &mut navigation.motion,
            frame.dt,
            navigation.look_at.take(),
        );
    }
    let context = sc_world::fish_model::Context {
        dt: frame.dt,
        swim: behavior
            .navigation
            .as_ref()
            .and_then(|n| n.motion.last_swim)
            .map(|v| v.to_array()),
        turn: behavior
            .navigation
            .as_ref()
            .map_or(0., |n| n.motion.last_turn.x),
        bend: None,
        // Existing brains have no fish bend/dig orders yet.
        dig: 0.,
        attack: behavior.navigation.as_ref().is_some_and(|n| n.attack_order),
        feed: behavior.navigation.as_ref().is_some_and(|n| {
            n.eating.as_ref().is_some_and(|s| s.feed)
                || n.random_feed.as_ref().is_some_and(|s| s.feed)
        }),
        health: life.health,
        change: life.state.as_ref().map_or(0., |s| s.change),
        ice: body.embedded_in_ice(),
    };
    let state = model.state(seed, id, frame.age);
    let fish = state.fish.get_or_insert_with(Default::default);
    let (min, max) = body.bounds();
    fish.update(profile, &context, max.y - min.y);
    state.hit = fish.hit;
    state.view = sc_world::creature_model::View {
        phase: fish.phase,
        death: fish.death,
        injury: fish.injury,
        rig: Some(sc_world::creature_model::Rig::Fish(fish.pose.clone())),
        ..sc_world::creature_model::View::default()
    };
    state.refresh_opacity(frame.age, life.state.as_ref().and_then(|s| s.despawn_time));
    projection.0.phase = state.view.phase;
    projection.0.pose = Some(state.view.clone());
}

fn birds(
    frame: Res<Frame>,
    rules: Res<Rules>,
    catalog: Res<Catalog>,
    mut creatures: Query<RigBody, Ready>,
) {
    for mut body in &mut creatures {
        if let BodyId::Creature(id) = body.identity.id {
            update_bird_rig(&mut body, id, rules.seed, &frame, &catalog.creatures);
        }
    }
}

fn update_bird_rig(
    body: &mut RigBodyItem<'_, '_>,
    id: u64,
    seed: u32,
    frame: &Frame,
    defs: &CreatureDefs,
) {
    let RigBodyItem {
        creature,
        physical,
        life,
        behavior,
        model,
        facing,
        projection,
        ..
    } = body;
    let behavior = &mut **behavior;
    let Some(profile) = defs.birds.get(&creature.model) else {
        return;
    };
    let body = &physical.body;
    let rotation = behavior.navigation.as_ref().map_or_else(
        || sc_world::creature_motion::Rotation::yaw(facing.0),
        |n| n.motion.rotation,
    );
    let axes = rotation.axes();
    let forward = -axes[2];
    if let Some(navigation) = &mut behavior.navigation
        && let Some(behavior) = &mut navigation.behavior
    {
        let eye = Vec3::from_array(body.position)
            + axes[1] * (0.95 * body.profile.size[1])
            + forward * (0.45 * body.profile.size[2]);
        behavior.update_look_at_eye(
            eye,
            &mut navigation.motion,
            frame.dt,
            navigation.look_at.take(),
        );
    }
    let velocity = body.velocity;
    let (min, max) = body.bounds();
    let context = sc_world::bird_model::Context {
        dt: frame.dt,
        clock_dt: frame.dt,
        speed: velocity[0] * forward.x + velocity[1] * forward.y + velocity[2] * forward.z,
        velocity,
        fly: behavior
            .navigation
            .as_ref()
            .and_then(|n| n.motion.last_fly)
            .map(|v| v.to_array()),
        standing: body.standing.is_some(),
        immersion: body.immersion_factor,
        feed: behavior.navigation.as_ref().is_some_and(|n| {
            n.eating.as_ref().is_some_and(|s| s.feed)
                || n.random_feed.as_ref().is_some_and(|s| s.feed)
        }),
        health: life.health,
        change: life.state.as_ref().map_or(0., |s| s.change),
        look: behavior
            .navigation
            .as_ref()
            .map_or([0.; 2], |n| n.motion.look.to_array()),
        angles: sc_world::bird_model::angles(rotation.0),
        height: max.y - min.y,
    };
    let state = model.state(seed, id, frame.age);
    let bird = state.bird.get_or_insert_with(Default::default);
    bird.update(profile, &context);
    state.view = sc_world::creature_model::View {
        phase: bird.phase,
        bob: bird.bob,
        death: bird.death,
        injury: bird.injury,
        rig: Some(sc_world::creature_model::Rig::Bird(bird.pose.clone())),
        ..sc_world::creature_model::View::default()
    };
    state.refresh_opacity(frame.age, life.state.as_ref().and_then(|s| s.despawn_time));
    facing.0 = context.angles[0];
    projection.0.phase = state.view.phase;
    projection.0.pose = Some(state.view.clone());
}

type FadingBody = (
    &'static CreatureIdentity,
    &'static Life,
    Option<&'static population::Shapeshifter>,
    &'static mut CreatureModel,
    &'static mut CreatureProjection,
);

fn fading(
    frame: Res<Frame>,
    catalog: Res<Catalog>,
    mut creatures: Query<FadingBody, With<Simulated>>,
) {
    let defs = &catalog.creatures;
    for (creature, life, shift, mut model, mut projection) in &mut creatures {
        let despawn = life.state.as_ref().and_then(|life| life.despawn_time);
        let (limit, transforming) =
            if let Some(population::Shapeshifter::Transforming { started, .. }) = shift
                && life.health > 0.
                && despawn.is_none()
            {
                let fade = 1. - (frame.age - started) / population::SHIFT_DURATION;
                (fade.clamp(0., 1.) as f32, true)
            } else if defs
                .quadrupeds
                .get(&creature.model)
                .is_some_and(|profile| profile.neck.is_some())
                || defs
                    .flightless
                    .get(&creature.model)
                    .is_some_and(|profile| profile.neck.is_some())
                || defs.fish.contains_key(&creature.model)
                || defs.birds.contains_key(&creature.model)
            {
                continue;
            } else {
                (1., false)
            };
        if let Some(state) = &mut model.0 {
            state.refresh_opacity(frame.age, despawn);
            state.view.opacity = state.view.opacity.min(limit);
            // Keep the flag off the cached rig so cancellation clears it on the next rig pass.
            projection.0.pose = Some(sc_world::creature_model::View {
                transforming,
                ..state.view.clone()
            });
        }
    }
}
impl AuthorityWorld {
    pub fn update_preview_model(&mut self, rules: Rules, pass: Pass) -> Result<(), String> {
        residents::set_creature_order(&mut self.world, true)?;
        self.world.insert_resource(self.phase_frame());
        self.world.insert_resource(rules);
        run_pass(&mut self.world, pass);
        std::mem::take(&mut *self.world.resource_mut::<Events>())
            .error
            .map_or(Ok(()), Err)
    }

    pub fn creature_models(
        &mut self,
        rules: Rules,
        frame: Frame,
        pass: Pass,
        creatures: residents::CreatureInput,
    ) -> Result<Output, String> {
        let residents = self.enter_creatures(creatures, true)?;
        self.world.insert_resource(frame);
        self.world.insert_resource(rules);
        run_pass(&mut self.world, pass);
        let creatures = self.finish_creatures(residents, true, false)?;
        Ok(Output {
            creatures,
            events: std::mem::take(&mut *self.world.resource_mut::<Events>()),
        })
    }
}

fn run_pass(world: &mut World, pass: Pass) {
    match pass {
        Pass::All => world.run_schedule(ModelsStep),
        Pass::Fish => world.run_schedule(FishStep),
        Pass::Birds => world.run_schedule(BirdsStep),
        Pass::DeathSide { creature, attacker } => {
            world
                .resource_mut::<DeathSides>()
                .0
                .push((creature, attacker));
            world.run_schedule(DeathSideStep);
        }
    }
}
