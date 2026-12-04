//! Health and death transactions operate on shared Life components. The scalar
//! rules remain in health; network, audio and pickable creation consume effects.
use super::{entities::*, *};
use crate::health::{Context, Effect, Profiles};

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct LifeStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct PendingDeathsStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct InjuryStep;

#[derive(Resource, Default)]
pub struct Burning(pub BTreeSet<BodyId>);
#[derive(Resource, Default)]
pub struct LootBurning(pub BTreeSet<BodyId>);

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
    Blast(crate::blast::Effect),
    ComeBack(PlayerId),
}
#[derive(Resource, Default)]
pub struct Events {
    pub players: Vec<PlayerEffect>,
    pub creature_deaths: Vec<BodyId>,
    pub creature_pains: Vec<u64>,
    pub remove: Vec<u64>,
    pub loot: Vec<LootDrop>,
}

pub enum Pass {
    Update,
    Finalize,
    Injury(Injury),
}
pub struct Batch {
    pub pass: Pass,
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub creatures: residents::CreatureInput,
    pub burning: BTreeSet<BodyId>,
    pub burning_loot: BTreeSet<BodyId>,
}
pub struct Output {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    #[cfg(test)]
    pub creatures: Vec<crate::authority::Creature>,
    pub events: Events,
}

pub fn configure(app: &mut App) {
    app.init_resource::<Burning>()
        .init_resource::<LootBurning>()
        .init_resource::<Events>()
        .init_resource::<Injuries>()
        .init_schedule(LifeStep)
        .init_schedule(PendingDeathsStep)
        .init_schedule(InjuryStep)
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
                .in_set(Phase::Life),
        );
}

fn clear_events(mut events: ResMut<Events>) {
    events.players.clear();
    events.creature_deaths.clear();
    events.creature_pains.clear();
    events.remove.clear();
    events.loot.clear();
}

fn apply_injuries(
    mut requests: ResMut<Injuries>,
    identities: Res<Identities>,
    rules: Res<Rules>,
    mut lives: Query<&mut Life>,
) {
    for request in requests.0.drain(..) {
        let entity = match request.target {
            BodyId::Player(id) => identities.players.get(&id),
            BodyId::Creature(id) => identities.creatures.get(&id),
        };
        let Some(&entity) = entity else {
            continue;
        }; // A delayed hit can outlive its target.
        let Ok(mut life) = lives.get_mut(entity) else {
            continue;
        };
        injure(
            &mut life,
            request.amount,
            matches!(request.target, BodyId::Player(_)) && !rules.survival,
            request.ignore,
            &request.cause,
        );
    }
}

pub(super) fn injure(life: &mut Life, amount: f32, invulnerable: bool, ignore: bool, cause: &str) {
    let state = life.state.get_or_insert_with(|| crate::health::State {
        last: life.health,
        ..Default::default()
    });
    state.injure(&mut life.health, amount, invulnerable, ignore, cause);
}

fn context(
    terrain: &Terrain,
    frame: &Frame,
    body: &crate::locomotion::Body,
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
        eye_fluid: crate::fluids::max_level(terrain.get(eye)).is_some(),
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
    life: &mut Life,
    values: &mut CharacterValues,
    actions: &mut Actions,
    projection: &mut PlayerProjection,
    pending: bool,
) {
    let state = life.state.get_or_insert_with(Default::default);
    if state.death_tick.is_none() {
        state.death_tick = Some(frame.tick);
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
        crate::noise::Random::new(rules.seed ^ id as u32 ^ frame.tick as u32 ^ 0x44454144)
    });
    let mut clothing_random =
        crate::noise::Random::new(rules.seed ^ id as u32 ^ frame.tick as u32 ^ 0x434c4f54);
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
    profiles: Res<'w, Profiles>,
    burning: Res<'w, Burning>,
    catalog: Res<'w, Catalog>,
}
fn update_players(
    environment: Environment,
    mut players: Query<PlayerData, With<Simulated>>,
    mut events: ResMut<Events>,
) {
    let Environment {
        terrain,
        frame,
        rules,
        profiles,
        burning,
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
            burning.0.contains(&identity.id),
        );
        c.player = true;
        c.mode = i32::from(rules.mode);
        c.food = values.food;
        c.sleep = conditions.sleep.as_ref().map_or(0., |s| s.factor);
        c.resilience = conditions
            .calculate_level_factors(&values, &equipment, metabolism, rules.mode)
            .resilience;
        c.invulnerable = !rules.survival;
        let life = &mut *life;
        let effects = life.state.get_or_insert_with(Default::default).update(
            &mut life.health,
            &mut life.air,
            profiles.get("Player"),
            &c,
        );
        if life.health <= 0. {
            mark_dead(
                &frame,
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
                        .get_or_insert_with(|| (-1000., crate::noise::Random::new(id as u32)));
                    if c.time > *last + 1. {
                        *last = c.time;
                        events.players.push(PlayerEffect::Blast(
                            crate::blast::Effect::CreatureSound {
                                directory: "Audio/Creatures/MalePain".into(),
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
);
type CreatureLootData = (
    &'static Identity,
    &'static PhysicalBody,
    &'static CreatureIdentity,
    &'static Life,
    &'static mut CreatureBehavior,
);
fn update_creatures(
    terrain: Res<Terrain>,
    frame: Res<Frame>,
    profiles: Res<Profiles>,
    burning: Res<Burning>,
    mut creatures: Query<CreatureHealthData, WarmCreatures>,
    mut events: ResMut<Events>,
) {
    let mut ids: Vec<_> = creatures.iter().map(|(e, id, ..)| (id.id, e)).collect();
    ids.sort_by_key(|(id, _)| *id);
    for (_, entity) in ids {
        let Ok((_, identity, physical, creature, mut life)) = creatures.get_mut(entity) else {
            continue;
        };
        let BodyId::Creature(id) = identity.id else {
            continue;
        };
        let body = &physical.body;
        let c = context(
            &terrain,
            &frame,
            body,
            body.position[1] + body.profile.size[1] * 0.95,
            burning.0.contains(&identity.id),
        );
        let life = &mut *life;
        let state = life.state.get_or_insert_with(Default::default);
        let effects = state.update(
            &mut life.health,
            &mut life.air,
            profiles.get(&creature.model),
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
    profiles: Res<crate::loot::Profiles>,
    health: Res<crate::health::Profiles>,
    burning: Res<LootBurning>,
    mut creatures: Query<CreatureLootData, WarmCreatures>,
    mut events: ResMut<Events>,
) {
    let mut drops = Vec::new();
    for (identity, physical, creature, life, mut behavior) in &mut creatures {
        let Some(profile) = profiles.get(&creature.model) else {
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
            .get_or_insert_with(|| crate::loot::State::new(rules.seed ^ id as u32 ^ 0x4c4f4f54));
        let items = loot.update(
            profile,
            frame.age,
            life.death_time,
            health.get(&creature.model).corpse,
            burning.0.contains(&identity.id),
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
