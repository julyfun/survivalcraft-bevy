//! Changed-cell reactions, independent of rendering and input. Work is queued
//! only by actual writes, so quiet terrain never needs a support/heat scan.
use bevy::math::IVec3;

pub const NORMALS: [IVec3; 6] = [
    IVec3::Z,
    IVec3::X,
    IVec3::NEG_Z,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
];
const OPPOSITE: [usize; 6] = [2, 3, 0, 1, 5, 4];

pub fn exposes_treasure(world: &crate::terrain::Terrain, changed: IVec3, neighbor: u16) -> bool {
    neighbor == crate::treasure::GENERATOR && matches!(world.get(changed), 0 | 18)
}

pub fn door(id: u16) -> bool {
    matches!(id, 56..=58)
}

fn solid(value: u32) -> bool {
    !crate::thermal::properties(value).transparent
}

fn collidable(value: u32) -> bool {
    crate::thermal::properties(value).collidable
}

fn face_transparent(value: u32, face: usize) -> bool {
    crate::shapes::ladders::face_transparent(value, face).unwrap_or(true)
}

pub fn door_floor(world: &crate::terrain::Terrain, p: IVec3) -> bool {
    solid(world.value(p - IVec3::Y))
}

pub fn supported_by(value: u32, support: u32, face: usize, valid_cell: bool) -> bool {
    let p = crate::thermal::properties(support);
    if matches!(value & 1023, 133 | 138) {
        // Wire domains and batteries use the block-wide IsTransparent field.
        p.collidable && !p.transparent
    } else {
        // Mounted elements query a face and allow the top of fences.
        !valid_cell
            || (p.collidable && !face_transparent(support, face))
            || (face == 4 && crate::shapes::electric::fence(support))
    }
}

fn kills_grass(above: u32) -> bool {
    let id = (above & 1023) as u16;
    crate::fluids::max_level(id).is_some()
        || (collidable(above) && !face_transparent(above, 5))
}

/// Neighbor-driven in-place block transformation (returns `value` unchanged when no transition applies).
pub fn neighbor_transform(world: &crate::terrain::Terrain, p: IVec3, value: u32) -> u32 {
    if value & 1023 == 8 {
        let above = world.value(p + IVec3::Y);
        if above & 1023 == 61 {
            return 8 | (1 << 14);
        }
        return if kills_grass(above) { 2 } else { 8 };
    }
    value
}

/// Returns `Some(no_drop)` when `value` at `p` lacks valid support and must be destroyed.
pub fn unsupported(world: &crate::terrain::Terrain, p: IVec3, value: u32) -> Option<bool> {
    let id = value & 1023;
    let data = value >> 14;
    let floor = p - IVec3::Y;
    let floor_id = world.get(floor);
    match id {
        19 | 20 | 24 | 25 | 28 | 99 | 174 | 204 => {
            (!matches!(floor_id, 2 | 7 | 8 | 168)).then_some(false)
        }
        131 | 244 => (!matches!(floor_id, 2 | 8 | 168)).then_some(false),
        132 => {
            let support = world.value(floor);
            (!collidable(support)
                || (face_transparent(support, 4) && !crate::shapes::electric::fence(support)))
            .then_some(false)
        }
        119 | 167 | 189 | 208 | 209 | 261 => (!solid(world.value(floor))).then_some(false),
        61 => (!solid(world.value(floor))
            && !matches!(floor_id, 12 | 13 | 14 | 225 | 256 | 263))
        .then_some(false),
        56..=58 => (!door(floor_id) && !door_floor(world, p)).then_some(false),
        83 | 84 => {
            let hinge = NORMALS[(data & 3) as usize];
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
        127 => (!matches!(floor_id, 7 | 127)).then_some(false),
        197 => {
            let face = (data & 3) as usize;
            let above = world.value(p + IVec3::Y);
            if above & 1023 == 197 && (above >> 14 & 3) as usize == face {
                return None;
            }
            (!collidable(world.value(p + NORMALS[face]))).then_some(true)
        }
        31 => crate::shapes::torch::support_face(value)
            .and_then(|face| (!collidable(world.value(p - NORMALS[face]))).then_some(false)),
        59 | 213 => {
            let face = (data & 3) as usize;
            face_transparent(world.value(p - NORMALS[face]), face).then_some(false)
        }
        98 | 211 => {
            let face = (data & 3) as usize;
            (!collidable(world.value(p - NORMALS[face]))).then_some(false)
        }
        97 | 210 => {
            let support = if data & 8 != 0 { p + IVec3::Y } else { floor };
            (!collidable(world.value(support))).then_some(false)
        }
        120 | 121 => {
            let face = (data & 3) as usize;
            (!solid(world.value(p - NORMALS[face]))).then_some(false)
        }
        232 | 233 => {
            (!matches!(floor_id, 2 | 7 | 72) && u32::from(floor_id) != id).then_some(false)
        }
        226 | 229 => {
            let face = ((data >> 8) & 7) as usize;
            if face > 5 {
                return None;
            }
            let support = world.value(p - NORMALS[face]);
            (!collidable(support) || face_transparent(support, OPPOSITE[face])).then_some(false)
        }
        _ if id == 138 || sc_electric::electricity::is_mounted_electric(value) => {
            let face = sc_electric::electricity::mounted_face(value) as usize;
            if face > 5 {
                return None;
            }
            let support = p - NORMALS[face];
            (!supported_by(
                value,
                world.value(support),
                face,
                sc_core::is_valid_y(support.y),
            ))
            .then_some(false)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::Terrain;

    fn terrain_with(cells: &[(IVec3, u32)]) -> Terrain {
        let mut t = Terrain::new(0, false);
        for &(p, v) in cells {
            t.edit(p, v);
        }
        t
    }

    #[test]
    fn grass_transforms_to_dirt_under_opaque_or_fluid_and_tracks_snow() {
        let p = IVec3::new(4, 10, 4);
        let above = p + IVec3::Y;
        // Solid stone, bottom granite slab (id 53, data 0), and water kill grass.
        for killer in [3, 53, 18] {
            let t = terrain_with(&[(p, 8), (above, killer)]);
            assert_eq!(neighbor_transform(&t, p, 8), 2, "expected killer {killer}");
        }
        // Glass (15), Window (60), top granite slab (53, top bit=1), torch (31) keep grass.
        for safe in [15, 60, 53 | (1 << 14), 31] {
            let t = terrain_with(&[(p, 8), (above, safe)]);
            assert_eq!(neighbor_transform(&t, p, 8), 8, "expected safe {safe}");
        }
        // Snow (61) sets snowy grass data=1; removing snow clears data back to 0.
        let snowy = terrain_with(&[(p, 8), (above, 61)]);
        assert_eq!(neighbor_transform(&snowy, p, 8), 8 | (1 << 14));
        let cleared = terrain_with(&[(p, 8 | (1 << 14)), (above, 0)]);
        assert_eq!(neighbor_transform(&cleared, p, 8 | (1 << 14)), 8);
    }

    #[test]
    fn spikes_and_mounted_electric_blocks_require_valid_support() {
        let p = IVec3::new(4, 10, 4);
        // Floor-mounted spikes (face=4 -> encoded data=0): supported on stone or fence, breaks on air/glass.
        let floor_spikes = 86;
        assert_eq!(unsupported(&terrain_with(&[(p - IVec3::Y, 3)]), p, floor_spikes), None);
        assert_eq!(unsupported(&terrain_with(&[(p - IVec3::Y, 94)]), p, floor_spikes), None);
        assert_eq!(unsupported(&terrain_with(&[]), p, floor_spikes), Some(false));
        assert_eq!(unsupported(&terrain_with(&[(p - IVec3::Y, 15)]), p, floor_spikes), Some(false));

        // Wall-mounted spikes facing +Z (face=0 -> support at p - Z): encoded ((0+2)%6)<<1 = 4.
        let wall_spikes = 86 | (4 << 14);
        assert_eq!(unsupported(&terrain_with(&[(p - IVec3::Z, 3)]), p, wall_spikes), None);
        assert_eq!(unsupported(&terrain_with(&[]), p, wall_spikes), Some(false));

        // Pressure plate (144, face=4 -> data = 4<<1 = 8), detonator (147, face=4), target (199, face=0).
        let plate = 144 | (8 << 14);
        assert_eq!(unsupported(&terrain_with(&[(p - IVec3::Y, 3)]), p, plate), None);
        assert_eq!(unsupported(&terrain_with(&[]), p, plate), Some(false));
        assert_eq!(unsupported(&terrain_with(&[]), p, 147 | (4 << 14)), Some(false));
        assert_eq!(unsupported(&terrain_with(&[(p - IVec3::Z, 3)]), p, 199), None);
        assert_eq!(unsupported(&terrain_with(&[]), p, 199), Some(false));
    }

    #[test]
    fn support_rules_match_upstream_for_cactus_window_snow_signs_meters_and_water_blocks() {
        let p = IVec3::new(4, 10, 4);
        // Window (60) has no support restriction in upstream.
        assert_eq!(unsupported(&terrain_with(&[]), p, 60), None);
        // Cactus (127): only Sand (7) or Cactus (127).
        assert_eq!(unsupported(&terrain_with(&[(p - IVec3::Y, 7)]), p, 127), None);
        assert_eq!(unsupported(&terrain_with(&[(p - IVec3::Y, 3)]), p, 127), Some(false));
        // Carpet/Campfire/Gravestone/Magnet/FallenLeaves require opaque floor.
        for id in [208, 209, 189, 167, 261] {
            assert_eq!(unsupported(&terrain_with(&[(p - IVec3::Y, 3)]), p, id), None);
            assert_eq!(unsupported(&terrain_with(&[(p - IVec3::Y, 15)]), p, id), Some(false));
        }
        // Snow (61): solid OR leaves (12).
        assert_eq!(unsupported(&terrain_with(&[(p - IVec3::Y, 12)]), p, 61), None);
        assert_eq!(unsupported(&terrain_with(&[(p - IVec3::Y, 15)]), p, 61), Some(false));
        // Posted sign (97, hanging=bit 3) and attached sign (98, face=0).
        assert_eq!(unsupported(&terrain_with(&[(p + IVec3::Y, 3)]), p, 97 | (8 << 14)), None);
        assert_eq!(unsupported(&terrain_with(&[]), p, 97 | (8 << 14)), Some(false));
        assert_eq!(unsupported(&terrain_with(&[(p - IVec3::Z, 3)]), p, 98), None);
        assert_eq!(unsupported(&terrain_with(&[]), p, 98), Some(false));
        // Thermometer (120) / Hygrometer (121) require opaque wall.
        assert_eq!(unsupported(&terrain_with(&[(p - IVec3::Z, 3)]), p, 120), None);
        assert_eq!(unsupported(&terrain_with(&[(p - IVec3::Z, 15)]), p, 121), Some(false));
        // Water plants (232 Kelp): Dirt/Sand/Clay/self.
        assert_eq!(unsupported(&terrain_with(&[(p - IVec3::Y, 72)]), p, 232), None);
        assert_eq!(unsupported(&terrain_with(&[(p - IVec3::Y, 3)]), p, 232), Some(false));
    }
}
