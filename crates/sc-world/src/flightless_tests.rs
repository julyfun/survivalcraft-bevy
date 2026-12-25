//! Reference flightless bird animation, bone transforms, and queued-sound fixture checks.
use crate::{
    material_audio,
    quadruped::{Context, State},
};
use bevy::math::{Mat4, Vec3};
use serde::Deserialize;
use std::{collections::BTreeMap, io::Read};
#[derive(Deserialize)]
struct Source {
    format: String,
    metadata: serde_json::Value,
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
    context: ClockContext,
    state: Expected,
}
#[derive(Deserialize)]
struct ClockContext {
    #[serde(flatten)]
    model: Context,
    clock_dt: f32,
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
        &include_bytes!("../../../tests/fixtures/flightless24/reference.json.gz")[..],
    )
    .read_to_end(&mut bytes)
    .map_err(|e| e.to_string())?;
    let source: Source = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if source.format != "FLIGHTLESS24/1" {
        return Err("Original flightless identity".into());
    }
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(include_str!("../../../data/flightless24.json")).unwrap(),
        source.metadata
    );
    let (mut differences, mut frames, mut matrices, mut sounds, mut scalar, mut matrix_error) =
        (Vec::new(), 0, 0, 0, 0_f32, 0_f32);
    let math: serde_json::Value =
        serde_json::from_slice(sc_core::test_fixtures::include_json!("quadruped24/math.json"))
            .map_err(|e| e.to_string())?;
    for case in math["cases"].as_array().unwrap() {
        if crate::quadruped::radians(case["degrees"].as_f64().unwrap() as f32).to_bits()
            != case["bits"].as_i64().unwrap() as i32 as u32
        {
            differences.push(format!("original radians {}", case["degrees"]));
        }
    }
    let defs = crate::creatures::test_defs()?;
    let mut gaits = std::collections::BTreeSet::new();
    let mut maximum_linear_error = 0_f32;
    for t in &source.traces {
        let profile = &defs.flightless[&t.template];
        let bones = &source.models[&profile.model];
        assert_eq!(profile.neck, Some(bones.iter().any(|b| b.name == "Neck")));
        let mut state = State::new(42, 0.);
        let mut audio = material_audio::State::new(42, 59);
        for (tick, f) in t.frames.iter().enumerate() {
            let c = &f.context.model;
            let e = &f.state;
            let crossing = super::update(&mut state, profile, c, c.time, f.context.clock_dt);
            let records = if crossing && c.standing {
                audio
                    .footstep(material_audio::Footstep {
                        material: "Stone",
                        custom: profile.custom.get("Stone").map(String::as_str),
                        wetness: None,
                        position: Vec3::new(0.5, 65., 0.5),
                        loudness: 1.,
                        clock: c.time,
                    })
                    .1
            } else {
                Vec::new()
            };
            if tick == 89 {
                let loaded: State =
                    serde_json::from_value(serde_json::to_value(&state).unwrap()).unwrap();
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
                let local = crate::corpse_pose::apply(Mat4::from_cols_array(&b.rest), delta);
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
        serde_json::json!({"original_math_cases":math["cases"].as_array().unwrap().len(),"original_load_reset_cases":source.traces.len(),"profiles":defs.flightless.len(),"traces":source.traces.len(),"frames":frames,"absolute_bone_matrices":matrices,"queued_sounds":sounds,"gaits":gaits,"maximum_scalar_error":scalar,"maximum_matrix_error":matrix_error,"maximum_linear_matrix_error":maximum_linear_error,"translation_tolerance":0.000008,"linear_matrix_tolerance":0.000001,"differences":differences}),
    )
}
#[test]
fn reference_flightless_update_animation_and_bones() {
    let report = verify().unwrap();
    std::fs::write(
        sc_core::test_fixtures::workspace_path("validation/flightless-source-report.json"),
        serde_json::to_string_pretty(&report).unwrap(),
    )
    .unwrap();
    assert_eq!(report["differences"], serde_json::json!([]), "{report}");
}
