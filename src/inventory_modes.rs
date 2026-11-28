//! The two original player inventory components remain independent. The active
//! component is already in PlayerView; only the inactive component stays private.
use crate::inventory::Inventory;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inactive {
    pub inventory: Inventory,
    pub selected: u8,
}
impl Inactive {
    pub fn valid(&self, active: &Inventory) -> bool {
        self.inventory.valid()
            && self.inventory.overflow.is_empty()
            && self.selected < 10
            && self.inventory.creative != active.creative
    }
}
pub fn select(
    active: &mut Inventory,
    selected: &mut u8,
    inactive: &mut Option<Inactive>,
    creative: bool,
) -> Result<(), String> {
    if inactive.as_ref().is_some_and(|other| !other.valid(active)) {
        return Err("Invalid inactive inventory".into());
    }
    if active.creative == creative {
        return Ok(());
    }
    let target = inactive.take().unwrap_or_else(|| Inactive {
        inventory: if creative {
            Inventory::creative()
        } else {
            Inventory::default()
        },
        selected: 0,
    });
    *inactive = Some(Inactive {
        inventory: std::mem::replace(active, target.inventory),
        selected: std::mem::replace(selected, target.selected),
    });
    Ok(())
}
