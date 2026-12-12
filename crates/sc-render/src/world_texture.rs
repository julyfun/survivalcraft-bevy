//! World atlas sampling is independent of UI/icon sampling. Original terrain
//! optionally uses PointMipLinear, clamp addressing and maximum LOD 4. This
//! client enables that option to reduce distant texture shimmer.
use bevy::{
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::TextureFormat,
};

/// A separate image asset: UI and item previews retain the original nearest
/// sampler and full-resolution atlas, even when terrain enables mipmaps.
#[derive(Resource)]
pub struct WorldAtlas {
    pub image: Handle<Image>,
    pub source: Handle<Image>,
    pub source_pixels: Vec<u8>,
}
pub fn setup(mut commands: Commands, assets: Res<AssetServer>, images: Res<Assets<Image>>) {
    let source = assets.load("imported/Textures/Blocks.png");
    // Let material preparation wait for the filtered texture. Publishing a
    // placeholder here would let bind groups keep its old texture view.
    let image = images.reserve_handle();
    commands.insert_resource(WorldAtlas {
        image,
        source,
        source_pixels: Vec::new(),
    });
}

pub fn prepare(image: &mut Image) -> Result<(), &'static str> {
    let size = image.texture_descriptor.size;
    if size.width != size.height
        || !size.width.is_power_of_two()
        || size.width < 32
        || size.depth_or_array_layers != 1
        || !matches!(
            image.texture_descriptor.format,
            TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb
        )
    {
        return Err("World atlas must be a square power-of-two RGBA image with 16 tiles per side");
    }
    // Stop before a mip pixel could combine neighboring atlas tiles. Higher
    // resolution replacement atlases retain the original maximum LOD policy.
    let levels = 5.min((size.width / 16).ilog2() + 1);
    if image.texture_descriptor.mip_level_count == 1 {
        let bytes = image
            .data
            .as_mut()
            .ok_or("World atlas has no CPU source pixels")?;
        if bytes.len() != size.width as usize * size.height as usize * 4 {
            return Err("World atlas pixel length mismatch");
        }
        let mut side = size.width as usize;
        let mut offset = 0;
        for _ in 1..levels {
            let next = side / 2;
            let mut mip = Vec::with_capacity(next * next * 4);
            for y in 0..next {
                for x in 0..next {
                    let index = offset + ((2 * y) * side + 2 * x) * 4;
                    let corners = [index, index + 4, index + side * 4, index + side * 4 + 4];
                    let alpha = corners.map(|corner| u32::from(bytes[corner + 3]));
                    let coverage = alpha.iter().sum::<u32>();
                    for channel in 0..3 {
                        let weighted = corners
                            .iter()
                            .zip(alpha)
                            .map(|(&corner, alpha)| u32::from(bytes[corner + channel]) * alpha)
                            .sum::<u32>();
                        mip.push(((weighted + coverage / 2) / coverage.max(1)) as u8);
                    }
                    // Transparent texels contribute coverage without coloring
                    // the fine branches and stems that survive alpha testing.
                    mip.push(((coverage + 2) / 4) as u8);
                }
            }
            offset = bytes.len();
            bytes.extend(mip);
            side = next;
        }
        image.texture_descriptor.mip_level_count = levels;
    }
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Nearest,
        min_filter: ImageFilterMode::Nearest,
        mipmap_filter: ImageFilterMode::Linear,
        lod_max_clamp: (levels - 1) as f32,
        ..default()
    });
    Ok(())
}

pub fn loaded(
    mut events: MessageReader<AssetEvent<Image>>,
    mut atlas: ResMut<WorldAtlas>,
    mut images: ResMut<Assets<Image>>,
) {
    let mut refresh = atlas.source_pixels.is_empty() && images.get(&atlas.source).is_some();
    for event in events.read() {
        let id = match event {
            AssetEvent::Added { id }
            | AssetEvent::Modified { id }
            | AssetEvent::LoadedWithDependencies { id } => *id,
            _ => continue,
        };
        if id == atlas.source.id() {
            refresh = true;
        }
    }
    if !refresh {
        return;
    }
    let Some(image) = images.get(&atlas.source) else {
        return;
    };
    let mut filtered = image.clone();
    match prepare(&mut filtered) {
        Ok(()) => {
            if let Some(data) = &image.data {
                atlas.source_pixels.clone_from(data);
            }
            if let Err(error) = images.insert(atlas.image.id(), filtered) {
                warn!("Cannot replace filtered terrain atlas: {error}");
            }
        }
        Err(error) => warn!("{error}"),
    }
}

#[cfg(test)]
#[test]
fn mip_levels_never_combine_tiles_and_keep_pixel_magnification() {
    use bevy::{
        asset::RenderAssetUsages,
        render::render_resource::{Extent3d, TextureDimension},
    };
    let mut bytes = Vec::new();
    for y in 0..512 {
        for x in 0..512 {
            bytes.extend_from_slice(if x == 0 && y < 2 {
                &[255, 255, 255, 0]
            } else if (x / 16 + y / 16) % 2 == 0 {
                &[255, 0, 0, 255]
            } else {
                &[0, 255, 0, 0]
            });
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: 512,
            height: 512,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        bytes,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    prepare(&mut image).unwrap();
    assert_eq!(image.texture_descriptor.mip_level_count, 5);
    let bytes = image.data.as_ref().unwrap();
    assert_eq!(
        bytes.len(),
        4 * (512 * 512 + 256 * 256 + 128 * 128 + 64 * 64 + 32 * 32)
    );
    assert_eq!(&bytes[512 * 512 * 4..512 * 512 * 4 + 4], &[255, 0, 0, 128]);
    let last = &bytes[bytes.len() - 32 * 32 * 4..];
    for y in 0..32 {
        for x in 0..32 {
            assert_eq!(
                &last[(x + y * 32) * 4..(x + y * 32 + 1) * 4],
                if x == 0 && y == 0 {
                    &[255, 0, 0, 253]
                } else if (x + y) % 2 == 0 {
                    &[255, 0, 0, 255]
                } else {
                    &[0, 0, 0, 0]
                }
            );
        }
    }
    let ImageSampler::Descriptor(sampler) = &image.sampler else {
        panic!("explicit sampler")
    };
    assert_eq!(sampler.mag_filter, ImageFilterMode::Nearest);
    assert_eq!(sampler.min_filter, ImageFilterMode::Nearest);
    assert_eq!(sampler.mipmap_filter, ImageFilterMode::Linear);
    assert_eq!(sampler.lod_max_clamp, 4.);
    let original = bytes.clone();
    prepare(&mut image).unwrap();
    assert_eq!(image.data.as_ref().unwrap(), &original);
}
