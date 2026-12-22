//! Original sky dome, cloud grid and queued celestial geometry.
use crate::air_fog::{self, Fog, Input};
use serde::{Deserialize, Serialize};
pub use sc_core::Vertex;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Batch {
    pub texture: String,
    pub layer: i32,
    pub depth_write: bool,
    pub source_blend: i32,
    pub destination_blend: i32,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Frame {
    /// Earlier isolated dome/cloud fixtures intentionally omit the star layer.
    #[serde(default)]
    pub stars: Option<crate::stars::View>,
    pub input: Input,
    pub game_time: f64,
    pub sky_light: f32,
    pub moon: i32,
    pub sky_fog: f32,
    pub fog_color: [u8; 4],
    pub vertices: Vec<Vertex>,
    pub batches: Vec<Batch>,
}
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn sin(x: f32) -> f32 {
    f64::from(x).sin() as f32
}
fn cos(x: f32) -> f32 {
    f64::from(x).cos() as f32
}
fn scale(c: [u8; 4], f: f32) -> [u8; 4] {
    c.map(|v| (f32::from(v) * f).clamp(0., 255.) as u8)
}
fn color_lerp(a: [u8; 4], b: [u8; 4], t: f32) -> [u8; 4] {
    std::array::from_fn(|i| lerp(f32::from(a[i]), f32::from(b[i]), t).clamp(0., 255.) as u8)
}
pub fn dome_indices() -> Vec<u32> {
    let mut out = Vec::with_capacity(714);
    for y in 0..7 {
        for x in 0..16 {
            let a = x + y * 16;
            let b = (x + 1) % 16 + y * 16;
            out.extend([a, b, b + 16, b + 16, a + 16, a]);
        }
    }
    for x in 2..16 {
        out.extend([0, x - 1, x]);
    }
    out
}
pub fn dome(input: &Input, fog: &Fog) -> Vec<Vertex> {
    let mut out = Vec::with_capacity(128);
    for y in 0..8 {
        let q = y as f32 / 7.;
        let angle = std::f32::consts::PI / 2. * (q * q);
        for x in 0..16 {
            let a = std::f32::consts::PI * 2. * x as f32 / 16.;
            let r = 1800. * cos(angle);
            let p = [
                r * sin(a),
                1800. * sin(angle) - if y == 0 { 450. } else { 0. },
                r * cos(a),
            ];
            out.push(Vertex {
                p,
                uv: [0.; 2],
                color: air_fog::sky_color(input, fog, p),
            });
        }
    }
    out
}
fn batch(name: &str, layer: i32, add: bool) -> Batch {
    Batch {
        texture: name.into(),
        layer,
        depth_write: false,
        source_blend: if add { 6 } else { 1 },
        destination_blend: if add { 1 } else { 7 },
        vertices: Vec::new(),
        indices: Vec::new(),
    }
}
pub fn clouds(input: &Input, fog: &Fog, time: f64) -> Batch {
    let light = sc_world::calendar::light(input.time, input.starts);
    let haze = (input.rain + 30. * fog.fog_density).clamp(0., 1.);
    let strength = lerp(0.03, 1., light * light) * lerp(1., 0.2, haze);
    let sky = fog.sky_factor(input.eye);
    let colors = [
        color_lerp(scale([255; 4], strength * 0.75), fog.color, sky),
        color_lerp(scale([255; 4], strength * 0.66), fog.color, sky),
        fog.color,
        [0; 4],
    ];
    let drift = [input.eye[0], input.eye[2]].map(|v| {
        let position = v / 1900. * 1.75;
        let f = 0.0020000000949949026 * time - f64::from(position);
        (f - f.floor()) as f32 + position
    });
    let mut b = batch("Clouds", 2, false);
    for z in 0i32..7 {
        for x in 0i32..7 {
            let dx = x - 3;
            let dz = z - 3;
            let ring = dx.abs().max(dz.abs()) as usize;
            let r = [0., 0.8, 0.95, 1.][ring];
            let n = if ring > 0 {
                r / (f64::from(dx * dx + dz * dz).sqrt() as f32)
            } else {
                0.
            };
            let p = [
                input.eye[0] + dx as f32 * n * 1900.,
                lerp(600., 60., r * r),
                input.eye[2] + dz as f32 * n * 1900.,
            ];
            // 2D vector division multiplies by a rounded f32 reciprocal.
            let uv = [
                p[0] * (1. / 1900.) * 1.75 - drift[0],
                p[2] * (1. / 1900.) * 1.75 - drift[1],
            ];
            b.vertices.push(Vertex {
                p,
                uv,
                color: colors[ring],
            });
            if x > 0 && z > 0 {
                let a = (x + z * 7) as u32;
                let c = a - 8;
                let left = a - 1;
                let top = a - 7;
                if (dx <= 0 && dz <= 0) || (dx > 0 && dz > 0) {
                    b.indices.extend([a, left, c, c, top, a]);
                } else {
                    b.indices.extend([a, left, top, left, c, top]);
                }
            }
        }
    }
    b
}
type Matrix = [[f32; 4]; 4];
pub fn multiply(a: Matrix, b: Matrix) -> Matrix {
    std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j] + a[i][3] * b[3][j]
        })
    })
}
pub fn translation(p: [f32; 3]) -> Matrix {
    [
        [1., 0., 0., 0.],
        [0., 1., 0., 0.],
        [0., 0., 1., 0.],
        [p[0], p[1], p[2], 1.],
    ]
}
fn sun_angle(input: &Input) -> f32 {
    let mid = input.starts[1] + ((input.starts[2] - input.starts[1]).rem_euclid(1.)) * 0.5;
    std::f32::consts::PI * 2. * (input.time - mid.rem_euclid(1.))
}
fn celestial_axes(input: &Input, angle: f32) -> ([[f32; 4]; 4], [[f32; 4]; 4]) {
    let c = cos(-angle);
    let s = sin(-angle);
    let z = [
        [c, s, 0., 0.],
        [-s, c, 0., 0.],
        [0., 0., 1., 0.],
        [0., 0., 0., 1.],
    ];
    let season = -0.4 - 0.7 * (0.5 - 0.5 * cos((input.year - 0.125) * 2. * std::f32::consts::PI));
    let c = cos(season);
    let s = sin(season);
    let x = [
        [1., 0., 0., 0.],
        [0., c, s, 0.],
        [0., -s, c, 0.],
        [0., 0., 0., 1.],
    ];
    (z, x)
}
pub fn sun_direction(input: &Input) -> [f32; 3] {
    let (z, x) = celestial_axes(input, sun_angle(input));
    let m = multiply(multiply(translation([0., 1., 0.]), z), x);
    let p = [m[3][0], m[3][1], m[3][2]];
    let len = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt().max(1e-6);
    [p[0] / len, p[1] / len, p[2] / len]
}
fn celestial(b: &mut Batch, input: &Input, fog: &Fog, color: [u8; 4], radius: f32, angle: f32) {
    let color = scale(color, 1. - fog.sky_factor(input.eye));
    if color[3] == 0 {
        return;
    }
    let (z, x) = celestial_axes(input, angle);
    let m = multiply(
        multiply(multiply(translation([0., 900., 0.]), z), x),
        translation(input.eye),
    );
    let start = b.vertices.len() as u32;
    for (p, uv) in [
        ([-radius, 0., -radius], [1., 0.]),
        ([radius, 0., -radius], [1., 1.]),
        ([radius, 0., radius], [0., 1.]),
        ([-radius, 0., radius], [0., 0.]),
    ] {
        let p = std::array::from_fn(|j| p[0] * m[0][j] + p[1] * m[1][j] + p[2] * m[2][j] + m[3][j]);
        b.vertices.push(Vertex { p, uv, color });
    }
    b.indices
        .extend([start, start + 1, start + 2, start + 2, start + 3, start]);
}
pub fn frame(input: Input, time: f64, moon: i32) -> Frame {
    let fog = air_fog::parameters(&input);
    let sky_light = sc_world::calendar::light(input.time, input.starts);
    let glow = air_fog::glow(&input, false).max(air_fog::glow(&input, true));
    let angle = sun_angle(&input);
    let opposite = angle + std::f32::consts::PI;
    let sun_radius = lerp(90., 160., glow);
    let moon_radius = lerp(60., 80., glow);
    let sun = scale(
        color_lerp([255; 4], [255, 255, 160, 255], glow),
        lerp(1., 0., input.rain),
    );
    let moon_color = scale(scale([255; 4], 1. - sky_light), lerp(1., 0., input.rain));
    let mut glows = batch("SkyGlow", 0, true);
    celestial(
        &mut glows,
        &input,
        &fog,
        scale(scale(sun, 0.6), lerp(1., 0., input.rain)),
        3.5 * sun_radius,
        angle,
    );
    celestial(
        &mut glows,
        &input,
        &fog,
        scale(scale(sun, 0.2), lerp(1., 0., input.rain)),
        3.5 * moon_radius,
        opposite,
    );
    let mut sun_batch = batch("Sun", 1, false);
    celestial(&mut sun_batch, &input, &fog, sun, sun_radius, angle);
    let mut moon_batch = batch(&format!("Moon{}", moon + 1), 1, false);
    celestial(
        &mut moon_batch,
        &input,
        &fog,
        moon_color,
        moon_radius,
        opposite,
    );
    let mut batches = vec![clouds(&input, &fog, time), glows, sun_batch, moon_batch];
    batches.retain(|b| !b.vertices.is_empty());
    Frame {
        stars: Some(crate::stars::view(&input)),
        input,
        game_time: time,
        sky_light,
        moon,
        sky_fog: fog.sky_factor(input.eye),
        fog_color: fog.color,
        vertices: dome(&input, &fog),
        batches,
    }
}
pub fn verify() -> Result<serde_json::Value, String> {
    #[derive(Deserialize)]
    struct Reference {
        indices: Vec<u32>,
        samples: Vec<Frame>,
    }
    let data: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        sc_core::test_fixtures::include_fixture_bytes!("sky24/reference.json.gz"),
    ))
    .map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut vertices = 0;
    let mut batch_vertices = 0;
    let mut max_position_error = 0_f32;
    if dome_indices() != data.indices {
        differences.push("Dome indices".into());
    }
    for (i, s) in data.samples.iter().enumerate() {
        let f = frame(s.input, s.game_time, s.moon);
        if f.sky_light != s.sky_light || f.sky_fog != s.sky_fog || f.fog_color != s.fog_color {
            differences.push(format!("sample {i} sky factors"));
        }
        let compare = |label: &str,
                       a: &[Vertex],
                       b: &[Vertex],
                       differences: &mut Vec<String>,
                       max_position_error: &mut f32| {
            if a.len() != b.len() {
                differences.push(format!(
                    "sample {i} {label} count {} != {}",
                    a.len(),
                    b.len()
                ));
                return;
            }
            for (n, (a, b)) in a.iter().zip(b).enumerate() {
                let position_error =
                    a.p.iter()
                        .zip(b.p)
                        .map(|(a, b)| (a - b).abs())
                        .fold(0_f32, f32::max);
                *max_position_error = max_position_error.max(position_error);
                if a.p != b.p || a.uv != b.uv || a.color != b.color {
                    differences.push(format!("sample {i} {label} vertex {n}: {a:?} != {b:?}"));
                }
            }
        };
        vertices += s.vertices.len();
        compare(
            "dome",
            &f.vertices,
            &s.vertices,
            &mut differences,
            &mut max_position_error,
        );
        for b in &s.batches {
            let Some(a) = f.batches.iter().find(|a| a.texture == b.texture) else {
                differences.push(format!("sample {i} missing {}", b.texture));
                continue;
            };
            batch_vertices += b.vertices.len();
            compare(
                &b.texture,
                &a.vertices,
                &b.vertices,
                &mut differences,
                &mut max_position_error,
            );
            if a.indices != b.indices
                || a.layer != b.layer
                || a.depth_write != b.depth_write
                || a.source_blend != b.source_blend
                || a.destination_blend != b.destination_blend
            {
                differences.push(format!("sample {i} batch {} state/indices", b.texture));
            }
        }
        if f.batches.len() != s.batches.len() {
            differences.push(format!("sample {i} batch count"));
        }
    }
    let difference_count = differences.len();
    differences.truncate(20);
    Ok(
        serde_json::json!({"samples":data.samples.len(),"sky_vertices":vertices,"batch_vertices":batch_vertices,"dome_indices":data.indices.len(),"max_position_error":max_position_error,"difference_count":difference_count,"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_sky_clouds_and_celestial_geometry() {
        let r = super::verify().unwrap();
        assert_eq!(r["difference_count"], 0, "{r}");
    }
}
