use bevy::{asset::RenderAssetUsages, math::{IVec2, Vec2}, prelude::Image, render::render_resource::{Extent3d, TextureDimension, TextureFormat}};
use sc_world::geography::{Continent, Geography};
use sc_world::{catalog::Catalog, generation, horizon::Samples, lighting, terrain::Terrain};
use sc_worldmap::{Surface, SurfaceCache, view::{RenderInput, SeedCache, render_map}};
use std::{path::Path, time::Instant};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let atlas = image::open("target/desktop-assets/imported/Textures/Blocks.png")?.to_rgba8();
    let (width, height) = atlas.dimensions();
    let pixels = atlas.into_raw();
    let mut image = Image::new(Extent3d { width, height, depth_or_array_layers: 1 }, TextureDimension::D2, pixels.clone(), TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
    let averages = sc_render::world_texture::prepare(&mut image)?;
    let seed = 12345;
    let geo = Geography::new(seed, Continent::default());
    let mut terrain = Terrain::new(seed, false);
    terrain.configure_blocks(&Catalog::load(Path::new("assets"))?);
    for z in -1..=1 { for x in -1..=1 {
        let key = IVec2::new(x, z);
        terrain.chunks.insert(key, generation::continent(&geo, seed, key));
    }}
    let mut lighting = lighting::State::default();
    for z in -1..=1 { for x in -1..=1 { lighting.ensure([x, z]); }}
    for z in -1..=1 { for x in -1..=1 { lighting.sunlight(&terrain, [x, z], 15)?; }}
    let mut cache = SurfaceCache::default();
    for (&key, chunk) in &terrain.chunks {
        let samples = Samples::from_chunk(chunk);
        cache.chunks.insert(key, Box::new(std::array::from_fn(|i| samples.top(i).map(|sample| {
            let p = [key.x * 16 + (i % 16) as i32, (i32::from(sample.height) + 1).min(sc_core::WORLD_HEIGHT - 1), key.y * 16 + (i / 16) as i32];
            Surface { sample, light: Some(lighting.level(p)) }
        }))));
    }
    std::fs::create_dir_all("target/worldmap-capture")?;
    for zoom in [2., 1., 0.5, 0.25, 0.125, 0.0625] {
        let mut seed_cache = SeedCache::default();
        let mut data = vec![0; 512 * 320 * 4];
        let empty = Default::default();
        for pass in 0..2 {
            let start = Instant::now();
            let stats = render_map(&RenderInput { geo: &geo, flat: false, seed_available: true, sky_light: 15, tiles: &terrain.tiles, chunks: &cache.chunks, current: &empty, server: &empty, visible: &empty, pixels: &pixels, averages: &averages, center: Vec2::ZERO, zoom }, &mut data, &mut seed_cache);
            println!("zoom={zoom} pass={} ms={:.2} tiles_drawn={} seed_calls={}", pass + 1, start.elapsed().as_secs_f64() * 1000., stats.tiles_drawn, stats.seed_calls);
        }
        image::save_buffer(format!("target/worldmap-capture/preview_{zoom}.png"), &data, 512, 320, image::ColorType::Rgba8)?;
    }
    Ok(())
}
