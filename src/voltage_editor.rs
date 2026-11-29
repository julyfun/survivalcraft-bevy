//! Original voltage editing and slider rules. No devices, renderer or transport.
use crate::inventory::Slot;
pub const EDITABLE_IDS: [u16; 10] = [138, 141, 142, 186, 188, 191, 200, 212, 224, 237];
pub fn editable(value: u32) -> bool {
    EDITABLE_IDS.contains(&((value & 1023) as u16))
}
pub fn supported(value: u32) -> bool {
    matches!(value & 1023, 138 | 141 | 142)
}
pub fn snap(value: f32) -> u8 {
    value.clamp(0., 15.).round_ties_even() as u8
}
pub fn dragged(x: f32, width: f32, thumb: f32) -> u8 {
    snap(15. * ((x - thumb / 2.) / (width - thumb)))
}
pub fn volts(level: u8) -> f32 {
    1.5 * f32::from(level) / 15.
}
pub fn edited_slot(old: Slot, level: u8, creative: bool) -> Option<Slot> {
    if !supported(old.value) || old.count == 0 || level > 15 {
        return None;
    }
    let value = crate::electricity::set_voltage(old.value, u32::from(level));
    Some(if value == old.value {
        old
    } else {
        Slot {
            value,
            count: if creative { crate::creative::COUNT } else { 1 },
        }
    })
}
#[cfg(test)]
#[path = "voltage_editor_tests.rs"]
mod tests;
