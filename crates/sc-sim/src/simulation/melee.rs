//! Server-validated melee commands retain source and target entities throughout
//! swing preparation, shared damage, kill statistics and active-item wear.
use super::{entities::*, *};
use sc_world::{
    combat,
    protocol::ServerMessage,
};

pub(super) fn player_miner(seed: u32, player: PlayerId) -> combat::Miner {
    combat::Miner::new(seed ^ player as u32 ^ 0x4d454c45)
}

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct MeleeStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct PrepareStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct FinishStep;

#[derive(Clone, Copy)]
pub struct Request {
    pub player: PlayerId,
    pub target: BodyId,
    pub point: Vec3,
    pub direction: Vec3,
}
#[derive(Resource, Default)]
pub struct Requests(pub Vec<Request>);
#[derive(Resource, Default)]
pub struct Events {
    pub results: Vec<Result<Report, String>>,
}
pub struct Attempt {
    pub swing: combat::Swing,
    pub item: u32,
    pub required_level: u32,
    pub source_position: Vec3,
    pub source_velocity: Vec3,
    pub source_center: Vec3,
    pub target_position: Vec3,
}
pub struct Report {
    pub request: Request,
    pub attempt: Option<Attempt>,
    pub damage: Option<strikes::Report>,
}
#[derive(Resource, Default)]
struct Active {
    request: Option<Request>,
    selected_body: bool,
    attempt: Option<Attempt>,
    strike: Option<strikes::Request>,
    damage: Option<strikes::Report>,
    error: Option<String>,
}
pub struct Batch {
    pub requests: Vec<Request>,
    pub players: players::Input,
    pub creatures: residents::CreatureInput,
    pub policy: strikes::Policy,
}
pub struct Output {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub creatures: Vec<crate::authority::Creature>,
    pub events: Events,
}

pub fn configure(app: &mut App) {
    app.init_resource::<Requests>()
        .init_resource::<Events>()
        .init_resource::<Active>()
        .init_schedule(MeleeStep)
        .init_schedule(PrepareStep)
        .init_schedule(FinishStep)
        .add_systems(MeleeStep, execute)
        .add_systems(PrepareStep, prepare)
        .add_systems(FinishStep, finish);
    #[cfg(test)]
    app.add_systems(
        AuthorityStep,
        execute
            .in_set(FixturePhase::Combat)
            .after(strikes::Commands),
    );
}

type PlayerData = (
    &'static Identity,
    &'static PhysicalBody,
    &'static Life,
    &'static CharacterValues,
    &'static Conditions,
    &'static Metabolism,
    &'static Equipment,
    &'static mut Actions,
    Option<&'static BodyPending>,
);
#[derive(bevy::ecs::system::SystemParam)]
struct Context<'w> {
    identities: Res<'w, Identities>,
    rules: Res<'w, Rules>,
    frame: Res<'w, Frame>,
    catalog: Res<'w, Catalog>,
    combat: Res<'w, combat::Profiles>,
    mining: Res<'w, sc_world::miner::Profiles>,
}
fn prepare(
    mut active: ResMut<Active>,
    mut players: Query<PlayerData>,
    bodies: Query<(&PhysicalBody, Option<&BodyPending>)>,
    context: Context,
) {
    let Some(request) = active.request else {
        return;
    };
    let result = (|| -> Result<(), String> {
        if !request.point.is_finite() || !request.direction.is_finite() {
            return Err("Melee hit geometry must be finite".into());
        }
        if request.target == BodyId::Player(request.player) {
            return Ok(());
        }
        let Some(&source) = context.identities.players.get(&request.player) else {
            return Ok(());
        };
        let target = match request.target {
            BodyId::Player(id) => context.identities.players.get(&id),
            BodyId::Creature(id) => context.identities.creatures.get(&id),
        };
        let Some(&target) = target else { return Ok(()) };
        let (target_body, pending) = bodies
            .get(target)
            .map_err(|_| "Melee target body is missing")?;
        if pending.is_some() {
            return Ok(());
        }
        let (identity, body, life, values, conditions, metabolism, equipment, mut actions, pending) =
            players
                .get_mut(source)
                .map_err(|_| "Melee source components are missing")?;
        if pending.is_some() || life.health <= 0. || conditions.sleep_blocked() {
            return Ok(());
        }
        let item = equipment
            .inventory
            .item(usize::from(values.selected))
            .unwrap_or(0);
        if sc_world::plugin_items::has_attachment(item) {
            return Ok(());
        }
        active.selected_body = true;
        actions.miner.cell = None;
        let slash = actions.slash.as_ref().map(|s| (s.item, s.power));
        let item = slash.map_or(item, |s| s.0);
        let miner = actions
            .combat
            .get_or_insert_with(|| player_miner(context.rules.seed, request.player));
        miner.dig_blocked = true;
        if slash.is_none()
            && sc_world::material_audio::distance(request.point, body.body.eye_with_yaw(values.yaw))
                > 2.
        {
            return Ok(());
        }
        let data = context.combat.data();
        let profile = &context.catalog.creatures.combat["Player"];
        let sufficient = context.mining.sufficient(
            (item & 1023) as u16,
            values.level,
            !context.rules.survival,
            context.rules.mechanics,
        );
        let strength = conditions
            .level_factors(values, equipment, metabolism, context.rules.mode)
            .strength;
        let swing = if let Some((_, power)) = slash {
            combat::Swing {
                power,
                hit: true,
                insufficient: false,
                swoosh: None,
            }
        } else {
            let Some(swing) = miner.hit_with(
                data,
                &combat::Hit {
                    time: context.frame.game_time,
                    item,
                    power: profile.power,
                    strength,
                    target_velocity: Vec3::from_array(target_body.body.velocity),
                    player: true,
                    sufficient,
                },
            ) else {
                return Ok(());
            };
            actions.miner.poke(false);
            swing
        };
        let position = Vec3::from_array(body.body.position);
        let (min, max) = body.body.bounds();
        if swing.hit && !swing.insufficient {
            active.strike = Some(strikes::Request {
                target: request.target,
                source: Some(strikes::Source {
                    id: identity.id,
                    mass: body.body.profile.mass,
                    name: identity.name.clone(),
                    verbs: profile.verbs.clone(),
                }),
                power: swing.power,
                direction: request.direction,
                melee: true,
                experience: true,
            });
        }
        active.attempt = Some(Attempt {
            swing,
            item,
            required_level: context
                .mining
                .all()
                .get(&((item & 1023) as u16))
                .map_or(1, |p| p.level),
            source_position: position,
            source_velocity: Vec3::from_array(body.body.velocity),
            source_center: (min + max) / 2.,
            target_position: Vec3::from_array(target_body.body.position),
        });
        Ok(())
    })();
    if let Err(error) = result {
        active.error = Some(error);
    }
}

fn finish(
    mut active: ResMut<Active>,
    identities: Res<Identities>,
    rules: Res<Rules>,
    frame: Res<Frame>,
    item_damage: Res<sc_world::item_damage::Profiles>,
    mut pool: ResMut<items::Pool>,
    mut players: Query<ToolUser>,
) {
    let Some(request) = active.request else {
        return;
    };
    if !active.selected_body {
        return;
    }
    let result = (|| -> Result<(), String> {
        let entity = identities
            .players
            .get(&request.player)
            .ok_or("Melee source disappeared")?;
        let (mut actions, mut equipment, values, body, mut projection, unbreakable) = players
            .get_mut(*entity)
            .map_err(|_| "Melee completion components are missing")?;
        if let Some(damage) = &active.damage {
            if damage.outcome.killed {
                actions
                    .combat
                    .as_mut()
                    .ok_or("Melee statistics are missing")?
                    .kills += 1;
            }
            let wear = actions
                .slash
                .as_mut()
                .is_none_or(|s| !std::mem::replace(&mut s.worn, true));
            if wear
                && actions.slash.is_some()
                && let Some(miner) = &mut actions.combat
            {
                miner.hits += 1;
            }
            if wear
                && rules.survival
                && !unbreakable
                && let Some((value, position, velocity)) = items::damage_selected_with_salvage(
                    &mut equipment.inventory,
                    usize::from(values.selected),
                    1,
                    &item_damage,
                    rules.seed,
                    frame.tick,
                    request.player,
                    &body.body,
                    values.yaw,
                )
            {
                pool.0
                    .add(value, 1, position, Some(velocity), None, frame.age);
            }
            if wear && let Some(s) = &mut actions.slash {
                s.item = equipment
                    .inventory
                    .item(usize::from(values.selected))
                    .unwrap_or(0);
            }
        }
        projection.0.poking = actions.miner.phase;
        projection.0.dig_time = actions.miner.visible_time(frame.game_time);
        projection.0.mining = actions
            .miner
            .cell
            .map(|p| (p, actions.miner.visible_progress()));
        Ok(())
    })();
    if let Err(error) = result {
        active.error = Some(error);
    }
}

fn execute(world: &mut World) {
    let requests = std::mem::take(&mut world.resource_mut::<Requests>().0);
    let mut events = Events::default();
    // Each command completes before preparing the next attacker. A player killed
    // by an earlier command cannot swing, and shared RNG follows command order.
    let pending = std::mem::take(&mut world.resource_mut::<strikes::Requests>().0);
    let previous = std::mem::take(&mut world.resource_mut::<strikes::Events>().results);
    for request in requests {
        world.insert_resource(Active {
            request: Some(request),
            ..Default::default()
        });
        world.run_schedule(PrepareStep);
        let strike = world.resource_mut::<Active>().strike.take();
        if let Some(strike) = strike {
            world.resource_mut::<strikes::Requests>().0.push(strike);
            world.run_schedule(strikes::StrikeStep);
            let damage = world
                .resource_mut::<strikes::Events>()
                .results
                .pop()
                .ok_or_else(|| "Melee damage result is missing".to_owned())
                .and_then(|r| r);
            match damage {
                Ok(damage) => world.resource_mut::<Active>().damage = damage,
                Err(error) => world.resource_mut::<Active>().error = Some(error),
            }
        }
        if world.resource::<Active>().error.is_none() {
            world.run_schedule(FinishStep);
        }
        let active = std::mem::take(&mut *world.resource_mut::<Active>());
        if let Some(error) = active.error {
            events.results.push(Err(error));
            break;
        }
        events.results.push(Ok(Report {
            request,
            attempt: active.attempt,
            damage: active.damage,
        }));
    }
    world.resource_mut::<strikes::Requests>().0 = pending;
    world.resource_mut::<strikes::Events>().results = previous;
    *world.resource_mut::<Events>() = events;
}

fn run_schedule(world: &mut World, requests: Vec<Request>, policy: strikes::Policy) -> Events {
    world.insert_resource(policy);
    world.resource_mut::<Requests>().0 = requests;
    world.run_schedule(MeleeStep);
    std::mem::take(&mut *world.resource_mut::<Events>())
}

fn publish_notice(world: &mut World, player: PlayerId, text: String) {
    world.resource_mut::<effects::Outbox>().0.push((
        player,
        ServerMessage::VitalNotice {
            text,
            blinking: true,
            notify: true,
        },
    ));
}

pub(super) fn insufficient(world: &mut World, player: PlayerId, item: u32, level: u32) {
    let name = world
        .resource::<Catalog>()
        .blocks
        .get(&((item & 1023) as u16))
        .map_or("tool", |block| block.name.as_str());
    publish_notice(
        world,
        player,
        format!("Must be level {level} to use {name}"),
    );
}

pub(super) fn swoosh(world: &mut World, position: Vec3, pitch: f32) -> Result<(), String> {
    let seed = world.resource::<Rules>().seed;
    let clock = world.resource::<timeflow::WorldTime>().calendar.game_time;
    let cue = world.resource::<combat::Profiles>().data().swoosh.clone();
    let sound = effects::material_state(world, seed).fixed(cue, 1., pitch, position, 3., clock);
    effects::publish_material(world, sound, false)
}

fn publish_hit(
    world: &mut World,
    seed: u32,
    request: &Request,
    attempt: &Attempt,
    text: String,
) -> Result<(), String> {
    strikes::publish_hit_value(
        world,
        seed,
        request.point + 0.75 * request.direction,
        request.direction + attempt.source_velocity,
        text,
    )
}

pub(super) fn run_action(
    world: &mut World,
    request: Request,
    policy: strikes::Policy,
) -> Result<(), String> {
    let events = run_schedule(world, vec![request], policy);
    world
        .resource_mut::<residents::Registry>()
        .0
        .sort_unstable();
    let Report {
        request,
        attempt,
        damage,
    } = events
        .results
        .into_iter()
        .next()
        .ok_or("Melee result is missing")??;
    let Some(attempt) = attempt else {
        return Ok(());
    };
    if attempt.swing.insufficient {
        insufficient(world, request.player, attempt.item, attempt.required_level);
        return Ok(());
    }
    let seed = world.resource::<Rules>().seed;
    if let Some(pitch) = attempt.swing.swoosh {
        swoosh(world, attempt.target_position, pitch)?;
    }
    if !attempt.swing.hit {
        return publish_hit(world, seed, &request, &attempt, "Miss".into());
    }
    let Some(mut damage) = damage else {
        return Ok(());
    };
    strikes::publish_report(world, &mut damage)?;
    if damage.blocked {
        publish_notice(
            world,
            request.player,
            "Player-on-player attacks are disabled".into(),
        );
    } else {
        strikes::publish_impact(
            world,
            strikes::Impact {
                source: BodyId::Player(request.player),
                target: request.target,
                source_position: attempt.source_position,
                source_velocity: attempt.source_velocity,
                point: request.point,
                direction: request.direction,
            },
            &damage,
        )?;
        if damage.outcome.killed {
            strikes::publish_kill(world, request.target, attempt.source_center, damage)?;
        }
    }
    world.resource_mut::<SaveRequest>().record(true);
    Ok(())
}

impl AuthorityWorld {
    pub fn melee(&mut self, rules: Rules, frame: Frame, batch: Batch) -> Result<Output, String> {
        let cohort = self.enter_players(batch.players)?;
        let (cohort, residents) =
            self.enter_creatures_with_players(cohort, batch.creatures, false)?;
        self.world.insert_resource(rules);
        self.world.insert_resource(frame);
        let events = run_schedule(&mut self.world, batch.requests, batch.policy);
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
#[path = "melee_tests.rs"]
mod tests;
