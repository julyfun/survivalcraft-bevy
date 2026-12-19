//! Client-only main/render-world handshake for the opening world view.
use sc_client::{
    Page,
    Player,
    Session,
    client::Client,
};
use crate::{
    air_fog_view::FogMaterial,
    render::{Landscape, TerrainMaterial},
};
use sc_world::terrain::Terrain;
use bevy::{
    asset::{AssetId, UntypedAssetId},
    pbr::{
        PreparedMaterial, RenderMaterialInstances, RenderMeshInstances,
        SpecializedMaterialPipelineCache,
    },
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        erased_render_asset::ErasedRenderAssets,
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        mesh::{RenderMesh, allocator::MeshAllocator},
        render_asset::RenderAssets,
        render_resource::{CachedPipeline, CachedPipelineState, PipelineCache, PipelineDescriptor},
        sync_world::MainEntity,
        view::{ExtractedView, visibility::RenderVisibleEntities},
    },
};
use std::sync::{Arc, Mutex};
#[derive(Resource, Default)]
pub struct Diagnostics(pub bool);
#[derive(Resource)]
pub struct EntryRadius(pub i32);
impl Default for EntryRadius {
    fn default() -> Self {
        Self(3)
    }
}
/// A world model that must be drawable in the opening view.
#[derive(Component)]
pub(crate) struct EntryScene;

#[derive(Clone, PartialEq)]
struct Target {
    entity: Entity,
    mesh: AssetId<Mesh>,
    material: UntypedAssetId,
}

fn target<M: Material>(
    entity: Entity,
    meshes: &Query<(&Mesh3d, &MeshMaterial3d<M>)>,
) -> Option<Target> {
    let (mesh, material) = meshes.get(entity).ok()?;
    Some(Target {
        entity,
        mesh: mesh.id(),
        material: material.id().untyped(),
    })
}

#[derive(Clone, Default, serde::Serialize)]
pub struct Status {
    pub light_chunks: usize,
    pub required_light_chunks: usize,
    pub epoch: u64,
    pub cpu_ready: bool,
    pub total_meshes: usize,
    pub required_meshes: usize,
    pub gpu_meshes: usize,
    pub instances: usize,
    pub view_found: bool,
    pub material_ready: bool,
    pub visible_meshes: usize,
    pub ready_pipelines: usize,
    pub missing_pipelines: usize,
    pub pending_render_pipelines: usize,
    pub pending_compute_pipelines: usize,
    pub pending_labels: Vec<String>,
    pub errors: Vec<String>,
    pub ready: bool,
}
#[derive(Resource, Clone, Default, ExtractResource)]
#[extract_app(RenderApp)]
pub struct Bridge {
    light_chunks: usize,
    required_light_chunks: usize,
    active: bool,
    epoch: u64,
    cpu_ready: bool,
    total_meshes: usize,
    camera: Option<Entity>,
    targets: Vec<Target>,
    feedback: Arc<Mutex<Status>>,
}
impl Bridge {
    /// Reject feedback already in flight when leaving or replacing a world.
    pub fn invalidate(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.active = false;
        self.cpu_ready = false;
        self.targets.clear();
    }
    pub fn status(&self) -> Status {
        let mut report = match self.feedback.lock() {
            Ok(report) => report.clone(),
            Err(_) => {
                // A partially written render acknowledgement must never
                // release the loading screen. A complete publication repairs it.
                return Status {
                    epoch: self.epoch,
                    errors: vec!["Render readiness feedback was interrupted".into()],
                    ..default()
                };
            }
        };
        report.ready &= self.active && self.cpu_ready && report.epoch == self.epoch;
        report
    }
    fn publish(&self, report: Status) {
        let mut feedback = self
            .feedback
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *feedback = report;
        // Only a complete replacement is trusted after interrupted publication.
        self.feedback.clear_poison();
    }
    /// Loading must not display the previous world's completed mesh counters.
    /// Keep status()'s raw epoch for diagnostics of late render acknowledgements.
    pub fn loading_status(&self) -> Status {
        let report = self.status();
        if !self.active || report.epoch != self.epoch {
            return Status {
                epoch: self.epoch,
                ..Default::default()
            };
        }
        report
    }
}
pub struct ReadyPlugin;
impl Plugin for ReadyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Bridge>()
            .init_resource::<Diagnostics>()
            .init_resource::<EntryRadius>()
            .add_plugins(ExtractResourcePlugin::<Bridge>::default())
            .add_systems(PostUpdate, request);
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.add_systems(Render, acknowledge.in_set(RenderSystems::Cleanup));
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "world entry resources and draw targets"
)]
fn request(
    mut bridge: ResMut<Bridge>,
    game: Res<Session>,
    client: Res<Client>,
    scene: Option<Res<Landscape>>,
    world: Res<Terrain>,
    camera: Option<Single<Entity, With<Player>>>,
    chunks: Query<(&Mesh3d, &MeshMaterial3d<TerrainMaterial>)>,
    models: Query<(&Mesh3d, &MeshMaterial3d<FogMaterial>)>,
    roots: Query<(Entity, &WorldAssetRoot), With<EntryScene>>,
    children: Query<&Children>,
    assets: Res<AssetServer>,
    diagnostics: Res<Diagnostics>,
    entry_radius: Res<EntryRadius>,
    options: Res<sc_client::options::Options>,
    images: Res<Assets<Image>>,
    atlas: Option<Res<crate::world_texture::WorldAtlas>>,
) {
    let active =
        client.connected && game.started && (diagnostics.0 || game.page == Page::Loading);
    if !active {
        if bridge.active {
            bridge.invalidate();
        }
        return;
    }
    let (Some(scene), Some(camera), Some(atlas)) = (scene, camera, atlas) else {
        return;
    };
    let Some(avatar) = client.avatar else {
        return;
    };
    let center = sc_world::terrain::key(avatar.eye.floor().as_ivec3());
    let y = (avatar.eye.y as i32).clamp(0, sc_core::WORLD_HEIGHT - 1);
    let mut targets = Vec::new();
    let entry_radius = entry_radius.0.min(options.mesh_radius(&client));
    let required = ((entry_radius * 2 + 1) * (entry_radius * 2 + 1)) as usize;
    let mut cpu_ready = scene.meshes.len() >= required;
    let loading = game.page == Page::Loading;
    let radius = if loading { entry_radius } else { 1 };
    bridge.required_light_chunks = ((radius * 2 + 1) * (radius * 2 + 1)) as usize;
    bridge.light_chunks = 0;
    for z in -radius..=radius {
        for x in -radius..=radius {
            let k = center + IVec2::new(x, z);
            if world.chunks.get(&k).is_some_and(|c| c.light.is_some())
                && (!loading || world.lights.contains_key(&k))
                && !world.mesh_pending(k)
            {
                bridge.light_chunks += 1;
            }
        }
    }
    cpu_ready &= bridge.light_chunks == bridge.required_light_chunks
        && images
            .get(&atlas.image)
            .is_some_and(|image| image.texture_descriptor.size.width >= 32);
    let chunk = |entity| target(entity, &chunks);
    for z in -1..=1 {
        for x in -1..=1 {
            let k = center + IVec2::new(x, z);
            cpu_ready &= scene.meshes.contains_key(&k);
            for entity in scene.entities(k) {
                if let Some(mesh) = chunk(entity) {
                    targets.push(mesh);
                } else {
                    cpu_ready = false;
                }
            }
            // A GPU-ready mesh built before its first light packet is still
            // black. Keep the loading screen until lit geometry is uploaded.
            cpu_ready &= world
                .chunks
                .get(&k)
                .is_some_and(|c| c.known(y) && c.light.is_some())
                && !world.mesh_pending(k);
        }
    }
    if loading {
        for (root, asset) in &roots {
            // A failed optional model cannot become ready. Let the world open without it.
            if let Some((scene, direct, recursive)) = assets.get_load_states(asset.id())
                && (scene.is_failed() || direct.is_failed() || recursive.is_failed())
            {
                continue;
            }
            let before = targets.len();
            targets.extend(
                children.iter_descendants(root).filter_map(|e| target(e, &models)),
            );
            cpu_ready &= assets.is_loaded_with_dependencies(asset.id()) && targets.len() > before;
        }
    }
    let view = Some(*camera);
    if bridge.active != active
        || bridge.camera != view
        || bridge.targets != targets
        || bridge.cpu_ready != cpu_ready
    {
        bridge.epoch = bridge.epoch.wrapping_add(1);
        bridge.active = active;
        bridge.camera = view;
        bridge.targets = targets;
        bridge.cpu_ready = cpu_ready;
    }
    bridge.total_meshes = scene.meshes.len();
}
#[expect(
    clippy::too_many_arguments,
    reason = "read-only render resource readiness"
)]
fn acknowledge(
    bridge: Res<Bridge>,
    meshes: Res<RenderAssets<RenderMesh>>,
    allocator: Res<MeshAllocator>,
    instances: Res<RenderMeshInstances>,
    materials: Res<ErasedRenderAssets<PreparedMaterial>>,
    material_instances: Res<RenderMaterialInstances>,
    pipelines: Res<SpecializedMaterialPipelineCache>,
    cache: Res<PipelineCache>,
    views: Query<(&ExtractedView, &RenderVisibleEntities)>,
) {
    if !bridge.active {
        return;
    }
    let mut report = Status {
        light_chunks: bridge.light_chunks,
        required_light_chunks: bridge.required_light_chunks,
        epoch: bridge.epoch,
        cpu_ready: bridge.cpu_ready,
        total_meshes: bridge.total_meshes,
        required_meshes: bridge.targets.len(),
        ..default()
    };
    // Material specialization alone does not mean meshes can draw: Bevy's GPU
    // uniform allocation, bin unpacking and indirect-parameter compute passes
    // also return early while their pipelines compile. Wait for the currently
    // queued renderer work, retaining the normal CPU fallback on other devices.
    pending_pipelines(cache.pipelines(), &mut report);
    report.material_ready = bridge
        .targets
        .iter()
        .all(|target| materials.get(target.material).is_some());
    for target in &bridge.targets {
        if meshes.get(target.mesh).is_some_and(|mesh| {
            mesh.vertex_count == 0 || allocator.mesh_slabs(&target.mesh).is_some()
        }) {
            report.gpu_meshes += 1;
        }
        let entity = MainEntity::from(target.entity);
        if instances.mesh_asset_id(entity) == Some(target.mesh)
            && material_instances
                .instances
                .get(&entity)
                .is_some_and(|m| m.asset_id == target.material)
        {
            report.instances += 1;
        }
    }
    if let Some((view, visible)) = views.iter().find(|(view, _)| {
        Some(view.retained_view_entity.main_entity) == bridge.camera.map(MainEntity::from)
    }) {
        report.view_found = true;
        if let Some(entities) = visible.get::<Mesh3d>() {
            for (_, entity) in entities.iter_visible() {
                let Some(target) = bridge
                    .targets
                    .iter()
                    .find(|target| MainEntity::from(target.entity) == *entity)
                else {
                    continue;
                };
                // An empty chunk has no draw call and no pipeline to wait for.
                if meshes
                    .get(target.mesh)
                    .is_some_and(|mesh| mesh.vertex_count == 0)
                {
                    continue;
                }
                report.visible_meshes += 1;
                if instances.mesh_asset_id(*entity) != Some(target.mesh)
                    || !material_instances
                        .instances
                        .get(entity)
                        .is_some_and(|m| m.asset_id == target.material)
                {
                    report.missing_pipelines += 1;
                    continue;
                }
                if let Some(id) = pipelines
                    .get(&view.retained_view_entity)
                    .and_then(|p| p.get(entity))
                {
                    if cache.get_render_pipeline(*id).is_some() {
                        report.ready_pipelines += 1;
                    } else {
                        report.missing_pipelines += 1;
                        if let CachedPipelineState::Err(error) =
                            cache.get_render_pipeline_state(*id)
                        {
                            report.errors.push(error.to_string());
                        }
                    }
                } else {
                    report.missing_pipelines += 1;
                }
            }
        }
    }
    report.ready = report.cpu_ready
        && report.gpu_meshes == report.required_meshes
        && report.material_ready
        && report.view_found
        && report.missing_pipelines == 0
        && report.pending_render_pipelines == 0
        && report.pending_compute_pipelines == 0
        && report.errors.is_empty();
    bridge.publish(report);
}

fn pending_pipelines<'a>(pipelines: impl Iterator<Item = &'a CachedPipeline>, report: &mut Status) {
    for pipeline in pipelines {
        let (compute, label) = match &pipeline.descriptor {
            PipelineDescriptor::RenderPipelineDescriptor(d) => (false, d.label.as_deref()),
            PipelineDescriptor::MeshPipelineDescriptor(d) => (false, d.label.as_deref()),
            PipelineDescriptor::ComputePipelineDescriptor(d) => (true, d.label.as_deref()),
        };
        match &pipeline.state {
            CachedPipelineState::Ok(_) => {}
            CachedPipelineState::Err(error) => report.errors.push(error.to_string()),
            CachedPipelineState::Queued | CachedPipelineState::Creating(_) => {
                if compute {
                    report.pending_compute_pipelines += 1;
                } else {
                    report.pending_render_pipelines += 1;
                }
                report
                    .pending_labels
                    .push(label.unwrap_or("unlabelled pipeline").to_owned());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interrupted_render_feedback_requires_a_complete_current_epoch_publication() {
        let bridge = Bridge {
            active: true,
            cpu_ready: true,
            epoch: 7,
            ..default()
        };
        let interrupted = bridge.clone();
        assert!(
            std::thread::spawn(move || {
                let mut feedback = interrupted.feedback.lock().unwrap();
                feedback.ready = true;
                panic!("interrupted acknowledgement");
            })
            .join()
            .is_err()
        );
        let status = bridge.status();
        assert!(!status.ready);
        assert_eq!(status.errors.len(), 1);
        bridge.publish(Status {
            epoch: 6,
            ready: true,
            ..default()
        });
        assert!(
            !bridge.status().ready,
            "old acknowledgement cannot release loading"
        );
        bridge.publish(Status {
            epoch: 7,
            ready: true,
            ..default()
        });
        assert!(bridge.status().ready);
        assert!(bridge.status().errors.is_empty());
    }
    #[test]
    fn pipeline_probe_includes_compute_work_needed_before_mesh_draws() {
        use bevy::render::render_resource::{ComputePipelineDescriptor, RenderPipelineDescriptor};
        let pipelines = [
            CachedPipeline {
                descriptor: PipelineDescriptor::ComputePipelineDescriptor(Box::new(
                    ComputePipelineDescriptor {
                        label: Some("mesh uniform allocation".into()),
                        ..default()
                    },
                )),
                state: CachedPipelineState::Queued,
            },
            CachedPipeline {
                descriptor: PipelineDescriptor::RenderPipelineDescriptor(Box::new(
                    RenderPipelineDescriptor {
                        label: Some("terrain".into()),
                        ..default()
                    },
                )),
                state: CachedPipelineState::Queued,
            },
        ];
        let mut report = Status::default();
        pending_pipelines(pipelines.iter(), &mut report);
        assert_eq!(
            (
                report.pending_compute_pipelines,
                report.pending_render_pipelines
            ),
            (1, 1)
        );
        assert_eq!(
            report.pending_labels,
            ["mesh uniform allocation", "terrain"]
        );
    }
    /// The render thread can finish an old extraction after the main world has
    /// already been replaced. Its Arc stays alive; its readiness must not.
    #[test]
    fn in_flight_ack_cannot_release_a_replaced_world() {
        let mut bridge = Bridge {
            active: true,
            cpu_ready: true,
            epoch: 7,
            ..default()
        };
        let extracted = bridge.clone();
        let (send, receive) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || {
            receive.recv().unwrap();
            *extracted.feedback.lock().unwrap() = Status {
                epoch: extracted.epoch,
                cpu_ready: true,
                ready: true,
                ..default()
            };
        });
        bridge.invalidate();
        bridge.active = true;
        bridge.cpu_ready = true;
        send.send(()).unwrap();
        thread.join().unwrap();
        assert_eq!(bridge.status().epoch, 7);
        assert_eq!(bridge.loading_status().epoch, 8);
        assert!(!bridge.loading_status().cpu_ready);
        assert!(
            !bridge.status().ready,
            "late old-world render completion released the new view"
        );
        *bridge.feedback.lock().unwrap() = Status {
            epoch: bridge.epoch,
            cpu_ready: true,
            ready: true,
            ..default()
        };
        assert!(bridge.status().ready);
        bridge.cpu_ready = false;
        assert!(
            !bridge.status().ready,
            "new dirty terrain must revoke the previous acknowledgement"
        );
    }
}
