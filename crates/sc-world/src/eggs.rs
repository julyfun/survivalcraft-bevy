//! Original egg metadata, packing and projectile-impact hatch decision.
use sc_core::noise::Random;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Type {
    pub index: u32,
    pub template: String,
}
pub fn laid_value(index: u32) -> u32 {
    118 | ((((index & 4095) << 4) | 2) << 14)
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Notice {
    TooManyCreatures,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Impact {
    None,
    TooMany,
    Spawn { index: u32, yaw: f32 },
}
pub fn impact(
    random: &mut Random,
    value: u32,
    creative: bool,
    population: usize,
    egg_count: usize,
) -> Result<Impact, &'static str> {
    let data = value >> 14;
    if data & 1 != 0 {
        return Ok(Impact::None);
    }
    if !creative && random.unit() > if data & 2 != 0 { 0.15 } else { 1. } {
        return Ok(Impact::None);
    }
    if population >= 45 {
        return Ok(Impact::TooMany);
    }
    let index = (data >> 4) & 4095;
    if index as usize >= egg_count {
        return Err("Invalid egg type");
    }
    Ok(Impact::Spawn {
        index,
        yaw: random.unit() * std::f32::consts::TAU,
    })
}

#[cfg(test)]
#[path = "eggs_tests.rs"]
mod tests;
