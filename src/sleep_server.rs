//! Protocol and world-boundary adapters for shared ECS sleep systems.
use crate::{
    authority::Core,
    simulation::{
        physiology::Pass,
        rest::{Command, Request},
    },
};
impl Core {
    fn rest_command(&mut self, id: u64, command: Command) -> Result<(), String> {
        self.run_player_update(Pass::Rest(Request {
            player: id,
            command,
        }))?
        .into_iter()
        .next()
        .ok_or("Player sleep result is missing")??;
        Ok(())
    }
    pub(crate) fn request_sleep(&mut self, id: u64) -> Result<(), String> {
        self.rest_command(id, Command::Sleep)
    }
    pub(crate) fn request_wake(&mut self, id: u64) -> Result<(), String> {
        self.rest_command(id, Command::Wake)
    }
}
