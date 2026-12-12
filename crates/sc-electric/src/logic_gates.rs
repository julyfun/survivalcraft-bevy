//! Six original four-bit gates, packed rotation and placement. No devices or rendering.
pub const IDS: [u16; 6] = [140, 137, 143, 156, 134, 135];
pub fn supported(value: u32) -> bool {
    IDS.contains(&((value & 1023) as u16))
}
pub fn mounted_face(value: u32) -> u8 {
    ((value >> 16) & 7) as u8
}
pub fn rotate(value: u32) -> u32 {
    (value & !(3 << 14)) | ((((value >> 14) + 1) & 3) << 14)
}
pub fn placement(item: u32, face: usize, forward: [f32; 3]) -> Option<u32> {
    if !supported(item) {
        return None;
    }
    Some(mounted_placement(item, face, forward))
}
pub fn mounted_placement(item: u32, face: usize, forward: [f32; 3]) -> u32 {
    let rotation = if face < 4 {
        0
    } else {
        let scores = [forward[2], forward[0], -forward[2], -forward[0]];
        let max = scores.into_iter().fold(f32::NEG_INFINITY, f32::max);
        [2, 1, 0, 3][scores.iter().position(|v| *v == max).unwrap_or(0)]
    };
    let data = (((item >> 14) & !28) | (face as u32) << 2) & !3 | rotation;
    (item & 1023) | (data << 14)
}
pub fn output(id: u16, inputs: &[f32]) -> f32 {
    let bits = |v: f32| (v * 15.).round_ties_even() as i32;
    let or = || inputs.iter().fold(0, |a, v| a | bits(*v));
    let result = match id {
        140 => !inputs.first().copied().map_or(0, bits) & 15,
        137 | 134 if inputs.len() == 2 => {
            let v = bits(inputs[0]) & bits(inputs[1]);
            if id == 134 { !v & 15 } else { v }
        }
        137 | 134 => 0,
        143 => or(),
        156 => inputs.iter().fold(0, |a, v| a ^ bits(*v)),
        135 => !or() & 15,
        _ => unreachable!("not a supported gate"),
    };
    result as f32 / 15.
}
#[cfg(test)]
#[path = "logic_gates_tests.rs"]
mod tests;
