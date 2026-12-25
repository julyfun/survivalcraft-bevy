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
    pub(crate) averages: std::sync::Arc<[Vec3]>,
}
impl WorldAtlas {
    pub fn averages(&self) -> &[Vec3] {
        &self.averages
    }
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
        averages: default(),
    });
}

pub fn prepare(image: &mut Image) -> Result<[Vec3; 256], &'static str> {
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
    let bytes = image
        .data
        .as_mut()
        .ok_or("World atlas has no CPU source pixels")?;
    let width = size.width as usize;
    let pixels = bytes
        .get(..width * width * 4)
        .ok_or("World atlas pixel length mismatch")?;
    let mut sums = [[0u64; 4]; 256];
    let tile = width / 16;
    for (row, strip) in pixels.chunks_exact(tile * 4).enumerate() {
        let sum = &mut sums[row / width * 16 + row % 16];
        for rgba in strip.chunks_exact(4) {
            let alpha = u64::from(rgba[3]);
            for c in 0..3 {
                sum[c] += u64::from(rgba[c]) * alpha;
            }
            sum[3] += alpha;
        }
    }
    if image.texture_descriptor.mip_level_count == 1 {
        if bytes.len() != pixels.len() {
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
    Ok(sums.map(|[r, g, b, a]| {
        let rgb = Vec3::new(r as f32, g as f32, b as f32) / (255. * a.max(1) as f32);
        if image.texture_descriptor.format.is_srgb() {
            rgb
        } else {
            Color::linear_rgb(rgb.x, rgb.y, rgb.z).to_srgba().to_vec3()
        }
    }))
}

fn touch_matching<M: Asset>(
    materials: Option<&mut Assets<M>>,
    predicate: impl Fn(&M) -> bool,
) {
    let Some(materials) = materials else {
        return;
    };
    let dirty: Vec<_> = materials
        .iter()
        .filter(|(_, mat)| predicate(mat))
        .map(|(id, _)| id)
        .collect();
    for id in dirty {
        let _ = materials.get_mut(id);
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct DependentMaterials<'w> {
    terrain: Option<ResMut<'w, Assets<crate::render::TerrainMaterial>>>,
    horizon: Option<ResMut<'w, Assets<crate::render::horizon::HorizonMaterial>>>,
    standard: Option<ResMut<'w, Assets<StandardMaterial>>>,
    fog: Option<ResMut<'w, Assets<crate::air_fog_view::FogMaterial>>>,
    splash: Option<ResMut<'w, Assets<crate::weather_splash_view::SplashMaterial>>>,
}

pub fn loaded(
    mut events: MessageReader<AssetEvent<Image>>,
    mut atlas: ResMut<WorldAtlas>,
    mut images: ResMut<Assets<Image>>,
    mut materials: DependentMaterials,
) {
    let mut refresh = atlas.source_pixels.is_empty() || atlas.is_changed();
    let mut modified = std::collections::BTreeSet::new();
    for event in events.read() {
        let id = match event {
            AssetEvent::Modified { id } => {
                modified.insert(*id);
                *id
            }
            AssetEvent::Added { id } | AssetEvent::LoadedWithDependencies { id } => *id,
            _ => continue,
        };
        if id == atlas.source.id() {
            refresh = true;
        }
    }
    let replaced_atlas = if refresh && let Some(image) = images.get(&atlas.source) {
        let had_previous = !atlas.source_pixels.is_empty();
        let mut filtered = image.clone();
        match prepare(&mut filtered) {
            Ok(averages) => {
                if let Some(data) = &image.data {
                    atlas.source_pixels.clone_from(data);
                }
                if let Err(error) = images.insert(atlas.image.id(), filtered) {
                    warn!("Cannot replace filtered terrain atlas: {error}");
                    false
                } else {
                    atlas.averages = averages.into();
                    had_previous
                }
            }
            Err(error) => {
                warn!("{error}");
                false
            }
        }
    } else {
        false
    };
    if replaced_atlas {
        modified.insert(atlas.image.id());
    }
    if modified.is_empty() {
        return;
    }
    let has_image = |tex: &Option<Handle<Image>>| {
        tex.as_ref().is_some_and(|h| modified.contains(&h.id()))
    };
    touch_matching(materials.terrain.as_deref_mut(), |m| {
        modified.contains(&m.image.id())
    });
    touch_matching(materials.horizon.as_deref_mut(), |m| {
        modified.contains(&m.atlas.id())
    });
    touch_matching(materials.standard.as_deref_mut(), |m| {
        has_image(&m.base_color_texture)
    });
    touch_matching(materials.fog.as_deref_mut(), |m| {
        has_image(&m.base.base_color_texture)
    });
    touch_matching(materials.splash.as_deref_mut(), |m| {
        has_image(&m.base.base_color_texture)
    });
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
    let averages = prepare(&mut image).unwrap();
    assert_eq!(averages[0], Vec3::X);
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

#[test]
fn only_source_events_replace_the_palette() {
    let mut images = Assets::<Image>::default();
    let source = images.add(Image::new_fill(
        bevy::render::render_resource::Extent3d {
            width: 32,
            height: 32,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        &[120, 30, 10, 255],
        TextureFormat::Rgba8UnormSrgb,
        default(),
    ));
    let image = images.reserve_handle();
    let mut app = App::new();
    app.add_message::<AssetEvent<Image>>()
        .insert_resource(images)
        .insert_resource(WorldAtlas {
            image: image.clone(),
            source: source.clone(),
            source_pixels: vec![],
            averages: default(),
        })
        .add_systems(Update, loaded);
    app.update();
    let first = app.world().resource::<WorldAtlas>().averages.clone();
    assert_eq!(first.len(), 256);
    for handle in [&image, &source] {
        app.world_mut()
            .write_message(AssetEvent::Modified { id: handle.id() });
        app.update();
        let current = &app.world().resource::<WorldAtlas>().averages;
        assert_eq!(std::sync::Arc::ptr_eq(&first, current), handle == &image);
    }
}
