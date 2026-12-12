//! Original two-layer atlas animation. Only eighteen fluid tiles and their
//! independent mips change; UI/icon source images and terrain meshes stay intact.
use bevy::{
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderSystems,
        render_asset::RenderAssets,
        render_resource::{
            Extent3d, Origin3d, TexelCopyBufferLayout, TexelCopyTextureInfo, TextureAspect,
        },
        renderer::RenderQueue,
        texture::GpuImage,
    },
};
use std::sync::Arc;

const CENTERS: [[i32; 2]; 2] = [[13, 11], [13, 8]];
#[derive(Clone, Copy, Debug, Default)]
struct Layer {
    order: bool,
    offsets: [[f32; 2]; 2],
}
#[derive(Clone, Copy, Debug)]
pub struct Quad {
    pub slot: [i32; 2],
    pub min: [f32; 2],
    pub max: [f32; 2],
    pub alpha: u8,
}
#[derive(Resource)]
pub struct Animation {
    layers: [Layer; 2],
    random: sc_core::noise::Random,
    previous: f64,
    authority: Option<f64>,
    received: f64,
    drawn: Option<f64>,
    pub updates: u64,
    upload: Option<Arc<AtlasPatch>>,
}
impl Default for Animation {
    fn default() -> Self {
        Self::new(42)
    }
}
impl Animation {
    fn new(seed: u32) -> Self {
        Self {
            layers: [Layer::default(); 2],
            random: sc_core::noise::Random::new(seed),
            previous: 0.,
            authority: None,
            received: 0.,
            drawn: None,
            updates: 0,
            upload: None,
        }
    }
    pub fn quads(&mut self, time: f64, dt: f32) -> Vec<Quad> {
        let mut out = Vec::with_capacity(36);
        for (index, slot) in CENTERS.into_iter().enumerate() {
            let rate = if index == 0 { 1. } else { 0.5 };
            let t = rate * time;
            let old = rate * (time - f64::from(dt));
            let remainder = |v: f64, period: f64| v - (v / period).floor() * period;
            let state = &mut self.layers[index];
            if remainder(t, 2.) >= 1. && remainder(old, 2.) < 1. {
                state.order = true;
                state.offsets[1] = [self.random.unit(), self.random.unit()];
            } else if remainder(t + 1., 2.) >= 1. && remainder(old + 1., 2.) < 1. {
                state.order = false;
                state.offsets[0] = [self.random.unit(), self.random.unit()];
            }
            let weights = [
                (255. * (remainder(t, 2.) as f32).min(1.)) as u8,
                (255. * (remainder(t + 1., 2.) as f32).min(1.)) as u8,
            ];
            let flow = if index == 0 { 1.75f32 } else { 0.4f32 };
            let diagonal = flow / (2f64.sqrt() as f32);
            let a = (remainder(f64::from(flow) * time, 1.) as f32 * 16.).floor() / 16.;
            let b = 1. - a;
            let c = (remainder(f64::from(diagonal) * time, 1.) as f32 * 16.).floor() / 16.;
            let d = 1. - c;
            for (dx, dy, u, v) in [
                (0, 0, 0., 0.),
                (-1, 0, a, 0.),
                (1, 0, b, 0.),
                (0, -1, 0., a),
                (0, 1, 0., b),
                (-1, 1, c, d),
                (1, 1, d, d),
                (-1, -1, c, c),
                (1, -1, d, c),
            ] {
                for which in if state.order { [0, 1] } else { [1, 0] } {
                    let offset = state.offsets[which];
                    let min = [
                        (u + slot[0] as f32 - offset[0]) / 16.,
                        (v + slot[1] as f32 - offset[1]) / 16.,
                    ];
                    let max = [
                        (u + 1. + slot[0] as f32 - offset[0]) / 16.,
                        (v + 1. + slot[1] as f32 - offset[1]) / 16.,
                    ];
                    out.push(Quad {
                        slot: [slot[0] + dx, slot[1] + dy],
                        min,
                        max,
                        alpha: weights[which],
                    });
                }
            }
        }
        out
    }
}

struct Region {
    level: u32,
    origin: Origin3d,
    size: Extent3d,
    offset: usize,
    len: usize,
}

struct AtlasPatch {
    image: AssetId<Image>,
    side: u32,
    regions: Vec<Region>,
    data: Vec<u8>,
}

impl AtlasPatch {
    fn new(image: AssetId<Image>, bytes: &[u8], side: usize, levels: u32) -> Self {
        let mut regions = Vec::with_capacity(2 * levels as usize);
        let mut total_bytes = 0usize;
        for level in 0..levels {
            let span = 3 * ((side >> level) / 16);
            total_bytes += 2 * span * span * 4;
        }
        let mut data = Vec::with_capacity(total_bytes);
        let mut offset = 0;
        for level in 0..levels {
            let width = side >> level;
            let tile = width / 16;
            let span = 3 * tile;
            for [x, y] in CENTERS {
                let x = (x as usize - 1) * tile;
                let y = (y as usize - 1) * tile;
                let start_out = data.len();
                for row in y..y + span {
                    let start = offset + (row * width + x) * 4;
                    data.extend_from_slice(&bytes[start..start + span * 4]);
                }
                regions.push(Region {
                    level,
                    origin: Origin3d {
                        x: x as u32,
                        y: y as u32,
                        z: 0,
                    },
                    size: Extent3d {
                        width: span as u32,
                        height: span as u32,
                        depth_or_array_layers: 1,
                    },
                    offset: start_out,
                    len: data.len() - start_out,
                });
            }
            offset += width * width * 4;
        }
        Self {
            image,
            side: side as u32,
            regions,
            data,
        }
    }
}

#[derive(Resource, Default)]
struct PendingPatch(Option<Arc<AtlasPatch>>);

pub fn install(app: &mut App) {
    app.init_resource::<Animation>();
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render
            .init_resource::<PendingPatch>()
            .add_systems(ExtractSchedule, extract_patch)
            .add_systems(Render, upload_patch.in_set(RenderSystems::PrepareResources));
    }
}

fn extract_patch(animation: Extract<Res<Animation>>, mut pending: ResMut<PendingPatch>) {
    pending.0.clone_from(&animation.upload);
}

fn upload_patch(
    pending: Res<PendingPatch>,
    images: Res<RenderAssets<GpuImage>>,
    queue: Res<RenderQueue>,
    mut uploaded: Local<Option<Arc<AtlasPatch>>>,
) {
    let Some(patch) = &pending.0 else {
        *uploaded = None;
        return;
    };
    if uploaded
        .as_ref()
        .is_some_and(|last| Arc::ptr_eq(last, patch))
    {
        return;
    }
    let Some(image) = images
        .get(patch.image)
        .filter(|image| image.texture_descriptor.size.width == patch.side)
    else {
        return;
    };
    for region in &patch.regions {
        queue.write_texture(
            TexelCopyTextureInfo {
                texture: &image.texture,
                mip_level: region.level,
                origin: region.origin,
                aspect: TextureAspect::All,
            },
            &patch.data[region.offset..region.offset + region.len],
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(region.size.width * 4),
                rows_per_image: None,
            },
            region.size,
        );
    }
    *uploaded = Some(patch.clone());
}

pub fn paint(source: &[u8], bytes: &mut [u8], side: usize, quads: &[Quad], levels: u32) {
    let tile = side / 16;
    let sample = |min: f32, max: f32, i: usize| {
        let uv = min + (max - min) * (i as f32 + 0.5) / tile as f32;
        (uv * side as f32).floor().clamp(0., (side - 1) as f32) as usize
    };
    let mut columns = Vec::with_capacity(tile);
    // Restore just these regions before applying original premultiplied blends.
    for pair in quads.chunks_exact(2) {
        let q = pair[0];
        let x = q.slot[0] as usize * tile;
        let y = q.slot[1] as usize * tile;
        for row in y..y + tile {
            let i = (row * side + x) * 4;
            bytes[i..i + tile * 4].copy_from_slice(&source[i..i + tile * 4]);
        }
        for q in pair {
            if q.alpha == 0 {
                continue;
            }
            let weight = f32::from(q.alpha) / 255.;
            columns.clear();
            columns.extend((0..tile).map(|i| sample(q.min[0], q.max[0], i)));
            for j in 0..tile {
                let from_row = sample(q.min[1], q.max[1], j) * side * 4;
                let to_row = ((y + j) * side + x) * 4;
                let src_row = source[from_row..from_row + side * 4].as_chunks::<4>().0;
                let dst_row = bytes[to_row..to_row + tile * 4].as_chunks_mut::<4>().0;
                for (&sx, dst) in columns.iter().zip(dst_row) {
                    let src = src_row[sx];
                    let inverse = 1. - f32::from(src[3]) / 255. * weight;
                    for channel in 0..4 {
                        dst[channel] = (f32::from(src[channel]) * weight
                            + f32::from(dst[channel]) * inverse)
                            .round()
                            .clamp(0., 255.) as u8;
                    }
                }
            }
        }
    }
    let mut previous = 0;
    let mut width = side;
    let mut next = side * side * 4;
    for _ in 1..levels {
        let small = width / 2;
        let tile = small / 16;
        let (prev_slice, rest) = bytes.split_at_mut(next);
        let prev_mip = &prev_slice[previous..];
        let next_mip = &mut rest[..small * small * 4];
        for pair in quads.chunks_exact(2) {
            let x = pair[0].slot[0] as usize * tile;
            let y = pair[0].slot[1] as usize * tile;
            for j in y..y + tile {
                let row0 = &prev_mip[(2 * j * width + 2 * x) * 4..][..tile * 8];
                let row1 = &prev_mip[((2 * j + 1) * width + 2 * x) * 4..][..tile * 8];
                let out = &mut next_mip[(j * small + x) * 4..][..tile * 4];
                for ((a, b), dst) in row0
                    .chunks_exact(8)
                    .zip(row1.chunks_exact(8))
                    .zip(out.chunks_exact_mut(4))
                {
                    for c in 0..4 {
                        let sum = u32::from(a[c])
                            + u32::from(a[c + 4])
                            + u32::from(b[c])
                            + u32::from(b[c + 4]);
                        dst[c] = ((sum + 2) / 4) as u8;
                    }
                }
            }
        }
        previous = next;
        next += small * small * 4;
        width = small;
    }
}
pub fn update(
    mut animation: ResMut<Animation>,
    game: Res<sc_client::Session>,
    time: Res<Time<Real>>,
    atlas: Res<crate::world_texture::WorldAtlas>,
    mut images: ResMut<Assets<Image>>,
) {
    if !game.started {
        *animation = Animation::default();
        return;
    }
    let now = time.elapsed_secs_f64();
    if animation.authority != Some(game.game_time) {
        if animation.authority.is_some_and(|t| game.game_time < t) {
            *animation = Animation::default();
        }
        animation.authority = Some(game.game_time);
        animation.received = now;
    }
    let t = game.game_time + (now - animation.received).min(f64::from(sc_world::protocol::DT));
    if animation.drawn.is_some_and(|old| t - old < 1. / 60.) {
        return;
    }
    // Keep the CPU pixels for parity captures without making Bevy extract
    // and upload the entire atlas as a modified Image every frame.
    let Some(image) = images.get_mut_untracked(&atlas.image) else {
        return;
    };
    let side = image.width() as usize;
    if side < 32 || atlas.source_pixels.len() != side * side * 4 {
        return;
    }
    let levels = image.texture_descriptor.mip_level_count;
    let Some(bytes) = image.data.as_mut() else {
        return;
    };
    let dt = (t - animation.previous).max(0.) as f32;
    let quads = animation.quads(t, dt);
    animation.previous = t;
    paint(&atlas.source_pixels, bytes, side, &quads, levels);
    animation.upload = Some(Arc::new(AtlasPatch::new(
        atlas.image.id(),
        bytes,
        side,
        levels,
    )));
    animation.drawn = Some(t);
    animation.updates += 1;
}

#[cfg(test)]
#[test]
fn partial_upload_reconstructs_the_animated_atlas_at_every_mip() {
    let side = 512;
    let levels = 5;
    let mut image = Image::new_fill(
        Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        &[0, 0, 0, 255],
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::default(),
    );
    let source = image.data.as_mut().unwrap();
    for (i, pixel) in source.chunks_exact_mut(4).enumerate() {
        pixel[0] = (i % 151) as u8;
        pixel[1] = (i % 193) as u8;
        pixel[2] = (i % 241) as u8;
    }
    let source = source.clone();
    crate::world_texture::prepare(&mut image).unwrap();
    let base = image.data.take().unwrap();
    let mut animated = base.clone();
    let quads = Animation::default().quads(1.35, 1.35);
    paint(&source, &mut animated, side as usize, &quads, levels);
    let patch = AtlasPatch::new(AssetId::default(), &animated, side as usize, levels);

    let mut rebuilt = base;
    for region in patch.regions {
        let offset: usize = (0..region.level)
            .map(|level| ((side >> level) as usize).pow(2) * 4)
            .sum();
        let width = (side >> region.level) as usize;
        let row_bytes = region.size.width as usize * 4;
        for (row, pixels) in patch.data[region.offset..region.offset + region.len]
            .chunks_exact(row_bytes)
            .enumerate()
        {
            let start =
                offset + ((region.origin.y as usize + row) * width + region.origin.x as usize) * 4;
            rebuilt[start..start + row_bytes].copy_from_slice(pixels);
        }
    }
    assert_eq!(rebuilt, animated);
}
