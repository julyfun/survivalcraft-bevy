//! Logical electrical parameter editing. Shared by authority and presentation.
use crate::inventory::Slot;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Voltage,
    Delay,
}
impl Kind {
    pub fn for_value(value: u32) -> Option<Self> {
        if sc_electric::voltage_editor::supported(value) {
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
            Self::Voltage => sc_electric::electricity::voltage_level(value),
            Self::Delay => sc_electric::delay_gates::parameter(value),
        }
    }
    pub fn apply(self, value: u32, level: u8) -> Option<u32> {
        if Self::for_value(value) != Some(self) || level > self.maximum() {
            return None;
        }
        Some(match self {
            Self::Voltage => sc_electric::electricity::set_voltage(value, u32::from(level)),
            Self::Delay => sc_electric::delay_gates::set_parameter(value, u32::from(level)),
        })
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
        self.snap(maximum * drag_fraction(x, width, thumb))
    }
}
pub fn drag_fraction(x: f32, width: f32, thumb: f32) -> f32 {
    ((x - thumb / 2.) / (width - thumb)).clamp(0., 1.)
}
pub fn seconds(level: u8) -> f32 {
    (f32::from(level) + 1.) * 0.01
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parameter {
    Scalar(Kind, u8),
    Piston(sc_core::piston::PistonSettings),
    Program(u32),
    Sign,
    Dispenser { shoot: bool, accepts_drops: bool },
}

pub fn program_size(value: u32) -> Option<usize> {
    match value & 1023 {
        186 => Some(256),
        188 => Some(16),
        _ => None,
    }
}

pub fn sign(value: u32) -> bool {
    matches!(value & 1023, 97 | 98 | 210 | 211)
}

pub fn valid_sign(text: &str) -> bool {
    text.split('\n').count() <= 4 && text.split('\n').all(|line| {
        line.chars().count() <= 24 && !line.chars().any(char::is_control)
    })
}

impl Parameter {
    pub fn read(value: u32) -> Option<Self> {
        use sc_core::piston;
        if program_size(value).is_some() {
            Some(Self::Program(value >> 14))
        } else if value & 1023 == 216 {
            Some(Self::Dispenser {
                shoot: value & (8 << 14) != 0,
                accepts_drops: value & (16 << 14) != 0,
            })
        } else if piston::valid(value) {
            Some(Self::Piston(piston::settings(value)))
        } else {
            Kind::for_value(value).map(|kind| Self::Scalar(kind, kind.read(value)))
        }
    }

    pub fn apply(self, value: u32) -> Option<u32> {
        use sc_core::piston;
        match self {
            Self::Scalar(kind, level) => kind.apply(value, level),
            Self::Sign => None,
            Self::Piston(settings) => (piston::valid(value) && settings.valid())
                .then(|| piston::with_settings(value, settings)),
            Self::Program(index) => (program_size(value).is_some() && index < (1 << 18))
                .then_some((value & 1023) | (index << 14)),
            Self::Dispenser {
                shoot,
                accepts_drops,
            } => (value & 1023 == 216).then(|| {
                (value & !(24 << 14)) | (u32::from(shoot) << 17) | (u32::from(accepts_drops) << 18)
            }),
        }
    }

    pub fn edited_slot(self, old: Slot, creative: bool) -> Option<Slot> {
        if old.count == 0 {
            return None;
        }
        let value = self.apply(old.value)?;
        Some(
            if value == old.value || matches!(self, Self::Program(_) | Self::Dispenser { .. }) {
                Slot { value, ..old }
            } else {
                Slot {
                    value,
                    count: if creative { crate::creative::COUNT } else { 1 },
                }
            },
        )
    }

    pub fn error(self, reason: &str) -> String {
        let name = match self {
            Self::Scalar(Kind::Voltage, _) => "voltage",
            Self::Scalar(Kind::Delay, _) => "delay",
            Self::Piston(_) => "piston",
            Self::Program(_) => "program",
            Self::Sign => "sign",
            Self::Dispenser { .. } => "dispenser",
        };
        format!("{name}:{reason}")
    }
}
