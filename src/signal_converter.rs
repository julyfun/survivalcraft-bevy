//! Original bidirectional four-bit converters, independent of devices and rendering.
pub const IDS: [u16; 2] = [180, 181];
pub fn supported(value: u32) -> bool {
    IDS.contains(&((value & 1023) as u16))
}
pub fn connector(value: u32, mount: u8, face: u8) -> Option<u8> {
    if mount != crate::logic_gates::mounted_face(value) {
        return None;
    }
    let direction = crate::electricity::connector_direction(mount, (value >> 14 & 3) as u8, face)?;
    Some(match (value & 1023, direction) {
        (180, 4) | (181, 0..=3) => 1,
        (180, 0..=3) | (181, 4) => 0,
        _ => return None,
    })
}
#[derive(Clone, Debug)]
pub enum Converter {
    DigitalToAnalog(f32),
    AnalogToDigital(i32),
}
impl Converter {
    pub fn new(id: u16) -> Self {
        match id {
            180 => Self::DigitalToAnalog(0.),
            181 => Self::AnalogToDigital(0),
            _ => unreachable!(),
        }
    }
    pub fn output(&self, direction: Option<u8>) -> f32 {
        match self {
            Self::DigitalToAnalog(v) => *v,
            Self::AnalogToDigital(bits) => {
                let mask = match direction {
                    Some(0) => 1,
                    Some(3) => 2,
                    Some(2) => 4,
                    Some(1) => 8,
                    _ => 0,
                };
                if bits & mask != 0 { 1. } else { 0. }
            }
        }
    }
    pub fn advance(&mut self, inputs: &[(u8, f32)]) -> bool {
        match self {
            Self::DigitalToAnalog(voltage) => {
                let old = *voltage;
                *voltage = 0.;
                for &(direction, input) in inputs {
                    if input >= 0.5 {
                        let contribution = match direction {
                            0 => 1. / 15.,
                            3 => 2. / 15.,
                            2 => 4. / 15.,
                            1 => 8. / 15.,
                            _ => 0.,
                        };
                        // Original sums each eligible connection in order, including
                        // duplicates. OR-ing bits changes both values and float bits.
                        *voltage += contribution;
                    }
                }
                *voltage != old
            }
            Self::AnalogToDigital(bits) => {
                let old = *bits;
                for &(direction, input) in inputs {
                    if direction == 4 {
                        *bits = (input * 15.).round_ties_even() as i32;
                    }
                }
                // No In connection retains the current bits until the element is rebuilt.
                *bits != old
            }
        }
    }
}
#[cfg(test)]
#[path = "signal_converter_tests.rs"]
mod tests;
