//! Bounded, on-demand GPU cache of actual original preprojected UI geometry.
use crate::{Page, Session, draw_models, item_models::Icons};
use bevy::{
    asset::RenderAssetUsages,
    camera::{RenderTarget, ScalingMode, visibility::RenderLayers},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    prelude::*,
    render::{
        gpu_readback::{Readback, ReadbackComplete},
        render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages},
    },
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
const COLS: u32 = 8;
const ROWS: u32 = 4;
const CELL: u32 = 192;
const ICON: u32 = 96;
const WIDTH: u32 = COLS * CELL;
const HEIGHT: u32 = ROWS * CELL;
#[derive(Resource, Default)]
pub struct Precache(pub bool);
#[derive(Resource, Default)]
pub struct Renderer {
    queue: VecDeque<u32>,
    queued: BTreeSet<u32>,
    textures: BTreeMap<String, Handle<Image>>,
    materials: BTreeMap<String, Handle<StandardMaterial>>,
    meshes: BTreeMap<u32, Handle<Mesh>>,
    busy: bool,
    audit: bool,
    precache_complete: bool,
    pixels: BTreeMap<u32, (usize, String)>,
}
#[derive(Component)]
pub struct Job {
    values: Vec<u32>,
    frame: u32,
    previous: Vec<u8>,
    stable: u8,
    objects: Vec<Entity>,
    reported: bool,
}
pub fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut layouts: ResMut<Assets<TextureAtlasLayout>>,
) {
    commands.init_resource::<Renderer>();
    commands.insert_resource(Icons {
        blocks: assets.load("imported/Textures/Blocks.png"),
        layout: layouts.add(TextureAtlasLayout::from_grid(
            UVec2::splat(32),
            16,
            16,
            None,
            None,
        )),
        items: BTreeMap::new(),
    });
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct RequestView<'w> {
    game: Res<'w, Session>,
    precache: Res<'w, Precache>,
    assets: Res<'w, AssetServer>,
}
pub fn request(view: RequestView, icons: Res<Icons>, mut renderer: ResMut<Renderer>) {
    renderer.audit = view.precache.0;
    let mut values: BTreeSet<u32> = BTreeSet::new();
    if view.precache.0 && !renderer.precache_complete {
        values.extend(draw_models::data().models.iter().map(|m| m.value));
    }
    for i in 0..10 {
        if let Some(v) = view.game.inventory.item(i) {
            values.insert(v);
        }
    }
    if view.game.page == Page::Craft {
        for i in 0..96 {
            if view.game.slot_exists(i) {
                let s = view.game.inventory_slot(i);
                if s.count > 0 {
                    values.insert(s.value);
                }
            }
        }
    }
    // A processed food bucket returns to the same visible slot. Warm its model
    // alongside the food so the first drink does not flash the atlas fallback.
    let returns: Vec<_> = values
        .iter()
        .filter(|&&v| crate::food::properties(v).is_some_and(|p| p.bucket && p.nutrition > 0.))
        .map(|&v| (v & !1023) | 90)
        .collect();
    values.extend(returns);
    // Inventory processing can change the weapon value in one authoritative
    // reply. Prepare the visible ammo/weapon combinations alongside their icons.
    let weapons: Vec<_> = values
        .iter()
        .copied()
        .filter(|v| matches!(v & 1023, 191 | 200 | 212))
        .collect();
    let ammo: Vec<_> = values
        .iter()
        .copied()
        .filter(|v| matches!(v & 1023, 109 | 192 | 205 | 214))
        .collect();
    for weapon in weapons {
        for &incoming in &ammo {
            if let Some(value) = crate::item_processing::replacement(
                crate::inventory::Slot {
                    value: weapon,
                    count: 1,
                },
                incoming,
            ) {
                values.insert(value);
            }
        }
    }
    for v in values {
        if let Some(model) = draw_models::model(v) {
            if !icons.items.contains_key(&model.value) && renderer.queued.insert(model.value) {
                renderer.queue.push_back(model.value);
            }
            let texture = &model.projected().texture;
            renderer
                .textures
                .entry(texture.clone())
                .or_insert_with(|| view.assets.load(format!("imported/{texture}")));
        }
    }
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct AssetsView<'w> {
    assets: Res<'w, AssetServer>,
    images: ResMut<'w, Assets<Image>>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
}
pub fn render(
    mut commands: Commands,
    mut renderer: ResMut<Renderer>,
    mut view: AssetsView,
    mut jobs: Query<&mut Job>,
) {
    for mut job in &mut jobs {
        job.frame += 1;
    }
    if renderer.busy || renderer.queue.is_empty() {
        return;
    }
    let values: Vec<_> = renderer
        .queue
        .iter()
        .take((COLS * ROWS) as usize)
        .copied()
        .collect();
    if values.iter().any(|&v| {
        !view.assets.is_loaded_with_dependencies(
            &renderer.textures[&draw_models::model(v).unwrap().projected().texture],
        )
    }) {
        return;
    }
    let mut image = Image::new_target_texture(
        WIDTH,
        HEIGHT,
        TextureFormat::Rgba8Unorm,
        Some(TextureFormat::Rgba8UnormSrgb),
    );
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let target = view.images.add(image);
    let mut objects = Vec::new();
    for (i, &value) in values.iter().enumerate() {
        let g = draw_models::model(value).unwrap().projected();
        let mesh = renderer
            .meshes
            .entry(value)
            .or_insert_with(|| view.meshes.add(g.projected_mesh()))
            .clone();
        let material = if let Some(m) = renderer.materials.get(&g.texture) {
            m.clone()
        } else {
            let h = view.materials.add(StandardMaterial {
                base_color_texture: Some(renderer.textures[&g.texture].clone()),
                unlit: true,
                alpha_mode: AlphaMode::Mask(0.001),
                perceptual_roughness: 1.,
                ..default()
            });
            renderer.materials.insert(g.texture.clone(), h.clone());
            h
        };
        let x = (i as u32 % COLS) as f32 - (COLS - 1) as f32 / 2.;
        let y = (ROWS - 1) as f32 / 2. - (i as u32 / COLS) as f32;
        objects.push(
            commands
                .spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(material),
                    Transform::from_xyz(x * 3.6, y * 3.6, 0.),
                    RenderLayers::layer(1),
                    Visibility::Visible,
                    // These are preprojected widget tiles, deliberately all included in this capture.
                    bevy::camera::visibility::NoFrustumCulling,
                ))
                .id(),
        );
    }
    for _ in &values {
        renderer.queue.pop_front();
    }
    renderer.busy = true;
    // Every job has a fresh target/entity: late readbacks cannot be mistaken for the next page.
    commands
        .spawn((
            Job {
                values,
                frame: 0,
                previous: Vec::new(),
                stable: 0,
                objects,
                reported: false,
            },
            Readback::texture(target.clone()),
            Camera3d::default(),
            Camera {
                order: -1,
                clear_color: Color::NONE.into(),
                ..default()
            },
            RenderTarget::Image(target.into()),
            Projection::Orthographic(OrthographicProjection {
                scaling_mode: ScalingMode::Fixed {
                    width: 3.6 * COLS as f32,
                    height: 3.6 * ROWS as f32,
                },
                ..OrthographicProjection::default_3d()
            }),
            Transform::from_xyz(0., 0., 20.).looking_at(Vec3::ZERO, Vec3::Y),
            Tonemapping::None,
            DebandDither::Disabled,
            RenderLayers::layer(1),
        ))
        .observe(finish);
}
fn finish(
    event: On<ReadbackComplete>,
    mut jobs: Query<&mut Job>,
    mut icons: ResMut<Icons>,
    mut renderer: ResMut<Renderer>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
) {
    let Ok(mut job) = jobs.get_mut(event.entity) else {
        return;
    };
    if job.frame < 6 || event.data.len() != WIDTH as usize * HEIGHT as usize * 4 {
        return;
    }
    if job.previous == event.data {
        job.stable = job.stable.saturating_add(1);
    } else {
        job.stable = 0;
        job.previous = event.data.clone();
    }
    if job.stable < 2 {
        return;
    }
    let mut tiles = Vec::new();
    let mut empty = Vec::new();
    for (i, &value) in job.values.iter().enumerate() {
        let x = (i as u32 % COLS) * CELL + (CELL - ICON) / 2;
        let y = (i as u32 / COLS) * CELL + (CELL - ICON) / 2;
        let mut rgba = Vec::with_capacity((ICON * ICON * 4) as usize);
        for row in y..y + ICON {
            let start = ((row * WIDTH + x) * 4) as usize;
            rgba.extend_from_slice(&event.data[start..start + (ICON * 4) as usize]);
        }
        if !rgba.chunks_exact(4).any(|p| p[3] > 0) {
            empty.push(value);
        }
        tiles.push((value, rgba));
    }
    if !empty.is_empty() {
        if job.frame > 120 && !job.reported {
            warn!("Waiting for visible original item icons: {:?}", empty);
            let pixels = event.data.chunks_exact(4).filter(|p| p[3] > 0).count();
            warn!("Icon target nontransparent pixels: {}", pixels);
            job.reported = true;
        }
        return;
    }
    for (value, rgba) in tiles {
        let opaque = rgba.chunks_exact(4).filter(|p| p[3] > 0).count();
        let hash = rgba.iter().fold(0xcbf29ce484222325u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
        renderer
            .pixels
            .insert(value, (opaque, format!("{hash:016x}")));
        let image = Image::new(
            Extent3d {
                width: ICON,
                height: ICON,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            rgba,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        icons.items.insert(value, images.add(image));
    }
    info!(
        "Cached {} original DrawBlock icons ({} total)",
        job.values.len(),
        icons.items.len()
    );
    if renderer.audit && icons.items.len() == draw_models::data().models.len() {
        renderer.precache_complete = true;
        let report = serde_json::json!({"values":icons.items.len(),"all_have_nontransparent_pixels":renderer.pixels.values().all(|(n,_)|*n>0),"fresh_targets_and_static_cache":true,"rgba_fnv1a64_and_opaque_pixels":renderer.pixels});
        if let Err(e) = std::fs::write(
            "validation/draw-icons-gpu-report.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        ) {
            warn!("Could not write icon acceptance report: {e}");
        }
    }
    for &e in &job.objects {
        commands.entity(e).despawn();
    }
    commands.entity(event.entity).despawn();
    renderer.busy = false;
}
