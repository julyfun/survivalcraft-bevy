//! Original resource-list order. Gameplay pitch and shared clip selection are
//! server-owned; the client receives the final sound and listener attenuation.
use std::{collections::BTreeMap, sync::OnceLock};
pub fn paths(directory: &str) -> Result<Option<&'static [String]>, String> {
    #[derive(serde::Deserialize)]
    struct Data {
        directories: BTreeMap<String, Vec<String>>,
    }
    static DATA: OnceLock<Result<Data, String>> = OnceLock::new();
    let data = DATA
        .get_or_init(|| {
            serde_json::from_slice(include_bytes!("../../../data/feeding-audio24.json"))
                .map_err(|error| format!("Invalid physiology sound catalog: {error}"))
        })
        .as_ref()
        .map_err(Clone::clone)?;
    Ok(data.directories.get(directory).map(Vec::as_slice))
}
#[test]
fn original_queue_clip_rng_and_attenuation() {
    #[derive(serde::Deserialize)]
    struct Queued {
        name: String,
        volume: f32,
        pitch: f32,
        pan: f32,
        at: f64,
    }
    #[derive(serde::Deserialize)]
    struct Case {
        directory: String,
        listener: [f32; 3],
        minimum: f32,
        before: u64,
        after: u64,
        sounds: Vec<Queued>,
    }
    #[derive(serde::Deserialize)]
    struct Reference {
        cases: Vec<Case>,
    }
    let source: Reference =
        serde_json::from_slice(sc_core::test_fixtures::include_json!("sickness24/audio.json"))
            .unwrap();
    for c in &source.cases {
        let mut state = crate::material_audio::State::new(42, 17);
        assert_eq!(state.clips.state(), c.before);
        let sound = state
            .select_paths(
                paths(&c.directory).unwrap().unwrap(),
                1.,
                0.125,
                bevy::math::Vec3::ZERO,
                c.minimum,
                12.,
            )
            .unwrap()
            .for_listeners_with_delay(
                std::iter::once(bevy::math::Vec3::from_array(c.listener)),
                false,
            );
        assert_eq!(state.clips.state(), c.after);
        assert_eq!(c.sounds.len(), 1);
        let expected = &c.sounds[0];
        assert_eq!(sound.name, expected.name);
        assert_eq!(sound.volume.to_bits(), expected.volume.to_bits());
        assert_eq!(sound.pitch, expected.pitch);
        assert_eq!(sound.pan, expected.pan);
        assert_eq!(sound.at, expected.at);
    }
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/feeding-audio-source-report.json"),serde_json::to_vec_pretty(&serde_json::json!({"actual_source_calls":source.cases.len(),"queue_and_clip_random_differences":0,"device_audio_claimed":false})).unwrap()).unwrap();
}
