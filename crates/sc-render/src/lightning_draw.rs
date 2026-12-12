//! Lightning line geometry; visual RNG never feeds the server.
use sc_core::noise::Random;
use sc_core::Vertex;
use serde::Deserialize;
#[derive(Clone, Copy, Deserialize)]
pub struct Input {
    pub position: [f32; 3],
    pub brightness: f32,
    pub direction: [f32; 3],
    pub scale: f32,
    pub sky_fog: f32,
}
fn gaussian(r: &mut Random, stddev: f32) -> f32 {
    let p = r.unit();
    let q = if p < 0.5 { p } else { 1. - p };
    let n = f64::from(-2. * (f64::from(q).ln() as f32)).sqrt() as f32;
    let a = 0.32223243 + n * (1. + n * (0.3422421 + n * (0.020423122 + n * 4.536422e-5)));
    let b = 0.09934846 + n * (0.58858156 + n * (0.5311035 + n * (0.10353775 + n * 0.00385607)));
    if p < 0.5 {
        stddev * (a / b - n)
    } else {
        -stddev * (a / b - n)
    }
}
pub fn geometry(input: Input, r: &mut Random) -> Vec<Vertex> {
    let cross = [-input.direction[2], 0., input.direction[0]];
    let len = f64::from(cross[0] * cross[0] + cross[2] * cross[2]).sqrt() as f32;
    let right = if len > 0. {
        cross.map(|v| v * (1. / len))
    } else {
        [1., 0., 0.]
    };
    let color = ((1. - input.sky_fog) * 255.).clamp(0., 255.) as u8;
    let color = (f32::from(color) * 0.2) as u8;
    let mut vertices = Vec::new();
    for _ in 0..(input.brightness * 30.) as i32 {
        let a = gaussian(r, input.scale);
        let b = gaussian(r, input.scale);
        let jitter =
            std::array::from_fn::<_, 3, _>(|i| a * right[i] + b * if i == 1 { 1. } else { 0. });
        let mut y = 260.;
        while y > input.position[1] {
            // Saturating f32-to-u32 cast matches the expected deterministic hash input.
            let h = sc_core::noise::hash(
                (input.position[0] + 100. * input.position[2] + 200. * y) as u32,
            );
            let length = 4. + (10. - 4.) * ((h & 255) as f32 / 255.);
            let sign = if h & 1 == 0 { 1. } else { -1. };
            let width = 0.05 + (0.2 - 0.05) * (((h >> 8) & 255) as f32 / 255.);
            let levels = [
                y,
                y - length * (0.45 + (0.55 - 0.45) * (((h >> 16) & 255) as f32 / 255.)),
                y - length * (0.45 + (0.55 - 0.45) * (((h >> 24) & 255) as f32 / 255.)),
                y - length,
            ];
            let points: [[f32; 3]; 4] = std::array::from_fn(|i| {
                let mut p = [
                    input.position[0] + jitter[0],
                    levels[i] + jitter[1],
                    input.position[2] + jitter[2],
                ];
                for (j, value) in p.iter_mut().enumerate() {
                    let offset = length * right[j] * sign * width;
                    if i == 1 {
                        *value -= offset;
                    } else if i == 2 {
                        *value += offset;
                    }
                }
                p
            });
            for i in [0, 1, 1, 2, 2, 3] {
                let c = (f32::from(color) * ((260. - levels[i]) * 0.2).clamp(0., 1.)) as u8;
                vertices.push(Vertex {
                    p: points[i],
                    uv: [0.; 2],
                    color: [c; 4],
                });
            }
            y -= length;
        }
    }
    vertices
}
pub fn verify() -> Result<serde_json::Value, String> {
    #[derive(Deserialize)]
    struct Case {
        name: String,
        seed: i32,
        position: [f32; 3],
        brightness: f32,
        direction: [f32; 3],
    }
    #[derive(Deserialize)]
    struct SourceVertex {
        p: [serde_json::Value; 3],
        color: [u8; 4],
    }
    #[derive(Deserialize)]
    struct Sample {
        input: Case,
        time: f64,
        dt: f32,
        width: u32,
        projection_x: f32,
        clip_w: f32,
        sky_fog: f32,
        vertices: Vec<SourceVertex>,
        indices: Vec<u32>,
        random_after: u64,
        brightness_after: f32,
        position_after: Option<[f32; 3]>,
    }
    #[derive(Deserialize)]
    struct ColorSample {
        input: crate::air_fog::Input,
        color: [u8; 4],
    }
    #[derive(Deserialize)]
    struct Reference {
        samples: Vec<Sample>,
        colors: Vec<ColorSample>,
    }
    let source: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        &sc_core::test_fixtures::include_fixture_bytes!("lightning24/draw.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut vertices = 0;
    for s in &source.samples {
        let mut r = Random::new(s.input.seed as u32);
        let actual = geometry(
            Input {
                position: s.input.position,
                brightness: s.input.brightness,
                direction: s.input.direction,
                scale: s.clip_w * 2. / (s.width as f32 * s.projection_x),
                sky_fog: s.sky_fog,
            },
            &mut r,
        );
        vertices += actual.len();
        if actual.len() != s.vertices.len()
            || s.indices != (0..actual.len() as u32).collect::<Vec<_>>()
            || r.state() != s.random_after
        {
            differences.push(format!("{} count/index/RNG", s.input.name));
        }
        for (i, (a, b)) in actual.iter().zip(&s.vertices).enumerate() {
            let expected =
                b.p.each_ref()
                    .map(|p| p.as_f64().map(|n| n as f32).unwrap_or(f32::NAN));
            if !a
                .p
                .iter()
                .zip(expected)
                .all(|(a, b)| *a == b || (a.is_nan() && b.is_nan()))
                || a.color != b.color
            {
                differences.push(format!(
                    "{} vertex {i}: {:?} {:?} versus {:?} {:?}",
                    s.input.name, a.p, a.color, b.p, b.color
                ));
                break;
            }
        }
        let mut state = sc_world::lightning::State::new(0);
        state.active = Some(sc_world::lightning::View {
            id: 1,
            position: s.input.position,
            brightness: s.input.brightness,
            started: 0.,
            visual_seed: 0,
            pitch: None,
        });
        state.finish_frame(s.time, s.dt);
        if state.active.as_ref().map_or(0., |v| v.brightness) != s.brightness_after
            || state.active.map(|v| v.position) != s.position_after
        {
            differences.push(format!("{} decay", s.input.name));
        }
    }
    for (i, s) in source.colors.iter().enumerate() {
        let fog = crate::air_fog::parameters(&s.input);
        if crate::air_fog::sky_color(&s.input, &fog, s.input.direction) != s.color {
            differences.push(format!("flash sky color {i}"));
        }
    }
    Ok(
        serde_json::json!({"samples":source.samples.len(),"vertices":vertices,"sky_colors":source.colors.len(),"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_lightning_lines_and_decay() {
        let r = super::verify().unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
