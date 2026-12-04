//! Source XML layout and original ArrowLineWidget triangles, rasterized into transparent UI images.
use crate::builtin::Json;
use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use serde::Deserialize;
#[derive(Deserialize)]
pub struct Layout {
    pub size: u8,
    pub panel: [f32; 2],
    pub slot: [f32; 2],
    pub grid: [f32; 2],
    pub inventory: [f32; 2],
    pub result: [f32; 2],
    pub remains: [f32; 2],
    pub title: String,
    pub title_position: [f32; 2],
    arrow_vertices: Vec<[f32; 2]>,
    arrow_color: [u8; 4],
}
#[derive(Deserialize)]
struct Data {
    views: Vec<Layout>,
}
static DATA: Json<Data> = Json::new(
    "crafting UI metadata",
    include_bytes!("data/crafting-ui24.json"),
)
.checked(|data: &Data| {
    if [2, 3, 4]
        .into_iter()
        .any(|size| !data.views.iter().any(|layout| layout.size == size))
        || data.views.iter().any(|layout| {
            layout
                .panel
                .iter()
                .any(|dimension| !(1. ..=4096.).contains(dimension))
        })
    {
        return Err("Missing or invalid crafting panel layout");
    }
    Ok(())
});

pub(crate) fn validate_metadata() -> Result<(), &'static str> {
    DATA.validate()
}

pub fn layouts() -> &'static [Layout] {
    DATA.get().map_or(&[], |data| data.views.as_slice())
}
pub fn layout(size: u8) -> Option<&'static Layout> {
    let layouts = layouts();
    layouts
        .iter()
        .find(|layout| layout.size == size)
        .or_else(|| layouts.first())
}
pub fn arrow(layout: &Layout) -> Image {
    let [width, height] = layout.panel.map(|v| v as u32);
    let mut rgba = vec![0; (width * height * 4) as usize];
    let triangles: Vec<_> = layout
        .arrow_vertices
        .chunks_exact(3)
        .map(|v| {
            [
                Vec2::from_array(v[0]),
                Vec2::from_array(v[1]),
                Vec2::from_array(v[2]),
            ]
        })
        .filter(|&[a, b, c]| (b - a).perp_dot(c - a) != 0.)
        .collect();
    let min = triangles
        .iter()
        .flatten()
        .copied()
        .fold(Vec2::splat(f32::MAX), Vec2::min)
        .floor()
        .max(Vec2::ZERO)
        .as_uvec2();
    let max = triangles
        .iter()
        .flatten()
        .copied()
        .fold(Vec2::splat(f32::MIN), Vec2::max)
        .ceil()
        .min(Vec2::new(width as f32, height as f32))
        .as_uvec2();
    for y in min.y..max.y {
        for x in min.x..max.x {
            let samples = [
                Vec2::new(0.25, 0.25),
                Vec2::new(0.75, 0.25),
                Vec2::new(0.25, 0.75),
                Vec2::new(0.75, 0.75),
            ];
            let coverage = samples
                .into_iter()
                .filter(|offset| {
                    let p = Vec2::new(x as f32, y as f32) + *offset;
                    triangles.iter().any(|&[a, b, c]| {
                        let d = [
                            (b - a).perp_dot(p - a),
                            (c - b).perp_dot(p - b),
                            (a - c).perp_dot(p - c),
                        ];
                        d.iter().all(|&v| v >= 0.) || d.iter().all(|&v| v <= 0.)
                    })
                })
                .count() as u32;
            let i = ((x + y * width) * 4) as usize;
            rgba[i..i + 4].copy_from_slice(&layout.arrow_color);
            rgba[i + 3] = (u32::from(layout.arrow_color[3]) * coverage / 4) as u8;
        }
    }
    Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}
