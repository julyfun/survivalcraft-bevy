//! Logical electrical parameter editing. Shared by authority and presentation.
use crate::inventory::Slot;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Voltage,
    Delay,
}
impl Kind {
    pub fn for_value(value: u32) -> Option<Self> {
        if crate::voltage_editor::supported(value) {
            Some(Self::Voltage)
        } else if value & 1023 == 224 {
            Some(Self::Delay)
        } else {
            None
        }
    }
    pub fn maximum(self) -> u8 {
        match self {
            Self::Voltage => 15,
            Self::Delay => 255,
        }
    }
    pub fn read(self, value: u32) -> u8 {
        match self {
            Self::Voltage => crate::electricity::voltage_level(value),
            Self::Delay => crate::delay_gates::parameter(value),
        }
    }
    pub fn apply(self, value: u32, level: u8) -> Option<u32> {
        if Self::for_value(value) != Some(self) || level > self.maximum() {
            return None;
        }
        Some(match self {
            Self::Voltage => crate::electricity::set_voltage(value, u32::from(level)),
            Self::Delay => crate::delay_gates::set_parameter(value, u32::from(level)),
        })
    }
    pub fn edited_slot(self, old: Slot, level: u8, creative: bool) -> Option<Slot> {
        if old.count == 0 {
            return None;
        }
        let value = self.apply(old.value, level)?;
        Some(if value == old.value {
            old
        } else {
            Slot {
                value,
                count: if creative { crate::creative::COUNT } else { 1 },
            }
        })
    }
    pub fn invalid(self) -> &'static str {
        match self {
            Self::Voltage => "voltage:invalid",
            Self::Delay => "delay:invalid",
        }
    }
    pub fn changed(self) -> &'static str {
        match self {
            Self::Voltage => "voltage:changed",
            Self::Delay => "delay:changed",
        }
    }
    pub fn reach(self) -> &'static str {
        match self {
            Self::Voltage => "voltage:reach",
            Self::Delay => "delay:reach",
        }
    }
    pub fn snap(self, value: f32) -> u8 {
        value.clamp(0., f32::from(self.maximum())).round_ties_even() as u8
    }
    pub fn adjusted(self, mut level: u8, minus: bool, plus: bool) -> u8 {
        if minus {
            level = level.saturating_sub(1);
        }
        if plus {
            level = level.saturating_add(1).min(self.maximum());
        }
        level
    }
    pub fn dragged(self, x: f32, width: f32, thumb: f32) -> u8 {
        let maximum = f32::from(self.maximum());
        self.snap(maximum * ((x - thumb / 2.) / (width - thumb)))
    }
}
pub fn seconds(level: u8) -> f32 {
    (f32::from(level) + 1.) * 0.01
}
#[cfg(all(test, feature = "client"))]
#[path = "electric_parameter_tests.rs"]
mod tests;
