//! Original rounded bevel Draw queues, rasterized once for UI presentation.
use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use serde::Deserialize;
use std::{collections::BTreeMap, sync::OnceLock};
#[derive(Deserialize)]
pub struct Shape {
    pub name: String,
    pub size: [u32; 2],
    pub vertices: Vec<[f32; 6]>,
    pub indices: Vec<usize>,
    #[serde(default)]
    pub line_vertices: Vec<[f32; 6]>,
    #[serde(default)]
    pub line_indices: Vec<usize>,
}
pub fn shapes() -> Result<&'static [Shape], &'static String> {
    static DATA: OnceLock<Result<Vec<Shape>, String>> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut shapes = Vec::new();
        for (name, source) in [
            ("inventory", include_str!("../../../data/inventory-skin24.json")),
            ("hotbar", include_str!("../../../data/hotbar-skin24.json")),
            ("vital stats", include_str!("../../../data/vital-stats-skin24.json")),
            (
                "inventory panel",
                include_str!("../../../data/inventory-panel24.json"),
            ),
            (
                "weapon editor",
                include_str!("../../../data/weapon-editor-skin24.json"),
            ),
            ("pause menu", include_str!("../../../data/pause-menu-skin24.json")),
        ] {
            let decoded: Vec<Shape> = serde_json::from_str(source)
                .map_err(|error| format!("Cannot load {name} skin: {error}"))?;
            shapes.extend(decoded);
        }
        Ok(shapes)
    })
    .as_deref()
}
fn edge(a: Vec2, b: Vec2, p: Vec2) -> f32 {
    (b - a).perp_dot(p - a)
}
fn top(a: Vec2, b: Vec2) -> bool {
    let d = b - a;
    d.y < 0. || (d.y == 0. && d.x > 0.)
}
pub fn raster(shape: &Shape) -> (Image, Vec2, Vec2) {
    let minimum = shape
        .vertices
        .iter()
        .chain(shape.line_vertices.iter())
        .map(|v| Vec2::new(v[0], v[1]))
        .fold(Vec2::ZERO, Vec2::min)
        .floor();
    let maximum = shape
        .vertices
        .iter()
        .chain(shape.line_vertices.iter())
        .map(|v| Vec2::new(v[0], v[1]))
        .fold(
            Vec2::new(shape.size[0] as f32, shape.size[1] as f32),
            Vec2::max,
        )
        .ceil();
    let size = (maximum - minimum).as_uvec2();
    let mut samples = vec![[0_f32; 4]; (size.x * size.y * 4) as usize];
    let offsets = [
        Vec2::new(0.25, 0.25),
        Vec2::new(0.75, 0.25),
        Vec2::new(0.25, 0.75),
        Vec2::new(0.75, 0.75),
    ];
    for ids in shape.indices.chunks_exact(3) {
        let mut v = [
            shape.vertices[ids[0]],
            shape.vertices[ids[1]],
            shape.vertices[ids[2]],
        ];
        let point = |v: [f32; 6]| Vec2::new(v[0], v[1]) - minimum;
        if edge(point(v[0]), point(v[1]), point(v[2])) < 0. {
            v.swap(1, 2);
        }
        let [a, b, c] = v.map(point);
        let area = edge(a, b, c);
        if area == 0. {
            continue;
        }
        let lo = a.min(b).min(c).floor().max(Vec2::ZERO).as_uvec2();
        let hi = a.max(b).max(c).ceil().min(size.as_vec2()).as_uvec2();
        for y in lo.y..hi.y {
            for x in lo.x..hi.x {
                for (i, offset) in offsets.into_iter().enumerate() {
                    let p = Vec2::new(x as f32, y as f32) + offset;
                    let e = [edge(b, c, p), edge(c, a, p), edge(a, b, p)];
                    let limits = [top(b, c), top(c, a), top(a, b)];
                    if e.iter()
                        .zip(limits)
                        .any(|(&e, inclusive)| e < 0. || (e == 0. && !inclusive))
                    {
                        continue;
                    }
                    let w = e.map(|n| n / area);
                    let color: [f32; 4] = std::array::from_fn(|k| {
                        (w[0] * v[0][2 + k] + w[1] * v[1][2 + k] + w[2] * v[2][2 + k]) / 255.
                    });
                    let old = &mut samples[(((y * size.x + x) * 4) as usize) + i];
                    let inverse = 1. - color[3];
                    for k in 0..4 {
                        old[k] = color[k] + old[k] * inverse;
                    }
                }
            }
        }
    }
    // UI batch flushes triangles before its line list. This offline
    // renderer uses four coverage samples for the imported one-pixel lines.
    for pair in shape.line_indices.chunks_exact(2) {
        let va = shape.line_vertices[pair[0]];
        let vb = shape.line_vertices[pair[1]];
        let a = Vec2::new(va[0], va[1]) - minimum;
        let b = Vec2::new(vb[0], vb[1]) - minimum;
        let d = b - a;
        let length = d.length_squared();
        if length == 0. {
            continue;
        }
        let lo = (a.min(b) - Vec2::ONE).floor().max(Vec2::ZERO).as_uvec2();
        let hi = (a.max(b) + Vec2::ONE).ceil().min(size.as_vec2()).as_uvec2();
        for y in lo.y..hi.y {
            for x in lo.x..hi.x {
                for (i, offset) in offsets.into_iter().enumerate() {
                    let p = Vec2::new(x as f32, y as f32) + offset;
                    let t = (p - a).dot(d) / length;
                    if !(0. ..1.).contains(&t) || (p - (a + t * d)).length_squared() > 0.25 {
                        continue;
                    }
                    let old = &mut samples[(((y * size.x + x) * 4) as usize) + i];
                    let color: [f32; 4] =
                        std::array::from_fn(|k| ((1. - t) * va[2 + k] + t * vb[2 + k]) / 255.);
                    for k in 0..4 {
                        old[k] = color[k] + old[k] * (1. - color[3]);
                    }
                }
            }
        }
    }
    let mut rgba = Vec::with_capacity((size.x * size.y * 4) as usize);
    for s in samples.chunks_exact(4) {
        let color: [f32; 4] = std::array::from_fn(|k| (s[0][k] + s[1][k] + s[2][k] + s[3][k]) / 4.);
        let a = color[3];
        for &c in &color[..3] {
            rgba.push(if a > 0. {
                (255. * c / a).clamp(0., 255.).round() as u8
            } else {
                0
            });
        }
        rgba.push((255. * a).clamp(0., 255.).round() as u8);
    }
    let mut image = Image::new(
        Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::linear();
    (image, minimum, size.as_vec2())
}
#[derive(Component)]
#[require(ImageNode, Node)]
pub struct Skin(pub &'static str);
/// Optional logical dimensions for a reusable imported background.
#[derive(Component)]
pub struct SkinSize(pub Vec2);
struct SkinImage {
    handle: Handle<Image>,
    origin: Vec2,
    size: Vec2,
    source_size: Vec2,
}
#[derive(Resource, Default)]
pub struct Images(BTreeMap<String, SkinImage>);

impl Images {
    fn get_or_raster(&mut self, name: &str, assets: &mut Assets<Image>) -> Option<&SkinImage> {
        if !self.0.contains_key(name) {
            let shapes = match shapes() {
                Ok(shapes) => shapes,
                Err(error) => {
                    warn!("{error}");
                    return None;
                }
            };
            let shape = shapes.iter().find(|shape| shape.name == name)?;
            let (image, origin, size) = raster(shape);
            self.0.insert(
                shape.name.clone(),
                SkinImage {
                    handle: assets.add(image),
                    origin,
                    size,
                    source_size: Vec2::new(shape.size[0] as f32, shape.size[1] as f32),
                },
            );
        }
        self.0.get(name)
    }
}
type SkinNodes<'w, 's> = Query<
    'w,
    's,
    (
        &'static Skin,
        &'static mut ImageNode,
        &'static mut Node,
        Option<&'static SkinSize>,
    ),
    Or<(Changed<Skin>, Changed<SkinSize>)>,
>;
pub fn update(
    mut images: ResMut<Images>,
    mut assets: ResMut<Assets<Image>>,
    mut nodes: SkinNodes,
) {
    for (skin, mut image, mut node, desired) in &mut nodes {
        let Some(source) = images.get_or_raster(skin.0, &mut assets) else {
            continue;
        };
        image.image = source.handle.clone();
        let (origin, size) = match desired {
            Some(size) if matches!(image.image_mode, NodeImageMode::Sliced(_)) => {
                (source.origin, size.0 + source.size - source.source_size)
            }
            Some(size) => {
                image.image_mode = NodeImageMode::Stretch;
                let scale = size.0 / source.source_size;
                (source.origin * scale, source.size * scale)
            }
            None => (source.origin, source.size),
        };
        node.position_type = PositionType::Absolute;
        node.left = Val::Px(origin.x);
        node.top = Val::Px(origin.y);
        node.width = Val::Px(size.x);
        node.height = Val::Px(size.y);
    }
}
