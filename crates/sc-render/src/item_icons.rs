//! Bounded, on-demand GPU cache of preprojected item UI geometry.
use sc_client::{
    Page,
    Session,
};
use crate::{
    draw_models,
    item_models::Icons,
};
use bevy::{
    asset::RenderAssetUsages,
    camera::{RenderTarget, ScalingMode, visibility::RenderLayers},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    platform::time::Instant,
    prelude::*,
    render::{
        gpu_readback::{Readback, ReadbackComplete},
        render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages},
    },
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;
const COLS: u32 = 8;
const ROWS: u32 = 4;
const CELL: u32 = 384;
const ICON: u32 = 192;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Item(u32),
    Editor(u32),
}
impl Key {
    fn editor(self) -> bool {
        matches!(self, Self::Editor(_))
    }

    fn model(self) -> Option<&'static draw_models::Model> {
        match self {
            Self::Item(value) => draw_models::model(value),
            Self::Editor(value) => draw_models::editor_model(value),
        }
    }
}

#[derive(Resource, Default)]
pub struct Precache(pub bool);
#[derive(Resource, Default)]
pub struct Renderer {
    anticipation_inputs: BTreeSet<u32>,
    anticipated_outputs: BTreeSet<u32>,
    queue: VecDeque<Key>,
    queued: BTreeSet<Key>,
    raster: Option<RasterIcon>,
    raster_geometry: Option<(Key, Arc<draw_models::Geometry>)>,
    textures: BTreeMap<String, Handle<Image>>,
    materials: BTreeMap<String, Handle<StandardMaterial>>,
    meshes: BTreeMap<Key, Handle<Mesh>>,
    busy: bool,
    audit: bool,
    precache_complete: bool,
    pixels: BTreeMap<u32, (usize, String)>,
}
#[derive(Component)]
pub struct Job {
    complete: bool,
    target: Handle<Image>,
    values: Vec<Key>,
    width: u32,
    height: u32,
    cell: u32,
    icon: u32,
    cols: u32,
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
        editors: BTreeMap::new(),
    });
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct RequestView<'w> {
    catalog: Res<'w, sc_world::catalog::Catalog>,
    game: Res<'w, Session>,
    precache: Res<'w, Precache>,
    assets: Res<'w, AssetServer>,
}
pub fn request(
    view: RequestView,
    icons: Res<Icons>,
    mut renderer: ResMut<Renderer>,
    mut exit: MessageWriter<AppExit>,
) {
    renderer.audit = view.precache.0;
    let mut values: BTreeSet<u32> = BTreeSet::new();
    if view.precache.0 && !renderer.precache_complete {
        match draw_models::data() {
            Ok(data) => values.extend(data.models.iter().map(|m| m.value)),
            Err(error) => {
                sc_client::capture_output::fail(&mut exit, error);
                return;
            }
        }
    }
    for i in 0..10 {
        if let Some(v) = view.game.inventory.item(i) {
            values.insert(v);
        }
    }
    // Initialize the shared model catalog and compile the icon pass behind
    // the loading screen, even when this save starts with an empty inventory.
    if view.game.page == Page::Loading
        && icons.items.is_empty()
        && let Ok(data) = draw_models::data()
        && let Some(model) = data.models.first()
    {
        values.insert(model.value);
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
    // Anticipate only assets, never a client-side crafting result. The server
    // still supplies every displayed result and validates every crafting move.
    let mut inputs: BTreeSet<u32> = view
        .game
        .inventory
        .slots
        .iter()
        .filter(|s| s.count > 0)
        .map(|s| s.value)
        .collect();
    if view.game.page == Page::Craft
        && !view.game.creative_inventory()
        && !view.game.bench.furnace
        && !view.game.bench.chest
    {
        inputs.extend(
            view.game
                .crafting
                .slots
                .iter()
                .take(view.game.crafting.size as usize * view.game.crafting.size as usize)
                .filter(|s| s.count > 0)
                .map(|s| s.value),
        );
    }
    if inputs != renderer.anticipation_inputs {
        let names: BTreeSet<&str> = inputs
            .iter()
            .filter_map(|v| view.catalog.blocks.get(&((v & 1023) as u16)))
            .map(|b| b.crafting.as_str())
            .collect();
        renderer.anticipated_outputs.clear();
        for recipe in &view.catalog.recipes {
            if recipe
                .pattern
                .iter()
                .flatten()
                .filter(|s| !s.is_empty())
                .all(|s| names.contains(s.split(':').next().unwrap_or("")))
            {
                renderer.anticipated_outputs.insert(recipe.result);
                if let Some((value, _)) = recipe.remains {
                    renderer.anticipated_outputs.insert(value);
                }
            }
        }
        renderer.anticipation_inputs = inputs;
    }
    values.extend(renderer.anticipated_outputs.iter().copied());
    // A processed food bucket returns to the same visible slot. Warm its model
    // alongside the food so the first drink does not flash the atlas fallback.
    let returns: Vec<_> = values
        .iter()
        .filter(|&&v| sc_world::food::properties(v).is_some_and(|p| p.bucket && p.nutrition > 0.))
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
            if let Some(value) = sc_world::item_processing::replacement(
                sc_world::inventory::Slot {
                    value: weapon,
                    count: 1,
                },
                incoming,
            ) {
                values.insert(value);
            }
        }
    }
    if let Some(binding) = view.game.weapon_edit {
        let current = view.game.inventory.slot(binding.slot);
        let mut editor_values = BTreeSet::from([current.value]);
        if binding.contents == 200 {
            for draw in 0..16 {
                editor_values.insert((current.value & !(15 << 14)) | (draw << 14));
            }
        }
        for &incoming in &values {
            if let Some(value) = sc_world::item_processing::replacement(current, incoming) {
                editor_values.insert(value);
            }
        }
        for value in editor_values {
            if let Some(model) = draw_models::editor_model(value) {
                let key = Key::Editor(model.value);
                if !icons.editors.contains_key(&model.value) && renderer.queued.insert(key) {
                    let texture = model.projected_texture();
                    if !renderer.textures.contains_key(texture) {
                        renderer.textures.insert(
                            texture.to_owned(),
                            view.assets.load(format!("imported/{texture}")),
                        );
                    }
                    renderer.queue.push_back(key);
                }
            }
        }
    }
    for v in values {
        if let Some(model) = draw_models::model(v) {
            let key = Key::Item(model.value);
            if !icons.items.contains_key(&model.value) && renderer.queued.insert(key) {
                let texture = model.projected_texture();
                if !renderer.textures.contains_key(texture) {
                    renderer.textures.insert(
                        texture.to_owned(),
                        view.assets.load(format!("imported/{texture}")),
                    );
                }
                renderer.queue.push_back(key);
            }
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
    mut jobs: Query<(Entity, &mut Job)>,
    mut icons: ResMut<Icons>,
) {
    if cfg!(all(target_arch = "wasm32", feature = "web-preview")) {
        // Keep software rasterization off the frame's critical path, even for
        // a single complex icon queued by a new hotbar or an inventory update.
        let Some(&key) = renderer.queue.front() else {
            return;
        };
        let Some(model) = key.model() else {
            renderer.queue.pop_front();
            renderer.raster_geometry = None;
            return;
        };
        let texture = &renderer.textures[model.projected_texture()];
        let Some(texture) = view.images.get(texture) else {
            return;
        };
        let geometry = match &renderer.raster_geometry {
            Some((cached_key, geom)) if *cached_key == key => Arc::clone(geom),
            _ => {
                let geom = model.projected();
                renderer.raster_geometry = Some((key, Arc::clone(&geom)));
                geom
            }
        };
        let size = if key.editor() { 384 } else { ICON };
        let deadline = Instant::now() + Duration::from_millis(1);
        let raster = renderer.raster.get_or_insert_with(|| RasterIcon::new(size));
        if raster.advance(&geometry, texture, size, deadline)
            && let Some(raster) = renderer.raster.take()
        {
            cache_icon(&mut icons, &mut view.images, key, size, raster.rgba);
            renderer.queue.pop_front();
            renderer.raster_geometry = None;
        }
        return;
    }
    for (entity, mut job) in &mut jobs {
        job.frame += 1;
        // Readback is continuous while the component exists. Submit just
        // one copy per sample, leaving time for the offscreen pass to settle.
        match job.frame {
            frame if frame >= 6 && frame % 4 == 2 => {
                commands
                    .entity(entity)
                    .insert(Readback::texture(job.target.clone()));
            }
            frame if frame >= 7 && frame % 4 == 3 => {
                commands.entity(entity).remove::<Readback>();
            }
            _ => {}
        }
    }
    if renderer.busy {
        return;
    }
    let Some(&first) = renderer.queue.front() else {
        return;
    };
    let editor = first.editor();
    let (cols, rows, cell, icon) = if editor {
        (4, 4, 384, 384)
    } else {
        (COLS, ROWS, CELL, ICON)
    };
    let pending: Vec<Key> = renderer
        .queue
        .iter()
        .copied()
        .take_while(|key| key.editor() == editor)
        .take((cols * rows) as usize)
        .collect();
    let models: Vec<&draw_models::Model> = pending.iter().filter_map(|key| key.model()).collect();
    if models.len() != pending.len() {
        renderer.queue.drain(..pending.len());
        return;
    }
    let cols = cols.min(pending.len() as u32);
    let rows = (pending.len() as u32).div_ceil(cols);
    let (width, height) = (cols * cell, rows * cell);
    let textures: Option<Vec<_>> = models
        .iter()
        .map(|model| renderer.textures.get(model.projected_texture()).cloned())
        .collect();
    let Some(textures) = textures else {
        return;
    };
    if textures
        .iter()
        .any(|texture| !view.assets.is_loaded_with_dependencies(texture))
    {
        return;
    }
    let geometries = draw_models::projected_batch(&models);
    let mut image = Image::new_target_texture(
        width,
        height,
        TextureFormat::Rgba8Unorm,
        Some(TextureFormat::Rgba8UnormSrgb),
    );
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let target = view.images.add(image);
    let mut objects = Vec::new();
    for (i, ((&value, g), texture)) in pending.iter().zip(&geometries).zip(textures).enumerate() {
        let mesh = renderer
            .meshes
            .entry(value)
            .or_insert_with(|| view.meshes.add(g.projected_mesh()))
            .clone();
        let material = if let Some(m) = renderer.materials.get(&g.texture) {
            m.clone()
        } else {
            let h = view.materials.add(StandardMaterial {
                base_color_texture: Some(texture),
                unlit: true,
                alpha_mode: AlphaMode::Mask(0.001),
                perceptual_roughness: 1.,
                ..default()
            });
            renderer.materials.insert(g.texture.clone(), h.clone());
            h
        };
        let x = (i as u32 % cols) as f32 - (cols - 1) as f32 / 2.;
        let y = (rows - 1) as f32 / 2. - (i as u32 / cols) as f32;
        objects.push(
            commands
                .spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(material),
                    Transform::from_xyz(x * 3.6, y * 3.6, 0.).with_scale(Vec3::splat(if editor {
                        2.
                    } else {
                        1.
                    })),
                    RenderLayers::layer(1),
                    Visibility::Visible,
                    // These are preprojected widget tiles, deliberately all included in this capture.
                    bevy::camera::visibility::NoFrustumCulling,
                ))
                .id(),
        );
    }
    let values = renderer.queue.drain(..pending.len()).collect();
    renderer.busy = true;
    // Every job has a fresh target/entity: late readbacks cannot be mistaken for the next page.
    commands
        .spawn((
            Job {
                complete: false,
                target: target.clone(),
                values,
                width,
                height,
                cell,
                icon,
                cols,
                frame: 0,
                previous: Vec::new(),
                stable: 0,
                objects,
                reported: false,
            },
            Camera3d::default(),
            Camera {
                order: -1,
                clear_color: Color::NONE.into(),
                ..default()
            },
            RenderTarget::Image(target.into()),
            Projection::Orthographic(OrthographicProjection {
                scaling_mode: ScalingMode::Fixed {
                    width: 3.6 * cols as f32,
                    height: 3.6 * rows as f32,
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

struct RasterIcon {
    depth: Vec<f32>,
    rgba: Vec<u8>,
    triangle: usize,
    row: u32,
}

impl RasterIcon {
    fn new(size: u32) -> Self {
        let pixels = (size * size) as usize;
        Self {
            depth: vec![f32::INFINITY; pixels],
            rgba: vec![0; pixels * 4],
            triangle: 0,
            row: 0,
        }
    }

    fn advance(
        &mut self,
        geometry: &draw_models::Geometry,
        texture: &Image,
        size: u32,
        deadline: Instant,
    ) -> bool {
        let (width, height) = (texture.width(), texture.height());
        let extent = Vec2::new(width as f32, height as f32);
        let canvas = Vec2::splat(size as f32);
        for triangle in geometry.indices.chunks_exact(3).skip(self.triangle) {
            if Instant::now() >= deadline {
                return false;
            }
            let vertices =
                [triangle[0], triangle[1], triangle[2]].map(|i| geometry.vertices[i as usize]);
            let [a, b, c] = vertices.map(|v| {
                let [x, y, _] = v.position;
                0.5 * canvas * (Vec2::ONE + Vec2::new(x, -y))
            });
            let edge = |a: Vec2, b: Vec2, p: Vec2| (b - a).perp_dot(p - a);
            let area = edge(a, b, c);
            if area <= 0. {
                self.triangle += 1;
                continue;
            }
            let low = a.min(b).min(c).floor().max(Vec2::ZERO).as_uvec2();
            let high = a.max(b).max(c).ceil().min(canvas).as_uvec2();
            let uv = vertices.map(|v| Vec2::from_array(v.uv));
            let color = vertices.map(|v| {
                let [r, g, b, a] = v.color;
                Vec4::from_array(Color::srgba_u8(r, g, b, a).to_linear().to_f32_array())
            });
            for y in low.y.max(self.row)..high.y {
                for x in low.x..high.x {
                    let p = Vec2::new(x as f32, y as f32) + Vec2::splat(0.5);
                    let weights = [edge(b, c, p), edge(c, a, p), edge(a, b, p)].map(|e| e / area);
                    let [wa, wb, wc] = weights;
                    if weights.iter().any(|&w| w < 0.) {
                        continue;
                    }
                    let z = wa * vertices[0].position[2]
                        + wb * vertices[1].position[2]
                        + wc * vertices[2].position[2];
                    let index = (y * size + x) as usize;
                    if z >= self.depth[index] {
                        continue;
                    }
                    let texel = ((wa * uv[0] + wb * uv[1] + wc * uv[2]) * extent).as_uvec2();
                    let Ok(sample) =
                        texture.get_color_at(texel.x.min(width - 1), texel.y.min(height - 1))
                    else {
                        continue;
                    };
                    let sample = Vec4::from_array(sample.to_linear().to_f32_array());
                    let color = sample * (wa * color[0] + wb * color[1] + wc * color[2]);
                    if color.w > 0.001 {
                        self.depth[index] = z;
                        self.rgba[index * 4..index * 4 + 4].copy_from_slice(
                            &Color::linear_rgba(color.x, color.y, color.z, 1.)
                                .to_srgba()
                                .to_u8_array(),
                        );
                    }
                }
                if Instant::now() >= deadline {
                    self.row = y + 1;
                    return false;
                }
            }
            self.triangle += 1;
            self.row = 0;
        }
        true
    }
}

fn cache_icon(icons: &mut Icons, images: &mut Assets<Image>, key: Key, size: u32, rgba: Vec<u8>) {
    let image = images.add(Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    ));
    match key {
        Key::Item(value) => icons.items.insert(value, image),
        Key::Editor(value) => icons.editors.insert(value, image),
    };
}

fn finish(
    event: On<ReadbackComplete>,
    mut jobs: Query<&mut Job>,
    mut icons: ResMut<Icons>,
    mut renderer: ResMut<Renderer>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(mut job) = jobs.get_mut(event.entity) else {
        return;
    };
    if job.complete {
        return;
    }
    if event.data.len() != job.width as usize * job.height as usize * 4 {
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
        let x = (i as u32 % job.cols) * job.cell + (job.cell - job.icon) / 2;
        let y = (i as u32 / job.cols) * job.cell + (job.cell - job.icon) / 2;
        let mut rgba = Vec::with_capacity((job.icon * job.icon * 4) as usize);
        for row in y..y + job.icon {
            let start = ((row * job.width + x) * 4) as usize;
            rgba.extend_from_slice(&event.data[start..start + (job.icon * 4) as usize]);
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
    job.complete = true;
    for (value, rgba) in tiles {
        if renderer.audit
            && let Key::Item(value) = value
        {
            let opaque = rgba.chunks_exact(4).filter(|p| p[3] > 0).count();
            let hash = rgba.iter().fold(0xcbf29ce484222325u64, |h, &b| {
                (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
            });
            renderer
                .pixels
                .insert(value, (opaque, format!("{hash:016x}")));
        }
        cache_icon(&mut icons, &mut images, value, job.icon, rgba);
    }
    info!(
        "Cached {} item draw icons ({} total)",
        job.values.len(),
        icons.items.len()
    );
    if renderer.audit
        && draw_models::data().is_ok_and(|data| icons.items.len() == data.models.len())
    {
        renderer.precache_complete = true;
        let report = serde_json::json!({"values":icons.items.len(),"all_have_nontransparent_pixels":renderer.pixels.values().all(|(n,_)|*n>0),"fresh_targets_and_static_cache":true,"rgba_fnv1a64_and_opaque_pixels":renderer.pixels});
        sc_client::capture_output::json(&mut exit, "validation/draw-icons-gpu-report.json", &report);
    }
    for &e in &job.objects {
        commands.entity(e).despawn();
    }
    commands.entity(event.entity).despawn();
    renderer.busy = false;
}
