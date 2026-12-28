//! FourLeggedModel death branch, expressed in glTF/Bevy column-vector matrices.
use bevy::math::{Mat4, Vec3, Vec4};
pub fn body_delta(height: f32, phase: f32, side: f32) -> Mat4 {
    Mat4::from_translation(Vec3::Y * (0.2 * height * phase))
        * Mat4::from_rotation_z(std::f32::consts::PI / 2. * phase * side)
        * Mat4::from_translation(Vec3::Y * (-0.5 * height * phase))
}
/// Model pose strips the bind translation, applies the override, then restores it.
pub fn apply(rest: Mat4, delta: Mat4) -> Mat4 {
    let translation = rest.w_axis;
    let mut linear = rest;
    linear.w_axis = Vec4::W;
    let mut result = delta * linear;
    result.w_axis += Vec4::new(translation.x, translation.y, translation.z, 0.);
    result
}
pub fn head(phase: f32) -> Mat4 {
    Mat4::from_rotation_x((50_f32 / 180. * std::f32::consts::PI) * phase)
}
