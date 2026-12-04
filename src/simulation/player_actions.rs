//! Player action policy on the same entity as the weapon kernel. Native world
//! interaction and effect publication pass IDs; player components remain resident.
use super::{entities::*, *};
#[cfg(test)]
use crate::authority::Actor;
use bevy::ecs::schedule::SingleThreadedExecutor;

pub enum Operation {
    Interact,
    Effects(Vec<weapons::Effect>),
    MiningEffect(mining::Effect),
    PlacementEffect(placement::Effect),
}
#[derive(Clone, Debug)]
pub enum Feedback {
    Interacted(bool),
    EffectsPublished,
    Mine(crate::terrain::RayHit),
    MiningPublished,
    Place(placement::Request),
    PlacementPublished,
}
pub struct Token(u64);
pub struct Call {
    pub reply: Token,
    pub operation: Operation,
    pub player: PlayerId,
    pub randoms: weapons::Randoms,
    pub save_requested: bool,
}
pub struct Resume {
    ticket: u64,
    outcome: Result<(PlayerId, Feedback), String>,
    randoms: weapons::Randoms,
}
impl Token {
    pub fn respond(
        self,
        outcome: Result<(PlayerId, Feedback), String>,
        randoms: weapons::Randoms,
    ) -> Resume {
        Resume {
            ticket: self.0,
            outcome,
            randoms,
        }
    }
}
pub struct Output {
    #[cfg(test)]
    pub actor: Option<Actor>,
    pub randoms: weapons::Randoms,
    pub save_requested: bool,
    pub error: Option<String>,
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Prepare,
    Weapon,
    AfterWeapon,
    Interact,
    Mining,
    Placement,
    AfterPlacement,
    Finish,
    Waiting,
    Done,
}
#[derive(Clone, Copy)]
enum Boundary {
    Priority,
    Effects,
    Interaction,
    Mining,
    Placement,
}
#[derive(Resource, Default)]
struct Runtime {
    active: bool,
    id: PlayerId,
    entity: Option<Entity>,
    frame: Frame,
    rules: Rules,
    phase: Phase,
    aimable: bool,
    priority: bool,
    used: bool,
    consumed: bool,
    dig: bool,
    ticket: u64,
    waiting: Option<(u64, Boundary)>,
    #[cfg(test)]
    scene: bool,
    placement_boundary: Option<Boundary>,
    save_requested: bool,
    error: Option<String>,
}
#[derive(Resource, Default)]
struct Input(Option<Resume>);
#[derive(Resource, Default)]
struct Reply(Option<Result<Option<Call>, String>>);
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct PlayerActionStep;
pub fn configure(app: &mut App) {
    app.init_resource::<Runtime>()
        .init_resource::<Input>()
        .init_resource::<Reply>()
        .init_schedule(PlayerActionStep)
        .add_systems(PlayerActionStep, advance)
        .edit_schedule(PlayerActionStep, |schedule| {
            schedule.set_executor(SingleThreadedExecutor::new());
        });
}
type PolicyData = (
    &'static mut Actions,
    &'static mut Controller,
    &'static Equipment,
    &'static CharacterValues,
    &'static Conditions,
    &'static Life,
);
fn prepare(
    mut runtime: ResMut<Runtime>,
    frame: Res<Frame>,
    rules: Res<Rules>,
    profiles: Res<crate::throwable::Profiles>,
    mut players: Query<PolicyData>,
) -> Result<(), String> {
    let entity = runtime.entity.ok_or("Action player entity is missing")?;
    let (mut actions, mut controller, equipment, values, conditions, life) = players
        .get_mut(entity)
        .map_err(|_| "Action policy components are missing")?;
    actions
        .miner
        .update(frame.dt, frame.tick, !rules.survival, 0.2);
    runtime.aimable = equipment
        .inventory
        .item(usize::from(values.selected))
        .is_some_and(|value| crate::weapon_aim::supported(value, &profiles));
    runtime.priority = runtime.aimable
        && controller.input.use_item
        && controller.input.active
        && !controller.input.cancel_aim
        && !conditions.sleep_blocked()
        && life.health > 0.
        && frame.game_time - actions.weapon.last_action > 0.33000001311302185;
    runtime.dig = controller.input.dig;
    if runtime.priority {
        controller.input.dig = false;
    }
    runtime.phase = Phase::Weapon;
    Ok(())
}
fn after_weapon(
    mut runtime: ResMut<Runtime>,
    players: Query<(&Controller, &Conditions)>,
) -> Result<(), String> {
    let entity = runtime.entity.ok_or("Action player entity is missing")?;
    let (controller, conditions) = players
        .get(entity)
        .map_err(|_| "Action input components are missing")?;
    let aiming = !runtime.used && runtime.consumed;
    runtime.phase = if !aiming
        && !runtime.priority
        && controller.input.active
        && !conditions.sleep_blocked()
        && !(runtime.aimable && controller.input.cancel_aim)
    {
        Phase::Interact
    } else {
        Phase::Finish
    };
    Ok(())
}
fn finish_player(
    runtime: Res<Runtime>,
    frame: Res<Frame>,
    rules: Res<Rules>,
    mut players: Query<(&Actions, &mut Controller, &mut PlayerProjection)>,
) -> Result<(), String> {
    let entity = runtime.entity.ok_or("Action player entity is missing")?;
    let (actions, mut controller, mut projection) = players
        .get_mut(entity)
        .map_err(|_| "Action completion components are missing")?;
    projection.0.poking = actions.miner.phase;
    projection.0.dig_time = actions.miner.visible_time(frame.game_time);
    projection.0.mining = actions
        .miner
        .cell
        .map(|cell| (cell, actions.miner.visible_progress()));
    super::clear_input_edges(&mut controller.input, rules.survival);
    Ok(())
}
fn callback(world: &mut World, operation: Operation, boundary: Boundary) -> Result<Call, String> {
    let runtime = world.resource::<Runtime>();
    let ticket = runtime
        .ticket
        .checked_add(1)
        .ok_or("Action callback counter exhausted")?;
    let id = runtime.id;
    let save_requested = runtime.save_requested;
    // Nested native interactions can cancel another player's weapon. Transfer
    // this shared stream through the request, so nested calls retain source RNG order.
    let randoms = std::mem::take(&mut *world.resource_mut::<weapons::Randoms>());
    let mut runtime = world.resource_mut::<Runtime>();
    runtime.ticket = ticket;
    runtime.waiting = Some((ticket, boundary));
    runtime.phase = Phase::Waiting;
    Ok(Call {
        reply: Token(ticket),
        operation,
        player: id,
        randoms,
        save_requested,
    })
}
fn resume_callback(world: &mut World, resume: Resume) -> Result<(), String> {
    world.insert_resource(resume.randoms);
    let (_, boundary) = world
        .resource_mut::<Runtime>()
        .waiting
        .take()
        .ok_or("Action callback is not pending")?;
    let (_, feedback) = resume.outcome?;
    match (boundary, feedback) {
        (Boundary::Priority, Feedback::Interacted(used)) => {
            complete_interaction(world, Boundary::Priority, used)?
        }
        (Boundary::Effects, Feedback::EffectsPublished) => {
            world.resource_mut::<Runtime>().phase = Phase::AfterWeapon
        }
        (Boundary::Interaction, Feedback::Interacted(_)) => {
            world.resource_mut::<Runtime>().phase = Phase::Finish
        }
        (Boundary::Interaction, Feedback::Mine(hit)) => {
            let id = world.resource::<Runtime>().id;
            world.resource_mut::<mining::Target>().0 = Some((id, hit));
            world.resource_mut::<Runtime>().phase = Phase::Mining;
        }
        (Boundary::Mining, Feedback::MiningPublished) => {
            world.resource_mut::<Runtime>().phase = Phase::Finish
        }
        (boundary @ (Boundary::Priority | Boundary::Interaction), Feedback::Place(request)) => {
            let id = world.resource::<Runtime>().id;
            world.resource_mut::<placement::Target>().0 = Some((id, request));
            let mut runtime = world.resource_mut::<Runtime>();
            runtime.placement_boundary = Some(boundary);
            runtime.phase = Phase::Placement;
        }
        (Boundary::Placement, Feedback::PlacementPublished) => {
            world.resource_mut::<Runtime>().phase = Phase::AfterPlacement
        }
        _ => return Err("Action callback has the wrong result".into()),
    }
    Ok(())
}
fn complete_interaction(world: &mut World, boundary: Boundary, used: bool) -> Result<(), String> {
    match boundary {
        Boundary::Priority => {
            let runtime = world.resource::<Runtime>();
            let entity = runtime.entity.ok_or("Action player entity is missing")?;
            let dig = runtime.dig;
            world
                .get_mut::<Controller>(entity)
                .ok_or("Restored action input is missing")?
                .input
                .dig = dig;
            let mut runtime = world.resource_mut::<Runtime>();
            runtime.used = used;
            runtime.phase = Phase::Weapon;
        }
        Boundary::Interaction => world.resource_mut::<Runtime>().phase = Phase::Finish,
        _ => return Err("Placement completion has the wrong interaction boundary".into()),
    }
    Ok(())
}
fn run(world: &mut World) -> Result<Option<Call>, String> {
    if let Some(resume) = world.resource_mut::<Input>().0.take() {
        resume_callback(world, resume)?;
    }
    loop {
        let phase = world.resource::<Runtime>().phase;
        match phase {
            Phase::Prepare => {
                world
                    .run_system_cached(prepare)
                    .map_err(|error| format!("{error:?}"))??;
                if world.resource::<Runtime>().priority {
                    return callback(world, Operation::Interact, Boundary::Priority).map(Some);
                }
            }
            Phase::Weapon => {
                let runtime = world.resource::<Runtime>();
                let player = runtime.id;
                let operation = if runtime.used {
                    weapons::Operation::Cancel
                } else {
                    weapons::Operation::Update
                };
                world.resource_mut::<weapons::Requests>().0 =
                    vec![weapons::Request { player, operation }];
                world.run_schedule(weapons::WeaponStep);
                let mut events = std::mem::take(&mut *world.resource_mut::<weapons::Events>());
                world.resource_mut::<Runtime>().save_requested |= events.save_requested;
                if events.results.len() != 1 {
                    return Err("Action weapon result count is invalid".into());
                }
                let (owner, consumed) = events
                    .results
                    .pop()
                    .ok_or("Action weapon result is missing")?;
                if owner != player {
                    return Err("Action weapon result has another owner".into());
                }
                world.resource_mut::<Runtime>().consumed = consumed?;
                world.resource_mut::<Runtime>().phase = Phase::AfterWeapon;
                if !events.effects.is_empty() {
                    return callback(world, Operation::Effects(events.effects), Boundary::Effects)
                        .map(Some);
                }
            }
            Phase::AfterWeapon => {
                world
                    .run_system_cached(after_weapon)
                    .map_err(|error| format!("{error:?}"))??;
            }
            Phase::Interact => {
                return callback(world, Operation::Interact, Boundary::Interaction).map(Some);
            }
            Phase::Mining => {
                world.run_schedule(mining::MiningStep);
                let effect = world
                    .resource_mut::<mining::Events>()
                    .0
                    .take()
                    .ok_or("Mining result is missing")??;
                world.resource_mut::<Runtime>().phase = Phase::Finish;
                if let Some(effect) = effect {
                    return callback(world, Operation::MiningEffect(effect), Boundary::Mining)
                        .map(Some);
                }
            }
            Phase::Placement => {
                world.run_schedule(placement::PlacementStep);
                let effect = world
                    .resource_mut::<placement::Events>()
                    .0
                    .take()
                    .ok_or("Placement result is missing")??;
                let mut runtime = world.resource_mut::<Runtime>();
                runtime.used = effect.is_some();
                runtime.phase = Phase::AfterPlacement;
                if let Some(effect) = effect {
                    return callback(
                        world,
                        Operation::PlacementEffect(effect),
                        Boundary::Placement,
                    )
                    .map(Some);
                }
            }
            Phase::AfterPlacement => {
                let mut runtime = world.resource_mut::<Runtime>();
                let boundary = runtime
                    .placement_boundary
                    .take()
                    .ok_or("Placement interaction boundary is missing")?;
                let used = runtime.used;
                complete_interaction(world, boundary, used)?;
            }
            Phase::Finish => {
                world
                    .run_system_cached(finish_player)
                    .map_err(|error| format!("{error:?}"))??;
                world.resource_mut::<Runtime>().phase = Phase::Done;
            }
            Phase::Done => return Ok(None),
            Phase::Waiting => return Err("Action callback result is missing".into()),
        }
    }
}
fn advance(world: &mut World) {
    let result = run(world);
    if let Err(error) = &result {
        let mut runtime = world.resource_mut::<Runtime>();
        runtime.error = Some(error.clone());
        runtime.phase = Phase::Done;
        runtime.waiting = None;
    }
    world.resource_mut::<Reply>().0 = Some(result);
}
pub enum Owner {
    Resident(PlayerId),
    #[cfg(test)]
    Scene(Box<Actor>),
}
#[cfg(test)]
impl From<Actor> for Owner {
    fn from(actor: Actor) -> Self {
        Self::Scene(Box::new(actor))
    }
}
impl AuthorityWorld {
    pub fn player_action_active(&self) -> bool {
        self.world.resource::<Runtime>().active
    }
    pub fn begin_player_action(
        &mut self,
        frame: Frame,
        rules: Rules,
        owner: Owner,
        randoms: weapons::Randoms,
    ) -> Result<(), String> {
        if self.world.resource::<Runtime>().active {
            return Err("A player action is already running".into());
        }
        let (id, entity, _scene) = match owner {
            Owner::Resident(id) => (
                id,
                *self
                    .world
                    .resource::<Identities>()
                    .players
                    .get(&id)
                    .ok_or("Action player is missing")?,
                false,
            ),
            #[cfg(test)]
            Owner::Scene(actor) => {
                let id = actor.view.id;
                (id, spawn_player(&mut self.world, *actor, true)?, true)
            }
        };
        let ticket = self.world.resource::<Runtime>().ticket;
        self.world.insert_resource(Runtime {
            active: true,
            id,
            entity: Some(entity),
            #[cfg(test)]
            scene: _scene,
            frame,
            rules,
            ticket,
            ..Default::default()
        });
        self.world.insert_resource(randoms);
        Ok(())
    }
    pub fn player_action_step(
        &mut self,
        terrain: &mut Terrain,
        catalog: &mut Catalog,
        resume: Option<Resume>,
    ) -> Result<Option<Call>, String> {
        let runtime = self.world.resource::<Runtime>();
        if !runtime.active {
            return Err("No player action is running".into());
        }
        match (&runtime.waiting, &resume) {
            (None, None) => {}
            (Some((ticket, boundary)), Some(resume)) if *ticket == resume.ticket => {
                if let Ok((player, feedback)) = &resume.outcome {
                    if *player != runtime.id {
                        return Err("Action callback has another player".into());
                    }
                    if !matches!(
                        (boundary, feedback),
                        (
                            Boundary::Priority | Boundary::Interaction,
                            Feedback::Interacted(_)
                        ) | (Boundary::Effects, Feedback::EffectsPublished)
                            | (Boundary::Interaction, Feedback::Mine(_))
                            | (Boundary::Mining, Feedback::MiningPublished)
                            | (
                                Boundary::Priority | Boundary::Interaction,
                                Feedback::Place(_)
                            )
                            | (Boundary::Placement, Feedback::PlacementPublished)
                    ) {
                        return Err("Action callback has the wrong result".into());
                    }
                }
            }
            _ => return Err("Action callback does not match its pending request".into()),
        }
        let frame = Frame {
            tick: runtime.frame.tick,
            age: runtime.frame.age,
            game_time: runtime.frame.game_time,
            dt: runtime.frame.dt,
        };
        let rules = Rules {
            seed: runtime.rules.seed,
            survival: runtime.rules.survival,
            mode: runtime.rules.mode,
            mechanics: runtime.rules.mechanics,
        };
        self.world.insert_resource(frame);
        self.world.insert_resource(rules);
        self.world.resource_mut::<Input>().0 = resume;
        std::mem::swap(terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(catalog, &mut self.world.resource_mut::<Catalog>());
        let cohort = self.enter_players(players::Input::active([self
            .world
            .resource::<Runtime>()
            .id]))?;
        self.world.run_schedule(PlayerActionStep);
        self.finish_players(cohort, false, false)?;
        std::mem::swap(catalog, &mut self.world.resource_mut::<Catalog>());
        std::mem::swap(terrain, &mut self.world.resource_mut::<Terrain>());
        self.world
            .resource_mut::<Reply>()
            .0
            .take()
            .ok_or("Action step output is missing")?
    }
    pub fn finish_player_action(&mut self) -> Result<Output, String> {
        let runtime = self.world.resource::<Runtime>();
        if !runtime.active || runtime.phase != Phase::Done || runtime.waiting.is_some() {
            return Err("Player action has not completed".into());
        }
        #[cfg(test)]
        let id = runtime.id;
        let _entity = runtime.entity.ok_or("Completed player entity is missing")?;
        #[cfg(test)]
        let actor = if runtime.scene && self.world.get::<Identity>(_entity).is_some() {
            let pending = self.world.get::<BodyPending>(_entity).is_some();
            let (mut actor, _) = take_player(&mut self.world, id)?;
            if pending {
                actor.body = None;
            }
            Some(actor)
        } else {
            None
        };
        let mut runtime = self.world.resource_mut::<Runtime>();
        runtime.active = false;
        runtime.entity = None;
        let save_requested = runtime.save_requested;
        let error = runtime.error.take();
        Ok(Output {
            #[cfg(test)]
            actor,
            save_requested,
            error,
            randoms: std::mem::take(&mut *self.world.resource_mut::<weapons::Randoms>()),
        })
    }
}

#[cfg(test)]
#[path = "player_actions_tests.rs"]
mod tests;
