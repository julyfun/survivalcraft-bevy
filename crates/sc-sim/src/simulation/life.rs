//! Health and death transactions operate on shared Life components. The scalar
//! rules remain in health; network, audio and pickable creation consume effects.
use super::{entities::*, *};
use sc_world::health::{Context, Effect};

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct LifeStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct PendingDeathsStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct InjuryStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct HealthEffectsStep;

pub struct LootDrop {
    pub value: u32,
    pub position: [f32; 3],
}

pub struct Injury {
    pub target: BodyId,
    pub amount: f32,
    pub ignore: bool,
    pub cause: String,
}
#[derive(Resource, Default)]
pub struct Injuries(pub Vec<Injury>);

pub enum PlayerEffect {
    Drop {
        value: u32,
        count: u32,
        position: [f32; 3],
        velocity: [f32; 3],
    },
    Death(BodyId),
    Blast(sc_world::blast::Effect),
    ComeBack(PlayerId),
}
#[derive(Resource, Default)]
pub struct Events {
    pub players: Vec<PlayerEffect>,
    pub creature_deaths: Vec<BodyId>,
    pub creature_pains: Vec<u64>,
    pub remove: Vec<u64>,
    pub loot: Vec<LootDrop>,
    pub error: Option<String>,
}

pub enum Pass {
    Update,
    Finalize,
    Injury(Injury),
}
impl Pass {
    pub(super) fn publishes_health_effects(&self) -> bool {
        match self {
            Self::Update | Self::Finalize => true,
            Self::Injury(_) => false,
        }
    }
}
pub struct Batch {
    pub pass: Pass,
    pub players: players::Input,
    pub creatures: residents::CreatureInput,
}
pub struct Output {
    pub creatures: Vec<crate::authority::Creature>,
    pub events: Events,
}

pub fn configure(app: &mut App) {
    app.init_resource::<Events>()
        .init_resource::<Injuries>()
        .init_schedule(LifeStep)
        .init_schedule(PendingDeathsStep)
        .init_schedule(InjuryStep)
        .init_schedule(HealthEffectsStep)
        .add_systems(
            LifeStep,
            (
                clear_events,
                update_players,
                update_creatures,
                drop_creature_loot,
            )
                .chain(),
        )
        .add_systems(PendingDeathsStep, (clear_events, finalize_deaths).chain())
        .add_systems(InjuryStep, (clear_events, apply_injuries).chain())
        .add_systems(
            HealthEffectsStep,
            (
                items::spawn_corpse_loot,
                items::flush_pending,
                publish_health_effects,
            )
                .chain(),
        );
    #[cfg(test)]
    app.add_systems(
        AuthorityStep,
        (
            clear_events,
            apply_injuries,
            finalize_deaths,
            update_players,
            update_creatures,
            drop_creature_loot,
        )
            .chain()
            .in_set(FixturePhase::Life),
    );
}

fn clear_events(mut events: ResMut<Events>) {
    *events = Events::default();
}

fn run_schedule(world: &mut World, pass: Pass) {
    match pass {
        Pass::Update => world.run_schedule(LifeStep),
        Pass::Finalize => world.run_schedule(PendingDeathsStep),
        Pass::Injury(injury) => {
            world.resource_mut::<Injuries>().0.push(injury);
            world.run_schedule(InjuryStep);
        }
    }
}

pub(super) fn update(world: &mut World, pass: Pass) -> Result<(), String> {
    if matches!(pass, Pass::Finalize)
        && !world
            .resource::<Identities>()
            .players
            .values()
            .any(|&entity| {
                world.get::<Life>(entity).is_some_and(|life| {
                    life.health <= 0. && life.state.as_ref().is_none_or(|s| s.death_tick.is_none())
                })
            })
    {
        return Ok(());
    }
    residents::set_creature_order(world, false)?;
    run_schedule(world, pass);
    world
        .resource_mut::<residents::Registry>()
        .0
        .sort_unstable();
    world.run_schedule(HealthEffectsStep);
    let events = std::mem::take(&mut *world.resource_mut::<Events>());
    let result = events.error.map_or_else(
        || {
            for creature in events.creature_pains {
                reactions::publish_resident(
                    world,
                    reactions::Operation::Voice {
                        creature,
                        call: crate::creature_reactions::VoiceCall::Pain,
                    },
                )?;
            }
            for &id in &events.remove {
                let id = BodyId::Creature(id);
                let last = brains::body_frame(world, id);
                reactions::publish_resident(world, reactions::Operation::Removed { id, last })?;
            }
            Ok(())
        },
        Err,
    );
    for id in events.remove {
        residents::remove_creature(world, id);
    }
    result
}

impl AuthorityWorld {
    pub fn life(&mut self, rules: Rules, frame: Frame, batch: Batch) -> Result<Output, String> {
        let preserve_uninitialized = !batch.pass.publishes_health_effects();
        let cohort = self.enter_players(batch.players)?;
        let (cohort, residents) =
            self.enter_creatures_with_players(cohort, batch.creatures, false)?;
        self.world.insert_resource(frame);
        self.world.insert_resource(rules);
        run_schedule(&mut self.world, batch.pass);
        self.finish_players(cohort, preserve_uninitialized)?;
        let creatures = self.finish_creatures(residents, preserve_uninitialized, true)?;
        if !preserve_uninitialized {
            self.world.run_schedule(HealthEffectsStep);
        }
        let events = std::mem::take(&mut *self.world.resource_mut::<Events>());
        Ok(Output { creatures, events })
    }
}

fn publish_health_effects(
    mut events: ResMut<Events>,
    identities: Res<Identities>,
    rules: Res<Rules>,
    bodies: Query<&PhysicalBody>,
    audience: effects::Audience,
    mut outbox: ResMut<effects::Outbox>,
    mut sequence: ResMut<effects::VisualSequence>,
) {
    let mut error = None;
    let mut emit = |id, outbox: &mut effects::Outbox| {
        let entity = match id {
            BodyId::Player(id) => identities.players.get(&id),
            BodyId::Creature(id) => identities.creatures.get(&id),
        };
        let Some(physical) = entity.and_then(|&entity| bodies.get(entity).ok()) else {
            error = Some("Dead entity body is missing".into());
            return;
        };
        let body = &physical.body;
        let position =
            (Vec3::from_array(body.position) + Vec3::Y * (body.height() / 2.)).to_array();
        let serial = sequence.allocate();
        audience.blast(
            outbox,
            sc_world::blast::Effect::DeathParticles {
                position,
                size: body.profile.size[0],
                serial,
                seed: rules.seed ^ serial as u32 ^ 0x4b494c4c,
            },
        );
    };
    for effect in events.players.drain(..) {
        match effect {
            PlayerEffect::Death(id) => emit(id, &mut outbox),
            PlayerEffect::Blast(effect) => audience.blast(&mut outbox, effect),
            PlayerEffect::ComeBack(id) => outbox.0.push((
                id,
                sc_world::protocol::ServerMessage::VitalNotice {
                    text: "Come back!".into(),
                    blinking: true,
                    notify: false,
                },
            )),
            PlayerEffect::Drop { .. } => {}
        }
    }
    for id in events.creature_deaths.drain(..) {
        emit(id, &mut outbox);
    }
    events.error = events.error.take().or(error);
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Damage<'w, 's> {
    commands: Commands<'w, 's>,
    riders: Query<'w, 's, (Entity, &'static riding::Rider)>,
}

impl Damage<'_, '_> {
    pub(super) fn apply(
        &mut self,
        id: u64,
        body: &sc_world::locomotion::Body,
        health: &mut f32,
        amount: f32,
        profile: &sc_world::health::Damage,
        boat: bool,
    ) {
        let before = *health;
        *health = (before - amount).max(0.);
        let destroyed = *health <= 0.;
        if destroyed || (boat && boat::submerged(body)) {
            for (entity, rider) in &self.riders {
                if rider.mount == id {
                    self.commands.entity(entity).remove::<riding::Rider>();
                }
            }
        }
        let sinking =
            boat && body.immersion_factor > 0. && boat::stage(*health) > boat::stage(before);
        if !destroyed && !sinking {
            return;
        }
        let position = Vec3::from_array(body.position);
        let destruction = destroyed.then(|| profile.destruction_sound.clone());
        self.commands.queue(move |world: &mut World| {
            if !world.resource::<Identities>().creatures.contains_key(&id) {
                return;
            }
            if destroyed {
                residents::remove_creature(world, id);
            }
            let seed = world.resource::<Rules>().seed;
            let clock = world.resource::<Frame>().game_time;
            let audio = effects::material_state(world, seed);
            let sinking_sound =
                sinking.then(|| audio.fixed("Audio/Sinking".into(), 1., 0., position, 4., clock));
            let breaking_sound = destruction
                .and_then(|directory| audio.select(&directory, 1., 0., position, 4., clock));
            for sound in sinking_sound.into_iter().chain(breaking_sound) {
                if let Err(error) = effects::publish_material(world, sound, true) {
                    world.resource_mut::<Events>().error = Some(error);
                }
            }
        });
    }
}
#[derive(bevy::ecs::system::SystemParam)]
struct DamageTargets<'w, 's> {
    damage: Damage<'w, 's>,
    catalog: Res<'w, Catalog>,
    bodies: Query<
        'w,
        's,
        (
            &'static CreatureIdentity,
            &'static PhysicalBody,
            Has<boat::Boat>,
        ),
    >,
    identities: Res<'w, Identities>,
    lives: Query<'w, 's, &'static mut Life>,
}

impl DamageTargets<'_, '_> {
    fn apply(&mut self, request: &Injury, survival: bool) -> bool {
        let entity = match request.target {
            BodyId::Player(id) => self.identities.players.get(&id),
            BodyId::Creature(id) => self.identities.creatures.get(&id),
        };
        // A delayed hit can outlive its target.
        let Some(&entity) = entity else { return false };
        let Ok(mut life) = self.lives.get_mut(entity) else {
            return false;
        };
        if let BodyId::Creature(id) = request.target
            && let Ok((kind, physical, boat)) = self.bodies.get(entity)
            && let Some(profile) = self.catalog.creatures.damage_of(&kind.model)
        {
            self.damage.apply(
                id,
                &physical.body,
                &mut life.health,
                request.amount.max(0.),
                profile,
                boat,
            );
            return true;
        }
        injure(
            &mut life,
            request.amount,
            invulnerable(request.target, survival),
            request.ignore,
            &request.cause,
        );
        true
    }
}

fn apply_injuries(mut requests: ResMut<Injuries>, rules: Res<Rules>, mut targets: DamageTargets) {
    for request in requests.0.drain(..) {
        targets.apply(&request, rules.survival);
    }
}

fn apply_immediate_injury(
    In((injury, survival)): In<(Injury, bool)>,
    mut targets: DamageTargets,
) -> bool {
    targets.apply(&injury, survival)
}

pub(super) fn injure_resident(
    world: &mut World,
    injury: Injury,
    survival: bool,
) -> Result<(), String> {
    let affected = world
        .run_system_cached_with(apply_immediate_injury, (injury, survival))
        .map_err(|error| format!("Damage system failed: {error}"))?;
    if affected {
        world
            .resource_mut::<residents::Registry>()
            .0
            .sort_unstable();
    }
    Ok(())
}

impl AuthorityWorld {
    pub fn choke_player(&mut self, player: PlayerId) -> Result<(), String> {
        let survival = self.survival();
        let result = injure_resident(
            &mut self.world,
            Injury {
                target: BodyId::Player(player),
                amount: 0.1,
                ignore: true,
                cause: "Choked".into(),
            },
            survival,
        );
        self.request_save(true);
        result
    }

    pub fn injure_resident(&mut self, injury: Injury, survival: bool) -> Result<(), String> {
        injure_resident(&mut self.world, injury, survival)
    }
}

pub(super) fn invulnerable(target: BodyId, survival: bool) -> bool {
    !survival && matches!(target, BodyId::Player(id) if players::HUMAN_IDS.contains(&id))
}

impl Rules {
    // Creative level factors give infinite resilience, even before the injury gate.
    pub(super) fn damage_mode(&self, id: PlayerId) -> u8 {
        use sc_world::world_rules::Mode;
        if self.mode == Mode::Creative as u8 && !players::HUMAN_IDS.contains(&id) {
            Mode::Survival as u8
        } else {
            self.mode
        }
    }
}

pub(super) fn injure(life: &mut Life, amount: f32, invulnerable: bool, ignore: bool, cause: &str) {
    let state = life.state.get_or_insert_with(|| sc_world::health::State {
        last: life.health,
        ..Default::default()
    });
    state.injure(&mut life.health, amount, invulnerable, ignore, cause);
}

fn context(
    terrain: &Terrain,
    frame: &Frame,
    body: &sc_world::locomotion::Body,
    eye_y: f32,
    burning: bool,
) -> Context {
    let feet = Vec3::from_array(body.position);
    let eye = IVec3::new(
        feet.x.floor() as i32,
        eye_y.floor() as i32,
        feet.z.floor() as i32,
    );
    Context {
        time: frame.game_time,
        age: frame.age,
        dt: frame.dt,
        age_delta: frame.dt,
        player: false,
        mode: 2,
        food: 0.,
        sleep: 0.,
        resilience: 1.,
        invulnerable: false,
        y: feet.y,
        eye_fluid: sc_world::fluids::max_level(terrain.get(eye)).is_some(),
        immersion: body.immersion_factor,
        magma: body.immersion_fluid == Some(92),
        embedded: body.embedded_in_ice(),
        crushed: body.crushed,
        collision: body.motion.collision[1],
        standing: body.standing,
        standing_body: body.standing_body.is_some(),
        burning,
    }
}

type PlayerData = (
    Entity,
    &'static Identity,
    &'static PhysicalBody,
    &'static mut Life,
    &'static mut CharacterValues,
    &'static mut Conditions,
    &'static Metabolism,
    &'static mut Equipment,
    &'static mut Actions,
    &'static mut PlayerProjection,
);

fn mark_dead(
    frame: &Frame,
    day: f64,
    life: &mut Life,
    values: &mut CharacterValues,
    actions: &mut Actions,
    projection: &mut PlayerProjection,
    pending: bool,
) {
    let state = life.state.get_or_insert_with(Default::default);
    if state.death_tick.is_none() {
        state.death_tick = Some(frame.tick);
        values.statistics.highest_level = values.statistics.highest_level.max(values.level);
        values.deaths.push(sc_world::player_statistics::Death {
            day,
            cause: state.cause.clone(),
        });
        values.level = (values.level / 2.).floor().max(1.);
        projection.0.mining = None;
        actions.open_bench = None;
        actions.crossbow_drag = None;
        actions.inspecting_stats = false;
    }
    if pending {
        state.death_time = Some(frame.age);
        state.last = 0.;
    }
}

fn drop_player(
    id: u64,
    body: &PhysicalBody,
    life: &mut Life,
    equipment: &mut Equipment,
    rules: &Rules,
    frame: &Frame,
    catalog: &Catalog,
) -> Vec<PlayerEffect> {
    let (min, max) = body.body.bounds();
    let position = ((min + max) / 2.).to_array();
    let state = life.state.get_or_insert_with(Default::default);
    let random = state.drop_random.get_or_insert_with(|| {
        sc_core::noise::Random::new(rules.seed ^ id as u32 ^ frame.tick as u32 ^ 0x44454144)
    });
    let mut clothing_random =
        sc_core::noise::Random::new(rules.seed ^ id as u32 ^ frame.tick as u32 ^ 0x434c4f54);
    let drops = crate::health_server::PlayerInventories {
        active: &mut equipment.inventory,
        inactive: equipment
            .inactive_inventory
            .as_mut()
            .map(|other| &mut other.inventory),
        crafting: &mut equipment.personal_crafting,
        clothing: equipment.clothing.as_mut(),
    }
    .drop_all(catalog, random, &mut clothing_random);
    if let Some(clothing) = &equipment.clothing {
        equipment.clothes = clothing.into();
    }
    drops
        .into_iter()
        .map(|(slot, velocity)| PlayerEffect::Drop {
            value: slot.value,
            count: slot.count,
            position,
            velocity,
        })
        .chain(std::iter::once(PlayerEffect::Death(BodyId::Player(id))))
        .collect()
}

fn finalize_deaths(
    frame: Res<Frame>,
    time: Res<timeflow::WorldTime>,
    rules: Res<Rules>,
    catalog: Res<Catalog>,
    mut players: Query<PlayerData>,
    mut events: ResMut<Events>,
) {
    let mut ids: Vec<_> = players
        .iter()
        .filter_map(|(e, id, _, life, ..)| {
            (life.health <= 0. && life.state.as_ref().is_none_or(|s| s.death_tick.is_none()))
                .then_some((id.id, e))
        })
        .collect();
    ids.sort_by_key(|(id, _)| *id);
    for (_, entity) in ids {
        let Ok((
            _,
            identity,
            body,
            mut life,
            mut values,
            _,
            _,
            mut equipment,
            mut actions,
            mut projection,
        )) = players.get_mut(entity)
        else {
            continue;
        };
        let BodyId::Player(id) = identity.id else {
            continue;
        };
        mark_dead(
            &frame,
            time.calendar.view(frame.age).day,
            &mut life,
            &mut values,
            &mut actions,
            &mut projection,
            true,
        );
        events.players.extend(drop_player(
            id,
            body,
            &mut life,
            &mut equipment,
            &rules,
            &frame,
            &catalog,
        ));
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct Environment<'w> {
    terrain: Res<'w, Terrain>,
    frame: Res<'w, Frame>,
    rules: Res<'w, Rules>,
    catalog: Res<'w, Catalog>,
}
fn update_players(
    environment: Environment,
    time: Res<timeflow::WorldTime>,
    mut players: Query<PlayerData, (With<Simulated>, Without<BodyPending>)>,
    fires: Query<&ignition::BodyFire>,
    mut events: ResMut<Events>,
) {
    let Environment {
        terrain,
        frame,
        rules,
        catalog,
    } = environment;
    let mut ids: Vec<_> = players.iter().map(|(e, id, ..)| (id.id, e)).collect();
    ids.sort_by_key(|(id, _)| *id);
    for (_, entity) in ids {
        let Ok((
            _,
            identity,
            physical,
            mut life,
            mut values,
            mut conditions,
            metabolism,
            mut equipment,
            mut actions,
            mut projection,
        )) = players.get_mut(entity)
        else {
            continue;
        };
        let BodyId::Player(id) = identity.id else {
            continue;
        };
        let mut c = context(
            &terrain,
            &frame,
            &physical.body,
            physical.body.eye_with_yaw(values.yaw).y,
            fires.get(entity).is_ok_and(ignition::BodyFire::burning),
        );
        c.player = true;
        let mode = rules.damage_mode(id);
        c.mode = i32::from(mode);
        c.food = values.food;
        c.sleep = conditions.sleep.as_ref().map_or(0., |s| s.factor);
        c.resilience = conditions
            .calculate_level_factors(&values, &equipment, metabolism, mode)
            .resilience;
        c.invulnerable = invulnerable(identity.id, rules.survival);
        let life = &mut *life;
        let effects = life.state.get_or_insert_with(Default::default).update(
            &mut life.health,
            &mut life.air,
            catalog.creatures.health_of("Player"),
            &c,
        );
        if life.health <= 0. {
            mark_dead(
                &frame,
                time.calendar.view(frame.age).day,
                life,
                &mut values,
                &mut actions,
                &mut projection,
                false,
            );
        }
        projection.0.life = life.state.as_ref().map(|state| {
            let mut view = state.view(frame.tick);
            let (min, max) = physical.body.bounds();
            view.center = ((min + max) / 2.).to_array();
            view
        });
        for effect in effects {
            match effect {
                Effect::Death => events.players.extend(drop_player(
                    id,
                    physical,
                    life,
                    &mut equipment,
                    &rules,
                    &frame,
                    &catalog,
                )),
                Effect::ComeBack => events.players.push(PlayerEffect::ComeBack(id)),
                Effect::Pain => {
                    let (last, random) = conditions
                        .vital_sounds
                        .get_or_insert_with(|| (-1000., sc_core::noise::Random::new(id as u32)));
                    if c.time > *last + 1. {
                        *last = c.time;
                        events.players.push(PlayerEffect::Blast(
                            sc_world::blast::Effect::CreatureSound {
                                directory: sc_world::player_profile::voice(values.female)
                                    .pain
                                    .into(),
                                pitch: -0.1 + 0.2 * random.unit(),
                                position: physical.body.position,
                                minimum: 4.,
                            },
                        ));
                    }
                }
                Effect::Despawn => {} // Stable player identity owns its lifecycle.
            }
        }
    }
}

type WarmCreatures = (With<Simulated>, Without<BodyPending>);
type CreatureHealthData = (
    Entity,
    &'static Identity,
    &'static PhysicalBody,
    &'static CreatureIdentity,
    &'static mut Life,
    Has<boat::Boat>,
);
type CreatureLootData = (
    Entity,
    &'static Identity,
    &'static PhysicalBody,
    &'static CreatureIdentity,
    &'static Life,
    &'static mut CreatureBehavior,
);
fn update_creatures(
    mut damage: Damage,
    terrain: Res<Terrain>,
    frame: Res<Frame>,
    catalog: Res<Catalog>,
    fires: Query<&ignition::BodyFire>,
    mut creatures: Query<CreatureHealthData, WarmCreatures>,
    mut events: ResMut<Events>,
) {
    let mut ids: Vec<_> = creatures.iter().map(|(e, id, ..)| (id.id, e)).collect();
    ids.sort_by_key(|(id, _)| *id);
    for (_, entity) in ids {
        let Ok((_, identity, physical, creature, mut life, boat)) = creatures.get_mut(entity)
        else {
            continue;
        };
        let BodyId::Creature(id) = identity.id else {
            continue;
        };
        let body = &physical.body;
        let burning = fires.get(entity).is_ok_and(ignition::BodyFire::burning);
        if let Some(profile) = catalog.creatures.damage_of(&creature.model) {
            let mut amount = (body.motion.collision[1].abs() - profile.fall)
                .max(0.)
                .powi(2)
                / 15.;
            if body.crushed > 0. {
                amount += frame.dt;
            }
            if burning {
                amount += frame.dt / profile.fire;
            }
            if boat && boat::submerged(body) {
                amount += 0.005 * frame.dt;
            }
            damage.apply(id, body, &mut life.health, amount, profile, boat);
            continue;
        }
        let c = context(
            &terrain,
            &frame,
            body,
            body.position[1] + body.profile.size[1] * 0.95,
            burning,
        );
        let life = &mut *life;
        let state = life.state.get_or_insert_with(Default::default);
        let effects = state.update(
            &mut life.health,
            &mut life.air,
            catalog.creatures.health_of(&creature.model),
            &c,
        );
        state.air = life.air;
        if effects.contains(&Effect::Death) {
            events.creature_deaths.push(identity.id);
        }
        if effects.contains(&Effect::Pain) {
            events.creature_pains.push(id);
        }
        if effects.contains(&Effect::Despawn) {
            state.despawn_time.get_or_insert(frame.age);
        }
        if state.despawn_time.is_some_and(|t| frame.age >= t + 2.) {
            events.remove.push(id);
        }
    }
}

fn drop_creature_loot(
    frame: Res<Frame>,
    rules: Res<Rules>,
    catalog: Res<Catalog>,
    fires: Query<&ignition::BodyFire>,
    mut creatures: Query<CreatureLootData, WarmCreatures>,
    mut events: ResMut<Events>,
) {
    let mut drops = Vec::new();
    for (entity, identity, physical, creature, life, mut behavior) in &mut creatures {
        let Some(profile) = catalog.creatures.loot.get(&creature.model) else {
            continue;
        };
        let Some(life) = &life.state else {
            continue;
        };
        if life.death_time.is_none() {
            continue;
        }
        let BodyId::Creature(id) = identity.id else {
            continue;
        };
        let loot = behavior
            .loot
            .get_or_insert_with(|| sc_world::loot::State::new(rules.seed ^ id as u32 ^ 0x4c4f4f54));
        let items = loot.update(
            profile,
            frame.age,
            life.death_time,
            catalog.creatures.health_of(&creature.model).corpse,
            fires.get(entity).is_ok_and(|fire| fire.0.duration > 0.),
        );
        let (min, max) = physical.body.bounds();
        let position = ((min + max) / 2.).to_array();
        for value in items {
            drops.push((id, LootDrop { value, position }));
        }
    }
    drops.sort_by_key(|(id, _)| *id);
    events.loot.extend(drops.into_iter().map(|(_, drop)| drop));
}
