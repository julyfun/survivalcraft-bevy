//! Shared wire types and inventory rules for protocol cabinets.
use crate::{
    inventory::{Inventory, Slot},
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
pub const MIN_SIZE: u8 = 4;
pub const MAX_SIZE: u8 = 32;
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Action {
    Place,
    Remove([i32; 3]),
    Enable([i32; 3], bool),
    Resize([i32; 3], u8, u8),
    Reload { slot: u8, weapon: u32, ammo: u32 },
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cabinet {
    pub cell: [i32; 3],
    pub owner: PlayerId,
    pub enabled: bool,
    pub size: [u8; 3],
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
        (self.owner == id || self.owner == 0) && eye.distance(self.origin() + Vec3::Y * 0.5) <= 4.5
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
    pub ticks: u64,
    pub sources: Vec<usize>,
}

/// Simulate the same one-item operations as the manual editor without touching the bag.
pub fn plan(inventory: &Inventory, mut weapon: Slot, ammo: u32) -> Result<Load, Instruction> {
    use Instruction::*;
    let mut sources = Vec::new();
    let mut ticks = 0;
    loop {
        let step = weapon_editor::instruction(weapon.value);
        match step {
            Ready if ticks > 0 => {
                return Ok(Load {
                    loaded: weapon.value,
                    ticks,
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
                ticks += 18;
            }
            _ => {
                let final_round = matches!(step, LoadBullet | LoadBolt | LoadArrow);
                let (index, value) = inventory
                    .slots
                    .iter()
                    .enumerate()
                    .find_map(|(i, s)| {
                        if s.count == 0
                            || (final_round && s.value != ammo)
                            || !matches!(s.value & 1023, 109 | 205 | 214 | 192)
                        {
                            return None;
                        }
                        replacement(weapon, s.value).map(|v| (i, v))
                    })
                    .ok_or(step)?;
                weapon.value = value;
                sources.push(index);
                ticks += if step == LoadArrow { 12 } else { 10 };
            }
        }
    }
}

/// Inventory order is the default. Stack duplicates do not create extra choices.
pub fn rounds(bag: &Inventory, weapon: Slot) -> Vec<u32> {
    let mut values = Vec::new();
    for s in &bag.slots {
        if s.count > 0
            && matches!(s.value & 1023, 192 | 214)
            && !values.contains(&s.value)
            && plan(bag, weapon, s.value).is_ok()
        {
            values.push(s.value);
        }
    }
    values
}
