//! Ordered player interactions, weapons and input consumption on resident entities.
use super::{entities::*, *};
use bevy::ecs::schedule::SingleThreadedExecutor;

#[derive(Resource, Default)]
struct Active(bool);

struct Action {
    player: PlayerId,
    entity: Entity,
    loose_enabled: bool,
    friendly_fire: bool,
}

#[derive(Resource, Default)]
struct Request(Option<Action>);

#[derive(Resource, Default)]
struct Reply(Option<Result<(), String>>);

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct PlayerActionStep;

pub fn configure(app: &mut App) {
    app.init_resource::<Active>()
        .init_resource::<Request>()
        .init_resource::<Reply>()
        .init_schedule(PlayerActionStep)
        .add_systems(PlayerActionStep, advance)
        .edit_schedule(PlayerActionStep, |schedule| {
            schedule.set_executor(SingleThreadedExecutor::new());
        });
}

struct Prepared {
    aimable: bool,
    priority: bool,
    dig: bool,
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
    In(entity): In<Entity>,
    frame: Res<Frame>,
    rules: Res<Rules>,
    profiles: Res<sc_world::throwable::Profiles>,
    mut players: Query<PolicyData>,
) -> Result<Prepared, String> {
    let (mut actions, mut controller, equipment, values, conditions, life) = players
        .get_mut(entity)
        .map_err(|_| "Action policy components are missing")?;
    actions
        .miner
        .update(frame.dt, frame.tick, !rules.survival, 0.2);
    let held = equipment.inventory.item(usize::from(values.selected));
    let scoped = held.is_some_and(sc_world::plugin_items::has_attachment);
    let aimable = held.is_some_and(|value| sc_world::weapon_aim::supported(value, &profiles));
    let priority = aimable
        && controller.input.use_item
        && controller.input.active
        && !controller.input.cancel_aim
        && !conditions.sleep_blocked()
        && life.health > 0.
        && (!scoped || actions.weapon.zoom_level == 0)
        && frame.game_time - actions.weapon.last_action > 0.33000001311302185;
    let dig = controller.input.dig && !scoped;
    if priority {
        controller.input.dig = false;
    }
    Ok(Prepared {
        aimable,
        priority,
        dig,
    })
}

fn finish(
    In(entity): In<Entity>,
    frame: Res<Frame>,
    mut players: Query<(&Actions, &mut Controller, &mut PlayerProjection)>,
) -> Result<(), String> {
    let (actions, mut controller, mut projection) = players
        .get_mut(entity)
        .map_err(|_| "Action completion components are missing")?;
    projection.0.poking = actions.miner.phase;
    projection.0.dig_time = actions.miner.visible_time(frame.game_time);
    projection.0.mining = actions
        .miner
        .cell
        .map(|cell| (cell, actions.miner.visible_progress()));
    super::clear_input_edges(&mut controller.input);
    Ok(())
}

fn execute(world: &mut World, action: Action) -> Result<(), String> {
    let Action {
        player,
        entity,
        loose_enabled,
        friendly_fire,
    } = action;
    let prepared = world
        .run_system_cached_with(prepare, entity)
        .map_err(|error| format!("Player action preparation failed: {error}"))??;
    let swinging = slash::update(world, player, entity, friendly_fire)?;
    let operation = if swinging {
        weapons::Operation::Cancel
    } else if prepared.priority {
        let used = interactions::run_action(world, player, loose_enabled, friendly_fire);
        world
            .get_mut::<Controller>(entity)
            .ok_or("Restored action input is missing")?
            .input
            .dig = prepared.dig;
        if used? {
            weapons::Operation::Cancel
        } else {
            weapons::Operation::Update
        }
    } else {
        weapons::Operation::Update
    };
    let consumed = weapons::run_action(world, weapons::Request { player, operation })?;
    if !swinging && !consumed && !prepared.priority {
        let controller = world
            .get::<Controller>(entity)
            .ok_or("Action input is missing")?;
        let conditions = world
            .get::<Conditions>(entity)
            .ok_or("Action conditions are missing")?;
        if controller.input.active
            && !conditions.sleep_blocked()
            && !(prepared.aimable && controller.input.cancel_aim)
        {
            interactions::run_action(world, player, loose_enabled, friendly_fire)?;
        }
    }
    world
        .run_system_cached_with(finish, entity)
        .map_err(|error| format!("Player action completion failed: {error}"))?
}

fn advance(world: &mut World) {
    let action = world.resource_mut::<Request>().0.take();
    let result = action
        .ok_or_else(|| "Player action request is missing".into())
        .and_then(|action| execute(world, action));
    world.resource_mut::<Reply>().0 = Some(result);
}

pub(super) fn is_active(world: &World) -> bool {
    world.resource::<Active>().0
}

pub(super) fn run_action(
    world: &mut World,
    player: PlayerId,
    loose_enabled: bool,
    friendly_fire: bool,
) -> Result<(), String> {
    if is_active(world) {
        return Err("A player action is already running".into());
    }
    let entity = *world
        .resource::<Identities>()
        .players
        .get(&player)
        .ok_or("Action player is missing")?;
    world.resource_mut::<Active>().0 = true;
    world.resource_mut::<Request>().0 = Some(Action {
        player,
        entity,
        loose_enabled,
        friendly_fire,
    });
    world.run_schedule(PlayerActionStep);
    world.resource_mut::<Active>().0 = false;
    world
        .resource_mut::<Reply>()
        .0
        .take()
        .ok_or("Player action output is missing")?
}

impl AuthorityWorld {
    pub fn player_action_active(&self) -> bool {
        is_active(&self.world)
    }

    pub fn run_player_action(
        &mut self,
        rules: Rules,
        player: PlayerId,
        loose_enabled: bool,
        friendly_fire: bool,
    ) -> Result<(), String> {
        self.world.insert_resource(self.phase_frame());
        self.world.insert_resource(rules);
        run_action(&mut self.world, player, loose_enabled, friendly_fire)
    }
}

#[cfg(test)]
#[path = "player_actions_tests.rs"]
mod tests;
