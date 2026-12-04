//! Transport boundaries for component-owned command admission and sessions.
use crate::{
    authority::Core,
    protocol::{Intent, PlayerId},
    simulation::controls::{self, Accepted, Connection, Pass},
};
impl Core {
    pub(crate) fn cancel_weapon(&mut self, id: PlayerId) {
        if self.simulation_error.is_none()
            && let Err(error) = self.simulation.cancel_weapon(self.tick_rules(), id)
        {
            self.simulation_error = Some(error);
        }
    }

    fn run_control(
        &mut self,
        pass: Pass,
    ) -> Result<(controls::Results, controls::ConnectionResults), String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        Ok(self
            .simulation
            .run_control(self.tick_rules(), self.simulation.phase_frame(), pass))
    }
    pub(crate) fn admit_command(
        &mut self,
        id: PlayerId,
        sequence: u64,
        tick: u64,
        intent: Intent,
    ) -> Result<Accepted, String> {
        let (commands, _) = self.run_control(Pass::Commands(vec![controls::Command {
            player: id,
            sequence,
            tick,
            intent,
        }]))?;
        let (_, _, result) = commands
            .0
            .into_iter()
            .next()
            .ok_or("Command admission result is missing")?;
        result
    }
    pub(crate) fn control_connection(
        &mut self,
        id: PlayerId,
        connection: Connection,
    ) -> Result<(), String> {
        if matches!(connection, Connection::Left) && self.player(id).is_none() {
            return Ok(());
        }
        let (_, connections) = self.run_control(Pass::Connections(vec![controls::Change {
            player: id,
            connection,
        }]))?;
        let (_, result) = connections
            .0
            .into_iter()
            .next()
            .ok_or("Connection transition result is missing")?;
        result
    }
}
