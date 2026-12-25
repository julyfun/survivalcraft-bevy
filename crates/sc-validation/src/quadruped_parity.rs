//! Reference quadruped animation, bone transforms, and queued-sound fixture checks.
use sc_world::{
    material_audio,
    quadruped::{Context, State},
};
use bevy::math::{Mat4, Vec3};
use serde::Deserialize;
use std::{collections::BTreeMap, io::Read};
#[derive(Deserialize)]
struct Source {
    format: String,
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
    initial: serde_json::Value,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
struct Frame {
    context: Context,
    state: Expected,
}
#[derive(Deserialize)]
struct Expected {
    phase: f32,
    footsteps: f32,
    gait: u8,
    bob: f32,
    feed: f32,
    butt: f32,
    butt_phase: f32,
    hit: bool,
    death: f32,
    injury: f32,
    legs: [f32; 4],
    head: f32,
    opacity: f32,
    diffuse: [f32; 3],
    mode: u8,
    random: u64,
    pitch: u64,
    clips: u64,
    sounds: Vec<Record>,
    absolute: Vec<[f32; 16]>,
}
#[derive(Deserialize)]
struct Record {
    name: String,
    volume: f32,
    pitch: f32,
    pan: f32,
    at: f64,
}
pub fn verify() -> Result<serde_json::Value, String> {
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(
        sc_core::test_fixtures::include_fixture_bytes!("quadruped24/reference.json.gz"),
    )
    .read_to_end(&mut bytes)
    .map_err(|e| e.to_string())?;
    let source: Source = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if source.format != "QUADRUPED24/1" {
        return Err("Original quadruped identity".into());
    }
    let (mut differences, mut frames, mut matrices, mut sounds, mut scalar, mut matrix_error) =
        (Vec::new(), 0, 0, 0, 0_f32, 0_f32);
    #[derive(Deserialize)]
    struct MathCase {
        degrees: f64,
        bits: i64,
    }
    #[derive(Deserialize)]
    struct Math {
        cases: Vec<MathCase>,
    }
    let math: Math =
        serde_json::from_slice(sc_core::test_fixtures::include_json!("quadruped24/math.json"))
            .map_err(|e| e.to_string())?;
    for case in &math.cases {
        if sc_world::quadruped::radians(case.degrees as f32).to_bits() != case.bits as i32 as u32 {
            differences.push(format!("original radians {}", case.degrees));
        }
    }
    let mut gaits = std::collections::BTreeSet::new();
    let mut maximum_linear_error = 0_f32;
    let defs = sc_world::creatures::test_defs()?;
    for t in &source.traces {
        let profile = &defs.quadrupeds[&t.template];
        let bones = &source.models[&profile.model];
        let neck = bones.iter().any(|b| b.name == "Neck");
        let mut state = State::new(42, 0.);
        let mut audio = material_audio::State::new(42, 59);
        for (tick, f) in t.frames.iter().enumerate() {
            let c = &f.context;
            let e = &f.state;
            let crossing = state.update(profile, c, neck, c.time);
            let records = if crossing && c.standing {
                if state.view.gait == 2 && profile.canter_sound {
                    let pitch = -0.25 + 0.25 * state.random.unit();
                    audio
                        .canter(&defs.quadruped_canter, pitch, Vec3::new(0.5, 65., 0.5), c.time)
                        .into_iter()
                        .collect()
                } else {
                    audio
                        .footstep_with_extra(
                            material_audio::Footstep {
                                material: "Stone",
                                custom: profile.custom.get("Stone").map(String::as_str),
                                wetness: None,
                                position: Vec3::new(0.5, 65., 0.5),
                                loudness: 1.,
                                clock: c.time,
                            },
                            &defs.quadruped_directories,
                        )
                        .1
                }
            } else {
                Vec::new()
            };
            if tick == 89 {
                let snapshot = serde_json::to_value(&state).map_err(|error| error.to_string())?;
                let loaded: State =
                    serde_json::from_value(snapshot).map_err(|error| error.to_string())?;
                let reset = serde_json::json!({"phase":loaded.view.phase,"footsteps":loaded.footsteps,"bob":loaded.view.bob,"feed":loaded.feed,"butt":loaded.butt,"butt_phase":loaded.butt_phase,"death":loaded.view.death,"injury":loaded.view.injury,"legs":loaded.legs,"head":loaded.head_angle});
                if reset != t.initial && differences.len() < 20 {
                    differences.push(format!("{} original load-reset scalar fields", t.name));
                }
            }
            let mut failures = Vec::new();
            let actual = [
                state.view.phase,
                state.footsteps,
                state.view.bob,
                state.feed,
                state.butt,
                state.butt_phase,
                state.view.death,
                state.view.injury,
                state.head_angle,
                state.view.opacity,
            ];
            let expected = [
                e.phase,
                e.footsteps,
                e.bob,
                e.feed,
                e.butt,
                e.butt_phase,
                e.death,
                e.injury,
                e.head,
                e.opacity,
            ];
            let error = actual
                .into_iter()
                .zip(expected)
                .chain(state.legs.into_iter().zip(e.legs))
                .chain(
                    [1., 1. - state.view.injury, 1. - state.view.injury]
                        .into_iter()
                        .zip(e.diffuse),
                )
                .map(|(a, b)| (a - b).abs())
                .fold(0., f32::max);
            scalar = scalar.max(error);
            if error > 0.000002 {
                failures.push(format!("scalar {error}"));
            }
            if state.view.gait != e.gait
                || state.hit != e.hit
                || state.random.state() != e.random
                || audio.pitch.state() != e.pitch
                || audio.clips.state() != e.clips
            {
                failures.push("gait/hit/random".into());
            }
            if (state.view.opacity < 1.) != (e.mode != 0) {
                failures.push(format!("opacity mode {}", e.mode));
            }
            if records.len() != e.sounds.len()
                || records.iter().zip(&e.sounds).any(|(a, b)| {
                    a.name != b.name
                        || a.volume != b.volume
                        || a.pitch != b.pitch
                        || a.pan != b.pan
                        || a.at != b.at
                })
            {
                failures.push("queued sounds".into());
            }
            sounds += records.len();
            gaits.insert(e.gait);
            let mut absolute = Vec::<Mat4>::new();
            for (i, b) in bones.iter().enumerate() {
                let mut delta = state.view.delta(&b.name, profile.height);
                if b.name == "Body" {
                    delta = Mat4::from_translation(Vec3::new(0.5, 65., 0.5)) * delta;
                }
                let local = sc_world::corpse_pose::apply(Mat4::from_cols_array(&b.rest), delta);
                let world = if b.parent >= 0 {
                    absolute[b.parent as usize] * local
                } else {
                    local
                };
                absolute.push(world);
                let errors: Vec<_> = world
                    .to_cols_array()
                    .into_iter()
                    .zip(e.absolute[i])
                    .map(|(a, b)| (a - b).abs())
                    .collect();
                let error = errors.iter().copied().fold(0., f32::max);
                let linear = errors
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| !(12..15).contains(i))
                    .map(|(_, v)| *v)
                    .fold(0., f32::max);
                maximum_linear_error = maximum_linear_error.max(linear);
                matrix_error = matrix_error.max(error);
                matrices += 1;
                // Source and glam use different affine accumulation order. At
                // y=65 one float ULP is 7.629e-6; rotation/scale stays tighter.
                if error > 0.000008 || linear > 0.000001 {
                    failures.push(format!("bone {} {error}", b.name));
                }
            }
            if !failures.is_empty() && differences.len() < 20 {
                differences.push(format!(
                    "{} frame {}: {}",
                    t.name,
                    tick + 1,
                    failures.join(", ")
                ));
            }
            frames += 1;
        }
    }
    Ok(
        serde_json::json!({"original_math_cases":math.cases.len(),"original_load_reset_cases":source.traces.len(),"profiles":defs.quadrupeds.len(),"traces":source.traces.len(),"frames":frames,"absolute_bone_matrices":matrices,"queued_sounds":sounds,"gaits":gaits,"maximum_scalar_error":scalar,"maximum_matrix_error":matrix_error,"maximum_linear_matrix_error":maximum_linear_error,"translation_tolerance":0.000008,"linear_matrix_tolerance":0.000001,"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn reference_quadruped_update_animation_and_bones() {
        let report = super::verify().unwrap();
        std::fs::write(
            sc_core::test_fixtures::workspace_path("validation/quadruped-source-report.json"),
            serde_json::to_string_pretty(&report).unwrap(),
        )
        .unwrap();
        assert_eq!(report["differences"], serde_json::json!([]), "{report}");
    }
}
