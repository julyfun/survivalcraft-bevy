//! The single-cell wooden and barred trapdoors use a hinged 1/8-block panel.
use bevy::math::{Quat, Vec3};
use std::f32::consts::{FRAC_PI_2, PI};

pub const OPEN: u32 = 4 << 14;

pub fn is_trapdoor(id: u16) -> bool {
    matches!(id, 83 | 84)
}

pub fn mounting_face(value: u32) -> u8 {
    4 + ((value >> 17) & 1) as u8
}

pub fn transform(data: u32) -> (Vec3, Quat) {
    let upside_down = data & 8 != 0;
    let pivot = Vec3::new(0., 1. / 16., -7. / 16.);
    let swing = Quat::from_rotation_x(if data & 4 != 0 { -FRAC_PI_2 } else { 0. });
    let facing = Quat::from_rotation_y((data & 3) as f32 * FRAC_PI_2);
    let mount = if upside_down {
        facing * Quat::from_rotation_z(PI)
    } else {
        facing
    };
    let origin = Vec3::new(0.5, if upside_down { 1. } else { 0. }, 0.5);
    (origin + mount * (pivot - swing * pivot), mount * swing)
}
