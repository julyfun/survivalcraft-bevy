//! Original 15×15 listener scan, height attenuation and rain-loop smoothing.
use bevy::math::Vec3;
use serde::{Deserialize, Serialize};
fn attenuation(distance: f32) -> f32 {
    if distance > 1. {
        1. / (1. + (2. * (distance - 1.)).max(0.))
    } else {
        1.
    }
}
pub fn normalization() -> f32 {
    let mut sum = 0.;
    for x in -7..=7 {
        for z in -7..=7 {
            let distance = ((x * x + z * z) as f64).sqrt() as f32;
            sum += attenuation(distance);
        }
    }
    sum
}
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct State {
    pub target: f32,
    pub volume: f32,
}
pub struct Input<'a> {
    pub time: f64,
    pub frame_dt: f32,
    pub dt: f32,
    pub settings: f32,
    pub intensity: f32,
    pub listeners: &'a [Vec3],
}
impl State {
    pub fn update(
        &mut self,
        input: Input,
        mut shaft: impl FnMut(i32, i32) -> sc_world::weather::Shaft,
    ) -> bool {
        let Input {
            time,
            frame_dt,
            dt,
            settings,
            intensity,
            listeners,
        } = input;
        if sc_world::spread::periodic(time, frame_dt, 0.33000001311302185) {
            let mut sum = 0.;
            if intensity > 0. {
                for listener in listeners {
                    let center = listener.floor().as_ivec3();
                    for x in center.x - 7..=center.x + 7 {
                        for z in center.z - 7..=center.z + 7 {
                            let col = shaft(x, z);
                            if col.kind == 0 && col.intensity > 0. {
                                let dx = x as f32 + 0.5 - listener.x;
                                let dy = 8. * ((col.y_limit as f32).max(listener.y) - listener.y);
                                let dz = z as f32 + 0.5 - listener.z;
                                let squared = dx * dx + dy * dy + dz * dz;
                                let distance = f64::from(squared).sqrt() as f32;
                                sum += attenuation(distance) * col.intensity;
                            }
                        }
                    }
                }
            }
            self.target = (2. * sum / normalization()).clamp(0., 1.);
        }
        self.volume =
            (self.volume + (settings * self.target - self.volume) * (5. * dt)).clamp(0., 1.);
        self.volume > 0.05 * settings
    }
}
pub fn verify() -> Result<serde_json::Value, String> {
    #[derive(Deserialize)]
    struct Frame {
        time: f64,
        dt: f32,
        settings: f32,
        intensity: f32,
        listeners: Vec<[f32; 3]>,
        target: f32,
        volume: f32,
        playing: bool,
    }
    #[derive(Deserialize)]
    struct Case {
        name: String,
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Reference {
        normalization: f32,
        cases: Vec<Case>,
    }
    let data: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        &sc_core::test_fixtures::include_fixture_bytes!("rainsound24/reference.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    if normalization() != data.normalization {
        differences.push("normalization".into());
    }
    let mut frames = 0;
    for case in &data.cases {
        let mut state = State::default();
        for (i, f) in case.frames.iter().enumerate() {
            let listeners: Vec<_> = f.listeners.iter().copied().map(Vec3::from_array).collect();
            let playing = state.update(
                Input {
                    time: f.time,
                    frame_dt: f.dt,
                    dt: f.dt,
                    settings: f.settings,
                    intensity: f.intensity,
                    listeners: &listeners,
                },
                |x, _z| {
                    let top = if case.name == "roof" || (case.name == "edge" && x >= 0) {
                        73
                    } else {
                        64
                    };
                    let humidity = if case.name == "dry_climate" { 0 } else { 12 };
                    let season = if case.name == "snow" { -24 } else { 0 };
                    sc_world::weather::shaft(12, humidity, season, 0, top, f.intensity)
                },
            );
            frames += 1;
            if (state.target != f.target || state.volume != f.volume || playing != f.playing)
                && differences.len() < 16
            {
                differences.push(format!(
                    "{} {i}: {state:?}/{playing} != {}/{}/{}",
                    case.name, f.target, f.volume, f.playing
                ));
            }
        }
    }
    Ok(
        serde_json::json!({"cases":data.cases.len(),"frames":frames,"normalization":normalization(),"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_rain_listener_scan_and_audio_envelope() {
        let r = super::verify().unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
