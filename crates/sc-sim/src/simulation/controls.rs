//! Ordered server command admission and input state live on player components.
//! The transport supplies envelopes; accepted gameplay intents are dispatched
//! by their domains, while input is applied here without a second state copy.
use super::{entities::*, *};
use sc_world::protocol::Intent;

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct CommandStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ConnectionStep;
#[cfg(test)]
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Admission;

pub struct Command {
    pub player: PlayerId,
    pub sequence: u64,
    pub tick: u64,
    pub intent: Intent,
}
#[derive(Debug)]
pub enum Action {
    Input,
    Dispatch(Intent),
}
#[derive(Debug)]
pub struct Accepted {
    pub action: Action,
    pub cancel_weapon: bool,
}
#[derive(Resource, Default)]
pub struct Queue(pub Vec<Command>);
#[derive(Resource, Default)]
pub struct Results(pub Vec<(PlayerId, u64, Result<Accepted, String>)>);

#[derive(Clone, Copy)]
pub enum Connection {
    Joined,
    Left,
}
pub struct Change {
    pub player: PlayerId,
    pub connection: Connection,
}
#[derive(Resource, Default)]
pub struct Connections(pub Vec<Change>);
#[derive(Resource, Default)]
pub struct ConnectionResults(pub Vec<(PlayerId, Result<(), String>)>);
pub enum Pass {
    Commands(Vec<Command>),
    Connections(Vec<Change>),
}
pub struct Participant {
    pub actor: crate::authority::Actor,
    pub connected: bool,
}
pub struct Output {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub commands: Results,
    pub connections: ConnectionResults,
}
pub fn configure(app: &mut App) {
    app.init_resource::<Queue>()
        .init_resource::<Results>()
        .init_resource::<Connections>()
        .init_resource::<ConnectionResults>()
        .init_schedule(CommandStep)
        .init_schedule(ConnectionStep)
        .add_systems(CommandStep, admit)
        .add_systems(ConnectionStep, connections);
    #[cfg(test)]
    app.add_systems(
        AuthorityStep,
        (connections, admit)
            .chain()
            .in_set(FixturePhase::Input)
            .in_set(Admission),
    );
}
type PlayerData = (
    &'static mut Controller,
    &'static mut Actions,
    &'static CharacterValues,
    &'static Life,
    &'static Conditions,
    &'static Equipment,
    Option<&'static Simulated>,
);
fn admit(
    mut queue: ResMut<Queue>,
    mut results: ResMut<Results>,
    identities: Res<Identities>,
    rules: Res<Rules>,
    frame: Res<Frame>,
    mut players: Query<PlayerData, Without<Villager>>,
) {
    results.0.clear();
    for command in std::mem::take(&mut queue.0) {
        let result = (|| -> Result<Accepted, String> {
            let entity = identities
                .players
                .get(&command.player)
                .ok_or("Disconnected player")?;
            let (mut controller, mut actions, values, life, conditions, equipment, connected) =
                players
                    .get_mut(*entity)
                    .map_err(|_| "Command player components are missing")?;
            if connected.is_none() {
                return Err("Disconnected player".into());
            }
            if controller.acknowledged.checked_add(1) != Some(command.sequence) {
                return Err("Duplicate or out-of-order sequence".into());
            }
            // A rejected, in-order packet is still acknowledged, matching the
            // deployed server. Its sequence can never be replayed as a new action.
            controller.acknowledged = command.sequence;
            if command.tick > frame.tick.saturating_add(120)
                || command.tick.saturating_add(120) < frame.tick
            {
                return Err("Stale or future tick".into());
            }
            if life.health <= 0.
                && !matches!(
                    command.intent,
                    Intent::Input(_)
                        | Intent::Save
                        | Intent::Respawn
                        | Intent::CloseCrafting
                        | Intent::Chat { .. }
                )
            {
                return Err("Player is dead".into());
            }
            if conditions.sleep_blocked()
                && !matches!(
                    command.intent,
                    Intent::Input(_)
                        | Intent::Save
                        | Intent::WakeUp
                        | Intent::Respawn
                        | Intent::CloseCrafting
                        | Intent::HotbarSize { .. }
                        | Intent::Chat { .. }
                )
            {
                return Err("Player input is locked during sleep".into());
            }
            match command.intent {
                Intent::Input(mut input) => {
                    validate_input(&input, rules.survival)?;
                    let cancel_weapon = input.cancel_aim || !input.active;
                    if life.health <= 0. || conditions.sleep_blocked() {
                        input = Input {
                            active: input.active,
                            yaw: values.yaw,
                            pitch: values.pitch,
                            selected: values.selected,
                            ..Default::default()
                        };
                    }
                    input.yaw = input.yaw.rem_euclid(std::f32::consts::TAU);
                    input.pitch = input.pitch.clamp(-1.553, 1.553);
                    input.selected = sc_world::hotbar::selected(
                        i32::from(input.selected),
                        equipment.inventory.visible,
                    ) as u8;
                    if !input.dig
                        && let Some(combat) = actions.combat.as_mut()
                    {
                        combat.dig_blocked = false;
                    }
                    if !input.dig || !input.active {
                        actions.dig_target = None;
                    }
                    if input.axes != [0.; 3]
                        || input.jump
                        || input.dig
                        || input.use_item
                        || input.toggle_flight
                        || input.toggle_crouch
                        || input.toggle_mount
                    {
                        actions.crossbow_drag = None;
                    }
                    let inactive = !input.active || life.health <= 0. || conditions.sleep_blocked();
                    if inactive || cancel_weapon || input.selected != controller.input.selected {
                        actions.slash = None;
                        actions.follow_up = None;
                    }
                    if inactive {
                        controller.simulated_frame = 0;
                        controller.consumed_input_frame = 0;
                    }
                    merge_edges(&mut input, &controller.input);
                    controller.input = input;
                    controller.last_input = frame.tick;
                    Ok(Accepted {
                        action: Action::Input,
                        cancel_weapon,
                    })
                }
                intent => {
                    let cancel_weapon = !matches!(intent, Intent::Save);
                    Ok(Accepted {
                        action: Action::Dispatch(intent),
                        cancel_weapon,
                    })
                }
            }
        })();
        results.0.push((command.player, command.sequence, result));
    }
}
fn connections(
    mut requests: ResMut<Connections>,
    mut results: ResMut<ConnectionResults>,
    identities: Res<Identities>,
    frame: Res<Frame>,
    mut commands: Commands,
    (mut spatial, mut roster): (ResMut<SpatialIndex>, ResMut<ConnectedPlayers>),
    mut players: Query<(&mut Controller, &mut Actions, &mut PlayerProjection, &Conditions), Without<Villager>>,
) {
    results.0.clear();
    for change in std::mem::take(&mut requests.0) {
        let result = (|| -> Result<(), String> {
            let entity = identities
                .players
                .get(&change.player)
                .ok_or("Unknown player")?;
            let (mut controller, mut actions, mut projection, conditions) = players
                .get_mut(*entity)
                .map_err(|_| "Connection player components are missing")?;
            actions.slash = None;
            actions.follow_up = None;
            controller.input = Input::default();
            controller.simulated_frame = 0;
            controller.consumed_input_frame = 0;
            actions.dig_target = None;
            match change.connection {
                Connection::Joined => {
                    controller.last_input = frame.tick;
                    roster.0.insert(change.player);
                    commands.entity(*entity).insert(Simulated);
                }
                Connection::Left => {
                    roster.0.remove(&change.player);
                    spatial.0.remove(BodyId::Player(change.player));
                    actions.crossbow_drag = None;
                    actions.inspecting_stats = false;
                    actions.open_bench = None;
                    projection.0.mining = None;
                    projection.0.can_mount = false;
                    projection.0.vitals.target = conditions.vitals.target;
                    commands.entity(*entity).remove::<(Simulated, riding::Rider)>();
                }
            }
            Ok(())
        })();
        results.0.push((change.player, result));
    }
}
impl AuthorityWorld {
    pub fn run_control(
        &mut self,
        rules: Rules,
        frame: Frame,
        pass: Pass,
    ) -> (Results, ConnectionResults) {
        self.world.insert_resource(rules);
        self.world.insert_resource(frame);
        match pass {
            Pass::Commands(requests) => {
                self.world.resource_mut::<Queue>().0 = requests;
                self.world.run_schedule(CommandStep);
            }
            Pass::Connections(requests) => {
                self.world.resource_mut::<Connections>().0 = requests;
                self.world.run_schedule(ConnectionStep);
            }
        }
        (
            std::mem::take(&mut *self.world.resource_mut::<Results>()),
            std::mem::take(&mut *self.world.resource_mut::<ConnectionResults>()),
        )
    }
    pub fn control(
        &mut self,
        rules: Rules,
        frame: Frame,
        pass: Pass,
        participants: players::Input,
    ) -> Result<Output, String> {
        let cohort = self.enter_players(participants)?;
        let (commands, connections) = self.run_control(rules, frame, pass);
        let players = self.finish_players(cohort, true)?;
        Ok(Output {
            players,
            commands,
            connections,
        })
    }
}

#[cfg(test)]
#[path = "controls_tests.rs"]
mod tests;
