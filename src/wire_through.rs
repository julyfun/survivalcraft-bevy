//! Original five opaque through-wire cubes: one uncolored conductive axis.
pub const IDS: [u16; 5] = [153, 154, 155, 223, 243];
pub fn supported(value: u32) -> bool {
    IDS.contains(&((value & 1023) as u16))
}
pub fn wired_face(data: u32) -> u8 {
    match data & 3 {
        0 => 0,
        1 => 1,
        _ => 4,
    }
}
pub fn opposite(face: u8) -> u8 {
    [2, 3, 0, 1, 5, 4][usize::from(face)]
}
pub fn set_face(data: u32, face: i32) -> u32 {
    (data & !3)
        | match face {
            0 | 2 => 0,
            1 | 3 => 1,
            _ => 2,
        }
}
pub fn faces(value: u32, face: u8) -> u8 {
    let wired = wired_face(value >> 14);
    let other = opposite(wired);
    if face == wired || face == other {
        (1 << wired) | (1 << other)
    } else {
        0
    }
}
pub fn connector(value: u32, mount: u8, face: u8) -> Option<u8> {
    (faces(value, mount) != 0 && face == opposite(mount)).then_some(2)
}
pub fn placement(item: u32, forward: [f32; 3]) -> Option<u32> {
    if !supported(item) {
        return None;
    }
    let [x, y, z] = forward;
    let scores = [z, x, -z, -x, y, -y];
    let mut best = f32::NEG_INFINITY;
    let mut face = 0;
    for (i, score) in scores.into_iter().enumerate() {
        if score > best {
            best = score;
            face = i as i32;
        }
    }
    Some((item & 1023) | (set_face(0, face) << 14))
}
pub fn tile(value: u32, face: usize) -> u32 {
    let pair = match value & 1023 {
        153 => (168, 4),
        154 => (184, 1),
        155 => (216, 78),
        223 => (152, 70),
        243 => (136, 16),
        _ => unreachable!(),
    };
    if faces(value, face as u8) != 0 {
        pair.0
    } else {
        pair.1
    }
}
