//! Small host-only debug commands. UI sends intents; the server chooses cells,
//! validates permissions and owns all inventory, level and persistence changes.
use crate::starter_supplies::Manifest;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Action {
    Supplies,
    LevelUp,
    LevelDown,
}
#[derive(Clone)]
pub struct Authority {
    pub manifest: Manifest,
    pub last_supplies: Option<u64>,
}
impl Authority {
    pub fn new(manifest: Manifest) -> Self {
        Self {
            manifest,
            last_supplies: None,
        }
    }
}
