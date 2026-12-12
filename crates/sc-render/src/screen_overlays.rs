//! Desktop screen overlay geometry. The grid and activation RNG are
//! separate seed-zero passes; ice UVs remain linear across the irregular cells.
use sc_core::noise::Random;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vertex {
    pub p: [f32; 3],
    pub uv: [f32; 2],
    pub color: [u8; 4],
}
pub struct Ice {
    pub cells: [usize; 2],
    pub grid: Vec<[f32; 2]>,
    pub thresholds: Vec<f32>,
    pub random: u64,
    aspect: f32,
}
impl Ice {
    pub fn new(width: f32, height: f32) -> Self {
        let cells = [(12. * width / height).round_ties_even() as usize, 12];
        let [nx, ny] = cells;
        let mut random = Random::new(0);
        let mut grid = vec![[0.; 2]; (nx + 1) * (ny + 1)];
        for i in 0..=nx {
            for j in 0..=ny {
                let mut x = i as f32;
                let mut y = j as f32;
                if i != 0 && i != nx {
                    x += -0.4 + random.unit() * 0.8;
                }
                if j != 0 && j != ny {
                    y += -0.4 + random.unit() * 0.8;
                }
                grid[i + j * (nx + 1)] = [x / nx as f32, y / ny as f32];
            }
        }
        let mut random = Random::new(0);
        let mut thresholds = Vec::with_capacity(nx * ny);
        for k in 0..nx {
            for l in 0..ny {
                let x = (2 * k) as f32 / (nx - 1) as f32 - 1.;
                let y = (2 * l) as f32 / (ny - 1) as f32 - 1.;
                let radius = (x * x + y * y).sqrt() / 2_f32.sqrt();
                thresholds.push(1. - radius + random.unit() * 0.05);
            }
        }
        Self {
            cells,
            grid,
            thresholds,
            random: random.state(),
            aspect: width / height,
        }
    }
    fn corners(&self, k: usize, l: usize) -> [usize; 4] {
        let stride = self.cells[0] + 1;
        let p = k + l * stride;
        [p, p + 1, p + 1 + stride, p + stride]
    }
    pub fn vertices(&self, factor: f32, light: f32) -> Vec<Vertex> {
        let mut vertices = Vec::new();
        let shade = (255. * light) as u8;
        for k in 0..self.cells[0] {
            for l in 0..self.cells[1] {
                if self.thresholds[k * self.cells[1] + l] < factor {
                    let ids = self.corners(k, l);
                    for n in [0, 1, 2, 2, 3, 0] {
                        let [x, y] = self.grid[ids[n]];
                        vertices.push(Vertex {
                            p: [-0.2 + x * 0.4, -0.2 + y * 0.4, -0.2],
                            uv: [x * self.aspect, y],
                            color: [shade, shade, shade, 255],
                        });
                    }
                }
            }
        }
        vertices
    }
    /// Rasterize the original triangles once per viewport. Each pixel carries a
    /// float activation threshold, so changing body temperature needs no upload.
    /// Uses pixel centers and top-left triangle ownership. Original GPU subpixel
    /// snapping can differ at triangle edges; native QA records that separately.
    pub fn field(&self, width: u32, height: u32) -> Vec<f32> {
        let mut pixels = vec![2.; (width * height) as usize];
        for k in 0..self.cells[0] {
            for l in 0..self.cells[1] {
                let ids = self.corners(k, l);
                let points = ids.map(|i| {
                    [
                        self.grid[i][0] * width as f32,
                        (1. - self.grid[i][1]) * height as f32,
                    ]
                });
                for ids in [[0, 1, 2], [2, 3, 0]] {
                    raster_triangle(
                        &mut pixels,
                        width,
                        height,
                        ids.map(|i| points[i]),
                        self.thresholds[k * self.cells[1] + l],
                    );
                }
            }
        }
        pixels
    }
}
fn raster_triangle(pixels: &mut [f32], width: u32, height: u32, mut p: [[f32; 2]; 3], value: f32) {
    fn edge(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    }
    if edge(p[0], p[1], p[2]) < 0. {
        p.swap(1, 2);
    }
    let lo = std::array::from_fn::<_, 2, _>(|i| {
        p.iter()
            .map(|v| v[i])
            .fold(f32::INFINITY, f32::min)
            .floor()
            .max(0.) as u32
    });
    let hi =
        std::array::from_fn::<_, 2, _>(|i| p.iter().map(|v| v[i]).fold(0., f32::max).ceil() as u32);
    for y in lo[1]..hi[1].min(height) {
        for x in lo[0]..hi[0].min(width) {
            let point = [x as f32 + 0.5, y as f32 + 0.5];
            let inside = (0..3).all(|i| {
                let a = p[i];
                let b = p[(i + 1) % 3];
                let e = edge(a, b, point);
                e > 0. || (e == 0. && (b[1] < a[1] || (b[1] == a[1] && b[0] > a[0])))
            });
            if inside {
                pixels[(x + y * width) as usize] = value;
            }
        }
    }
}
pub fn blackout(factor: f32) -> [f32; 2] {
    let inner = (2. * (factor - 0.5)).clamp(0., 1.);
    [
        (255. * inner) as u8 as f32 / 255.,
        (255. * factor) as u8 as f32 / 255.,
    ]
}
pub fn verify() -> Result<serde_json::Value, String> {
    let raw = sc_core::test_fixtures::include_fixture_bytes!("overlays24/reference.json.gz");
    #[derive(Deserialize)]
    struct IceCase {
        size: [f32; 2],
        factor: f32,
        light: f32,
        cells: [usize; 2],
        grid: Vec<[f32; 2]>,
        vertices: Vec<Vertex>,
        indices: Vec<usize>,
        random: u64,
    }
    #[derive(Deserialize)]
    struct FlatVertex {
        p: [f32; 3],
        color: [u8; 4],
    }
    #[derive(Deserialize)]
    struct BlackCase {
        factor: f32,
        vertices: Vec<FlatVertex>,
    }
    #[derive(Deserialize)]
    struct Fixtures {
        ice: Vec<IceCase>,
        blackout: Vec<BlackCase>,
    }
    let data: Fixtures = serde_json::from_reader(flate2::read::GzDecoder::new(&raw[..]))
        .map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut vertices = 0;
    for (i, c) in data.ice.iter().enumerate() {
        let ice = Ice::new(c.size[0], c.size[1]);
        let actual = ice.vertices(c.factor, c.light);
        if ice.cells != c.cells
            || ice.grid != c.grid
            || actual != c.vertices
            || ice.random != c.random
            || c.indices != (0..actual.len()).collect::<Vec<_>>()
        {
            differences.push(format!(
                "ice case {i}: grid {}, vertices {}, random {}",
                ice.grid == c.grid,
                actual == c.vertices,
                ice.random == c.random
            ));
        }
        vertices += actual.len();
    }
    let corners = [
        [0., 0., 0.],
        [1180., 0., 0.],
        [1180., 720., 0.],
        [0., 720., 0.],
    ];
    for (i, c) in data.blackout.iter().enumerate() {
        let [inner, outer] = blackout(c.factor).map(|x| (x * 255.).round() as u8);
        if c.vertices.len() != 12
            || c.vertices.iter().enumerate().any(|(n, v)| {
                v.p != if n % 3 == 2 {
                    [590., 360., 0.]
                } else {
                    corners[(n / 3 + n % 3) % 4]
                } || v.color != [0, 0, 0, if n % 3 == 2 { inner } else { outer }]
            })
        {
            differences.push(format!("blackout case {i}"));
        }
    }
    Ok(
        serde_json::json!({"ice_cases":data.ice.len(),"ice_vertices":vertices,"blackout_cases":data.blackout.len(),"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_queued_geometry_and_byte_colors() {
        let report = super::verify().unwrap();
        assert_eq!(report["differences"], serde_json::json!([]), "{report}");
    }
    #[test]
    fn viewport_raster_has_no_gaps_and_respects_irregular_edges() {
        for [w, h] in [[1180, 720], [720, 1180], [800, 600]] {
            let ice = super::Ice::new(w as f32, h as f32);
            let field = ice.field(w, h);
            assert!(field.iter().all(|v| *v < 2.));
            assert!(field.iter().any(|v| *v < 0.1));
            assert!(field.iter().any(|v| *v > 0.8));
        }
    }
}
