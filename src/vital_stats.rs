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
