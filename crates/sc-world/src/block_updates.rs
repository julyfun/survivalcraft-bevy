//! Changed-cell reactions, independent of rendering and input. Work is queued
//! only by actual writes, so quiet terrain never needs a support/heat scan.
use bevy::math::IVec3;
pub fn door(id: u16) -> bool {
    matches!(id, 56..=58)
}

fn solid(value: u32) -> bool {
    !crate::thermal::properties(value).transparent
}

pub fn door_floor(world: &crate::terrain::Terrain, p: IVec3) -> bool {
    solid(world.value(p - IVec3::Y))
}

pub fn unsupported(world: &crate::terrain::Terrain, p: IVec3, value: u32) -> Option<bool> {
    let floor = p - IVec3::Y;
    match value & 1023 {
        19 | 20 | 24 | 25 | 28 | 99 | 174 | 204 => {
            (!matches!(world.get(floor), 2 | 7 | 8 | 168)).then_some(false)
        }
        131 | 244 => (!matches!(world.get(floor), 2 | 8 | 168)).then_some(false),
        132 => {
            let support = world.value(floor);
            (crate::ladders::face_transparent(support, 4).unwrap_or(true)
                && !crate::electric_shapes::fence(support))
            .then_some(false)
        }
        119 => (!door_floor(world, p)).then_some(false),
        56..=58 => (!door(world.get(floor)) && !door_floor(world, p)).then_some(false),
        83 | 84 => {
            let data = value >> 14;
            let hinge = [IVec3::Z, IVec3::X, IVec3::NEG_Z, IVec3::NEG_X][(data & 3) as usize];
            let level = if data & 8 == 0 {
                IVec3::NEG_Y
            } else {
                IVec3::Y
            };
            (![p - hinge, p + level, p + level - hinge]
                .into_iter()
                .any(|cell| solid(world.value(cell))))
            .then_some(false)
        }
        127 if !matches!(world.get(p - IVec3::Y), 7 | 127) => Some(false),
        197 => {
            let face = (value >> 14 & 3) as usize;
            let above = world.value(p + IVec3::Y);
            if above & 1023 == 197 && (above >> 14 & 3) as usize == face {
                return None;
            }
            let d = [IVec3::Z, IVec3::X, IVec3::NEG_Z, IVec3::NEG_X][face];
            (!world.collidable[world.get(p + d) as usize]).then_some(true)
        }
        _ => None,
    }
}
