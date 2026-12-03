//! Server-validated melee commands retain source and target entities throughout
//! swing preparation, shared damage, kill statistics and active-item wear.
use super::{entities::*, *};
use crate::combat;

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
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub creatures: Vec<crate::authority::Creature>,
    pub shared: Option<combat::Shared>,
    pub policy: strikes::Policy,
}
pub struct Output {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub creatures: Vec<crate::authority::Creature>,
    pub shared: Option<combat::Shared>,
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
        .add_systems(FinishStep, finish)
        .add_systems(
            AuthorityStep,
            execute.in_set(Phase::Combat).after(strikes::Commands),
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
    combat: Res<'w, combat::Profiles>,
    mining: Res<'w, crate::miner::Profiles>,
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
        active.selected_body = true;
        actions.miner.cell = None;
        let miner = actions.combat.get_or_insert_with(|| {
            combat::Miner::new(context.rules.seed ^ request.player as u32 ^ 0x4d454c45)
        });
        miner.dig_blocked = true;
        if crate::material_audio::distance(request.point, body.body.eye_with_yaw(values.yaw)) > 2. {
            return Ok(());
        }
        let data = context.combat.data();
        let profile = &data.profiles["Player"];
        let item = equipment
            .inventory
            .item(usize::from(values.selected))
            .unwrap_or(0);
        let sufficient = context.mining.sufficient(
            (item & 1023) as u16,
            values.level,
            !context.rules.survival,
            context.rules.mechanics,
        );
        let strength = conditions
            .level_factors(values, equipment, metabolism, context.rules.mode)
            .strength;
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
    mut players: Query<(
        &mut Actions,
        &mut Equipment,
        &CharacterValues,
        &mut PlayerProjection,
    )>,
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
        let (mut actions, mut equipment, values, mut projection) = players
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
            if rules.survival {
                crate::item_damage::active(
                    &mut equipment.inventory,
                    usize::from(values.selected),
                    1,
                );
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

impl AuthorityWorld {
    pub fn melee(&mut self, rules: Rules, frame: Frame, batch: Batch) -> Result<Output, String> {
        let ids: Vec<_> = batch.players.keys().copied().collect();
        let residents: Vec<_> = batch.creatures.iter().map(|c| c.view.id).collect();
        let cold_players: BTreeSet<_> = batch
            .players
            .iter()
            .filter_map(|(&id, a)| a.body.is_none().then_some(id))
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
        self.world.insert_resource(rules);
        self.world.insert_resource(frame);
        self.world.insert_resource(batch.policy);
        self.world.insert_resource(strikes::State(batch.shared));
        self.world.resource_mut::<Requests>().0 = batch.requests;
        self.world.run_schedule(MeleeStep);
        let mut players = BTreeMap::new();
        for id in ids {
            let (mut actor, _) = take_player(&mut self.world, id)?;
            if cold_players.contains(&id) {
                actor.body = None;
            }
            players.insert(id, actor);
        }
        let mut creatures = Vec::with_capacity(residents.len());
        for id in residents {
            let (mut creature, _) = take_creature(&mut self.world, id)?;
            if cold_creatures.contains(&id) {
                creature.body = None;
            }
            creatures.push(creature);
        }
        Ok(Output {
            players,
            creatures,
            shared: std::mem::take(&mut self.world.resource_mut::<strikes::State>().0),
            events: std::mem::take(&mut *self.world.resource_mut::<Events>()),
        })
    }
}

#[cfg(test)]
#[path = "melee_tests.rs"]
mod tests;
