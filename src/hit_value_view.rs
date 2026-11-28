//! Original glyph quads in world space; presentation cannot modify authority state.
use crate::{
    Player, Session,
    hit_values::{self, Particle},
};
use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::render_resource::{
        AsBindGroup, CompareFunction, RenderPipelineDescriptor, SpecializedMeshPipelineError,
    },
};
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct FontExtension {
    #[uniform(100)]
    pub padding: Vec4,
}
pub type FontMaterial = ExtendedMaterial<StandardMaterial, FontExtension>;
impl MaterialExtension for FontExtension {
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &bevy::mesh::MeshVertexBufferLayoutRef,
        _: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(depth) = descriptor.depth_stencil.as_mut() {
            depth.depth_write_enabled = Some(false);
            depth.depth_compare = Some(CompareFunction::Always);
        }
        Ok(())
    }
}
#[derive(Component)]
pub struct Glyphs;
#[derive(Resource, Default)]
pub struct Presentation {
    pub received: usize,
    pub visible_glyphs: usize,
    pub observations: Vec<serde_json::Value>,
    particles: Vec<Particle>,
    clock: Option<f64>,
    mesh: Option<Handle<Mesh>>,
    material: Option<Handle<FontMaterial>>,
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w> {
    game: Res<'w, Session>,
    client: ResMut<'w, crate::client::Client>,
    assets: Res<'w, AssetServer>,
    display: ResMut<'w, Presentation>,
}
pub fn update(
    mut commands: Commands,
    view: View,
    camera: Single<&Transform, With<Player>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<FontMaterial>>,
) {
    let View {
        game,
        mut client,
        assets,
        mut display,
    } = view;
    let dt = display
        .clock
        .map_or(0., |t| (game.game_time - t).max(0.) as f32);
    display.clock = Some(game.game_time);
    if dt > 0. {
        display.particles.retain_mut(|p| !p.simulate(dt));
    }
    for event in std::mem::take(&mut client.hit_values) {
        display.received += 1;
        let age = (game.game_time - event.at).max(0.) as f32;
        let mut p = Particle::new(event);
        if age > 0. {
            p.simulate(age);
        }
        if display.observations.len() < 40 {
            display.observations.push(serde_json::json!({"text":p.text,"position":p.position.to_array(),"velocity":p.velocity.to_array(),"ttl":p.ttl}));
        }
        display.particles.push(p);
    }
    let mut vertices =
        hit_values::vertices(&display.particles, camera.translation, *camera.forward());
    display.visible_glyphs = vertices.len() / 4;
    if vertices.is_empty() {
        vertices = (0..4)
            .map(|_| crate::sky_parity::Vertex {
                p: [0.; 3],
                uv: [0.; 2],
                color: [0; 4],
            })
            .collect();
    }
    if display.material.is_none() {
        let texture = assets
            .load_builder()
            .with_settings(|settings: &mut bevy::image::ImageLoaderSettings| {
                settings.sampler = bevy::image::ImageSampler::linear()
            })
            .load("imported/Fonts/Pericles18.png");
        let material = materials.add(FontMaterial {
            base: StandardMaterial {
                base_color_texture: Some(texture),
                unlit: true,
                fog_enabled: false,
                alpha_mode: AlphaMode::Premultiplied,
                cull_mode: None,
                ..default()
            },
            extension: default(),
        });
        let mesh = meshes.add(crate::block_debris_view::vertices_mesh(
            &vertices,
            *camera.forward(),
        ));
        commands.spawn((
            Name::new("Original floating hit values"),
            Glyphs,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::default(),
            bevy::camera::visibility::NoFrustumCulling,
        ));
        display.mesh = Some(mesh);
        display.material = Some(material);
    }
    if let Some(mesh) = &display.mesh {
        meshes
            .insert(
                mesh.id(),
                crate::block_debris_view::vertices_mesh(&vertices, *camera.forward()),
            )
            .unwrap();
    }
}
