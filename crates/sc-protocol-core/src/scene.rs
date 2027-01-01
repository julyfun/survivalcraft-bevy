use bevy::{
    gltf::GltfAssetLabel,
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};
use sc_client::bridge::WorldScoped;
use sc_client::client::Client;
use sc_render::render::layers::SurfaceLayers;
use sc_world::protocol_core::CABINET;

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Boundary {
    #[uniform(0)]
    center: Vec4,
    #[uniform(0)]
    half: Vec4,
    #[texture(1)]
    #[sampler(2)]
    glyph: Handle<Image>,
}

impl Material for Boundary {
    fn fragment_shader() -> ShaderRef {
        "shaders/protocol_boundary.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(
        _: &MaterialPipeline,
        desc: &mut RenderPipelineDescriptor,
        _: &bevy::mesh::MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        desc.primitive.cull_mode = None;
        Ok(())
    }
}

#[derive(Component)]
struct Model([i32; 3]);

pub fn install(app: &mut App) {
    app.world_mut()
        .resource_mut::<SurfaceLayers>()
        .register_scene_value(CABINET);
    app.add_plugins(MaterialPlugin::<Boundary>::default())
        .add_systems(
            Update,
            sync.after(sc_client::client::receive)
                .run_if(sc_client::bridge::world_active),
        );
}

fn sync(
    mut commands: Commands,
    client: Res<Client>,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<Boundary>>,
    models: Query<(Entity, &Model)>,
    mut walls: Query<(
        &ChildOf,
        &mut Visibility,
        &mut Transform,
        &MeshMaterial3d<Boundary>,
    )>,
) {
    let cabinets = &client.protocols.cabinets;
    for (entity, model) in &models {
        if !cabinets.iter().any(|c| c.cell == model.0) {
            commands.entity(entity).despawn();
        }
    }
    for cabinet in cabinets {
        let visibility = if cabinet.enabled {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if let Some((id, _)) = models.iter().find(|(_, model)| model.0 == cabinet.cell) {
            for (parent, mut wall, mut t, material) in &mut walls {
                if parent.parent() == id {
                    wall.set_if_neq(visibility);
                    let size = 2. * cabinet.half();
                    if t.scale != size
                        && let Some(mut mat) = mats.get_mut(material)
                    {
                        t.scale = size;
                        mat.half = cabinet.half().extend(0.);
                    }
                }
            }
            continue;
        }
        commands
            .spawn((
                WorldScoped,
                Model(cabinet.cell),
                WorldAssetRoot(
                    assets.load(GltfAssetLabel::Scene(0).from_asset("protocol/core.glb")),
                ),
                Transform::from_translation(cabinet.origin()),
            ))
            .with_child((
                Mesh3d(meshes.add(Cuboid::from_size(Vec3::ONE))),
                MeshMaterial3d(mats.add(Boundary {
                    center: cabinet.center().extend(0.),
                    half: cabinet.half().extend(0.),
                    glyph: assets.load("protocol/reload.png"),
                })),
                Transform::from_translation(cabinet.center() - cabinet.origin())
                    .with_scale(2. * cabinet.half()),
                visibility,
            ));
    }
}
