//! Transport boundaries for component-owned command admission and sessions.
use crate::{
    authority::Core,
    protocol::{Intent, PlayerId},
    simulation::{
        Frame, Rules,
        controls::{self, Accepted, Connection, Pass},
    },
};
impl Core {
    fn run_control(
        &mut self,
        id: PlayerId,
        pass: Pass,
    ) -> Result<(controls::Results, controls::ConnectionResults), String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        let connected = self.connected.contains(&id);
        let participants = if self.player(id).is_some() {
            crate::simulation::players::Input::Residents(vec![(id, connected)])
        } else if connected {
            return Err("Unknown player".into());
        } else {
            crate::simulation::players::Input::active([])
        };
        let output = self.simulation.control(
            Rules {
                seed: self.config.seed,
                survival: self.config.survival,
                mode: self.mode() as u8,
                mechanics: self.mechanics(),
            },
            Frame {
                tick: self.tick,
                age: self.simulation.time().elapsed,
                game_time: self.simulation.time().calendar.game_time,
                dt: self.sim_dt,
            },
            pass,
            participants,
        );
        let output = match output {
            Ok(output) => output,
            Err(error) => {
                self.simulation_error = Some(error.clone());
                return Err(error);
            }
        };
        Ok((output.commands, output.connections))
    }
    pub(crate) fn admit_command(
        &mut self,
        id: PlayerId,
        sequence: u64,
        tick: u64,
        intent: Intent,
    ) -> Result<Accepted, String> {
        let (commands, _) = self.run_control(
            id,
            Pass::Commands(vec![controls::Command {
                player: id,
                sequence,
                tick,
                intent,
            }]),
        )?;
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
        if matches!(connection, Connection::Left) && !self.player(id).is_some() {
            return Ok(());
        }
        let (_, connections) = self.run_control(
            id,
            Pass::Connections(vec![controls::Change {
                player: id,
                connection,
            }]),
        )?;
        let (_, result) = connections
            .0
            .into_iter()
            .next()
            .ok_or("Connection transition result is missing")?;
        result
    }
}
