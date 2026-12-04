//! Small host-only debug commands. UI sends intents; the server chooses cells,
//! validates permissions and owns all inventory, level and persistence changes.
use crate::{authority::Core, protocol::PlayerId, starter_supplies::Manifest};
use bevy::math::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Action {
    Supplies,
    LevelUp,
    LevelDown,
}
#[derive(Clone)]
pub struct Authority {
    manifest: Manifest,
    last_supplies: Option<u64>,
}
impl Authority {
    pub fn new(manifest: Manifest) -> Self {
        Self {
            manifest,
            last_supplies: None,
        }
    }
}
impl Core {
    pub(crate) fn debug_command(&mut self, id: PlayerId, action: Action) -> Result<(), String> {
        const AUTH_REQUIRED: &str = "Debug commands require the enabled local host";
        let debug = self
            .simulation
            .debug()
            .filter(|_| self.local_owner == Some(id))
            .ok_or(AUTH_REQUIRED)?;
        match action {
            Action::Supplies => {
                if debug
                    .last_supplies
                    .is_some_and(|tick| self.tick().saturating_sub(tick) < 30)
                {
                    return Err(
                        "Resume play for a second before spawning more debug supplies".into(),
                    );
                }
                let manifest = debug.manifest.clone();
                let body = self
                    .player(id)
                    .ok_or("Unknown player")?
                    .body
                    .as_ref()
                    .ok_or("Missing player body")?;
                let position = Vec3::from_array(body.position).floor().as_ivec3();
                manifest.place_near(self, position)?;
                let tick = self.tick();
                self.simulation
                    .debug_mut()
                    .ok_or(AUTH_REQUIRED)?
                    .last_supplies = Some(tick);
            }
            Action::LevelUp | Action::LevelDown => {
                let delta = if matches!(action, Action::LevelUp) {
                    1.
                } else {
                    -1.
                };
                self.simulation.adjust_player_level(id, delta)?;
            }
        }
        self.simulation.request_save(true);
        Ok(())
    }
}
