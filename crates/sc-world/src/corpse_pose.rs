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
pub fn verify() -> Result<serde_json::Value, String> {
    use serde::Deserialize;
    use std::collections::BTreeMap;
    #[derive(Deserialize)]
    struct Source {
        format: String,
        models: BTreeMap<String, Vec<Bone>>,
        cases: Vec<Case>,
    }
    #[derive(Deserialize)]
    struct Bone {
        name: String,
        parent: i32,
        rest: [f32; 16],
    }
    #[derive(Deserialize)]
    struct Case {
        model: String,
        phase: f32,
        yaw: f32,
        offset: f32,
        height: f32,
        angles: [f32; 4],
        absolute: Vec<[f32; 16]>,
    }
    let source: Source =
        serde_json::from_slice(sc_core::test_fixtures::include_json!("death24/corpse.json"))
            .map_err(|e| e.to_string())?;
    if source.format != "CORPSEPOSE24/1" {
        return Err("Original corpse pose identity".into());
    }
    let mut differences = Vec::new();
    let mut maximum = 0_f32;
    let mut bones = 0;
    for c in &source.cases {
        let model = source
            .models
            .get(&c.model)
            .ok_or_else(|| format!("Missing corpse model {}", c.model))?;
        if model.len() != c.absolute.len() {
            return Err(format!("Wrong corpse bone count for {}", c.model));
        }
        let mut absolute = Vec::<Mat4>::new();
        let side = if c.yaw.cos() * c.offset > 0. { 1. } else { -1. };
        for (i, bone) in model.iter().enumerate() {
            let delta = match bone.name.as_str() {
                "Body" => {
                    Mat4::from_translation(Vec3::new(0.5, 65., 0.5))
                        * Mat4::from_rotation_y(c.yaw)
                        * body_delta(c.height, c.phase, side)
                }
                "Head" => head(c.phase),
                name if name.starts_with("Leg") => {
                    let angle = name
                        .strip_prefix("Leg")
                        .and_then(|index| index.parse::<usize>().ok())
                        .and_then(|index| index.checked_sub(1))
                        .and_then(|index| c.angles.get(index))
                        .ok_or_else(|| format!("Invalid corpse bone {name} for {}", c.model))?;
                    Mat4::from_rotation_x(angle * (1. - c.phase))
                }
                _ => Mat4::IDENTITY,
            };
            let local = apply(Mat4::from_cols_array(&bone.rest), delta);
            let result = if bone.parent >= 0 {
                *absolute
                    .get(bone.parent as usize)
                    .ok_or_else(|| format!("Invalid parent for {} in {}", bone.name, c.model))?
                    * local
            } else {
                local
            };
            absolute.push(result);
            let error = result
                .to_cols_array()
                .into_iter()
                .zip(c.absolute[i])
                .map(|(a, b)| (a - b).abs())
                .fold(0., f32::max);
            maximum = maximum.max(error);
            bones += 1;
            if error > 0.000003 && differences.len() < 20 {
                differences.push(format!(
                    "{} phase {} yaw {} offset {} bone {}: {}",
                    c.model, c.phase, c.yaw, c.offset, bone.name, error
                ));
            }
        }
    }
    Ok(
        serde_json::json!({"cases":source.cases.len(),"absolute_bone_matrices":bones,"maximum_error":maximum,"tolerance":0.000003,"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn reference_four_legged_death_and_bone_hierarchy() {
        let r = super::verify().unwrap();
        std::fs::write(
            sc_core::test_fixtures::workspace_path("validation/death-corpse-source-report.json"),
            serde_json::to_string_pretty(&r).unwrap(),
        )
        .unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
