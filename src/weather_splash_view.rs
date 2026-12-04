//! Source rain/snow impact pools and depth-writing premultiplied particle material.
use crate::{Player, Session, weather_splash::Pool};
use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};
pub type SplashMaterial = ExtendedMaterial<StandardMaterial, SplashExtension>;
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct SplashExtension {
    #[uniform(100)]
    pub settings: Vec4,
    #[uniform(101)]
    pub fog: crate::air_fog_view::Uniform,
    pub fixed: bool,
}
impl MaterialExtension for SplashExtension {
    fn fragment_shader() -> ShaderRef {
        "shaders/weather_splash.wesl".into()
    }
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
            depth.depth_write_enabled = Some(true);
        }
        Ok(())
    }
}
pub fn material(texture: Option<Handle<Image>>) -> SplashMaterial {
    particle_material(crate::weather_view::shaft_material(texture))
}
pub fn particle_material(mut base: StandardMaterial) -> SplashMaterial {
    base.fog_enabled = true;
    SplashMaterial {
        base,
        extension: Default::default(),
    }
}
pub fn item_material(base: StandardMaterial) -> SplashMaterial {
    let mut m = particle_material(base);
    m.base.fog_enabled = false;
    m
}
pub fn cracks_material(base: StandardMaterial) -> SplashMaterial {
    let mut m = particle_material(base);
    m.extension.settings.x = 0.5;
    m
}
#[derive(Resource)]
pub struct Presentation {
    pub pools: [Pool; 2],
    meshes: Vec<Handle<Mesh>>,
    entities: Vec<Entity>,
    pub vertices: [usize; 2],
    pub dropped_nonfinite_quads: usize,
    pub impact_totals: [usize; 2],
}
impl Default for Presentation {
    fn default() -> Self {
        Self {
            pools: [Pool::new(false, 43), Pool::new(true, 44)],
            meshes: Vec::new(),
            entities: Vec::new(),
            vertices: [0; 2],
            dropped_nonfinite_quads: 0,
            impact_totals: [0; 2],
        }
    }
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w> {
    time: Res<'w, Time>,
    game: Res<'w, Session>,
    world: Res<'w, crate::terrain::Terrain>,
    shafts: Res<'w, crate::weather_view::Presentation>,
    display: ResMut<'w, Presentation>,
    assets: Res<'w, AssetServer>,
}
pub fn update(
    mut commands: Commands,
    view: View,
    camera: Single<&Transform, With<Player>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SplashMaterial>>,
) {
    let View {
        time,
        game,
        world,
        shafts,
        mut display,
        assets,
    } = view;
    if display.entities.is_empty() {
        display.pools = [
            Pool::new(false, world.seed.wrapping_add(1)),
            Pool::new(true, world.seed.wrapping_add(2)),
        ];
        for name in ["RainSplashParticle", "SnowParticle"] {
            let handle = meshes.add(crate::weather_view::mesh(Vec::new(), 1));
            let mat = materials.add(material(Some(
                assets.load(format!("imported/Textures/{name}.png")),
            )));
            let entity = commands
                .spawn((
                    Mesh3d(handle.clone()),
                    MeshMaterial3d(mat),
                    Transform::IDENTITY,
                    Visibility::Hidden,
                ))
                .id();
            display.meshes.push(handle);
            display.entities.push(entity);
        }
    }
    if !crate::weather_view::visible(&game) {
        for e in &display.entities {
            commands.entity(*e).insert(Visibility::Hidden);
        }
        return;
    }
    // Original Weather.Load inserts impact pools before shaft systems. They
    // simulate before the current frame's shaft impacts are added and drawn.
    if crate::weather_view::animate(&game) {
        for pool in &mut display.pools {
            pool.simulate(time.delta_secs());
        }
    }
    let shade = (255. * (0.15 + 0.85 * game.environment.sky)) as u8;
    for s in &shafts.splash_events {
        let kind = s.kind as usize;
        display.pools[kind].add(
            s.value,
            s.position,
            s.size,
            [shade, shade, shade, 255],
            i32::from(s.slot),
        );
        display.impact_totals[kind] += 1;
    }
    for i in 0..2 {
        let raw = display.pools[i].vertices(*camera.forward());
        let mut vertices = Vec::new();
        for quad in raw.chunks_exact(4) {
            if quad.iter().all(|v| v.p.iter().all(|x| x.is_finite())) {
                vertices.extend_from_slice(quad);
            } else {
                display.dropped_nonfinite_quads += 1;
            }
        }
        display.vertices[i] = vertices.len();
        commands
            .entity(display.entities[i])
            .insert(if vertices.is_empty() {
                Visibility::Hidden
            } else {
                Visibility::Visible
            });
        if !vertices.is_empty()
            && let Some(mut mesh) = meshes.get_mut(&display.meshes[i])
        {
            *mesh = crate::weather_view::mesh(vertices, 1);
        }
    }
}
impl Presentation {
    pub fn report(&self) -> serde_json::Value {
        serde_json::json!({"vertices":self.vertices,"impact_totals":self.impact_totals,"active_particles":self.pools.each_ref().map(|p|p.particles.iter().filter(|p|p.active).count()),"dropped_nonfinite_quads":self.dropped_nonfinite_quads})
    }
}

/// End the view lifetime before a different world can reuse its IDs.
pub fn clear(world: &mut World) {
    let old = world.remove_resource::<Presentation>().unwrap_or_default();
    for entity in old.entities {
        world.despawn(entity);
    }
    world.insert_resource(Presentation::default());
}
