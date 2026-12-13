//! Source rain/snow impact pools and depth-writing premultiplied particle material.
use sc_client::{
    Player,
    Session,
};
use crate::{
    air_fog_view::Uniform,
    weather_splash::Pool,
};
use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::{
        render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError},
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
};
pub type SplashMaterial = ExtendedMaterial<StandardMaterial, SplashExtension>;
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
#[uniform(101, Uniform)]
pub struct SplashExtension {
    #[uniform(100)]
    pub settings: Vec4,
    pub fog: Uniform,
    #[storage(102, read_only, visibility(fragment))]
    shared_fog: Handle<ShaderBuffer>,
    pub fixed: bool,
    pub(crate) model: bool,
}
impl From<&SplashExtension> for Uniform {
    fn from(extension: &SplashExtension) -> Self {
        extension.fog.material(extension.fixed, extension.model)
    }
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
    visible: [bool; 2],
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
            visible: [false; 2],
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
    world: Res<'w, sc_world::terrain::Terrain>,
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
    if !game.world_view_visible() {
        let display = &mut *display;
        for (&e, shown) in display.entities.iter().zip(&mut display.visible) {
            if *shown {
                *shown = false;
                commands.entity(e).insert(Visibility::Hidden);
            }
        }
        return;
    }
    // Original Weather.Load inserts impact pools before shaft systems. They
    // simulate before the current frame's shaft impacts are added and drawn.
    if game.world_view_animating() {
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
        let show = !vertices.is_empty();
        if display.visible[i] != show {
            display.visible[i] = show;
            commands.entity(display.entities[i]).insert(if show {
                Visibility::Visible
            } else {
                Visibility::Hidden
            });
        }
        if show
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
