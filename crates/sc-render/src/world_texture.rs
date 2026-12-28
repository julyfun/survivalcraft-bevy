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
    pub has_leaf_sprigs: bool,
    pub pending_reload: bool,
    pub reload_queued: bool,
    pub(crate) averages: std::sync::Arc<[Vec3]>,
}
impl WorldAtlas {
    pub fn averages(&self) -> &[Vec3] {
        &self.averages
    }
    pub fn request_reload(&mut self, assets: &AssetServer) {
        if self.pending_reload {
            self.reload_queued = true;
            return;
        }
        self.pending_reload = true;
        assets.reload("imported/Textures/Blocks.png");
    }
}
pub fn setup(mut commands: Commands, assets: Res<AssetServer>, images: Res<Assets<Image>>) {
    let source = assets.load("imported/Textures/Blocks.png");
    let pending_reload = !images.contains(&source);
    // Let material preparation wait for the filtered texture. Publishing a
    // placeholder here would let bind groups keep its old texture view.
    let image = images.reserve_handle();
    commands.insert_resource(WorldAtlas {
        image,
        source,
        source_pixels: Vec::new(),
        has_leaf_sprigs: false,
        pending_reload,
        reload_queued: false,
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
        if let Some(material) = materials.get_mut(id) {
            // Only a mutable borrow emits Modified and rebinds the texture view.
            material.into_inner();
        }
    }
}

/// Checks whether the verified-unused leaf sprig slots (123 oak, 139 birch, 155 spruce)
/// carry cutout sprite texels (both opaque and transparent pixels) in the active terrain atlas.
pub fn has_leaf_sprigs(pixels: &[u8], width: usize) -> bool {
    if width < 32 || !width.is_multiple_of(16) || pixels.len() < width * width * 4 {
        return false;
    }
    let tile = width / 16;
    [123usize, 139, 155].into_iter().all(|slot| {
        let x0 = (slot % 16) * tile;
        let y0 = (slot / 16) * tile;
        let (mut has_opaque, mut has_clear) = (false, false);
        for dy in 0..tile {
            let row = ((y0 + dy) * width + x0) * 4;
            for rgba in pixels[row..row + tile * 4].chunks_exact(4) {
                if rgba[3] > 90 {
                    has_opaque = true;
                } else {
                    has_clear = true;
                }
                if has_opaque && has_clear {
                    return true;
                }
            }
        }
        false
    })
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct DependentMaterials<'w> {
    terrain: Option<ResMut<'w, Assets<crate::render::TerrainMaterial>>>,
    horizon: Option<ResMut<'w, Assets<crate::render::horizon::HorizonMaterial>>>,
    standard: Option<ResMut<'w, Assets<StandardMaterial>>>,
    fog: Option<ResMut<'w, Assets<crate::air_fog_view::FogMaterial>>>,
    splash: Option<ResMut<'w, Assets<crate::weather_splash_view::SplashMaterial>>>,
}

fn advance_reload(atlas: &mut ResMut<WorldAtlas>, assets: Option<&AssetServer>) -> bool {
    let raw = atlas.bypass_change_detection();
    if raw.reload_queued
        && let Some(assets) = assets
    {
        raw.reload_queued = false;
        raw.pending_reload = true;
        assets.reload("imported/Textures/Blocks.png");
        return true;
    }
    raw.reload_queued = false;
    raw.pending_reload = false;
    false
}

pub fn loaded(
    mut events: MessageReader<AssetEvent<Image>>,
    mut failed: MessageReader<bevy::asset::AssetLoadFailedEvent<Image>>,
    mut atlas: ResMut<WorldAtlas>,
    mut images: ResMut<Assets<Image>>,
    assets: Option<Res<AssetServer>>,
    mut materials: DependentMaterials,
) {
    let missing_initial = atlas.source_pixels.is_empty();
    // Only poll when idle; while a load or reload is pending, wait for its event
    // so a stale asset already in Assets<Image> cannot be republished on the next frame.
    let mut refresh = missing_initial && !atlas.pending_reload;
    let mut modified = std::collections::BTreeSet::new();
    let source_id = atlas.source.id();
    let mut source_failed = false;
    for event in failed.read() {
        if event.id == source_id {
            source_failed = true;
        }
    }
    for event in events.read() {
        // Bevy emits LoadedWithDependencies in PreUpdate and Added/Modified in PostUpdate.
        // Only act on Modified (or Added before the initial atlas exists) so one reload builds once.
        let id = match event {
            AssetEvent::Modified { id } => {
                modified.insert(*id);
                *id
            }
            AssetEvent::Added { id } if missing_initial => *id,
            _ => continue,
        };
        if id == source_id {
            refresh = true;
        }
    }
    if source_failed && !refresh && atlas.pending_reload {
        advance_reload(&mut atlas, assets.as_deref());
    }
    let replaced_atlas = if refresh && let Some(image) = images.get(&atlas.source) {
        if atlas.pending_reload && atlas.reload_queued {
            advance_reload(&mut atlas, assets.as_deref());
            false
        } else {
            let had_previous = !atlas.source_pixels.is_empty();
            let source_pixels = image.data.clone();
            let mut filtered = image.clone();
            match prepare(&mut filtered) {
                Ok(averages) => {
                    let width = filtered.texture_descriptor.size.width as usize;
                    if let Err(error) = images.insert(atlas.image.id(), filtered) {
                        warn!("Cannot replace filtered terrain atlas: {error}");
                        if atlas.pending_reload {
                            advance_reload(&mut atlas, assets.as_deref());
                        }
                        false
                    } else {
                        if let Some(data) = source_pixels {
                            atlas.source_pixels = data;
                        }
                        atlas.averages = averages.into();
                        atlas.has_leaf_sprigs = has_leaf_sprigs(&atlas.source_pixels, width);
                        atlas.pending_reload = false;
                        had_previous
                    }
                }
                Err(error) => {
                    warn!("{error}");
                    if atlas.pending_reload {
                        advance_reload(&mut atlas, assets.as_deref());
                    }
                    false
                }
            }
        }
    } else {
        if refresh && !missing_initial && atlas.pending_reload {
            advance_reload(&mut atlas, assets.as_deref());
        }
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
fn reloading_a_texture_invalidates_only_materials_using_it() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<StandardMaterial>();
    let mut materials = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
    let textured = materials.add(StandardMaterial {
        base_color_texture: Some(Handle::default()),
        ..default()
    });
    let _plain = materials.add(StandardMaterial::default());
    touch_matching(Some(&mut materials), |m| m.base_color_texture.is_some());
    app.update();

    let events = app
        .world()
        .resource::<Messages<AssetEvent<StandardMaterial>>>();
    let modified = events
        .iter_current_update_messages()
        .filter_map(|event| match event {
            AssetEvent::Modified { id } => Some(*id),
            _ => None,
        });
    assert!(modified.eq([textured.id()]));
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
        .add_message::<bevy::asset::AssetLoadFailedEvent<Image>>()
        .insert_resource(images)
        .insert_resource(WorldAtlas {
            image: image.clone(),
            source: source.clone(),
            source_pixels: vec![],
            has_leaf_sprigs: false,
            pending_reload: false,
            reload_queued: false,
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
    let after_modified = app.world().resource::<WorldAtlas>().averages.clone();
    app.world_mut()
        .write_message(AssetEvent::LoadedWithDependencies { id: source.id() });
    app.update();
    assert!(std::sync::Arc::ptr_eq(
        &after_modified,
        &app.world().resource::<WorldAtlas>().averages
    ));
}

#[test]
fn leaf_sprig_detection_requires_cutout_slots_and_tracks_atlas_replacement() {
    let width = 32usize;
    let tile = width / 16;
    let make_pixels = |mode: u8| {
        let mut px = vec![0u8; width * width * 4];
        for slot in [123usize, 139, 155] {
            let x0 = (slot % 16) * tile;
            let y0 = (slot / 16) * tile;
            for dy in 0..tile {
                for dx in 0..tile {
                    let i = ((y0 + dy) * width + x0 + dx) * 4;
                    px[i + 3] = match mode {
                        0 => 0,                                  // empty
                        1 => 255,                                // fully opaque (unrelated pack)
                        _ => if dx == 0 && dy == 0 { 255 } else { 0 }, // mixed cutout sprite
                    };
                }
            }
        }
        px
    };
    assert!(!has_leaf_sprigs(&make_pixels(0), width));
    assert!(!has_leaf_sprigs(&make_pixels(1), width));
    assert!(has_leaf_sprigs(&make_pixels(2), width));

    let make_img = |mode: u8| {
        Image::new(
            bevy::render::render_resource::Extent3d {
                width: width as u32,
                height: width as u32,
                depth_or_array_layers: 1,
            },
            bevy::render::render_resource::TextureDimension::D2,
            make_pixels(mode),
            TextureFormat::Rgba8UnormSrgb,
            default(),
        )
    };
    let mut images = Assets::<Image>::default();
    let source = images.add(make_img(2));
    let image = images.reserve_handle();
    let mut app = App::new();
    app.add_message::<AssetEvent<Image>>()
        .add_message::<bevy::asset::AssetLoadFailedEvent<Image>>()
        .insert_resource(images)
        .insert_resource(WorldAtlas {
            image,
            source: source.clone(),
            source_pixels: vec![],
            has_leaf_sprigs: false,
            pending_reload: false,
            reload_queued: false,
            averages: default(),
        })
        .add_systems(Update, loaded);
    app.update();
    assert!(app.world().resource::<WorldAtlas>().has_leaf_sprigs);

    app.world_mut().resource_mut::<WorldAtlas>().bypass_change_detection().pending_reload = true;
    app.world_mut().write_message(bevy::asset::AssetLoadFailedEvent {
        id: source.id(),
        path: "imported/Textures/Blocks.png".into(),
        error: bevy::asset::AssetLoadError::AssetReaderError(
            bevy::asset::io::AssetReaderError::NotFound("test".into()),
        ),
    });
    app.update();
    assert!(!app.world().resource::<WorldAtlas>().pending_reload);

    app.world_mut().resource_mut::<WorldAtlas>().bypass_change_detection().pending_reload = true;
    let _ = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .insert(source.id(), make_img(0));
    app.world_mut()
        .write_message(AssetEvent::Modified { id: source.id() });
    app.update();
    assert!(!app.world().resource::<WorldAtlas>().has_leaf_sprigs);
    assert!(!app.world().resource::<WorldAtlas>().pending_reload);

    let _ = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .insert(source.id(), make_img(2));
    app.world_mut()
        .write_message(AssetEvent::Modified { id: source.id() });
    app.update();
    assert!(app.world().resource::<WorldAtlas>().has_leaf_sprigs);
}

#[test]
fn pending_reload_keeps_initial_wait_and_skips_stale_queued_completion() {
    let images = Assets::<Image>::default();
    let source = images.reserve_handle();
    let image = images.reserve_handle();
    let mut app = App::new();
    app.add_message::<AssetEvent<Image>>()
        .add_message::<bevy::asset::AssetLoadFailedEvent<Image>>()
        .insert_resource(images)
        .insert_resource(WorldAtlas {
            image,
            source: source.clone(),
            source_pixels: vec![],
            has_leaf_sprigs: false,
            pending_reload: true,
            reload_queued: false,
            averages: default(),
        })
        .add_systems(Update, loaded);
    // Missing source image during initial load must not drop pending_reload.
    app.update();
    assert!(app.world().resource::<WorldAtlas>().pending_reload);

    // Queued reload skips stale A instead of publishing it, and keeps waiting on the next frame.
    let img = Image::new_fill(
        bevy::render::render_resource::Extent3d {
            width: 32,
            height: 32,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        &[10, 20, 30, 255],
        TextureFormat::Rgba8UnormSrgb,
        default(),
    );
    let _ = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .insert(source.id(), img);
    {
        let mut atlas = app.world_mut().resource_mut::<WorldAtlas>();
        atlas.bypass_change_detection().reload_queued = true;
    }
    app.world_mut()
        .write_message(AssetEvent::Added { id: source.id() });
    app.update();
    assert!(app.world().resource::<WorldAtlas>().source_pixels.is_empty());
    assert!(!app.world().resource::<WorldAtlas>().reload_queued);

    // Simulate the following frame while B is still in flight: stale A must not be polled/published.
    {
        let mut atlas = app.world_mut().resource_mut::<WorldAtlas>();
        atlas.bypass_change_detection().pending_reload = true;
    }
    app.update();
    assert!(app.world().resource::<WorldAtlas>().source_pixels.is_empty());
    assert!(app.world().resource::<WorldAtlas>().pending_reload);

    // Two failure events in the same frame coalesce to a single advance_reload (cannot drop queued B).
    {
        let mut atlas = app.world_mut().resource_mut::<WorldAtlas>();
        atlas.bypass_change_detection().reload_queued = true;
    }
    for _ in 0..2 {
        app.world_mut().write_message(bevy::asset::AssetLoadFailedEvent {
            id: source.id(),
            path: "imported/Textures/Blocks.png".into(),
            error: bevy::asset::AssetLoadError::AssetReaderError(
                bevy::asset::io::AssetReaderError::NotFound("test".into()),
            ),
        });
    }
    app.update();
    assert!(!app.world().resource::<WorldAtlas>().reload_queued);
}
