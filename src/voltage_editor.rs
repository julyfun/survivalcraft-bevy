//! Original voltage editing and slider rules. No devices, renderer or transport.
#[cfg(test)]
use crate::inventory::Slot;
pub const EDITABLE_IDS: [u16; 10] = [138, 141, 142, 186, 188, 191, 200, 212, 224, 237];
pub fn editable(value: u32) -> bool {
    EDITABLE_IDS.contains(&((value & 1023) as u16))
}
pub fn supported(value: u32) -> bool {
    matches!(value & 1023, 138 | 141 | 142)
}
#[cfg(test)]
pub fn snap(value: f32) -> u8 {
    crate::electric_parameter::Kind::Voltage.snap(value)
}
#[cfg(test)]
pub fn dragged(x: f32, width: f32, thumb: f32) -> u8 {
    crate::electric_parameter::Kind::Voltage.dragged(x, width, thumb)
}
pub fn volts(level: u8) -> f32 {
    1.5 * f32::from(level) / 15.
}
#[cfg(test)]
pub fn edited_slot(old: Slot, level: u8, creative: bool) -> Option<Slot> {
    crate::electric_parameter::Kind::Voltage.edited_slot(old, level, creative)
}
#[cfg(all(test, feature = "client"))]
#[path = "voltage_editor_tests.rs"]
mod tests;
