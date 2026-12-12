//! Camera-fluid depths and water-crossing screen overlay transitions.
use crate::screen_overlays::Vertex;
use sc_world::terrain::Terrain;
use bevy::math::Vec3;
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Depths {
    pub water: f32,
    pub magma: f32,
}
pub fn depths(world: &Terrain, eye: Vec3) -> Depths {
    let mut result = Depths::default();
    if let Some((height, id)) = sc_world::fluids::surface(world, eye.floor().as_ivec3()) {
        if sc_world::fluids::is_water(id) {
            result.water = height + 0.1 - eye.y;
        } else if id == 92 {
            result.magma = height + 1. - eye.y;
        }
    }
    result
}
#[derive(Default, Clone)]
pub struct Crossing {
    pub underwater: bool,
    pub cross_time: Option<f64>,
}
impl Crossing {
    pub fn update(&mut self, time: f64, water_depth: f32) {
        let under = water_depth > 0.;
        if under != self.underwater {
            self.underwater = under;
            self.cross_time = Some(time);
        }
    }
    pub fn frame(&self, time: f64, forward: [f32; 3], up: [f32; 3]) -> Option<Frame> {
        let elapsed = (time - self.cross_time?) as f32;
        let remaining = (1. - 0.75 * elapsed).clamp(0., 1.);
        let factor = 0.66 * (remaining * remaining);
        if factor <= 0.01 {
            return None;
        }
        let [yaw, pitch] = angles(forward, up);
        let sine = f64::from(5. * elapsed).sin() as f32;
        let x = 0. - (2. * yaw / std::f32::consts::PI + 0.05 * sine);
        let y = 2. * pitch / std::f32::consts::PI
            + if self.underwater {
                0.75 * elapsed
            } else {
                -0.75 * elapsed
            };
        Some(Frame {
            offset: [x - x.floor(), y - y.floor()],
            color: [156., 206., 210., 255.].map(|c| (c * factor) as u8),
            factor,
        })
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct Frame {
    pub offset: [f32; 2],
    pub color: [u8; 4],
    pub factor: f32,
}
impl Frame {
    pub fn vertices(&self, size: [f32; 2]) -> Vec<Vertex> {
        let [w, h] = size;
        let aspect = w / h;
        let positions = [
            [0., 0., 0.],
            [w, 0., 0.],
            [w, h, 0.],
            [0., h, 0.],
            [w / 2., h / 2., 0.],
        ];
        let uv = [
            [0., 0.],
            [aspect, 0.],
            [aspect, 1.],
            [0., 1.],
            [aspect / 2., 0.5],
        ];
        [0, 1, 4, 1, 2, 4, 2, 3, 4, 3, 0, 4]
            .into_iter()
            .map(|i| Vertex {
                p: positions[i],
                uv: [uv[i][0] + self.offset[0], uv[i][1] + self.offset[1]],
                color: self.color,
            })
            .collect()
    }
}
// Preserve Engine's cross/normalize, Matrix.Decompose, rotation-matrix quaternion
// branches and double transcendental calls; a direct Euler conversion differs.
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn length(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}
fn normalize(v: [f32; 3]) -> [f32; 3] {
    let l = length(v);
    if l > 0. {
        let r = 1. / l;
        v.map(|x| x * r)
    } else {
        [1., 0., 0.]
    }
}
pub fn angles(forward: [f32; 3], up: [f32; 3]) -> [f32; 2] {
    let right = normalize(cross(up, forward));
    let up = normalize(cross(right, forward));
    let mut rows = [right, up, forward.map(|v| -v)];
    for row in &mut rows {
        let l = length(*row);
        for v in row {
            *v /= l;
        }
    }
    let [[a, b, c], [d, e, f], [g, h, i]] = rows;
    let trace = a + e + i;
    let [x, y, z, w] = if trace > 0. {
        let mut s = (trace + 1.).sqrt();
        let w = s * 0.5;
        s = 0.5 / s;
        [(f - h) * s, (g - c) * s, (b - d) * s, w]
    } else if a >= e && a >= i {
        let s = (1. + a - e - i).sqrt();
        let t = 0.5 / s;
        [0.5 * s, (b + d) * t, (c + g) * t, (f - h) * t]
    } else if e > i {
        let s = (1. + e - a - i).sqrt();
        let t = 0.5 / s;
        [(d + b) * t, 0.5 * s, (h + f) * t, (g - c) * t]
    } else {
        let s = (1. + i - a - e).sqrt();
        let t = 0.5 / s;
        [(g + c) * t, (h + f) * t, 0.5 * s, (b - d) * t]
    };
    let n = -2. * (y * w + x * z);
    let p = 2. * (x * w - y * z);
    let q = 2. * (x * x + y * y) - 1.;
    [
        f64::from(0. - n).atan2(f64::from(0. - q)) as f32,
        f64::from(p).asin() as f32,
    ]
}
pub fn verify() -> Result<serde_json::Value, String> {
    #[derive(Deserialize)]
    struct Snap {
        time: f64,
        depth: f32,
        forward: [f32; 3],
        up: [f32; 3],
        underwater: bool,
        cross_time: Option<f64>,
        vertices: Vec<Vertex>,
    }
    #[derive(Deserialize)]
    struct Case {
        name: String,
        size: [f32; 2],
        initial_underwater: bool,
        frames: Vec<Snap>,
    }
    #[derive(Deserialize)]
    struct Query {
        id: u32,
        level: u32,
        eye: [f32; 3],
        water: f32,
        magma: f32,
    }
    #[derive(Deserialize)]
    struct Reference {
        cases: Vec<Case>,
        queries: Vec<Query>,
    }
    let raw = sc_core::test_fixtures::include_fixture_bytes!("splash24/reference.json.gz");
    let data: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(&raw[..]))
        .map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut frames = 0;
    let mut vertices = 0;
    let mut max_uv_error = 0_f32;
    for c in &data.cases {
        let mut state = Crossing::default();
        if c.initial_underwater {
            state.update(99., 1.);
        }
        for (index, f) in c.frames.iter().enumerate() {
            state.update(f.time, f.depth);
            let actual = state
                .frame(f.time, f.forward, f.up)
                .map_or(Vec::new(), |f| f.vertices(c.size));
            if state.underwater != f.underwater
                || state.cross_time != f.cross_time
                || actual.len() != f.vertices.len()
            {
                differences.push(format!("{} frame {index}: state/count", c.name));
                continue;
            }
            for (a, b) in actual.iter().zip(&f.vertices) {
                let error = (a.uv[0] - b.uv[0]).abs().max((a.uv[1] - b.uv[1]).abs());
                max_uv_error = max_uv_error.max(error);
                if a.p != b.p || a.color != b.color || a.uv != b.uv {
                    differences.push(format!("{} frame {index}: vertex {a:?} vs {b:?}", c.name));
                    break;
                }
            }
            frames += 1;
            vertices += actual.len();
        }
    }
    for (index, q) in data.queries.iter().enumerate() {
        let mut world = Terrain::new(42, true);
        let mut chunk = sc_world::terrain::Chunk::empty();
        chunk.set_value(0, 64, 0, 3);
        for y in 65..=68 {
            chunk.set_value(0, y, 0, q.id | q.level << 14);
        }
        world.chunks.insert(bevy::math::IVec2::ZERO, chunk);
        let actual = depths(&world, Vec3::from_array(q.eye));
        if actual
            != (Depths {
                water: q.water,
                magma: q.magma,
            })
        {
            differences.push(format!(
                "eye query {index}: {actual:?} vs {} / {}",
                q.water, q.magma
            ));
        }
    }
    Ok(
        serde_json::json!({"cases":data.cases.len(),"frames":frames,"vertices":vertices,"eye_queries":data.queries.len(),"maximum_uv_error":max_uv_error,"uv_tolerance":0,"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_crossing_pause_turning_and_eye_boundary() {
        let report = super::verify().unwrap();
        assert_eq!(report["differences"], serde_json::json!([]), "{report}");
    }
}
