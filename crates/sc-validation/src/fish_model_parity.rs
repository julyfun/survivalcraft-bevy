//! Independent original state, absolute-bone and eye-position replay.
use sc_world::creatures::fish_model::{Context, Profile, State};
use bevy::math::{Mat4, Quat, Vec3};
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path};
#[derive(Deserialize)]
struct Source {
    format: String,
    profiles: BTreeMap<String, Profile>,
    models: BTreeMap<String, Vec<Bone>>,
    traces: Vec<Trace>,
}
#[derive(Deserialize)]
struct Bone {
    name: String,
    parent: i32,
    rest: [f32; 16],
}
#[derive(Deserialize)]
struct Trace {
    name: String,
    template: String,
    initial: State,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
struct Frame {
    context: TestContext,
    state: Expected,
}
#[derive(Deserialize)]
struct TestContext {
    #[serde(flatten)]
    model: Context,
    yaw: f32,
    rotation: [f32; 4],
    height: f32,
}
#[derive(Deserialize)]
struct Expected {
    #[serde(flatten)]
    state: State,
    absolute: Vec<[f32; 16]>,
    eye: [f32; 3],
}
fn scalars(s: &State) -> [f32; 10] {
    [
        s.phase,
        s.bite,
        s.wag,
        s.turn[0],
        s.turn[1],
        s.depth,
        s.dig_phase,
        s.death,
        s.injury,
        u8::from(s.hit) as f32,
    ]
}
pub fn verify(
    path: &Path,
    profiles: &BTreeMap<String, Profile>,
) -> Result<serde_json::Value, String> {
    verify_bytes(&std::fs::read(path).map_err(|e| e.to_string())?, profiles)
}

fn verify_bytes(
    bytes: &[u8],
    profiles: &BTreeMap<String, Profile>,
) -> Result<serde_json::Value, String> {
    let source: Source = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if source.format != "FISHMODEL24/1" {
        return Err("Original fish identity".into());
    }
    let mut differences = Vec::new();
    if &source.profiles != profiles {
        differences.push("Original inherited fish metadata differs".to_owned());
    }
    let (mut frames, mut matrices, mut hits, mut scalar_error, mut matrix_error, mut eye_error) =
        (0, 0, 0, 0_f32, 0_f32, 0_f32);
    for trace in &source.traces {
        let p = &profiles[&trace.template];
        let bones = &source.models[&p.model];
        let mut state = trace.initial.clone();
        let position = Vec3::new(0.5, 65., 0.5);
        for (tick, frame) in trace.frames.iter().enumerate() {
            state.update(p, &frame.context.model, frame.context.height);
            frames += 1;
            hits += usize::from(state.hit);
            for (index, (a, b)) in scalars(&state)
                .into_iter()
                .zip(scalars(&frame.state.state))
                .enumerate()
            {
                let error = (a - b).abs();
                scalar_error = scalar_error.max(error);
                if error > 0.000001 && differences.len() < 20 {
                    differences.push(format!(
                        "{} tick {} scalar {index}: {a} != {b}",
                        trace.name,
                        tick + 1
                    ));
                }
            }
            let eye_rotation = Mat4::from_quat(Quat::from_array(frame.context.rotation));
            let rotation = Mat4::from_rotation_y(frame.context.yaw);
            let eye = sc_world::creatures::fish_model::eye(
                position,
                eye_rotation.y_axis.truncate(),
                -eye_rotation.z_axis.truncate(),
                p.size,
            );
            let error = eye
                .to_array()
                .into_iter()
                .zip(frame.state.eye)
                .map(|(a, b)| (a - b).abs())
                .fold(0., f32::max);
            eye_error = eye_error.max(error);
            if error > 0.000003 && differences.len() < 20 {
                differences.push(format!("{} tick {} eye: {error}", trace.name, tick + 1));
            }
            let mut absolute = Vec::<Mat4>::new();
            for (index, bone) in bones.iter().enumerate() {
                let delta = if bone.name == "Body" {
                    Mat4::from_translation(position) * rotation * state.pose.delta("Body")
                } else {
                    state.pose.delta(&bone.name)
                };
                let local = sc_world::corpse_pose::apply(Mat4::from_cols_array(&bone.rest), delta);
                let matrix = if bone.parent >= 0 {
                    absolute[bone.parent as usize] * local
                } else {
                    local
                };
                absolute.push(matrix);
                let error = matrix
                    .to_cols_array()
                    .into_iter()
                    .zip(frame.state.absolute[index])
                    .map(|(a, b)| (a - b).abs())
                    .fold(0., f32::max);
                matrix_error = matrix_error.max(error);
                matrices += 1;
                if error > 0.000003 && differences.len() < 20 {
                    differences.push(format!(
                        "{} tick {} bone {}: {error}",
                        trace.name,
                        tick + 1,
                        bone.name
                    ));
                }
            }
        }
    }
    Ok(
        serde_json::json!({"profiles":profiles.len(),"traces":source.traces.len(),"frames":frames,"absolute_bone_matrices":matrices,"attack_hit_frames":hits,"maximum_scalar_error":scalar_error,"maximum_matrix_error":matrix_error,"maximum_eye_error":eye_error,"differences":differences}),
    )
}
#[cfg(test)]
#[test]
fn original_fish_checkpoint_windows_include_both_tail_rigs_ice_death_and_strict_bite_crossings() {
    let report = verify_bytes(
        sc_core::test_fixtures::include_json!("fish-model24/reference.json"),
        &sc_world::creatures::test_defs().unwrap().fish,
    )
    .unwrap();
    assert_eq!(report["profiles"], 12);
    assert_eq!(report["frames"], 64);
    assert_eq!(report["differences"], serde_json::json!([]), "{report}");
}
