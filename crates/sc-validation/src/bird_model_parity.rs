//! Replay reference bird model state, eyes and complete bones.
use sc_world::creatures::bird_model::{Context, Profile, State};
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
    rotation: [f32; 4],
}
#[derive(Deserialize)]
struct Expected {
    #[serde(flatten)]
    state: State,
    absolute: Vec<[f32; 16]>,
    eye: [f32; 3],
}
#[cfg(test)]
#[test]
fn original_bird_bones_fold_dive_walk_stop_feed_death_and_rotation_checkpoints() {
    let report = verify_bytes(
        sc_core::test_fixtures::include_json!("bird-model24/reference.json"),
        &sc_world::creatures::test_defs().unwrap().birds,
    )
    .unwrap();
    assert_eq!(report["frames"], 160);
    assert_eq!(report["differences"], serde_json::json!([]), "{report}");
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
    if source.format != "BIRDMODEL24/1" {
        return Err("Original bird identity".into());
    }
    let mut differences = Vec::new();
    if profiles != &source.profiles {
        differences.push("Inherited bird profiles or bone metadata differ".into());
    }
    let (
        mut frames,
        mut matrices,
        mut scalar_error,
        mut matrix_error,
        mut eye_error,
        mut angles_error,
    ) = (0, 0, 0_f32, 0_f32, 0_f32, 0_f32);
    for trace in &source.traces {
        let p = &profiles[&trace.template];
        let bones = &source.models[&p.model];
        let mut state = trace.initial.clone();
        for (tick, frame) in trace.frames.iter().enumerate() {
            let c = &frame.context.model;
            state.update(p, c);
            frames += 1;
            let scalars = |s: &State| [s.phase, s.fly, s.peck, s.bob, s.death, s.injury];
            let error = scalars(&state)
                .into_iter()
                .zip(scalars(&frame.state.state))
                .map(|(a, b)| (a - b).abs())
                .fold(0., f32::max);
            scalar_error = scalar_error.max(error);
            if error > 0.000001 && differences.len() < 30 {
                differences.push(format!("{} frame{} scalar {error}", trace.name, tick + 1));
            }
            let error = sc_world::creatures::bird_model::angles(frame.context.rotation)
                .into_iter()
                .zip(c.angles)
                .map(|(a, b)| (a - b).abs())
                .fold(0., f32::max);
            angles_error = angles_error.max(error);
            if error > 0.000001 && differences.len() < 30 {
                differences.push(format!(
                    "{} frame{} rotation angles {error}",
                    trace.name,
                    tick + 1
                ));
            }
            let position = Vec3::new(0.5, 65., 0.5);
            let rotation = Mat4::from_quat(Quat::from_array(frame.context.rotation));
            let eye = position + rotation.y_axis.truncate() * (0.95 * p.size[1])
                - rotation.z_axis.truncate() * (0.45 * p.size[2]);
            let error = eye
                .to_array()
                .into_iter()
                .zip(frame.state.eye)
                .map(|(a, b)| (a - b).abs())
                .fold(0., f32::max);
            eye_error = eye_error.max(error);
            if error > 0.000003 && differences.len() < 30 {
                differences.push(format!("{} frame{} eye {error}", trace.name, tick + 1));
            }
            let root = Mat4::from_translation(position) * Mat4::from_rotation_y(c.angles[0]);
            let mut absolute = Vec::<Mat4>::new();
            for (index, bone) in bones.iter().enumerate() {
                let delta = if bone.name == "Body" {
                    root * state.pose.delta("Body")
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
                matrices += 1;
                let error = matrix
                    .to_cols_array()
                    .into_iter()
                    .zip(frame.state.absolute[index])
                    .map(|(a, b)| (a - b).abs())
                    .fold(0., f32::max);
                matrix_error = matrix_error.max(error);
                if error > 0.000003 && differences.len() < 30 {
                    differences.push(format!(
                        "{} frame{} bone{} {error}",
                        trace.name,
                        tick + 1,
                        bone.name
                    ));
                }
            }
        }
    }
    Ok(
        serde_json::json!({"profiles":profiles.len(),"traces":source.traces.len(),"frames":frames,"absolute_bone_matrices":matrices,"maximum_scalar_error":scalar_error,"maximum_matrix_error":matrix_error,"maximum_eye_error":eye_error,"maximum_angles_error":angles_error,"differences":differences}),
    )
}
