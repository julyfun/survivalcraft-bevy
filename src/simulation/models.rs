//! Authority-side rig controllers and hit timing, separate from render entities.
use super::{entities::*, *};
use std::sync::{Arc, OnceLock};

#[derive(Resource, Clone)]
pub struct Profiles {
    pub quadrupeds: Arc<crate::quadruped::Data>,
    pub flightless: Arc<crate::flightless::Data>,
    pub birds: Arc<crate::bird_profile::Profiles>,
    pub fish: Arc<crate::fish_profile::Profiles>,
}
impl Profiles {
    pub fn load() -> Result<Self, String> {
        static DATA: OnceLock<Result<Profiles, String>> = OnceLock::new();
        DATA.get_or_init(|| {
            Ok(Self {
                quadrupeds: Arc::new(crate::quadruped::data().clone()),
                flightless: Arc::new(crate::flightless::data().clone()),
                birds: crate::bird_profile::profiles()?,
                fish: crate::fish_profile::profiles()?,
            })
        })
        .clone()
    }
}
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
    #[cfg(test)]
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
                quadrupeds.run_if(healthy),
                fish.run_if(healthy),
                birds.run_if(healthy),
                fading.run_if(healthy),
            )
                .chain(),
        )
        .add_systems(FishStep, (clear_events, fish).chain())
        .add_systems(BirdsStep, (clear_events, birds).chain())
        .add_systems(DeathSideStep, (clear_events, death_sides).chain())
        .add_systems(
            AuthorityStep,
            (
                clear_events,
                death_sides,
                quadrupeds.run_if(healthy),
                fish.run_if(healthy),
                birds.run_if(healthy),
                fading.run_if(healthy),
            )
                .chain()
                .in_set(Phase::Models)
                .in_set(Controllers),
        )
        .add_systems(
            actors::ActorsStep,
            (
                clear_events,
                death_sides,
                quadrupeds.run_if(healthy),
                fish.run_if(healthy),
                birds.run_if(healthy),
                fading.run_if(healthy),
            )
                .chain()
                .in_set(Phase::Models)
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
    profiles: Res<Profiles>,
    frame: Res<Frame>,
    rules: Res<Rules>,
    mut creatures: Query<DeathData>,
    mut events: ResMut<Events>,
) {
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
            || (!profiles.quadrupeds.profiles.contains_key(&creature.model)
                && !profiles.flightless.profiles.contains_key(&creature.model))
        {
            continue;
        }
        let model = model.0.get_or_insert_with(|| {
            crate::creature_model::State::new(rules.seed ^ id as u32 ^ 0x51475044, frame.age - 2.)
        });
        if model.view.death == 0. {
            let (min, max) = body.body.bounds();
            let offset = attacker - (min + max) / 2.;
            let right = behavior.navigation.as_ref().map_or_else(
                || crate::creature_motion::Rotation::yaw(facing.0).right(),
                |navigation| navigation.rotation.right(),
            );
            model.view.death_side = if crate::navigation::dot(right, offset) > 0. {
                1.
            } else {
                -1.
            };
        }
    }
}
type CreatureData = (
    Entity,
    &'static Identity,
    &'static CreatureIdentity,
    &'static PhysicalBody,
    &'static Life,
    &'static CreatureOrder,
    &'static mut CreatureBehavior,
    &'static mut CreatureModel,
    &'static mut CreatureFacing,
    &'static mut CreatureProjection,
);
type Ready = (With<Simulated>, Without<BodyPending>);

fn quadrupeds(
    frame: Res<Frame>,
    rules: Res<Rules>,
    profiles: Res<Profiles>,
    terrain: Res<Terrain>,
    mut creatures: Query<CreatureData, Ready>,
    mut events: ResMut<Events>,
) {
    let mut ordered: Vec<_> = creatures
        .iter()
        .map(|(entity, identity, _, _, _, order, ..)| (order.0, identity.id, entity))
        .collect();
    ordered.sort_by_key(|(order, id, _)| (*order, *id));
    for (_, _, entity) in ordered {
        let Ok((
            _,
            identity,
            creature,
            physical,
            life,
            _,
            mut behavior,
            mut model,
            facing,
            mut projection,
        )) = creatures.get_mut(entity)
        else {
            continue;
        };
        let BodyId::Creature(id) = identity.id else {
            continue;
        };
        let behavior = &mut *behavior;
        let profile = profiles.quadrupeds.profiles.get(&creature.model);
        let bird = profiles.flightless.profiles.get(&creature.model);
        let Some(neck) = profile
            .and_then(|p| p.neck)
            .or_else(|| bird.and_then(|p| p.neck))
        else {
            continue;
        };
        let Some(custom) = profile
            .map(|p| &p.custom)
            .or_else(|| bird.map(|p| &p.custom))
        else {
            continue;
        };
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
        let forward = Quat::from_rotation_y(facing.0) * Vec3::NEG_Z;
        let v = body.velocity;
        let speed = v[0] * forward.x + v[1] * forward.y + v[2] * forward.z;
        // Legacy residents have already spawned. A real future spawn caller
        // can initialize State with its actual authoritative spawn time.
        let state = model.0.get_or_insert_with(|| {
            crate::creature_model::State::new(rules.seed ^ id as u32 ^ 0x51475044, frame.age - 2.)
        });
        let context = crate::quadruped::Context {
            dt: frame.dt,
            time: frame.game_time,
            speed,
            walk_speed: body.profile.walk,
            slip: body.motion.slip,
            standing: body.standing.is_some(),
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
            crate::flightless::update(state, bird, &context, frame.age, frame.dt)
        } else if let Some(profile) = profile {
            state.update(profile, &context, neck, frame.age)
        } else {
            continue;
        };
        projection.0.phase = state.view.phase;
        projection.0.pose = Some(state.view.clone());
        if !crossing {
            continue;
        }
        let name = crate::footsteps::material(
            terrain.value((position + Vec3::Y * 0.1).floor().as_ivec3()),
            body.standing,
            body.immersion_depth,
            body.immersion_fluid == Some(18),
            body.motion.ladder,
        );
        if name.is_empty() {
            continue;
        }
        let event = if state.view.gait == 2 && profile.is_some_and(|profile| profile.canter_sound) {
            if name == "Water" {
                continue;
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
        events.footsteps.push(event);
    }
}

fn fish(
    frame: Res<Frame>,
    rules: Res<Rules>,
    profiles: Res<Profiles>,
    mut creatures: Query<CreatureData, Ready>,
) {
    let mut ordered: Vec<_> = creatures
        .iter()
        .map(|(entity, identity, _, _, _, order, ..)| (order.0, identity.id, entity))
        .collect();
    ordered.sort_by_key(|(order, id, _)| (*order, *id));
    for (_, _, entity) in ordered {
        let Ok((
            _,
            identity,
            creature,
            physical,
            life,
            _,
            mut behavior,
            mut model,
            _,
            mut projection,
        )) = creatures.get_mut(entity)
        else {
            continue;
        };
        let BodyId::Creature(id) = identity.id else {
            continue;
        };
        let behavior = &mut *behavior;
        let Some(profile) = profiles.fish.get(&creature.model) else {
            continue;
        };
        let body = &physical.body;
        if let Some(navigation) = behavior.navigation.as_mut()
            && let Some(behavior) = navigation.behavior.as_mut()
        {
            let axes = navigation.motion.rotation.axes();
            let eye = crate::fish_model::eye(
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
        let context = crate::fish_model::Context {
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
            // Existing brains have no FishModel Bend/Dig orders yet.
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
        let state = model.0.get_or_insert_with(|| {
            crate::creature_model::State::new(rules.seed ^ id as u32 ^ 0x51475044, frame.age - 2.)
        });
        let fish = state.fish.get_or_insert_with(Default::default);
        let (min, max) = body.bounds();
        fish.update(profile, &context, max.y - min.y);
        state.hit = fish.hit;
        state.view = crate::creature_model::View {
            phase: fish.phase,
            death: fish.death,
            injury: fish.injury,
            rig: Some(crate::creature_model::Rig::Fish(fish.pose.clone())),
            ..crate::creature_model::View::default()
        };
        state.refresh_opacity(frame.age, life.state.as_ref().and_then(|s| s.despawn_time));
        projection.0.phase = state.view.phase;
        projection.0.pose = Some(state.view.clone());
    }
}

fn birds(
    frame: Res<Frame>,
    rules: Res<Rules>,
    profiles: Res<Profiles>,
    mut creatures: Query<CreatureData, Ready>,
) {
    let mut ordered: Vec<_> = creatures
        .iter()
        .map(|(entity, identity, _, _, _, order, ..)| (order.0, identity.id, entity))
        .collect();
    ordered.sort_by_key(|(order, id, _)| (*order, *id));
    for (_, _, entity) in ordered {
        let Ok((
            _,
            identity,
            creature,
            physical,
            life,
            _,
            mut behavior,
            mut model,
            mut facing,
            mut projection,
        )) = creatures.get_mut(entity)
        else {
            continue;
        };
        let BodyId::Creature(id) = identity.id else {
            continue;
        };
        let behavior = &mut *behavior;
        let Some(profile) = profiles.birds.get(&creature.model) else {
            continue;
        };
        let body = &physical.body;
        let rotation = behavior.navigation.as_ref().map_or_else(
            || crate::creature_motion::Rotation::yaw(facing.0),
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
        let context = crate::bird_model::Context {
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
            angles: crate::bird_model::angles(rotation.0),
            height: max.y - min.y,
        };
        let state = model.0.get_or_insert_with(|| {
            crate::creature_model::State::new(rules.seed ^ id as u32 ^ 0x51475044, frame.age - 2.)
        });
        let bird = state.bird.get_or_insert_with(Default::default);
        bird.update(profile, &context);
        state.view = crate::creature_model::View {
            phase: bird.phase,
            bob: bird.bob,
            death: bird.death,
            injury: bird.injury,
            rig: Some(crate::creature_model::Rig::Bird(bird.pose.clone())),
            ..crate::creature_model::View::default()
        };
        state.refresh_opacity(frame.age, life.state.as_ref().and_then(|s| s.despawn_time));
        facing.0 = context.angles[0];
        projection.0.phase = state.view.phase;
        projection.0.pose = Some(state.view.clone());
    }
}

fn fading(
    frame: Res<Frame>,
    profiles: Res<Profiles>,
    mut creatures: Query<
        (
            &CreatureIdentity,
            &Life,
            &mut CreatureModel,
            &mut CreatureProjection,
        ),
        With<Simulated>,
    >,
) {
    for (creature, life, mut model, mut projection) in &mut creatures {
        if profiles
            .quadrupeds
            .profiles
            .get(&creature.model)
            .is_some_and(|profile| profile.neck.is_some())
            || profiles
                .flightless
                .profiles
                .get(&creature.model)
                .is_some_and(|profile| profile.neck.is_some())
            || profiles.fish.contains_key(&creature.model)
            || profiles.birds.contains_key(&creature.model)
        {
            continue;
        }
        if let Some(state) = &mut model.0 {
            state.refresh_opacity(
                frame.age,
                life.state.as_ref().and_then(|life| life.despawn_time),
            );
            projection.0.pose = Some(state.view.clone());
        }
    }
}
impl AuthorityWorld {
    pub fn model_profiles(&self) -> &Profiles {
        self.world.resource::<Profiles>()
    }
    pub fn creature_models(
        &mut self,
        terrain: &mut Terrain,
        rules: Rules,
        frame: Frame,
        pass: Pass,
        creatures: Vec<crate::authority::Creature>,
    ) -> Result<Output, String> {
        let mut order = Vec::with_capacity(creatures.len());
        for (index, creature) in creatures.into_iter().enumerate() {
            order.push((creature.view.id, creature.body.is_none()));
            let entity = spawn_creature(&mut self.world, creature)?;
            self.world
                .entity_mut(entity)
                .insert(CreatureOrder(index as u64));
        }
        self.world.insert_resource(frame);
        self.world.insert_resource(rules);
        std::mem::swap(terrain, &mut self.world.resource_mut::<Terrain>());
        match pass {
            #[cfg(test)]
            Pass::All => self.world.run_schedule(ModelsStep),
            Pass::Fish => self.world.run_schedule(FishStep),
            Pass::Birds => self.world.run_schedule(BirdsStep),
            Pass::DeathSide { creature, attacker } => {
                self.world
                    .resource_mut::<DeathSides>()
                    .0
                    .push((creature, attacker));
                self.world.run_schedule(DeathSideStep);
            }
        }
        std::mem::swap(terrain, &mut self.world.resource_mut::<Terrain>());
        let mut creatures = Vec::with_capacity(order.len());
        for (id, cold) in order {
            let (mut creature, _) = take_creature(&mut self.world, id)?;
            if cold {
                creature.body = None;
            }
            creatures.push(creature);
        }
        Ok(Output {
            creatures,
            events: std::mem::take(&mut *self.world.resource_mut::<Events>()),
        })
    }
}
