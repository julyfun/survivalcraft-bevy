use bevy::math::Vec3;
use sc_world::{
    footsteps::{Motion, Phase, material},
    material_audio,
};
use serde::Deserialize;

pub fn verify() -> Result<serde_json::Value, String> {
    #[derive(Deserialize)]
    struct Context {
        position: [f32; 3],
        cell: u32,
        standing: Option<u32>,
        wetness: f32,
        depth: f32,
        fluid: u32,
        ladder: Option<u32>,
        custom: String,
    }
    #[derive(Deserialize, PartialEq)]
    struct Record {
        name: String,
        volume: f32,
        pitch: f32,
        pan: f32,
        at: f64,
    }
    fn records(sounds: Vec<material_audio::Sound>) -> Vec<Record> {
        sounds
            .into_iter()
            .map(|s| Record {
                name: s.name,
                volume: s.volume,
                pitch: s.pitch,
                pan: s.pan,
                at: s.at,
            })
            .collect()
    }
    #[derive(Deserialize)]
    struct Case {
        seed: i32,
        player: bool,
        context: Context,
        loudness: f32,
        listener: [f32; 3],
        material: String,
        result: bool,
        pitch_before: u64,
        clip_before: u64,
        pitch_after: u64,
        clip_after: u64,
        sounds: Vec<Record>,
    }
    #[derive(Deserialize)]
    struct Frame {
        tick: u32,
        time: f64,
        dt: f32,
        velocity: [f32; 3],
        standing_velocity: [f32; 3],
        ladder: bool,
        flying: bool,
        slip: Option<f32>,
        material_present: bool,
        phase: f32,
        movement: f32,
        sounds: Vec<Record>,
    }
    #[derive(Deserialize)]
    struct Trace {
        name: String,
        speed: f32,
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Reference {
        cases: Vec<Case>,
        traces: Vec<Trace>,
    }
    let reference: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        sc_core::test_fixtures::include_fixture_bytes!("footsteps24/reference.json.gz"),
    ))
    .map_err(|e| e.to_string())?;
    let mut state = material_audio::State::new(0, 17);
    let mut identity = None;
    let mut differences = Vec::new();
    let mut sounds = 0;
    for (i, c) in reference.cases.iter().enumerate() {
        if identity != Some((c.seed, c.player)) {
            identity = Some((c.seed, c.player));
            state = material_audio::State::new(c.seed as u32, (c.seed + 17) as u32);
        }
        let before = state.pitch.state() == c.pitch_before && state.clips.state() == c.clip_before;
        let x = &c.context;
        let name = material(x.cell, x.standing, x.depth, x.fluid == 18, x.ladder);
        let custom = if name == "Stone" {
            Some(x.custom.as_str())
        } else {
            None
        };
        let (result, actual) = state.footstep(material_audio::Footstep {
            material: name,
            custom,
            wetness: c.player.then_some(x.wetness),
            position: Vec3::from_array(x.position),
            loudness: c.loudness,
            clock: 12.5,
        });
        let actual = records(
            actual
                .into_iter()
                .map(|s| s.for_listeners(std::iter::once(Vec3::from_array(c.listener))))
                .collect(),
        );
        sounds += actual.len();
        if !before
            || name != c.material
            || result != c.result
            || actual != c.sounds
            || state.pitch.state() != c.pitch_after
            || state.clips.state() != c.clip_after
        {
            differences.push(format!("selection {i}"));
        }
    }
    let mut frames = 0;
    for trace in &reference.traces {
        let mut phase = Phase::default();
        let mut state = material_audio::State::new(42, 59);
        for f in &trace.frames {
            let crossing = phase.advance(Motion {
                velocity: Vec3::from_array(f.velocity),
                standing_velocity: Vec3::from_array(f.standing_velocity),
                ladder: f.ladder,
                flying: f.flying,
                slip: f.slip,
                speed: trace.speed,
                dt: f.dt,
            });
            let mut actual = Vec::new();
            if crossing {
                let name = if f.ladder {
                    "WoodenLadder"
                } else if f.material_present {
                    "Stone"
                } else {
                    ""
                };
                let (result, output) = state.footstep(material_audio::Footstep {
                    material: name,
                    custom: None,
                    wetness: Some(0.),
                    position: Vec3::new(0.5, 65., 0.5),
                    loudness: 1.,
                    clock: f.time,
                });
                phase.completed(result);
                actual = records(
                    output
                        .into_iter()
                        .map(|s| s.for_listeners(std::iter::empty()))
                        .collect(),
                );
            }
            if phase.phase != f.phase || phase.movement != f.movement || actual != f.sounds {
                differences.push(format!("phase {} frame {}", trace.name, f.tick));
            }
            frames += 1;
        }
    }
    Ok(
        serde_json::json!({"selection_calls":reference.cases.len(),"queued_sounds":sounds,"phase_traces":reference.traces.len(),"phase_frames":frames,"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_footsteps_match() {
        let report = super::verify().unwrap();
        assert_eq!(report["differences"], serde_json::json!([]), "{report}");
    }
}
