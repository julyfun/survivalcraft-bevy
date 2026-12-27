use super::{Color, ColorToComponents, MeshBuilder, NORMALS, Vec3};
use sc_electric::electricity::mounted_face;

const COLORS: [[u8; 3]; 8] = [
    [255, 255, 255],
    [0, 255, 255],
    [255, 0, 0],
    [0, 0, 255],
    [255, 240, 0],
    [0, 255, 0],
    [255, 120, 0],
    [255, 0, 255],
];

// Segments A..F run clockwise from the top, G is the middle bar.
const HEX: [u8; 16] = [
    0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f, 0x77, 0x7c, 0x39, 0x5e, 0x79, 0x71,
];
const SEGMENTS: [[f32; 4]; 7] = [
    [5., 1., 6., 2.],
    [11., 3., 2., 4.],
    [11., 9., 2., 4.],
    [5., 13., 6., 2.],
    [3., 9., 2., 4.],
    [3., 3., 2., 4.],
    [5., 7., 6., 2.],
];

pub(super) fn emit(out: &mut MeshBuilder, origin: Vec3, value: u32) {
    let level = (value >> 20) & 15;
    let id = value & 1023;
    let color = match id {
        253 | 254 if level >= 8 => level & 7,
        152 if level < 8 => return,
        152 | 182 | 185 => (value >> 17) & 7,
        _ => return,
    };
    let [r, g, b] = COLORS[color as usize];
    let tint = Color::srgb_u8(r, g, b).to_linear().to_f32_array();
    let n = NORMALS[mounted_face(value) as usize].as_vec3();
    let up = if n.y == 0. { Vec3::Y } else { Vec3::X };
    let right = up.cross(n);
    // Model fronts sit 1/16 from the support. Lift the pixels just clear of the
    // front, keeping their coordinates aligned to the 16x16 unlit texture.
    let center = origin + Vec3::splat(0.5) - n * (7. / 16. - 1. / 512.);
    let mut rect = |[x, y, w, h]: [f32; 4]| {
        let base = out.pos.len() as u32;
        for (u, v) in [(x, y), (x, y + h), (x + w, y + h), (x + w, y)] {
            let pos = center + (right * (u - 8.) + up * (8. - v)) / 16.;
            out.pos.push(pos.to_array());
            if !out.compact {
                out.normals.push(n.to_array());
            }
            out.uv.push([0.114258, 0.44043]); // White texel in atlas tile 113.
            out.push_color(tint, 1.);
        }
        out.indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
    };
    match id {
        152 | 254 => rect([7.5, 7.5, 1., 1.]),
        253 => rect([1., 1., 14., 14.]),
        182 => {
            for (bit, (x, y)) in [(1., 1.), (9., 1.), (1., 9.), (9., 9.)]
                .into_iter()
                .enumerate()
            {
                if level & (1 << bit) != 0 {
                    rect([x, y, 6., 6.]);
                }
            }
        }
        185 => {
            for (bit, segment) in SEGMENTS.into_iter().enumerate() {
                if HEX[level as usize] & (1 << bit) != 0 {
                    rect(segment);
                }
            }
        }
        _ => unreachable!(),
    }
}

#[cfg(test)]
#[test]
fn led_pixels_face_outward_and_stay_bright_in_dark_terrain() {
    use super::{BlockMesher, IVec3, MeshLayout, SurfaceRoutes, Terrain};
    let world = Terrain::new(42, true);
    let routes = SurfaceRoutes::default();
    let digits = [6, 2, 5, 5, 4, 5, 6, 3, 7, 6, 6, 5, 4, 5, 5, 4];
    for id in [152, 182, 185, 253, 254] {
        for (face, n) in NORMALS
            .iter()
            .enumerate()
            .take(if id == 185 { 4 } else { 6 })
        {
            let n = n.as_vec3();
            for level in 0u32..16 {
                let value = id | (face as u32) << 14 | 2 << 17 | level << 20;
                let mut mesh = BlockMesher::new(&world, MeshLayout::Terrain(&routes));
                mesh.emit(IVec3::ZERO, Vec3::ZERO, value, |_| 0, |_| 0, |_, _| 0);
                let out = mesh.cutout;
                let shape = sc_world::shapes::variant(value).unwrap();
                let count = match id {
                    182 => level.count_ones() as usize,
                    185 => digits[level as usize],
                    _ => usize::from(level >= 8),
                };
                let start = shape.vertices.len();
                assert_eq!(
                    out.pos.len(),
                    start + 4 * count,
                    "{id} face {face} level {level}"
                );
                let [r, g, b] = if id >= 253 {
                    COLORS[(level & 7) as usize]
                } else {
                    [255, 0, 0]
                };
                assert!(
                    out.packed_colors[start..]
                        .iter()
                        .all(|c| *c == [r, g, b, 255])
                );
                let front = out.pos[..start]
                    .iter()
                    .map(|p| Vec3::from(*p).dot(n))
                    .fold(f32::NEG_INFINITY, f32::max);
                for tri in out.indices[shape.indices.len()..].chunks_exact(3) {
                    let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(out.pos[tri[i] as usize]));
                    assert!((b - a).cross(c - a).dot(n) > 0.);
                    assert!([a, b, c].iter().all(|v| v.dot(n) > front));
                }
            }
        }
    }
}
