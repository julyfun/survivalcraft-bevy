//! Original voltage editing and slider rules. No devices, renderer or transport.
pub fn supported(value: u32) -> bool {
    matches!(value & 1023, 138 | 141 | 142)
}

pub fn volts(level: u8) -> f32 {
    1.5 * f32::from(level) / 15.
}
