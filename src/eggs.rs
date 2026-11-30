//! Original egg metadata, packing and projectile-impact hatch decision.
use crate::noise::Random;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::OnceLock};
#[derive(Deserialize)]
pub struct Type {
    pub index: u32,
    pub template: String,
}
#[derive(Deserialize)]
pub struct Data {
    pub profiles: BTreeMap<String, f32>,
    pub types: Vec<Type>,
}
pub fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| {
        let d: Data = serde_json::from_str(include_str!("data/eggs24.json")).unwrap();
        assert!(
            d.types.len() <= 4096
                && d.types
                    .iter()
                    .enumerate()
                    .all(|(i, t)| t.index == i as u32 && !t.template.is_empty())
        );
        assert!(d.profiles.values().all(|v| v.is_finite() && *v >= 0.));
        d
    })
}
pub fn egg_type(template: &str) -> Option<&'static Type> {
    data().types.iter().find(|t| t.template == template)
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
    if index as usize >= self::data().types.len() {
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
