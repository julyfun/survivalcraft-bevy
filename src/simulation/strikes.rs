//! Shared melee/projectile damage transactions on authoritative components.
use super::{entities::*, *};
use crate::combat as kernel;

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct StrikeStep;
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Commands;

/// Constructed by server-owned hit selection, never deserialized from a client.
pub struct Source {
    pub id: BodyId,
    pub mass: f32,
    pub name: String,
    pub verbs: Vec<String>,
}
pub struct Request {
    pub target: BodyId,
    pub source: Option<Source>,
    pub power: f32,
    pub direction: Vec3,
    pub melee: bool,
    pub experience: bool,
}
#[derive(Resource)]
pub struct Policy {
    pub friendly_fire: bool,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            friendly_fire: true,
        }
    }
}
#[derive(Resource, Default)]
pub struct State(pub Option<kernel::Shared>);
#[derive(Resource, Default)]
pub struct Requests(pub Vec<Request>);
#[derive(Resource, Default)]
pub struct Events {
    pub results: Vec<Result<Option<Report>, String>>,
}
pub struct Report {
    pub outcome: kernel::Result,
    pub blocked: bool,
    pub health: f32,
    pub position: [f32; 3],
    pub clothing: Option<physiology::ClothingEffect>,
    pub clothing_random: Option<(PlayerId, crate::noise::Random)>,
    pub experience: Vec<Vec3>,
    pub save_requested: bool,
}
pub struct Batch {
    pub requests: Vec<Request>,
    pub policy: Policy,
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub creatures: Vec<crate::authority::Creature>,
}
pub struct Output {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub creatures: Vec<crate::authority::Creature>,
    pub events: Events,
}

pub fn configure(app: &mut App) {
    app.init_resource::<Policy>()
        .init_resource::<State>()
        .init_resource::<Requests>()
        .init_resource::<Events>()
        .init_schedule(StrikeStep)
        .add_systems(StrikeStep, process)
        .add_systems(
            AuthorityStep,
            process.in_set(Phase::Combat).in_set(Commands),
        );
}

/// Synchronous NPC hits do not consume actions queued for the combat phase.
pub(super) fn apply(world: &mut World, request: Request) -> Result<Option<Report>, String> {
    let pending = std::mem::take(&mut world.resource_mut::<Requests>().0);
    let previous = std::mem::take(&mut *world.resource_mut::<Events>());
    world.resource_mut::<Requests>().0.push(request);
    world.run_schedule(StrikeStep);
    let results = std::mem::take(&mut world.resource_mut::<Events>().results);
    world.resource_mut::<Requests>().0 = pending;
    *world.resource_mut::<Events>() = previous;
    results
        .into_iter()
        .next()
        .ok_or_else(|| "Immediate strike result is missing".to_owned())?
}

type TargetData = (
    &'static mut PhysicalBody,
    &'static mut Life,
    Option<&'static CreatureIdentity>,
    Option<&'static CharacterValues>,
    Option<&'static mut Equipment>,
    Option<&'static mut Conditions>,
    Option<&'static Metabolism>,
    Option<&'static mut PlayerProjection>,
    Option<&'static BodyPending>,
);

#[derive(bevy::ecs::system::SystemParam)]
struct Context<'w> {
    frame: Res<'w, Frame>,
    rules: Res<'w, Rules>,
    policy: Res<'w, Policy>,
    metadata: Res<'w, crate::health::Profiles>,
    identities: Res<'w, Identities>,
}

fn process(
    mut requests: ResMut<Requests>,
    mut events: ResMut<Events>,
    mut state: ResMut<State>,
    mut targets: Query<TargetData>,
    context: Context,
) {
    let Context {
        frame,
        rules,
        policy,
        metadata,
        identities,
    } = context;
    events.results.clear();
    for request in requests.0.drain(..) {
        let result = (|| -> Result<Option<Report>, String> {
            if !request.power.is_finite() || !request.direction.is_finite() {
                return Err("Strike power and direction must be finite".into());
            }
            if let Some(source) = &request.source
                && (!source.mass.is_finite() || source.mass <= 0. || source.verbs.is_empty())
            {
                return Err("Strike source mass or death verbs are invalid".into());
            }
            let entity = match request.target {
                BodyId::Player(id) => identities.players.get(&id),
                BodyId::Creature(id) => identities.creatures.get(&id),
            };
            let Some(&entity) = entity else {
                return Ok(None);
            };
            let (
                mut physical,
                mut health,
                creature,
                values,
                mut equipment,
                mut conditions,
                metabolism,
                mut projection,
                pending,
            ) = targets
                .get_mut(entity)
                .map_err(|_| "Strike target components are missing")?;
            if pending.is_some() {
                return Ok(None);
            }
            let player = matches!(request.target, BodyId::Player(_));
            let template = if player {
                if values.is_none()
                    || equipment.is_none()
                    || conditions.is_none()
                    || metabolism.is_none()
                    || projection.is_none()
                {
                    return Err("Strike player components are missing".into());
                }
                "Player"
            } else {
                &creature.ok_or("Strike creature identity is missing")?.model
            };
            let resilience = metadata.get(template).attack;
            if !resilience.is_finite() || resilience <= 0. {
                return Err("Strike target resilience must be finite and positive".into());
            }
            let shared = state
                .0
                .get_or_insert_with(|| kernel::Shared::new(rules.seed));
            let blocked = player
                && request
                    .source
                    .as_ref()
                    .is_some_and(|source| matches!(source.id, BodyId::Player(_)))
                && (!shared.friendly_fire || !policy.friendly_fire);
            let mut report = Report {
                outcome: kernel::Result::default(),
                blocked,
                health: health.health,
                position: physical.body.position,
                clothing: None,
                clothing_random: None,
                experience: Vec::new(),
                save_requested: false,
            };
            if blocked {
                return Ok(Some(report));
            }
            let mut power = request.power;
            if power > 0.
                && let BodyId::Player(id) = request.target
            {
                let equipment = equipment
                    .as_deref_mut()
                    .ok_or("Strike equipment is missing")?;
                let clothing = equipment
                    .clothing
                    .as_mut()
                    .ok_or("Strike clothing is missing")?;
                let (remaining, effects) = clothing.armor(power, !rules.survival);
                report.clothing_random = Some((id, clothing.random.clone()));
                report.clothing = Some(physiology::ClothingEffect {
                    player: id,
                    position: physical.body.position,
                    effects,
                });
                equipment.clothes = (&*clothing).into();
                power = remaining
                    / conditions
                        .as_deref()
                        .ok_or("Strike conditions are missing")?
                        .level_factors(
                            values.ok_or("Strike character values are missing")?,
                            equipment,
                            metabolism.ok_or("Strike metabolism is missing")?,
                            rules.mode,
                        )
                        .resilience;
            }
            let invulnerable = player && !rules.survival;
            let mut target = kernel::Target {
                health: health.health,
                invulnerable,
                resilience,
                mass: physical.body.profile.mass,
                impulse: Vec3::from_array(physical.body.total_impulse),
                stun: physical.body.stun_time,
                cause: None,
            };
            let outcome = kernel::attack(
                &mut shared.random,
                &mut target,
                &kernel::Strike {
                    power,
                    melee: request.melee,
                    direction: request.direction,
                    attacker: request.source.as_ref().map(|source| kernel::Attacker {
                        mass: source.mass,
                        name: &source.name,
                        verbs: &source.verbs,
                    }),
                    friendly_disabled: false,
                },
            );
            life::injure(
                &mut health,
                power / resilience,
                invulnerable,
                false,
                target.cause.as_deref().unwrap_or(""),
            );
            if outcome.attacked && player {
                let conditions = conditions
                    .as_deref_mut()
                    .ok_or("Strike conditions are missing")?;
                report.save_requested |=
                    rest::attacked(conditions, physical.body.position, frame.game_time);
                projection
                    .as_deref_mut()
                    .ok_or("Strike sleep projection is missing")?
                    .0
                    .sleep = conditions.sleep_view(frame.age);
            }
            physical.body.total_impulse = target.impulse.to_array();
            physical.body.stun_time = target.stun;
            if outcome.killed && request.experience {
                let encoded = match request.target {
                    BodyId::Player(id) => id << 1,
                    BodyId::Creature(id) => (id << 1) | 1,
                };
                let life = health
                    .state
                    .as_mut()
                    .ok_or("Strike life state is missing")?;
                let random = life.drop_random.get_or_insert_with(|| {
                    crate::noise::Random::new(
                        rules.seed ^ encoded as u32 ^ frame.tick as u32 ^ 0x44454144,
                    )
                });
                report.experience = kernel::experience(random, resilience);
            }
            report.outcome = outcome;
            report.health = health.health;
            Ok(Some(report))
        })();
        let failed = result.is_err();
        events.results.push(result);
        if failed {
            break;
        }
    }
}

struct HitValue {
    seed: u32,
    position: Vec3,
    velocity: Vec3,
    text: String,
}
fn emit_hit_value(
    In(input): In<HitValue>,
    clock: Res<timeflow::WorldTime>,
    mut state: ResMut<State>,
) -> crate::hit_values::Emission {
    let shared = state
        .0
        .get_or_insert_with(|| kernel::Shared::new(input.seed));
    crate::hit_values::Emission::new(
        input.position,
        input.velocity,
        input.text,
        clock.calendar.game_time,
        &mut shared.particles,
    )
}
impl AuthorityWorld {
    pub fn hit_value(
        &mut self,
        seed: u32,
        position: Vec3,
        velocity: Vec3,
        text: String,
    ) -> Result<crate::hit_values::Emission, String> {
        self.world
            .run_system_cached_with(
                emit_hit_value,
                HitValue {
                    seed,
                    position,
                    velocity,
                    text,
                },
            )
            .map_err(|error| format!("Hit-value system failed: {error}"))
    }
    pub fn combat_state(&self) -> &Option<kernel::Shared> {
        &self.world.resource::<State>().0
    }
    pub fn combat_state_mut(
        &mut self,
    ) -> bevy::ecs::change_detection::Mut<'_, Option<kernel::Shared>> {
        self.world
            .resource_mut::<State>()
            .map_unchanged(|state| &mut state.0)
    }

    pub fn strike(&mut self, rules: Rules, frame: Frame, batch: Batch) -> Result<Output, String> {
        let players: Vec<_> = batch.players.keys().copied().collect();
        let creatures: Vec<_> = batch.creatures.iter().map(|c| c.view.id).collect();
        let cold_players: BTreeSet<_> = batch
            .players
            .iter()
            .filter_map(|(&id, actor)| actor.body.is_none().then_some(id))
            .collect();
        let cold_creatures: BTreeSet<_> = batch
            .creatures
            .iter()
            .filter_map(|c| c.body.is_none().then_some(c.view.id))
            .collect();
        for actor in batch.players.into_values() {
            spawn_player(&mut self.world, actor, true)?;
        }
        for creature in batch.creatures {
            spawn_creature(&mut self.world, creature)?;
        }
        self.world.insert_resource(frame);
        self.world.insert_resource(rules);
        self.world.insert_resource(batch.policy);
        self.world.resource_mut::<Requests>().0 = batch.requests;
        self.world.run_schedule(StrikeStep);
        let mut actors = BTreeMap::new();
        for id in players {
            let (mut actor, _) = take_player(&mut self.world, id)?;
            if cold_players.contains(&id) {
                actor.body = None;
            }
            actors.insert(id, actor);
        }
        let mut residents = Vec::with_capacity(creatures.len());
        for id in creatures {
            let (mut creature, _) = take_creature(&mut self.world, id)?;
            if cold_creatures.contains(&id) {
                creature.body = None;
            }
            residents.push(creature);
        }
        Ok(Output {
            players: actors,
            creatures: residents,
            events: std::mem::take(&mut *self.world.resource_mut::<Events>()),
        })
    }
}

#[cfg(test)]
#[path = "strikes_tests.rs"]
mod tests;
