//! Original voltage editing and slider rules. No devices, renderer or transport.
pub const EDITABLE_IDS: [u16; 10] = [138, 141, 142, 186, 188, 191, 200, 212, 224, 237];

pub fn editable(value: u32) -> bool {
    EDITABLE_IDS.contains(&((value & 1023) as u16))
}

pub fn supported(value: u32) -> bool {
    matches!(value & 1023, 138 | 141 | 142)
}

pub fn volts(level: u8) -> f32 {
    1.5 * f32::from(level) / 15.
}
