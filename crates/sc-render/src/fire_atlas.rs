//! Original world-fire atlas simulation and a clipped 32x96 Bevy render target.
use sc_client::Session;
use sc_core::noise::Random;
use bevy::{
    asset::RenderAssetUsages,
    camera::{RenderTarget, ScalingMode, visibility::RenderLayers},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::TextureFormat,
};
use serde::{Deserialize, Serialize};
// Layer 2 belongs to the wardrobe preview. Atlas sprites and its camera must
// share their own layer or fire quads also cover the player's portrait.
const ATLAS_LAYER: usize = 3;
#[derive(Clone, Default, Deserialize, Serialize)]
pub struct Particle {
    pub active: bool,
    pub position: [f32; 2],
    pub size: f32,
    pub speed: f32,
    pub slot: usize,
    pub flip_x: bool,
    pub flip_y: bool,
    pub animation: f32,
    pub ttl_nan: bool,
}
#[derive(Resource)]
pub struct Atlas {
    particles: Vec<Particle>,
    random: Random,
    generate: f32,
    target: Handle<Image>,
    material: Handle<StandardMaterial>,
    meshes: Vec<Handle<Mesh>>,
}
impl Atlas {
    fn new(seed: u32, target: Handle<Image>, material: Handle<StandardMaterial>, meshes: Vec<Handle<Mesh>>) -> Self {
        Self {
            particles: vec![Particle::default(); 200],
            random: Random::new(seed),
            generate: 0.,
            target,
            material,
            meshes,
        }
    }
    fn step(&mut self, dt: f32) {
        self.generate += 24. * dt;
        for p in &mut self.particles {
            if p.active {
                p.position[1] += p.speed * dt;
                p.animation += dt;
                p.slot = (9. * p.animation / 3.).max(0.) as usize;
                if p.slot > 8 || p.position[1] < 0. {
                    p.active = false;
                }
            } else if self.generate >= 1. {
                p.active = true;
                p.position = [32. * self.random.unit(), 112.];
                p.size = 32.;
                p.speed = -(0.75 + 0.5 * self.random.unit()) * (1.9 * 32.);
                p.animation = self.random.unit();
                self.random.unit(); // Original Lerp(+infinity,+infinity,draw) produces NaN.
                p.ttl_nan = true;
                p.flip_x = self.random.range(0, 1) == 0;
                p.flip_y = self.random.range(0, 1) == 0;
                self.generate -= 1.;
                // Original spawn keeps the slot from the previous lifetime until the next update.
            }
        }
        self.generate %= 1.;
    }
}
#[derive(Component)]
pub struct Sprite(usize);
fn quad(slot: usize) -> Mesh {
    let x = (slot % 3) as f32 / 3.;
    let y = (slot / 3) as f32 / 3.;
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![
            [-0.5, -0.5, 0.],
            [0.5, -0.5, 0.],
            [0.5, 0.5, 0.],
            [-0.5, 0.5, 0.],
        ],
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 0., 1.]; 4])
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![
            [x, y + 1. / 3.],
            [x + 1. / 3., y + 1. / 3.],
            [x + 1. / 3., y],
            [x, y],
        ],
    )
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}
#[derive(Component)]
pub struct AtlasCamera;
fn sprite_state(index: usize, p: &Particle, meshes: &[Handle<Mesh>]) -> (Transform, Visibility, Mesh3d) {
    if !p.active {
        return (Transform::default(), Visibility::Hidden, Mesh3d(meshes[0].clone()));
    }
    (
        Transform {
            translation: Vec3::new(p.position[0] - 16., 48. - p.position[1], index as f32 * 0.001),
            scale: Vec3::new(if p.flip_x { -p.size } else { p.size }, if p.flip_y { -p.size } else { p.size }, 1.),
            ..default()
        },
        Visibility::Visible,
        Mesh3d(meshes[p.slot.min(11)].clone()),
    )
}
pub fn setup(
    commands: &mut Commands,
    assets: &AssetServer,
    images: &mut Assets<Image>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> Handle<Image> {
    let target = images.add(Image::new_target_texture(
        32,
        96,
        TextureFormat::Rgba8Unorm,
        Some(TextureFormat::Rgba8UnormSrgb),
    ));
    let material = materials.add(StandardMaterial {
        base_color_texture: Some(assets.load("imported/Textures/FireParticle.png")),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        ..default()
    });
    let quad_meshes = (0..12).map(|i| meshes.add(quad(i))).collect();
    commands.insert_resource(Atlas::new(9217, target.clone(), material, quad_meshes));
    target
}
pub fn update(
    mut commands: Commands,
    mut atlas: ResMut<Atlas>,
    time: Res<Time>,
    game: Res<Session>,
    landscape: Res<crate::render::Landscape>,
    cameras: Query<Entity, With<AtlasCamera>>,
    mut sprites: Query<(Entity, &Sprite, &mut Transform, &mut Visibility, &mut Mesh3d)>,
) {
    if game.world_view_animating() {
        atlas.step(time.delta_secs().min(1.));
    }
    if !landscape.has_fire() {
        for entity in &cameras {
            commands.entity(entity).despawn();
        }
        for (entity, ..) in &sprites {
            commands.entity(entity).despawn();
        }
        return;
    }
    if cameras.is_empty() {
        commands.spawn((
            sc_client::bridge::WorldScoped,
            Camera3d::default(),
            Camera {
                order: -2,
                clear_color: Color::NONE.into(),
                ..default()
            },
            AtlasCamera,
            RenderTarget::Image(atlas.target.clone().into()),
            Projection::Orthographic(OrthographicProjection {
                scaling_mode: ScalingMode::Fixed {
                    width: 32.,
                    height: 96.,
                },
                ..OrthographicProjection::default_3d()
            }),
            Transform::from_xyz(0., 0., 100.).looking_at(Vec3::ZERO, Vec3::Y),
            Tonemapping::None,
            DebandDither::Disabled,
            Msaa::Off,
            RenderLayers::layer(ATLAS_LAYER),
        ));
    }
    if sprites.is_empty() {
        for (i, p) in atlas.particles.iter().enumerate() {
            let (transform, visibility, mesh) = sprite_state(i, p, &atlas.meshes);
            commands.spawn((
                sc_client::bridge::WorldScoped,
                Sprite(i),
                mesh,
                MeshMaterial3d(atlas.material.clone()),
                transform,
                visibility,
                RenderLayers::layer(ATLAS_LAYER),
            ));
        }
        return;
    }
    for (_, id, mut transform, mut visibility, mut mesh) in &mut sprites {
        let p = &atlas.particles[id.0];
        if !p.active {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        let (next_transform, next_visibility, next_mesh) = sprite_state(id.0, p, &atlas.meshes);
        visibility.set_if_neq(next_visibility);
        *transform = next_transform;
        *mesh = next_mesh;
    }
}
#[derive(Serialize)]
pub struct Report {
    pub frames: usize,
    pub particle_states: usize,
    pub differences: Vec<String>,
}
pub fn verify() -> Result<Report, String> {
    use std::io::Read;
    #[derive(Deserialize)]
    struct Reference {
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Frame {
        dt: f32,
        generate: f32,
        random: u64,
        particles: Vec<Particle>,
    }
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        sc_core::test_fixtures::include_fixture_bytes!("fire24/atlas.json.gz"),
    )
    .read_to_string(&mut raw)
    .map_err(|e| e.to_string())?;
    let reference: Reference = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let mut atlas = Atlas::new(42, Handle::default(), Handle::default(), Vec::new());
    let mut report = Report {
        frames: 0,
        particle_states: 0,
        differences: Vec::new(),
    };
    for f in reference.frames {
        atlas.step(f.dt);
        report.frames += 1;
        report.particle_states += f.particles.len();
        let equal = atlas.particles.iter().zip(&f.particles).all(|(a, b)| {
            a.active == b.active
                && a.position == b.position
                && a.size == b.size
                && a.speed == b.speed
                && a.slot == b.slot
                && a.flip_x == b.flip_x
                && a.flip_y == b.flip_y
                && a.animation == b.animation
                && a.ttl_nan == b.ttl_nan
        });
        if (!equal || atlas.generate != f.generate || atlas.random.state() != f.random)
            && report.differences.len() < 10
        {
            report.differences.push(format!("frame {}", report.frames));
        }
    }
    Ok(report)
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_fire_atlas_animation() {
        let r = super::verify().unwrap();
        std::fs::write(
            sc_core::test_fixtures::workspace_path("validation/fire24-atlas-report.json"),
            serde_json::to_vec_pretty(&r).unwrap(),
        )
        .unwrap();
        assert!(r.differences.is_empty(), "{:?}", r.differences);
    }
}
