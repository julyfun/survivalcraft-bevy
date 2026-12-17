//! Original human footstep phase and material resolution; the authority owns both.
use crate::material_audio;
use bevy::math::Vec3;
use serde::Deserialize;
#[derive(Clone, Default)]
pub struct Phase {
    pub phase: f32,
    pub movement: f32,
}
pub struct Motion {
    pub velocity: Vec3,
    pub standing_velocity: Vec3,
    pub ladder: bool,
    pub flying: bool,
    pub slip: Option<f32>,
    pub speed: f32,
    pub dt: f32,
}
impl Motion {
    pub fn from_body(body: &crate::locomotion::Body, flying: bool, speed: f32, dt: f32) -> Self {
        Self {
            velocity: Vec3::from_array(body.velocity),
            standing_velocity: Vec3::from_array(body.standing_velocity),
            ladder: body.motion.ladder.is_some(),
            flying,
            slip: body.motion.slip,
            speed,
            dt,
        }
    }

    /// Advance the human walk cycle and return the speed driving ground footsteps.
    pub fn advance_walk(&self, movement: &mut f32) -> f32 {
        if !self.ladder && !self.flying {
            let v = self.velocity - self.standing_velocity;
            let speed = self
                .slip
                .unwrap_or_else(|| f64::from(v.x * v.x + v.z * v.z).sqrt() as f32);
            if speed > 0.5 {
                *movement += speed * self.dt * self.speed;
                return speed;
            }
        }
        let floor = 0.5 * (2. * *movement).floor();
        *movement = if *movement - floor > 0.25 {
            (*movement + 2. * self.dt).min(floor + 0.5)
        } else {
            (*movement - 2. * self.dt).max(floor)
        };
        0.
    }
}
impl Phase {
    /// Return the original crossing predicate; failed sound resolution resets phase.
    pub fn advance(&mut self, input: Motion) -> bool {
        let before = self.phase;
        let speed = input.advance_walk(&mut self.movement);
        if input.ladder {
            let v = input.velocity;
            let length = f64::from(v.x * v.x + v.y * v.y + v.z * v.z).sqrt() as f32;
            self.phase += 1.5 * input.speed * length * input.dt;
        } else if speed > 0. {
            self.phase += input.speed * speed * input.dt;
        } else {
            self.phase = 0.;
        }
        let floor = self.phase.floor();
        self.phase > floor && before <= floor
    }
    pub fn completed(&mut self, played: bool) {
        if !played {
            self.phase = 0.;
        }
    }
}
pub fn material(
    cell: u32,
    standing: Option<u32>,
    immersion_depth: f32,
    water: bool,
    ladder: Option<u32>,
) -> &'static str {
    if immersion_depth > 0.2 && water {
        return "Water";
    }
    if let Some(ladder) = ladder {
        return if ladder & 1023 == 59 {
            "WoodenLadder"
        } else {
            "MetalLadder"
        };
    }
    let name = material_audio::material(cell);
    if name.is_empty() {
        standing.map(material_audio::material).unwrap_or("")
    } else {
        name
    }
}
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
