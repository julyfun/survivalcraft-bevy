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
        if self.local_owner != Some(id) || self.debug.is_none() {
            return Err("Debug commands require the enabled local host".into());
        }
        match action {
            Action::Supplies => {
                let debug = self.debug.as_ref().unwrap();
                if debug
                    .last_supplies
                    .is_some_and(|tick| self.tick.saturating_sub(tick) < 30)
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
                self.debug.as_mut().unwrap().last_supplies = Some(self.tick);
            }
            Action::LevelUp | Action::LevelDown => {
                let catalog = &self.catalog;
                self.simulation.configure_player(id, |a| {
                    let delta = if matches!(action, Action::LevelUp) {
                        1.
                    } else {
                        -1.
                    };
                    a.view.level = (a.view.level.floor() + delta).clamp(1., 100.);
                    a.view.personal_crafting.refresh(catalog, a.view.level);
                })?;
            }
        }
        self.save_requested = true;
        Ok(())
    }
}
