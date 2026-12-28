//! Original air haze, moving height-fog layer and directional sky colors.
use sc_core::noise::Random;
use serde::{Deserialize, Serialize};

pub(crate) const HORIZON_VERTICAL: f32 = 0.55;

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn smooth(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}
fn interval(a: f32, b: f32) -> f32 {
    let t = b - a;
    t - t.floor()
}
fn distance(a: f32, b: f32) -> f32 {
    interval(a, b).min(interval(b, a))
}
fn length(v: [f32; 3]) -> f32 {
    f64::from(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() as f32
}
fn unit(v: [f32; 3]) -> [f32; 3] {
    let n = length(v);
    if n > 0. {
        v.map(|x| x / n)
    } else {
        [1., 0., 0.]
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct Input {
    #[serde(default)]
    pub flash: f32,
    pub year: f32,
    pub time: f32,
    pub starts: [f32; 4],
    pub visibility: f32,
    pub temperature: i32,
    pub seed: i32,
    pub rain: f32,
    pub intensity: f32,
    pub progress: f32,
    pub eye: [f32; 3],
    pub direction: [f32; 3],
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Fog {
    pub color: [u8; 4],
    pub start: f32,
    pub density: f32,
    pub bottom: f32,
    pub top: f32,
    pub fog_density: f32,
    pub vertical: f32,
    #[serde(default)]
    pub extension: f32,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct HorizonRange {
    pub from: f32,
    pub to: f32,
    pub blend: f32,
}

impl HorizonRange {
    pub fn distance(self) -> f32 {
        self.from.max(self.to)
    }
}

impl Fog {
    pub(crate) fn extend_to_horizon(&mut self, input: &Input, range: HorizonRange) {
        if range.distance() <= input.visibility {
            return;
        }
        let haze = (input.rain + 30. * self.fog_density).clamp(0., 1.);
        // Blend distances before taking the reciprocal, so the far end moves continuously.
        let limits = |distance: f32| {
            if distance <= input.visibility {
                (
                    self.start,
                    self.start + 1. / self.density,
                    self.vertical,
                    0.,
                )
            } else {
                (
                    lerp(64_f32.min(distance * 0.5), 0., haze),
                    lerp(distance, distance.min(384.), haze),
                    lerp(HORIZON_VERTICAL, 1., haze),
                    1.,
                )
            }
        };
        let (a, end_a, y_a, ext_a) = limits(range.from);
        let (b, end_b, y_b, ext_b) = limits(range.to);
        self.start = lerp(a, b, range.blend);
        self.density = 1. / (lerp(end_a, end_b, range.blend) - self.start);
        self.vertical = lerp(y_a, y_b, range.blend);
        self.extension = lerp(ext_a, ext_b, range.blend);
    }

    fn layer_position(&self, y: f32) -> f32 {
        ((y - self.bottom) / (self.top - self.bottom)).clamp(0., 1.)
    }
    fn integral(&self, y: f32) -> f32 {
        smooth(self.layer_position(y)) * (self.top - self.bottom) + self.bottom
    }
    pub fn factor(&self, eye: [f32; 3], point: [f32; 3], haze: bool) -> f32 {
        let mut v = std::array::from_fn(|i| eye[i] - point[i]);
        let dy = v[1];
        v[1] *= self.vertical;
        let n = length(v);
        // Extended views use the shader's horizontal limit of the layer integral.
        let layer = if self.extension > 0. && dy.abs() <= 0.00001 {
            let t = self.layer_position(eye[1]);
            6. * t * (1. - t)
        } else {
            (self.integral(eye[1]) - self.integral(point[1])) / dy
        };
        let base = if haze {
            let t = (self.density * (n - self.start)).clamp(0., 1.);
            if self.extension > 0. {
                let altitude = ((point[1] - sc_world::geography::SEA as f32) / 128.).clamp(0., 1.);
                let scale = lerp(1600., 3200., smooth(altitude));
                let transmission = (1. - smooth(t)) * (-(n - self.start).max(0.) / scale).exp2();
                lerp(t, 1. - transmission, self.extension)
            } else {
                t
            }
        } else {
            0.
        };
        (base + layer * self.fog_density * n).clamp(0., 1.)
    }
    pub fn sky_factor(&self, eye: [f32; 3]) -> f32 {
        self.factor(eye, [eye[0] + 1000., eye[1] + 150., eye[2]], false)
    }
}
pub fn glow(input: &Input, dusk: bool) -> f32 {
    let winter = distance(input.year, 0.625) - 0.125;
    let scale = if dusk {
        lerp(0.2, 1., ((winter + 0.05) / 0.2).clamp(0., 1.))
    } else {
        lerp(0.1, 0.75, ((winter + 0.05) / 0.2).clamp(0., 1.))
    };
    let (a, b) = if dusk {
        (input.starts[2], input.starts[3])
    } else {
        (input.starts[0], input.starts[1])
    };
    let mid = a + interval(a, b) * 0.5;
    let mid = mid - mid.floor();
    scale * (1. - distance(input.time, mid) / interval(a, b) * 2.).max(0.)
}
pub fn sky_color(input: &Input, fog: &Fog, direction: [f32; 3]) -> [u8; 4] {
    let d = unit(direction);
    let h = f64::from(d[0] * d[0] + d[2] * d[2]).sqrt() as f32;
    let x = if h > 0. { d[0] / h } else { 1. };
    let haze = (input.rain + 30. * fog.fog_density).clamp(0., 1.);
    let light = sc_world::calendar::light(input.time, input.starts);
    let t = (input.temperature as f32 / 15.).clamp(0., 1.);
    let grey = [0.65, 0.68, 0.7];
    let high_cold = [0.33, 0.39, 0.46];
    let high_warm = [0.15, 0.3, 0.56];
    let low_cold = [0.79, 0.83, 0.88];
    let low_warm = [0.64, 0.77, 0.91];
    let dawn = lerp(glow(input, false), 0., haze) * (-x).clamp(0., 1.).powi(2);
    let dusk = lerp(glow(input, true), 0., haze) * x.clamp(0., 1.).powi(2);
    let height = ((d[1] - 0.1) / 0.4).clamp(0., 1.);
    let glow_color = [1., 0.3, -0.2];
    let mut c = [0; 4];
    for i in 0..3 {
        let high = lerp(lerp(high_cold[i], high_warm[i], t), grey[i], haze) * light;
        let high = high.max(input.flash);
        let low = lerp(lerp(low_cold[i], low_warm[i], t), grey[i], haze) * light;
        c[i] = (lerp(
            low + glow_color[i] * dawn + glow_color[i] * dusk,
            high,
            height,
        )
        .clamp(0., 1.)
            * 255.) as u8;
    }
    c[3] = 255;
    c
}
pub fn parameters(input: &Input) -> Fog {
    let mut r = Random::new(input.seed as u32);
    let low = r.unit() < 0.66;
    let a = 62. + r.unit() * (if low { 82. } else { 180. } - 62.);
    let b = (a + (-20. + r.unit() * 40.)).clamp(62., 180.);
    let thin = r.unit() < 0.66;
    let thickness = 12. + r.unit() * (if thin { 22. } else { 80. } - 12.);
    let bottom = lerp(a, b, input.progress);
    let density = (f64::from(input.intensity).powf(2.) as f32) * (0.04 + r.unit() * (0.1 - 0.04));
    let haze = (input.rain + 30. * density).clamp(0., 1.);
    let start = input.visibility * lerp(0.5, 0., haze);
    let end = lerp(1., 0.8, haze);
    let mut fog = Fog {
        color: [0; 4],
        start,
        density: 1. / ((end - lerp(0.5, 0., haze)) * input.visibility),
        bottom,
        top: bottom + thickness,
        fog_density: density,
        extension: 0.,
        vertical: lerp(
            input.visibility / 256.,
            input.visibility / 128.,
            f64::from(input.rain).powf(4.) as f32,
        ),
    };
    let mut average = [0u8; 4];
    for d in [[1., 0., 0.], [0., 0., 1.], [-1., 0., 0.], [0., 0., -1.]] {
        let c = sky_color(input, &fog, d);
        for i in 0..4 {
            average[i] = average[i].saturating_add((f32::from(c[i]) * 0.25) as u8);
        }
    }
    let forward = sky_color(input, &fog, [input.direction[0], 0., input.direction[2]]);
    let sky = fog.sky_factor(input.eye);
    fog.color =
        std::array::from_fn(|i| lerp(f32::from(forward[i]), f32::from(average[i]), sky) as u8);
    fog
}
pub fn verify() -> Result<serde_json::Value, String> {
    #[derive(Deserialize)]
    struct Probe {
        point: [f32; 3],
        factor: f32,
        no_haze: f32,
    }
    #[derive(Deserialize)]
    struct Sample {
        #[serde(flatten)]
        input: Input,
        #[serde(flatten)]
        fog: Fog,
        probes: Vec<Probe>,
    }
    #[derive(Deserialize)]
    struct Reference {
        samples: Vec<Sample>,
    }
    let reference: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        sc_core::test_fixtures::include_fixture_bytes!("airfog24/reference.json.gz"),
    ))
    .map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut probes = 0;
    let mut max_error = 0_f32;
    for (i, s) in reference.samples.iter().enumerate() {
        let f = parameters(&s.input);
        if f.color != s.fog.color {
            differences.push(format!(
                "sample {i} color {:?} != {:?}",
                f.color, s.fog.color
            ));
        }
        for (label, a, b) in [
            ("start", f.start, s.fog.start),
            ("density", f.density, s.fog.density),
            ("bottom", f.bottom, s.fog.bottom),
            ("top", f.top, s.fog.top),
            ("fog_density", f.fog_density, s.fog.fog_density),
            ("vertical", f.vertical, s.fog.vertical),
        ] {
            if a != b {
                differences.push(format!("sample {i} {label}: {a} != {b}"));
            }
        }
        for (j, p) in s.probes.iter().enumerate() {
            probes += 1;
            for (haze, expected) in [(true, p.factor), (false, p.no_haze)] {
                let a = f.factor(s.input.eye, p.point, haze);
                let error = (a - expected).abs();
                max_error = max_error.max(error);
                if error > 0.000001 || !a.is_finite() {
                    differences.push(format!(
                        "sample {i} probe {j} haze {haze}: {a} != {expected}"
                    ));
                }
            }
        }
    }
    Ok(
        serde_json::json!({"samples":reference.samples.len(),"probes":probes,"max_factor_error":max_error,"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_air_fog_and_directional_colors() {
        let r = super::verify().unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
