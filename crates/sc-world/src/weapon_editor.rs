//! Original weapon editor rules. No input device, window, renderer or language.
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub slot: usize,
    pub contents: u32,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum CrossbowAction {
    Begin,
    Pull(u8),
    Release,
}
pub fn supported(value: u32) -> bool {
    matches!(value & 1023, 191 | 200 | 212)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instruction {
    LoadArrow,
    Pull,
    LoadBolt,
    LoadPowder,
    LoadWad,
    LoadBullet,
    Ready,
}
pub fn instruction(value: u32) -> Instruction {
    let data = value >> 14;
    match value & 1023 {
        191 if data & 0xf0 == 0 => Instruction::LoadArrow,
        200 if data & 15 < 15 => Instruction::Pull,
        200 if data & 0xf0 == 0 => Instruction::LoadBolt,
        212 => match data & 3 {
            0 => Instruction::LoadPowder,
            1 => Instruction::LoadWad,
            2 => Instruction::LoadBullet,
            _ => Instruction::Ready,
        },
        _ => Instruction::Ready,
    }
}
pub fn can_pull(value: u32) -> bool {
    value & 1023 == 200 && ((value >> 14) & 15 < 15 || (value >> 14) & 0xf0 == 0)
}
/// Convert frozen legacy musket bit layout (`bullet@4..8, wear@8..15`) to the contiguous layout.
#[cfg(test)]
pub(crate) fn legacy_musket(value: u32) -> u32 {
    if value & 1023 != 212 {
        return value;
    }
    let data = value >> 14;
    let load_hammer = data & 7;
    let bullet = (data >> 4) & 7;
    let wear = (data >> 8) & 127;
    let unused_top = (data >> 16) & 3;
    (value & 0x3fff) | ((load_hammer | (bullet << 3) | (wear << 6) | (unused_top << 13)) << 14)
}

pub fn transition(value: u32, action: CrossbowAction) -> Result<u32, &'static str> {
    if value & 1023 != 200 {
        return Err("Item is not a crossbow");
    }
    let draw = (value >> 14) & 15;
    let next = match action {
        CrossbowAction::Begin if can_pull(value) => draw,
        CrossbowAction::Pull(n) if n <= 15 => u32::from(n),
        CrossbowAction::Release if draw == 15 => return Ok(value),
        CrossbowAction::Release => 0,
        _ => return Err("Crossbow cannot be pulled"),
    };
    Ok(200 | ((((value >> 14) & !15) | next) << 14))
}
