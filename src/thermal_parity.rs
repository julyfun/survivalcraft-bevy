#[cfg(test)]
use crate::{
    terrain::{Chunk, Terrain},
    thermal::{self, Column, World},
};
#[cfg(test)]
use bevy::math::{IVec2, IVec3, Vec3};
#[cfg(test)]
use serde::{Deserialize, Serialize};
#[derive(Deserialize)]
#[cfg(test)]
struct Ref {
    cases: Vec<Case>,
    altitude: Vec<i32>,
    sky_frames: Vec<SkyFrame>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct SkyFrame {
    time: f64,
    value: f32,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Case {
    name: String,
    point: [i32; 3],
    temperature: u8,
    humidity: u8,
    season: f32,
    rain: f32,
    sky: f32,
    top: Option<i32>,
    chunks: Option<Vec<[i32; 2]>>,
    ready: bool,
    boxes: Vec<[i32; 7]>,
    queries: Vec<Query>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Query {
    meter: f32,
    insulation: f32,
    target: f32,
    flux: f32,
    environment: f32,
    queue: Vec<i32>,
}
#[cfg(test)]
pub(crate) struct Grid {
    pub terrain: Terrain,
    pub top: Option<i32>,
    pub ready: bool,
    pub season: f32,
    pub rain: f32,
    pub sky: f32,
}
#[cfg(test)]
impl World for Grid {
    fn value(&self, p: IVec3) -> u32 {
        self.terrain.value(p)
    }
    fn column(&self, x: i32, z: i32) -> Option<Column> {
        let k = crate::terrain::key(IVec3::new(x, 0, z));
        let c = self.terrain.chunks.get(&k)?;
        let (t, h) = c.climate[((x & 15) + 16 * (z & 15)) as usize];
        let top = self.top.unwrap_or_else(|| {
            self.terrain
                .column(k, x & 15, z & 15)
                .iter()
                .rposition(|v| *v != 0)
                .unwrap_or(0) as i32
        });
        Some(Column {
            temperature: t as f32,
            humidity: h as f32,
            top,
            ready: self.ready,
        })
    }
    fn season(&self) -> f32 {
        self.season
    }
    fn sky(&self) -> f32 {
        self.sky
    }
    fn rain(&self) -> f32 {
        self.rain
    }
    fn ray_blocked(&self, a: Vec3, b: Vec3) -> bool {
        crate::raycast::segment_matching(&self.terrain, a, b, |v| {
            let p = thermal::properties(v);
            p.collidable && !p.transparent
        })
        .is_some()
    }
}
#[derive(Default, Serialize)]
#[cfg(test)]
pub struct Report {
    pub cases: usize,
    pub queries: usize,
    pub queue_entries: usize,
    pub altitude_queries: usize,
    pub sky_queries: usize,
    pub differences: Vec<String>,
}
#[cfg(test)]
pub fn verify() -> Result<Report, String> {
    let r: Ref = serde_json::from_reader(flate2::read::GzDecoder::new(
        include_bytes!("../tests/fixtures/thermal24/reference.json.gz").as_slice(),
    ))
    .map_err(|e| e.to_string())?;
    let mut report = Report::default();
    for frame in r.sky_frames {
        report.sky_queries += 1;
        if thermal::summer_sky(frame.time).to_bits() != frame.value.to_bits() {
            report.differences.push(format!(
                "sky {}: {} != {}",
                frame.time,
                thermal::summer_sky(frame.time),
                frame.value
            ));
        }
    }
    for (i, expected) in r.altitude.into_iter().enumerate() {
        report.altitude_queries += 1;
        if thermal::height_adjustment(i as i32 - 10) != expected {
            report
                .differences
                .push(format!("altitude {}", i as i32 - 10));
        }
    }
    for c in r.cases {
        report.cases += 1;
        let mut world = Grid {
            terrain: Terrain::new(42, true),
            top: c.top,
            ready: c.ready,
            season: c.season,
            rain: c.rain,
            sky: c.sky,
        };
        let chunks = c.chunks.unwrap_or_else(|| {
            (-1..=1)
                .flat_map(|x| (-1..=1).map(move |z| [x, z]))
                .collect()
        });
        for k in chunks {
            let mut chunk = Chunk::empty();
            chunk.climate.fill((c.temperature, c.humidity));
            world.terrain.chunks.insert(IVec2::from_array(k), chunk);
        }
        for [x, y, z, xx, yy, zz, value] in c.boxes {
            for x in x..=xx {
                for y in y..=yy {
                    for z in z..=zz {
                        if let Some(chunk) = world
                            .terrain
                            .chunks
                            .get_mut(&crate::terrain::key(IVec3::new(x, y, z)))
                        {
                            chunk.set_value(x & 15, y, z & 15, value as u32);
                        }
                    }
                }
            }
        }
        for q in c.queries {
            let result =
                thermal::calculate(&world, IVec3::from_array(c.point), q.meter, q.insulation);
            report.queries += 1;
            report.queue_entries += q.queue.len();
            for (field, ok) in [
                ("target", result.target == q.target),
                ("flux", result.flux == q.flux),
                ("environment", result.environment == q.environment),
                ("queue", result.queue == q.queue),
            ] {
                if !ok && report.differences.len() < 12 {
                    report.differences.push(format!(
                        "{} meter {} insulation {} {field}: {:?} expected {:?}",
                        c.name,
                        q.meter,
                        q.insulation,
                        (
                            result.target,
                            result.flux,
                            result.environment,
                            result.queue.len()
                        ),
                        (q.target, q.flux, q.environment, q.queue.len())
                    ));
                }
            }
        }
    }
    Ok(report)
}
#[cfg(test)]
mod tests {
    #[cfg(feature = "client")]
    #[test]
    fn original_thermometer_mesh_and_wall_placement() {
        let r = super::verify_geometry().unwrap();
        assert!(r.differences.is_empty(), "{:?}", r.differences);
    }
    #[test]
    fn original_temperature_search_and_rays() {
        let r = super::verify().unwrap();
        assert!(r.differences.is_empty(), "{:?}", r.differences);
    }
}
#[derive(Default, Serialize)]
#[cfg(all(test, feature = "client"))]
pub struct GeometryReport {
    pub cases: usize,
    pub vertices: usize,
    pub placements: usize,
    pub differences: Vec<String>,
}
#[cfg(all(test, feature = "client"))]
pub fn verify_geometry() -> Result<GeometryReport, String> {
    use bevy::{mesh::VertexAttributeValues, prelude::*};
    #[derive(Deserialize)]
    struct Geometry {
        cases: Vec<crate::thermometer::Gauge>,
        placements: Vec<Placement>,
    }
    #[derive(Deserialize)]
    struct Placement {
        face: usize,
        value: u32,
    }
    let reference: Geometry = serde_json::from_reader(flate2::read::GzDecoder::new(
        include_bytes!("../tests/fixtures/thermal24/geometry.json.gz").as_slice(),
    ))
    .map_err(|e| e.to_string())?;
    let mut report = GeometryReport::default();
    for p in reference.placements {
        report.placements += 1;
        if crate::shapes::placement(120, 3, p.face, 0.5, Vec3::NEG_Z) != (p.value, false) {
            report
                .differences
                .push(format!("placement face {}", p.face));
        }
    }
    for g in reference.cases {
        report.cases += 1;
        let runtime = crate::thermometer::gauge(g.data, g.reading).ok_or("Missing gauge")?;
        if crate::shapes::boxes(120 | (g.data << 14)) != g.boxes {
            report
                .differences
                .push(format!("collision face {}", g.data));
        }
        let mesh = crate::thermometer_view::mesh(runtime);
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return Err("Missing gauge positions".into());
        };
        let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            return Err("Missing gauge UVs".into());
        };
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            return Err("Missing gauge colors".into());
        };
        let Some(VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            return Err("Missing gauge normals".into());
        };
        let outward = [Vec3::Z, Vec3::X, Vec3::NEG_Z, Vec3::NEG_X][g.data as usize];
        if normals[normals.len() - 6..]
            .iter()
            .any(|n| Vec3::from_array(*n).dot(outward) < 0.999)
        {
            report
                .differences
                .push(format!("fluid normal faces into wall: {}", g.data));
        }
        report.vertices += positions.len();
        if positions.len() != g.indices.len() {
            report
                .differences
                .push(format!("gauge {} {} vertex count", g.data, g.reading));
            continue;
        }
        for (i, index) in g
            .indices
            .chunks_exact(3)
            .flat_map(|t| [t[0], t[2], t[1]])
            .enumerate()
        {
            let v = g.vertices[index as usize];
            let p = [
                positions[i][0] + 8.,
                positions[i][1] + 65.,
                positions[i][2] + 8.,
            ];
            let t = [v[3] / 32767., v[4] / 32767.];
            let c = Color::srgba(v[5] / 255., v[6] / 255., v[7] / 255., v[8] / 255.).to_linear();
            if p != v[..3] || uv[i] != t || colors[i] != [c.red, c.green, c.blue, c.alpha] {
                report
                    .differences
                    .push(format!("gauge {} {} vertex {i}", g.data, g.reading));
                break;
            }
        }
    }
    Ok(report)
}
