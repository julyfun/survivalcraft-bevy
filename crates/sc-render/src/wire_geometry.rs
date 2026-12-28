//! Original wire ridges and capped unused branches. Connections use the same
//! bounded local query as the electric simulation, evaluated only on remeshing.
use sc_electric::electricity::{self, CellFace};
use sc_world::terrain::Terrain;
use bevy::prelude::*;
const NORMALS: [IVec3; 6] = [
    IVec3::Z,
    IVec3::X,
    IVec3::NEG_Z,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
];
const OPPOSITE: [usize; 6] = [2, 3, 0, 1, 5, 4];
const WIDTH: f32 = 1. / 32.;
pub struct Vertex {
    pub position: Vec3,
    pub uv: [f32; 2],
    pub color: [f32; 4],
    pub normal: [f32; 3],
}
#[derive(Default)]
pub struct Geometry {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}
fn lighting(n: Vec3) -> f32 {
    0.5 + n.dot(Vec3::new(0.12, 0.25, 0.34)).max(0.) + n.dot(Vec3::new(-0.12, 0.25, -0.34)).max(0.)
}
fn intensity(level: u8) -> f32 {
    crate::render::light_intensity(level)
}
fn color(rgb: [u8; 3], intensity: f32) -> [f32; 4] {
    let c = rgb.map(|n| (f32::from(n) * intensity) as u8);
    Color::srgb_u8(c[0], c[1], c[2]).to_linear().to_f32_array()
}
fn uv(u: f32, v: f32) -> [f32; 2] {
    [0.9376 + WIDTH * u, 0.0001 + 0.0055078124 * v].map(|v| (v * 32767.) as i16 as f32 / 32767.)
}
fn jitter(position: Vec3, normal: Vec3) -> Vec3 {
    // 3D vector hashing sums f32 hashes of rounded coordinates.
    let p = (position * 2.).to_array().map(f32::round_ties_even);
    let hash = p.into_iter().fold(0u32, |h, v| {
        h.wrapping_add(if v == 0. { 0 } else { v.to_bits() })
    });
    Vec3::from_array(std::array::from_fn(|i| {
        if normal[i] == 0. {
            (sc_core::noise::hash(hash.wrapping_add(i as u32)) % 255) as f32 / 255. - 0.5
        } else {
            0.
        }
    })) * 0.25
}
pub fn supported(value: u32) -> bool {
    center_size(value & 1023).is_some()
}
fn center_size(id: u32) -> Option<f32> {
    Some(match id {
        133 => 0.,
        138 => 0.72,
        139 => 0.875,
        141 | 142 | 152 | 254 => 0.25,
        137 | 134 | 184 => 0.5,
        140 | 143 | 156 | 135 | 145 | 224 | 146 | 180 | 181 => 0.375,
        _ => return None,
    })
}
fn wire_color(value: u32) -> [u8; 3] {
    const DEFAULT: [u8; 3] = [79, 36, 21];
    if value & 1023 == 133 && value >> 14 & 64 != 0 {
        sc_world::shapes::palette(((value >> 21) & 15) as usize).unwrap_or(DEFAULT)
    } else {
        DEFAULT
    }
}
pub fn generate(world: &Terrain, p: IVec3, value: u32, read: impl Fn(IVec3) -> u32) -> Geometry {
    let id = value & 1023;
    let mut result = Geometry::default();
    let Some(box_size) = center_size(id) else {
        return result;
    };
    let mounts: Vec<_> = if id == 133 {
        (0..6).filter(|f| value >> 14 & (1 << f) != 0).collect()
    } else {
        vec![electricity::mounted_face(value) as usize]
    };
    let rgb = wire_color(value);
    let local_light = intensity(world.light_at(p));
    for mount in mounts {
        if mount >= 6 {
            continue;
        }
        let n = NORMALS[mount].as_vec3();
        let center = p.as_vec3() + Vec3::splat(0.5) - n * 0.5;
        let rough = matches!(read(p - NORMALS[mount]) & 1023, 2 | 7 | 8 | 6 | 62 | 72);
        let mut used = 0u32;
        for (path, _, _) in
            electricity::connection_paths(CellFace::new(p.to_array(), mount as u8), |q| {
                read(IVec3::from_array(q))
            })
        {
            let face = path[4] as usize;
            if used & (1 << face) != 0
                || electricity::connector_direction(mount as u8, 0, face as u8) == Some(4)
            {
                continue;
            }
            used |= 1 << face;
            let along = NORMALS[face].as_vec3();
            let across = n.cross(along);
            let start = WIDTH.max(box_size / 2.);
            let end = 0.5;
            let ridge_end = if face == path[3] as usize {
                end + WIDTH
            } else if face != OPPOSITE[path[3] as usize] {
                end
            } else {
                end - WIDTH
            };
            let mut points = [
                center - across * WIDTH + along * start,
                center - across * WIDTH + along * end,
                center + across * WIDTH + along * end,
                center + across * WIDTH + along * start,
                center + n * WIDTH + along * (box_size / 2.),
                center + n * WIDTH + along * ridge_end,
            ];
            if rough && box_size == 0. {
                let d = jitter(0.5 * (points[0] + points[3]), n);
                for i in [0, 3, 4] {
                    points[i] += d;
                }
            }
            let texture = [
                uv(0.0625_f32.max(box_size), 0.),
                uv(end * 2., 0.),
                uv(end * 2., 1.),
                uv(0.0625_f32.max(box_size), 1.),
                uv(box_size, 0.5),
                uv(ridge_end * 2., 0.5),
            ];
            let neighbor = p + IVec3::new(path[0] as i32, path[1] as i32, path[2] as i32);
            let rgb = if id == 133 {
                rgb
            } else {
                wire_color(read(neighbor))
            };
            let average = 0.5 * (local_light + intensity(world.light_at(neighbor)));
            let shade = [
                lighting(-across) * local_light,
                lighting(-across) * average,
                lighting(across) * average,
                lighting(across) * local_light,
                lighting(n) * local_light,
                lighting(n) * average,
            ];
            let base = result.vertices.len() as u32;
            for i in 0..6 {
                result.vertices.push(Vertex {
                    position: points[i],
                    uv: texture[i],
                    color: color(rgb, shade[i]),
                    normal: n.to_array(),
                });
            }
            result
                .indices
                .extend([0, 5, 1, 5, 0, 4, 4, 2, 5, 2, 4, 3].map(|i| base + i));
        }
        if box_size != 0. {
            continue;
        }
        for (face, normal) in NORMALS.iter().enumerate() {
            if face == mount || face == OPPOSITE[mount] || used & (1 << face) != 0 {
                continue;
            }
            let along = normal.as_vec3();
            let across = n.cross(along);
            let mut points = [
                center - across * WIDTH + along * WIDTH,
                center + across * WIDTH + along * WIDTH,
                center + n * WIDTH,
            ];
            if rough {
                let d = jitter(0.5 * (points[0] + points[1]), n);
                for point in &mut points {
                    *point += d;
                }
            }
            let base = result.vertices.len() as u32;
            for (i, texture) in [uv(0.0625, 0.), uv(0.0625, 1.), uv(0., 0.5)]
                .into_iter()
                .enumerate()
            {
                result.vertices.push(Vertex {
                    position: points[i],
                    uv: texture,
                    color: color(rgb, lighting(if i == 2 { n } else { along }) * local_light),
                    normal: n.to_array(),
                });
            }
            result.indices.extend([base, base + 2, base + 1]);
        }
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn piston_keeps_its_static_shape_without_mounted_wires() {
        let value = sc_electric::piston::BLOCK_ID;
        assert!(sc_world::shapes::variant(value).is_some());
        assert!(!supported(value));
        let mesh = generate(&Terrain::new(42, true), IVec3::ZERO, value, |_| 0);
        assert!(mesh.vertices.is_empty() && mesh.indices.is_empty());
    }

    #[test]
    fn original_wire_ridges_connections_caps_colors_and_ground_jitter() {
        let source: serde_json::Value = serde_json::from_slice(
            sc_core::test_fixtures::include_json!("wire-terrain24/reference.json"),
        )
        .unwrap();
        for row in source["centers"].as_array().unwrap() {
            assert_eq!(
                center_size(row["id"].as_u64().unwrap() as u32),
                Some(row["size"].as_f64().unwrap() as f32)
            );
        }
        let mut world = Terrain::new(42, true);
        world
            .chunks
            .insert(IVec2::ZERO, sc_world::terrain::Chunk::empty());
        world.chunks.get_mut(&IVec2::ZERO).unwrap().light =
            Some(sc_world::sections::LightSections::uniform(15));
        for case in source["cases"].as_array().unwrap() {
            for x in 5..=11 {
                for z in 5..=11 {
                    for y in 62..=68 {
                        world.edit(IVec3::new(x, y, z), 0);
                    }
                }
            }
            for cell in case["cells"].as_array().unwrap() {
                world.edit(
                    IVec3::new(
                        cell[0].as_i64().unwrap() as i32,
                        cell[1].as_i64().unwrap() as i32,
                        cell[2].as_i64().unwrap() as i32,
                    ),
                    cell[3].as_u64().unwrap() as u32,
                );
            }
            let p = IVec3::new(8, 65, 8);
            let actual = generate(&world, p, world.value(p), |q| world.value(q));
            let expected = case["vertices"].as_array().unwrap();
            assert_eq!(actual.vertices.len(), expected.len(), "{case}");
            for (a, e) in actual.vertices.iter().zip(expected) {
                for i in 0..3 {
                    assert!(
                        (a.position[i] - e[i].as_f64().unwrap() as f32).abs() < 0.00002,
                        "{} mount{} position{}",
                        case["kind"],
                        case["mount"],
                        i
                    );
                }
                for i in 0..2 {
                    assert!(
                        (a.uv[i] - e[i + 3].as_f64().unwrap() as f32 / 32767.).abs() < 0.00004,
                        "UV"
                    );
                }
                let color = Color::srgba_u8(
                    e[5].as_u64().unwrap() as u8,
                    e[6].as_u64().unwrap() as u8,
                    e[7].as_u64().unwrap() as u8,
                    e[8].as_u64().unwrap() as u8,
                )
                .to_linear()
                .to_f32_array();
                assert_eq!(
                    a.color, color,
                    "{} mount{} color",
                    case["kind"], case["mount"]
                );
            }
            assert_eq!(
                actual.indices,
                case["indices"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|n| n.as_u64().unwrap() as u32)
                    .collect::<Vec<_>>()
            );
        }
    }
}
