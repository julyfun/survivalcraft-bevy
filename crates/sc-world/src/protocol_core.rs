//! Shared wire types and inventory rules for protocol cabinets.
use crate::{
    inventory::{HOT_SLOTS, Inventory, Slot},
    item_processing::replacement,
    protocol::PlayerId,
    weapon_editor::{self, Instruction},
};
use bevy::math::{IVec3, Vec3};
use serde::{Deserialize, Serialize};

pub const CABINET: u32 = 3 | (0x15c01 << 14);
pub fn is_cabinet(value: u32) -> bool {
    value & !0x3c00 == CABINET
}
pub const MIN_SIZE: u16 = 16;
pub const MAX_SIZE: u16 = 1024;
pub const RELOAD_TICKS: u64 = 10;
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Action {
    Place,
    Remove([i32; 3]),
    Enable([i32; 3], bool),
    Resize([i32; 3], u8, u16),
    Reload { slot: u8, weapon: u32 },
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cabinet {
    pub cell: [i32; 3],
    pub owner: PlayerId,
    pub enabled: bool,
    pub size: [u16; 3],
    #[serde(default)]
    pub village: bool,
}
impl Cabinet {
    pub fn origin(self) -> Vec3 {
        IVec3::from_array(self.cell).as_vec3() + Vec3::new(0.5, 0., 0.5)
    }
    pub fn center(self) -> Vec3 {
        self.origin() + Vec3::Y * 2.
    }
    pub fn half(self) -> Vec3 {
        Vec3::from_array(self.size.map(f32::from)) * 0.5
    }
    pub fn covers(self, eye: Vec3) -> bool {
        self.enabled && (eye - self.center()).abs().cmplt(self.half()).all()
    }
    pub fn accessible(self, id: PlayerId, eye: Vec3) -> bool {
        !self.village
            && (self.owner == id || self.owner == 0)
            && eye.distance(self.origin() + Vec3::Y * 0.5) <= 4.5
    }
}
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub cabinets: Vec<Cabinet>,
    pub loading: Vec<(PlayerId, f32)>,
}
impl View {
    pub fn empty(&self) -> bool {
        self.cabinets.is_empty() && self.loading.is_empty()
    }
    pub fn progress(&self, id: PlayerId) -> Option<f32> {
        self.loading
            .iter()
            .find_map(|&(owner, t)| (owner == id).then_some(t))
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct Load {
    pub loaded: u32,
    pub sources: Vec<usize>,
}

/// Simulate the same one-item operations as the manual editor without touching the bag.
pub fn plan(inventory: &Inventory, mut weapon: Slot) -> Result<Load, Instruction> {
    use Instruction::*;
    let mut sources = Vec::new();
    let original = weapon.value;
    loop {
        let step = weapon_editor::instruction(weapon.value);
        match step {
            Ready if weapon.value != original => {
                return Ok(Load {
                    loaded: weapon.value,
                    sources,
                });
            }
            Ready => return Err(Ready),
            Pull => {
                weapon.value = weapon_editor::transition(
                    weapon.value,
                    weapon_editor::CrossbowAction::Pull(15),
                )
                .map_err(|_| Pull)?;
            }
            _ => {
                let (index, value) = (0..usize::from(inventory.visible))
                    .chain(HOT_SLOTS..inventory.slots.len())
                    .find_map(|i| {
                        let item = inventory.item(i)?;
                        // The manual editor also accepts weapon attachments.
                        if !matches!(item & 1023, 109 | 205 | 214 | 192) {
                            return None;
                        }
                        replacement(weapon, item).map(|v| (i, v))
                    })
                    .ok_or(step)?;
                weapon.value = value;
                sources.push(index);
            }
        }
    }
}
