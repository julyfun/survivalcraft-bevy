//! Fixed-seed starfield geometry and uniforms, independent of simulation RNG.
use crate::air_fog::{self, Input};
use crate::sky_parity::{self, Vertex};
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct View {
    pub brightness: f32,
    pub visible: bool,
    pub world: [[f32; 4]; 4],
}
fn unit(v: [f32; 3]) -> [f32; 3] {
    let n = f64::from(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() as f32;
    if n > 0. {
        let r = 1. / n;
        v.map(|x| x * r)
    } else {
        [1., 0., 0.]
    }
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub fn geometry() -> (Vec<Vertex>, Vec<u32>) {
    let mut random = sc_core::noise::Random::new(10);
    let mut out = Vec::with_capacity(1000);
    let mut indices = Vec::with_capacity(1500);
    for i in 0..250 {
        let (x, mut color, v) = match i {
            0 => (1.05, [255; 4], [0., 0., 1.]),
            1 => (0.91, [255, 204, 153, 255], [-0.007, -0.05, 1.]),
            2 => (0.94, [255, 204, 178, 255], [0., -0.11, 1.]),
            _ => {
                let x = 0.7 + random.unit() * (1. - 0.7);
                let color = [
                    ((0.8 + random.unit() * (1. - 0.8)) * 255.) as u8,
                    204,
                    ((0.8 + random.unit() * (1. - 0.8)) * 255.) as u8,
                    255,
                ];
                let v = loop {
                    let v = std::array::from_fn(|_| -1. + random.unit() * 2.);
                    if v[0] * v[0] + v[1] * v[1] + v[2] * v[2] <= 1. {
                        break v;
                    }
                };
                (x, color, v)
            }
        };
        let size = 7.6500006 * (f64::from(x).powf(3.) as f32);
        color[3] = (f32::from(color[3]) * (f64::from(x).powf(4.) as f32)).clamp(0., 255.) as u8;
        let v = unit(v);
        let center = v.map(|x| 900. * x);
        let a = unit(cross(
            if v[0] > v[1] {
                [0., 1., 0.]
            } else {
                [1., 0., 0.]
            },
            v,
        ));
        let b = unit(cross(a, v));
        for (ax, bx, uv) in [
            (-1., -1., [0., 0.]),
            (1., -1., [1., 0.]),
            (1., 1., [1., 1.]),
            (-1., 1., [0., 1.]),
        ] {
            out.push(Vertex {
                p: std::array::from_fn(|j| center[j] + size * (ax * a[j] + bx * b[j])),
                uv,
                color,
            });
        }
        let first = i * 4;
        indices.extend([first, first + 1, first + 2, first + 2, first + 3, first]);
    }
    (out, indices)
}
pub fn view(input: &Input) -> View {
    let light = sc_world::calendar::light(input.time, input.starts);
    let n = (1. - light) * (1. - input.rain);
    let brightness = (n * n) * (1. - air_fog::parameters(input).sky_factor(input.eye));
    let angle = -2. * input.time * std::f32::consts::PI;
    let c = f64::from(angle).cos() as f32;
    let s = f64::from(angle).sin() as f32;
    let z = [
        [c, s, 0., 0.],
        [-s, c, 0., 0.],
        [0., 0., 1., 0.],
        [0., 0., 0., 1.],
    ];
    let angle = -0.4
        - 0.7
            * (0.5
                - 0.5 * (f64::from((input.year - 0.125) * 2. * std::f32::consts::PI).cos() as f32));
    let c = f64::from(angle).cos() as f32;
    let s = f64::from(angle).sin() as f32;
    let x = [
        [1., 0., 0., 0.],
        [0., c, s, 0.],
        [0., -s, c, 0.],
        [0., 0., 0., 1.],
    ];
    View {
        brightness,
        visible: brightness > 0.01,
        world: sky_parity::multiply(
            sky_parity::multiply(z, x),
            sky_parity::translation(input.eye),
        ),
    }
}
#[derive(Deserialize)]
pub struct Sample {
    pub input: Input,
    pub sky_light: f32,
    pub sky_fog: f32,
    pub visible: bool,
    pub color: Option<[f32; 4]>,
    pub world: Option<[[f32; 4]; 4]>,
    pub depth_write: bool,
    pub source_blend: Option<i32>,
    pub destination_blend: Option<i32>,
}
#[derive(Deserialize)]
pub struct Reference {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub samples: Vec<Sample>,
}
pub fn reference() -> Result<&'static Reference, &'static str> {
    static DATA: std::sync::OnceLock<Result<Reference, String>> = std::sync::OnceLock::new();
    sc_client::capture_output::gzip_fixture(
        &DATA,
        "stars fixture",
        sc_core::test_fixtures::include_fixture_bytes!("stars24/reference.json.gz"),
    )
}
pub fn verify() -> Result<serde_json::Value, &'static str> {
    let source = reference()?;
    let (vertices, indices) = geometry();
    let mut differences = Vec::new();
    let mut max_position_error = 0_f32;
    for (i, (a, b)) in vertices.iter().zip(&source.vertices).enumerate() {
        for j in 0..3 {
            max_position_error = max_position_error.max((a.p[j] - b.p[j]).abs());
        }
        if a.p != b.p || a.uv != b.uv || a.color != b.color {
            differences.push(format!("vertex {i}: {a:?} != {b:?}"));
        }
    }
    if vertices.len() != source.vertices.len() || indices != source.indices {
        differences.push("Geometry counts/indices".into());
    }
    let mut visible = 0;
    for (i, s) in source.samples.iter().enumerate() {
        let v = view(&s.input);
        if v.visible != s.visible
            || sc_world::calendar::light(s.input.time, s.input.starts) != s.sky_light
            || air_fog::parameters(&s.input).sky_factor(s.input.eye) != s.sky_fog
            || s.depth_write
        {
            differences.push(format!("sample {i} draw gates/fog/depth"));
        }
        if s.visible {
            visible += 1;
            if s.color != Some([1., 1., 1., v.brightness])
                || s.world != Some(v.world)
                || s.source_blend != Some(6)
                || s.destination_blend != Some(1)
            {
                differences.push(format!(
                    "sample {i} uniforms/blend: {} vs {:?}; matrix {:?} vs {:?}",
                    v.brightness, s.color, v.world, s.world
                ));
            }
        }
    }
    let count = differences.len();
    differences.truncate(12);
    Ok(
        serde_json::json!({"stars":250,"vertices":vertices.len(),"indices":indices.len(),"samples":source.samples.len(),"visible_draws":visible,"max_position_error":max_position_error,"difference_count":count,"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_uploaded_stars_and_draw_uniforms() {
        let r = super::verify().unwrap();
        assert_eq!(r["difference_count"], 0, "{r}");
    }
}
