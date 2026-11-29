//! VitalStatsWidget's seven read-only value projections, in source row order.
//! Inputs are health, stamina, food, rest, temperature, wetness and level.
pub fn values(input: [f32; 7]) -> [f32; 7] {
    let [health, stamina, food, rest, temperature, wetness, level] = input;
    [
        health,
        stamina,
        food,
        rest,
        temperature / 24.,
        wetness,
        level - level.floor(),
    ]
    .map(|value| value.clamp(0., 1.))
}

use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RowView {
    pub reason: crate::level_details::Reason,
    pub value: Option<f32>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FactorView {
    pub kind: crate::level_details::Kind,
    pub total: Option<f32>,
    pub rows: Vec<RowView>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub name: String,
    pub female: bool,
    pub level: f32,
    pub bars: [f32; 7],
    pub insulation: f32,
    pub headline: [Option<f32>; 4],
    pub details: [FactorView; 4],
}
