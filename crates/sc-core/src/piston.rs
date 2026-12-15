//! Piston fields operate on complete cell values.
pub const BLOCK_ID: u32 = 237;
pub const HEAD_BLOCK_ID: u32 = 238;
const DATA: u32 = 14;
const SPEEDS: [(f32, (f32, f32)); 4] = [
    (5.0, (0.0, 0.5)),
    (4.5, (0.6, 0.6)),
    (4.0, (0.9, 0.9)),
    (3.5, (1.2, 1.2)),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum PistonMode {
    Pushing = 0,
    Pulling = 1,
    StrictPulling = 2,
}

impl PistonMode {
    fn decode(bits: u32) -> Option<Self> {
        match bits & 3 {
            0 => Some(Self::Pushing),
            1 => Some(Self::Pulling),
            2 => Some(Self::StrictPulling),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PistonSettings {
    pub max_extension: u8,
    pub pull_count: u8,
    pub speed: u8,
}

impl PistonSettings {
    pub fn valid(self) -> bool {
        (1..=8).contains(&self.max_extension)
            && (1..=8).contains(&self.pull_count)
            && usize::from(self.speed) < SPEEDS.len()
    }
}

/// Blocks per second and (start, stop) smoothness.
pub fn speed_params(speed: u8) -> (f32, (f32, f32)) {
    SPEEDS[usize::from(speed)]
}

pub fn is_extended(value: u32) -> bool {
    value & (1 << DATA) != 0
}

pub fn mode(value: u32) -> Option<PistonMode> {
    PistonMode::decode(value >> (DATA + 1))
}

pub fn face(value: u32) -> u8 {
    ((value >> (DATA + 3)) & 7) as u8
}

pub fn settings(value: u32) -> PistonSettings {
    let data = value >> DATA;
    PistonSettings {
        max_extension: ((data >> 6) & 7) as u8 + 1,
        pull_count: ((data >> 9) & 7) as u8 + 1,
        speed: ((data >> 12) & 3) as u8,
    }
}

pub fn valid(value: u32) -> bool {
    value & 1023 == BLOCK_ID
        && value >> (DATA + 14) == 0
        && mode(value).is_some()
        && face(value) < 6
}

pub fn with_face(value: u32, face: u8) -> u32 {
    assert!(face < 6);
    (value & !(7 << (DATA + 3))) | (u32::from(face) << (DATA + 3))
}

pub fn with_extended(value: u32, extended: bool) -> u32 {
    (value & !(1 << DATA)) | (u32::from(extended) << DATA)
}

pub fn with_settings(value: u32, settings: PistonSettings) -> u32 {
    assert!(settings.valid());
    let bits = u32::from(settings.max_extension - 1)
        | (u32::from(settings.pull_count - 1) << 3)
        | (u32::from(settings.speed) << 6);
    (value & !(0xff << (DATA + 6))) | (bits << (DATA + 6))
}

pub fn placement_face([x, y, z]: [f32; 3]) -> u8 {
    let dots = [z, x, -z, -x, y, -y];
    (1..6).fold(0, |best, i| if dots[i] < dots[best] { i } else { best }) as u8
}

pub fn head_mode(value: u32) -> Option<PistonMode> {
    PistonMode::decode(value >> DATA)
}

pub fn head_is_shaft(value: u32) -> bool {
    value & (4 << DATA) != 0
}

pub fn head_face(value: u32) -> u8 {
    face(value)
}

pub fn head_value(mode: PistonMode, face: u8, is_shaft: bool) -> u32 {
    let data = mode as u32 | (u32::from(is_shaft) << 2);
    with_face(HEAD_BLOCK_ID | (data << DATA), face)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        for m in [
            PistonMode::Pushing,
            PistonMode::Pulling,
            PistonMode::StrictPulling,
        ] {
            for f in 0..6 {
                for flag in [false, true] {
                    let head = head_value(m, f, flag);
                    let direction = u32::from(f) << 3;
                    assert_eq!(
                        head,
                        238 | ((direction | m as u32 | (u32::from(flag) << 2)) << 14)
                    );
                    assert_eq!(
                        (head_mode(head), head_face(head), head_is_shaft(head)),
                        (Some(m), f, flag)
                    );

                    let base = BLOCK_ID | ((m as u32) << 15);
                    let placed = with_extended(with_face(base, f), flag);
                    for bits in 0..256 {
                        let raw = placed | (bits << 20);
                        let s = settings(raw);
                        assert!(valid(raw) && s.valid());
                        assert_eq!(s.max_extension, (bits & 7) as u8 + 1);
                        assert_eq!(s.pull_count, ((bits >> 3) & 7) as u8 + 1);
                        assert_eq!(s.speed, (bits >> 6) as u8);
                        assert_eq!((mode(raw), face(raw), is_extended(raw)), (Some(m), f, flag));
                        assert_eq!(with_settings(placed | (0xff << 20), s), raw);
                    }
                }
            }
        }
    }

    #[test]
    fn invalid_fields() {
        for data in [6, 6 << 3, 1 << 14] {
            assert!(!valid(BLOCK_ID | (data << DATA)));
        }
        for (max_extension, pull_count, speed) in [(0, 1, 0), (1, 9, 0), (1, 1, 4)] {
            assert!(
                !PistonSettings {
                    max_extension,
                    pull_count,
                    speed
                }
                .valid()
            );
        }
    }

    #[test]
    fn first_opposing_face() {
        for (eye, expected) in [
            ([0., 0., -1.], 0),
            ([-1., 0., 0.], 1),
            ([0., 0., 1.], 2),
            ([1., 0., 0.], 3),
            ([0., -1., 0.], 4),
            ([0., 1., 0.], 5),
            ([-1., -1., -1.], 0),
            ([1., 1., 1.], 2),
            ([0.; 3], 0),
        ] {
            assert_eq!(placement_face(eye), expected);
        }
    }
}
