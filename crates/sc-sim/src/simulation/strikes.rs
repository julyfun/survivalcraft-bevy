//! Shared melee/projectile damage transactions on authoritative components.
use super::{entities::*, *};
use sc_world::combat as kernel;

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct StrikeStep;
#[cfg(test)]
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
    pub experience: Vec<Vec3>,
    pub save_requested: bool,
}
pub struct Batch {
    pub requests: Vec<Request>,
    pub policy: Policy,
    pub players: players::Input,
    pub creatures: residents::CreatureInput,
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
        .add_systems(StrikeStep, process);
    #[cfg(test)]
    app.add_systems(
        AuthorityStep,
        process.in_set(FixturePhase::Combat).in_set(Commands),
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
    Option<&'static mut CharacterValues>,
    Option<&'static mut Equipment>,
    Option<&'static mut Conditions>,
    Option<&'static Metabolism>,
    Option<&'static mut PlayerProjection>,
    Option<&'static BodyPending>,
    Has<boat::Boat>,
);

#[derive(bevy::ecs::system::SystemParam)]
struct Context<'w> {
    frame: Res<'w, Frame>,
    rules: Res<'w, Rules>,
    policy: Res<'w, Policy>,
    population: ResMut<'w, villagers::Population>,
    catalog: Res<'w, Catalog>,
    identities: Res<'w, Identities>,
}

fn process(
    mut damage: life::Damage,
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
        mut population,
        catalog,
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
                mut values,
                mut equipment,
                mut conditions,
                metabolism,
                mut projection,
                pending,
                boat,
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
            let shared = state
                .0
                .get_or_insert_with(|| kernel::Shared::new(rules.seed));
            let blocked = match (request.source.as_ref().map(|s| s.id), request.target) {
                (Some(BodyId::Player(a)), BodyId::Player(b)) => {
                    // PvP settings govern human duels. Factions govern allied NPCs.
                    population.allies(a, b)
                        || (players::HUMAN_IDS.contains(&a)
                            && players::HUMAN_IDS.contains(&b)
                            && (!shared.friendly_fire || !policy.friendly_fire))
                }
                _ => false,
            };
            let mut report = Report {
                outcome: kernel::Result::default(),
                blocked,
                health: health.health,
                position: physical.body.position,
                clothing: None,
                experience: Vec::new(),
                save_requested: false,
            };
            if let BodyId::Creature(id) = request.target
                && let Some(profile) = catalog.creatures.damage_of(template)
            {
                damage.apply(
                    id,
                    &physical.body,
                    &mut health.health,
                    request.power.max(0.) / profile.attack,
                    profile,
                    boat,
                );
                report.outcome.damage = (report.health - health.health) * profile.attack;
                report.health = health.health;
                return Ok(Some(report));
            }
            if blocked {
                return Ok(Some(report));
            }
            let profile = catalog.creatures.health_of(template);
            let resilience = profile.attack;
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
                            values
                                .as_deref()
                                .ok_or("Strike character values are missing")?,
                            equipment,
                            metabolism.ok_or("Strike metabolism is missing")?,
                            rules.damage_mode(id),
                        )
                        .resilience;
            }
            let invulnerable = life::invulnerable(request.target, rules.survival);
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
            if request.power > 0.
                && let Some(source) = &request.source
                && let BodyId::Player(victim) = request.target
            {
                population.attacked(victim, source.id, Vec3::from_array(report.position),frame.age);
                if health.health < report.health && let Some(values) = values.as_deref_mut() {
                    values.statistics.hits_received += 1;
                }
            }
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
                    sc_core::noise::Random::new(
                        rules.seed ^ encoded as u32 ^ frame.tick as u32 ^ 0x44454144,
                    )
                });
                report.experience = kernel::experience(random, resilience);
            }
            report.outcome = outcome;
            report.health = health.health;
            if report.outcome.killed
                && let Some(Source {
                    id: BodyId::Player(id),
                    ..
                }) = &request.source
                && let Some(entity) = identities.players.get(id)
                && let Ok((_, _, _, Some(mut attacker), ..)) = targets.get_mut(*entity)
            {
                use sc_world::health::Category;
                let stats = &mut attacker.statistics;
                let kills = if player {
                    &mut stats.player_kills
                } else {
                    match profile.category {
                        Category::Land => &mut stats.land_kills,
                        Category::Water => &mut stats.water_kills,
                        Category::Air => &mut stats.air_kills,
                    }
                };
                *kills += 1;
            }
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
) -> sc_world::hit_values::Emission {
    let shared = state
        .0
        .get_or_insert_with(|| kernel::Shared::new(input.seed));
    sc_world::hit_values::Emission::new(
        input.position,
        input.velocity,
        input.text,
        clock.calendar.game_time,
        &mut shared.particles,
    )
}

pub(super) fn publish_hit_value(
    world: &mut World,
    seed: u32,
    position: Vec3,
    velocity: Vec3,
    text: String,
) -> Result<(), String> {
    let value = world
        .run_system_cached_with(
            emit_hit_value,
            HitValue {
                seed,
                position,
                velocity,
                text,
            },
        )
        .map_err(|error| format!("Hit-value system failed: {error}"))?;
    effects::broadcast(world, sc_world::protocol::ServerMessage::HitValue(value));
    Ok(())
}

pub(super) fn publish_report(world: &mut World, report: &mut Report) -> Result<(), String> {
    let clothing_result = report
        .clothing
        .take()
        .map_or(Ok(()), |change| effects::publish_clothing(world, change));
    world
        .resource_mut::<SaveRequest>()
        .record(report.save_requested);
    clothing_result
}

pub(super) struct Impact {
    pub source: BodyId,
    pub target: BodyId,
    pub source_position: Vec3,
    pub source_velocity: Vec3,
    pub point: Vec3,
    pub direction: Vec3,
}

pub(super) fn publish_impact(
    world: &mut World,
    impact: Impact,
    report: &Report,
) -> Result<(), String> {
    let seed = world.resource::<Rules>().seed;
    if report.outcome.attacked
        && let BodyId::Creature(creature) = impact.target
    {
        let frame = brains::body_frame(world, impact.source);
        reactions::publish_resident(
            world,
            reactions::Operation::Attacked {
                creature,
                attacker: impact.source,
                position: impact.source_position,
                frame,
            },
        )?;
    }
    if let Some(pitch) = report.outcome.body_pitch {
        effects::publish_body_hit(world, seed, pitch, Vec3::from_array(report.position))?;
    }
    if matches!(impact.source, BodyId::Player(_)) && report.outcome.damage > 0. {
        publish_hit_value(
            world,
            seed,
            impact.point + 0.75 * impact.direction,
            impact.direction + impact.source_velocity,
            format!("{:.0}", -report.outcome.damage),
        )?;
    }
    Ok(())
}

pub(super) fn publish_kill(
    world: &mut World,
    target: BodyId,
    attacker_center: Vec3,
    report: Report,
) -> Result<(), String> {
    if let BodyId::Creature(creature) = target {
        models::apply_death_side(world, creature, attacker_center)?;
    }
    let time = world.resource::<timeflow::WorldTime>().elapsed;
    for velocity in report.experience {
        items::spawn_pickable(
            world,
            248,
            1,
            report.position,
            Some(velocity.to_array()),
            None,
            time,
        );
    }
    Ok(())
}

impl AuthorityWorld {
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

    fn run_strikes(
        &mut self,
        rules: Rules,
        frame: Frame,
        requests: Vec<Request>,
        policy: Policy,
    ) -> Events {
        self.world.insert_resource(rules);
        self.world.insert_resource(frame);
        self.world.insert_resource(policy);
        self.world.resource_mut::<Requests>().0 = requests;
        self.world.run_schedule(StrikeStep);
        std::mem::take(&mut *self.world.resource_mut::<Events>())
    }

    pub fn strike(&mut self, rules: Rules, frame: Frame, batch: Batch) -> Result<Output, String> {
        let cohort = self.enter_players(batch.players)?;
        let (cohort, residents) =
            self.enter_creatures_with_players(cohort, batch.creatures, false)?;
        let events = self.run_strikes(rules, frame, batch.requests, batch.policy);
        let players = self.finish_players(cohort, true)?;
        let creatures = self.finish_creatures(residents, true, false)?;
        Ok(Output {
            players,
            creatures,
            events,
        })
    }
}

#[cfg(test)]
#[path = "strikes_tests.rs"]
mod tests;
