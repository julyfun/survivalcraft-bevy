//! Draw projected item geometry once into GPU atlases shared by all inventory widgets.
use crate::{
    draw_models::{self, Model},
    item_models::{IconRegion, Icons},
};
use bevy::{
    asset::RenderAssetUsages,
    ecs::system::SystemParam,
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        render_asset::RenderAssets,
        render_resource::*,
        renderer::{RenderDevice, RenderQueue},
        texture::GpuImage,
    },
};
use sc_client::{Page, Session};
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

const ICON: u32 = 192;
const FORMAT: TextureFormat = TextureFormat::Rgba8UnormSrgb;
const DEPTH: TextureFormat = TextureFormat::Depth32Float;

#[derive(Resource, Default)]
pub struct Precache(pub bool);

struct Tile {
    model: &'static Model,
    texture: Handle<Image>,
    rect: Rect,
}

struct Atlas {
    target: Handle<Image>,
    tiles: Vec<Tile>,
    submitted: AtomicBool,
}

#[derive(Clone, Component, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct Batch(Arc<Atlas>);

pub fn install(app: &mut App) {
    app.init_resource::<Precache>().add_plugins(ExtractComponentPlugin::<Batch>::default());
    if app.world().resource::<Precache>().0 {
        audit::install(app);
    } else {
        app.add_systems(Update, release);
    }
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(Render, draw.in_set(RenderSystems::PrepareResources));
    }
}

pub fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(Icons::new(assets.load("imported/Textures/Blocks.png")));
}

#[derive(SystemParam)]
pub struct Targets<'w, 's> {
    commands: Commands<'w, 's>,
    assets: Res<'w, AssetServer>,
    images: ResMut<'w, Assets<Image>>,
}

impl Targets<'_, '_> {
    pub fn cache_items(&mut self, icons: &mut Icons, values: impl Iterator<Item = u32>) {
        self.cache(
            &mut icons.items,
            &mut icons.sources,
            values.filter_map(draw_models::model),
            ICON,
        );
    }

    fn create(&mut self, models: &[&'static Model], size: u32, audit: bool) -> Batch {
        let cols = 8.min(models.len() as u32);
        let rows = (models.len() as u32).div_ceil(cols);
        // Leave a transparent gutter between tiles. Align RGBA rows for audit copies.
        let stride = size + 4;
        let width = (cols * stride).next_multiple_of(64);
        let mut target = Image::new_uninit(
            Extent3d { width, height: rows * stride, ..default() },
            TextureDimension::D2,
            FORMAT,
            RenderAssetUsages::default(),
        );
        target.texture_descriptor.usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
        if audit {
            target.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        }
        let tiles = models
            .iter()
            .enumerate()
            .map(|(i, &model)| {
                let origin = UVec2::new(i as u32 % cols, i as u32 / cols) * stride + UVec2::splat(2);
                Tile {
                    model,
                    texture: self.assets.load(format!("imported/{}", model.projected_texture())),
                    rect: Rect::from_corners(origin.as_vec2(), (origin + UVec2::splat(size)).as_vec2()),
                }
            })
            .collect();
        let batch = Batch(Arc::new(Atlas {
            target: self.images.add(target),
            tiles,
            submitted: AtomicBool::new(false),
        }));
        self.commands.spawn(batch.clone());
        batch
    }

    fn cache(
        &mut self,
        cache: &mut BTreeMap<u32, IconRegion>,
        sources: &mut std::collections::BTreeSet<AssetId<Image>>,
        models: impl Iterator<Item = &'static Model>,
        size: u32,
    ) {
        let mut missing: Vec<_> = models.filter(|m| !cache.contains_key(&m.value)).collect();
        if missing.is_empty() {
            return;
        }
        missing.sort_unstable_by_key(|m| m.value);
        missing.dedup_by_key(|m| m.value);
        let Batch(atlas) = self.create(&missing, size, false);
        for tile in &atlas.tiles {
            sources.insert(tile.texture.id());
            cache.insert(tile.model.value, IconRegion { image: atlas.target.clone(), rect: tile.rect });
        }
    }
}

pub fn invalidate(
    mut events: MessageReader<AssetEvent<Image>>,
    images: Res<Assets<Image>>,
    mut icons: ResMut<Icons>,
    batches: Query<(Entity, &Batch)>,
    mut commands: Commands,
) {
    let mut dirty = false;
    let blocks_id = icons.blocks.id();
    for event in events.read() {
        match event {
            AssetEvent::Added { id } | AssetEvent::LoadedWithDependencies { id }
                if *id == blocks_id =>
            {
                if let Some(image) = images.get(blocks_id) {
                    let next_tile = (image.width() / 16).max(1) as f32;
                    if icons.tile_size != next_tile {
                        icons.tile_size = next_tile;
                        dirty = true;
                    }
                }
            }
            AssetEvent::Modified { id } if icons.sources.contains(id) => {
                if *id == blocks_id
                    && let Some(image) = images.get(blocks_id)
                {
                    icons.tile_size = (image.width() / 16).max(1) as f32;
                }
                dirty = true;
            }
            _ => {}
        }
    }
    if dirty {
        icons.items.clear();
        icons.editors.clear();
        icons.sources.clear();
        icons.sources.insert(blocks_id);
        icons.generation = icons.generation.wrapping_add(1);
        for (entity, _) in &batches {
            commands.entity(entity).despawn();
        }
    }
}

pub fn request(game: Res<Session>, mut icons: ResMut<Icons>, mut targets: Targets, audit: Res<Precache>) {
    if audit.0 {
        return;
    }
    let inv = &game.inventory;
    let creative = game.page == Page::Craft && game.creative_inventory();
    let page = if creative { sc_world::creative::page_slots(inv.category, inv.page) } else { &[] };
    let end = if game.page == Page::Craft && !creative { 64 } else { inv.visible as usize };
    let slots = (0..end).filter(|&i| game.slot_exists(i)).filter_map(|i| {
        let slot = game.inventory_slot(i);
        (slot.count > 0).then_some(slot.value)
    });
    let items = slots.chain(page.iter().filter_map(|&i| inv.item(i)));
    targets.cache_items(&mut icons, items);
    if let Some(binding) = game.weapon_edit {
        let held = game.inventory.slot(binding.slot).value;
        let model = draw_models::editor_model(held);
        let icons = &mut *icons;
        targets.cache(&mut icons.editors, &mut icons.sources, model.into_iter(), ICON * 2);
        if let Some((_, detached)) = sc_world::plugin_items::detach_attachment(held) {
            targets.cache_items(icons, std::iter::once(detached));
        }
    }
}

fn release(mut commands: Commands, batches: Query<(Entity, &Batch)>) {
    for (entity, batch) in &batches {
        if batch.0.submitted.load(Ordering::Acquire) {
            commands.entity(entity).despawn();
        }
    }
}

fn pipeline(device: &RenderDevice) -> RenderPipeline {
    let label = Some("item atlas");
    let shader = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label,
        source: ShaderSource::Wgsl(include_str!("item_icons.wgsl").into()),
    });
    device.create_render_pipeline(&RawRenderPipelineDescriptor {
        label,
        layout: None,
        vertex: RawVertexState {
            module: &shader,
            entry_point: None,
            compilation_options: default(),
            buffers: &[Some(RawVertexBufferLayout {
                array_stride: 36,
                step_mode: VertexStepMode::Vertex,
                attributes: &[
                    VertexAttribute { format: VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                    VertexAttribute { format: VertexFormat::Float32x2, offset: 12, shader_location: 1 },
                    VertexAttribute { format: VertexFormat::Float32x4, offset: 20, shader_location: 2 },
                ],
            })],
        },
        primitive: PrimitiveState { front_face: FrontFace::Cw, cull_mode: Some(Face::Back), ..default() },
        depth_stencil: Some(DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(true),
            depth_compare: Some(CompareFunction::Less),
            stencil: default(),
            bias: default(),
        }),
        multisample: default(),
        fragment: Some(RawFragmentState {
            module: &shader,
            entry_point: None,
            compilation_options: default(),
            targets: &[Some(FORMAT.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn draw(
    batches: Query<&Batch>,
    assets: Res<AssetServer>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut pass: Local<Option<RenderPipeline>>,
) {
    for Batch(atlas) in &batches {
        if atlas.submitted.load(Ordering::Acquire) {
            continue;
        }
        let Some(target) = images.get(&atlas.target) else { continue };
        // Wait for uploads, but a failed source must not block the rest of the page.
        if atlas
            .tiles
            .iter()
            .any(|tile| images.get(&tile.texture).is_none() && !assets.load_state(&tile.texture).is_failed())
        {
            continue;
        }
        let pipeline = pass.get_or_insert_with(|| pipeline(&device));
        let layout = BindGroupLayout::from(pipeline.get_bind_group_layout(0));
        let models: Vec<_> = atlas.tiles.iter().map(|tile| tile.model).collect();
        let mut vertices = RawBufferVec::new(BufferUsages::VERTEX);
        let mut indices = RawBufferVec::new(BufferUsages::INDEX);
        let mut draws = Vec::with_capacity(models.len());
        for (geometry, tile) in draw_models::projected_batch(&models).iter().zip(&atlas.tiles) {
            let Some(source) = images.get(&tile.texture) else { continue };
            let start = indices.len() as u32;
            let base = vertices.len() as u32;
            for vertex in &geometry.vertices {
                let [x, y, z] = vertex.position;
                let [u, v] = geometry.sample_uv(vertex);
                let [r, g, b, a] = vertex.color;
                let [r, g, b, a] = Color::srgba_u8(r, g, b, a).to_linear().to_f32_array();
                vertices.push([x, y, z, u, v, r, g, b, a]);
            }
            for &index in &geometry.indices {
                indices.push(base + index);
            }
            let group = device.create_bind_group(
                "item texture",
                &layout,
                &BindGroupEntries::sequential((&source.texture_view, &source.sampler)),
            );
            draws.push((tile.rect, start..indices.len() as u32, group));
        }
        vertices.write_buffer(&device, &queue);
        indices.write_buffer(&device, &queue);
        let depth = device.create_texture(&TextureDescriptor {
            label: Some("item depth"),
            size: target.texture_descriptor.size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: DEPTH,
            usage: TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let depth = depth.create_view(&default());
        let mut encoder = device.create_command_encoder(&default());
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("item atlas"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &target.texture_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations { load: LoadOp::Clear(default()), store: StoreOp::Store },
                })],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &depth,
                    depth_ops: Some(Operations { load: LoadOp::Clear(1.), store: StoreOp::Discard }),
                    stencil_ops: None,
                }),
                ..default()
            });
            if let (Some(vertices), Some(indices)) = (vertices.buffer(), indices.buffer()) {
                pass.set_pipeline(pipeline);
                pass.set_vertex_buffer(0, *vertices.slice(..));
                pass.set_index_buffer(*indices.slice(..), IndexFormat::Uint32);
                for (rect, range, group) in &draws {
                    // Some models extend outside their widget. Clip each draw independently.
                    let min = rect.min;
                    let size = rect.width();
                    pass.set_viewport(min.x, min.y, size, size, 0., 1.);
                    pass.set_scissor_rect(min.x as u32, min.y as u32, size as u32, size as u32);
                    pass.set_bind_group(0, &**group, &[]);
                    pass.draw_indexed(range.clone(), 0, 0..1);
                }
            }
        }
        // The UI render pass follows on the same queue; no CPU pixel transfer or fence.
        queue.submit([encoder.finish()]);
        atlas.submitted.store(true, Ordering::Release);
    }
}

mod audit {
    use super::*;
    use bevy::render::gpu_readback::{ReadbackComplete, ReadbackOnce};
    use sc_client::capture_output::{fail, json};

    #[derive(Resource, Default)]
    struct Report(BTreeMap<u32, (usize, String)>);

    #[derive(Component)]
    struct Reading(Arc<Atlas>);

    pub(super) fn install(app: &mut App) {
        app.init_resource::<Report>().add_systems(Update, advance);
    }

    fn advance(
        mut targets: Targets,
        report: Res<Report>,
        batches: Query<(Entity, &Batch)>,
        reading: Query<(), With<Reading>>,
        mut exit: MessageWriter<AppExit>,
    ) {
        if !reading.is_empty() {
            return;
        }
        if let Some((entity, Batch(atlas))) = batches.iter().next() {
            if atlas.submitted.load(Ordering::Acquire) {
                targets
                    .commands
                    .entity(entity)
                    .remove::<Batch>()
                    .insert((Reading(atlas.clone()), ReadbackOnce::texture(atlas.target.clone())))
                    .observe(inspect);
            }
            return;
        }
        let data = match draw_models::data() {
            Ok(data) => data,
            Err(error) => return fail(&mut exit, error),
        };
        let next = data.models.iter().skip(report.0.len()).take(32).collect::<Vec<_>>();
        if !next.is_empty() {
            targets.create(&next, ICON, true);
            return;
        }
        let result = serde_json::json!({
            "values": report.0.len(),
            "all_have_nontransparent_pixels": report.0.values().all(|(opaque, _)| *opaque > 0),
            "fresh_targets_and_static_cache": true,
            "rgba_fnv1a64_and_opaque_pixels": report.0,
        });
        if json(&mut exit, "validation/draw-icons-gpu-report.json", &result) {
            exit.write(AppExit::Success);
        }
    }

    fn inspect(
        event: On<ReadbackComplete>,
        reading: Query<&Reading>,
        images: Res<Assets<Image>>,
        mut report: ResMut<Report>,
        mut commands: Commands,
        mut exit: MessageWriter<AppExit>,
    ) {
        let Ok(Reading(atlas)) = reading.get(event.entity) else { return };
        let Some(image) = images.get(&atlas.target) else {
            return fail(&mut exit, "Item atlas missing during validation");
        };
        let width = image.width() as usize;
        if event.data.len() != width * image.height() as usize * 4 {
            return fail(&mut exit, "Invalid item atlas readback length");
        }
        for tile in &atlas.tiles {
            let rect = tile.rect.as_urect();
            let mut opaque = 0;
            let mut hash = 0xcbf29ce484222325u64;
            for y in rect.min.y..rect.max.y {
                let start = (y as usize * width + rect.min.x as usize) * 4;
                let row = &event.data[start..start + rect.width() as usize * 4];
                opaque += row.chunks_exact(4).filter(|p| p[3] != 0).count();
                for &b in row {
                    hash = (hash ^ u64::from(b)).wrapping_mul(0x100000001b3);
                }
            }
            if opaque == 0 {
                return fail(&mut exit, format!("Empty item icon {}", tile.model.value));
            }
            report.0.insert(tile.model.value, (opaque, format!("{hash:016x}")));
        }
        commands.entity(event.entity).despawn();
    }
}
