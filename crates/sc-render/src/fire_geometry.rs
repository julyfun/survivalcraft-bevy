//! Fire block geometry: face masks, stacked texture slots, packed UVs.
use bevy::math::IVec3;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Face {
    pub face: usize,
    pub vertices: Vec<[f32; 9]>,
    pub indices: Vec<u32>,
}
fn has(v: u32, face: usize) -> bool {
    v & 1023 == 104 && (v >> 14 == 0 || v >> 14 & (1 << face) != 0)
}
pub fn geometry(p: IVec3, value: u32, base: u32, at: impl Fn(IVec3) -> u32) -> Vec<Face> {
    let mut result = Vec::new();
    const CORNERS: [[[i32; 3]; 4]; 4] = [
        [[0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]],
        [[1, 0, 0], [1, 1, 0], [1, 1, 1], [1, 0, 1]],
        [[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0]],
        [[0, 0, 0], [0, 1, 0], [0, 1, 1], [0, 0, 1]],
    ];
    for (face, corners) in CORNERS.iter().enumerate() {
        if !has(value, face) {
            continue;
        }
        let d = sc_world::fire::FACES[face];
        let mut slot = base;
        if has(at(p + IVec3::Y), face) || has(at(p + IVec3::Y + d), (face + 2) % 4) {
            slot += 16;
            if has(at(p + 2 * IVec3::Y), face) || has(at(p + 2 * IVec3::Y + d), (face + 2) % 4) {
                slot += 16;
            }
        }
        let vertices = corners
            .iter()
            .enumerate()
            .map(|(i, corner)| {
                let uv_corner = if face % 2 == 1 { [0, 3, 2, 1][i] } else { i };
                let u = if uv_corner == 0 || uv_corner == 3 {
                    0.001
                } else {
                    0.999
                };
                let v = if uv_corner < 2 { 0.999 } else { 0.001 };
                let tx = (((slot % 16) as f32 + u) / 16. * 32767.) as i16;
                let ty = (((slot / 16) as f32 + v) / 16. * 32767.) as i16;
                let q = p + IVec3::from_array(*corner);
                [
                    q.x as f32, q.y as f32, q.z as f32, tx as f32, ty as f32, 255., 255., 255.,
                    255.,
                ]
            })
            .collect();
        let indices = if face < 2 {
            vec![0, 1, 2, 2, 1, 0, 2, 3, 0, 0, 3, 2]
        } else {
            vec![0, 2, 1, 1, 2, 0, 2, 0, 3, 3, 0, 2]
        };
        result.push(Face {
            face,
            vertices,
            indices,
        });
    }
    result
}
#[derive(Serialize)]
pub struct Report {
    pub cases: usize,
    pub vertices: usize,
    pub differences: Vec<String>,
}
pub fn verify() -> Result<Report, String> {
    #[derive(Deserialize)]
    struct Reference {
        slot: u32,
        cases: Vec<Case>,
    }
    #[derive(Deserialize)]
    struct Case {
        data: u32,
        mode: usize,
        point: [i32; 3],
        neighbors: Vec<[i32; 4]>,
        faces: Vec<Face>,
    }
    let reference: Reference =
        serde_json::from_slice(sc_core::test_fixtures::include_json!("fire24/geometry.json"))
            .map_err(|e| e.to_string())?;
    let mut report = Report {
        cases: 0,
        vertices: 0,
        differences: Vec::new(),
    };
    for c in reference.cases {
        report.cases += 1;
        report.vertices += c.faces.iter().map(|f| f.vertices.len()).sum::<usize>();
        let faces = geometry(
            IVec3::from_array(c.point),
            104 | (c.data << 14),
            reference.slot,
            |p| {
                if !sc_core::is_valid_y(p.y) {
                    0
                } else {
                    c.neighbors
                        .iter()
                        .find(|v| v[..3] == p.to_array())
                        .map_or(0, |v| v[3] as u32)
                }
            },
        );
        if faces != c.faces {
            report
                .differences
                .push(format!("data {} mode {}", c.data, c.mode));
        }
    }
    Ok(report)
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_fire_geometry_faces_stacks_and_uvs() {
        let r = super::verify().unwrap();
        std::fs::write(
            sc_core::test_fixtures::workspace_path("validation/fire24-geometry-report.json"),
            serde_json::to_vec_pretty(&r).unwrap(),
        )
        .unwrap();
        assert!(r.differences.is_empty(), "{:?}", r.differences);
    }
}
