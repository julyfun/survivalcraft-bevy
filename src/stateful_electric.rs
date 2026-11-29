//! Stateful circuit rules from the original Counter and SR latch.
//! All inputs are ordered local connector directions; no engine or transport dependencies.
pub const IDS: [u16; 2] = [184, 146];
pub fn supported(value: u32) -> bool {
    IDS.contains(&((value & 1023) as u16))
}
pub fn connector(value: u32, mount: u8, face: u8) -> Option<u8> {
    if mount != crate::logic_gates::mounted_face(value) {
        return None;
    }
    let d = crate::electricity::connector_direction(mount, (value >> 14 & 3) as u8, face)?;
    match (value & 1023, d) {
        (184, 1 | 3 | 4) | (146, 1..=3) => Some(0),
        (184, 0 | 2) | (146, 0 | 4) => Some(1),
        _ => None,
    }
}
#[derive(Clone, Debug)]
pub enum Memory {
    Counter {
        count: i32,
        overflow: bool,
        plus_allowed: bool,
        minus_allowed: bool,
    },
    Latch {
        voltage: f32,
        set_allowed: bool,
        reset_allowed: bool,
        clock_allowed: bool,
    },
}
impl Memory {
    pub fn new(id: u16, persistent: Option<f32>) -> Self {
        let voltage = persistent.unwrap_or(0.);
        match id {
            184 => Self::Counter {
                count: (voltage.abs() * 15.).round_ties_even() as i32,
                overflow: voltage < 0.,
                plus_allowed: true,
                minus_allowed: true,
            },
            146 => Self::Latch {
                voltage,
                set_allowed: true,
                reset_allowed: true,
                clock_allowed: true,
            },
            _ => unreachable!("unsupported stateful element"),
        }
    }
    pub fn output(&self, direction: Option<u8>) -> f32 {
        match self {
            Self::Counter {
                count, overflow, ..
            } => match direction {
                Some(0) => *count as f32 / 15.,
                Some(2) if *overflow => 1.,
                _ => 0.,
            },
            Self::Latch { voltage, .. } => *voltage,
        }
    }
    /// Return a persistent write only when the original Simulate returns true.
    /// Duplicate connections use the last value, including a low clock connection.
    pub fn advance(&mut self, inputs: &[(u8, f32)]) -> Option<f32> {
        let mut levels = [false; 5];
        let mut present = [false; 5];
        for &(direction, voltage) in inputs {
            if let Some(level) = levels.get_mut(usize::from(direction)) {
                *level = voltage >= 0.5;
                present[usize::from(direction)] = true;
            }
        }
        match self {
            Self::Counter {
                count,
                overflow,
                plus_allowed,
                minus_allowed,
            } => {
                let old = (*count, *overflow);
                if levels[3] && *plus_allowed {
                    *plus_allowed = false;
                    (*count, *overflow) = if *count < 15 {
                        (*count + 1, false)
                    } else {
                        (0, true)
                    };
                } else if levels[1] && *minus_allowed {
                    *minus_allowed = false;
                    (*count, *overflow) = if *count > 0 {
                        (*count - 1, false)
                    } else {
                        (15, true)
                    };
                } else if levels[4] {
                    // Original m_resetAllowed is never set false: held reset
                    // applies on every scheduled evaluation after +/- priority.
                    (*count, *overflow) = (0, false);
                }
                if !levels[3] {
                    *plus_allowed = true;
                }
                if !levels[1] {
                    *minus_allowed = true;
                }
                (old != (*count, *overflow))
                    .then(|| *count as f32 / 15. * if *overflow { -1. } else { 1. })
            }
            Self::Latch {
                voltage,
                set_allowed,
                reset_allowed,
                clock_allowed,
            } => {
                let old = *voltage;
                if present[2] {
                    if levels[2] && *clock_allowed {
                        *clock_allowed = false;
                        if levels[1] && levels[3] {
                            *voltage = if *voltage >= 0.5 { 0. } else { 1. };
                        } else if levels[1] {
                            *voltage = 1.;
                        } else if levels[3] {
                            *voltage = 0.;
                        }
                    }
                } else if levels[1] && *set_allowed {
                    *set_allowed = false;
                    *voltage = 1.;
                } else if levels[3] && *reset_allowed {
                    *reset_allowed = false;
                    *voltage = 0.;
                }
                if !levels[2] {
                    *clock_allowed = true;
                }
                if !levels[1] {
                    *set_allowed = true;
                }
                if !levels[3] {
                    *reset_allowed = true;
                }
                (*voltage != old).then_some(*voltage)
            }
        }
    }
}
#[cfg(test)]
#[path = "stateful_electric_tests.rs"]
mod tests;
