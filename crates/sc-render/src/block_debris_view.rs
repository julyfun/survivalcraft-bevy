//! Client-only fragments from server emissions, using the read-only terrain replica.
use sc_client::{
    Player,
    Session,
};
use sc_world::{
    block_debris::{Emission, Particle, Pool},
    protocol::{DT, HZ},
};
use crate::weather_splash_view::SplashMaterial;
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use std::collections::BTreeMap;

const STEP: f64 = 1. / HZ;

struct System {
    pool: Pool,
    previous: Vec<Particle>,
    accumulator: f64,
    mesh: Handle<Mesh>,
    entity: Entity,
}
impl System {
    fn new(
        mut pool: Pool,
        mesh: Handle<Mesh>,
        entity: Entity,
        mut ray: impl FnMut(Vec3, Vec3) -> Option<usize>,
    ) -> Self {
        let previous = pool.particles.clone();
        pool.simulate(DT, &mut ray);
        Self {
            pool,
            previous,
            accumulator: 0.,
            mesh,
            entity,
        }
    }

    fn step(&mut self, dt: f32, mut ray: impl FnMut(Vec3, Vec3) -> Option<usize>) -> bool {
        self.accumulator += f64::from(dt);
        while self.accumulator >= STEP {
            self.accumulator -= STEP;
            self.previous.clone_from(&self.pool.particles);
            if self.pool.simulate(DT, &mut ray) {
                return true;
            }
        }
        false
    }

    fn alpha(&self) -> f32 {
        (self.accumulator / STEP).clamp(0., 1.) as f32
    }
}
#[derive(Component)]
pub struct Fragments;
#[derive(Resource, Default)]
pub struct Presentation {
    pub pending: Vec<Emission>,
    systems: BTreeMap<u64, System>,
    material: Option<Handle<SplashMaterial>>,
    last: u64,
    clock: Option<f64>,
    pub received: usize,
    pub created_particles: usize,
    pub partial_hits: usize,
    pub partial_particles: usize,
    pub completed_breaks: usize,
    pub completed_particles: usize,
}
fn normalized(v: Vec3) -> Vec3 {
    let length = f64::from(v.x * v.x + v.y * v.y + v.z * v.z).sqrt() as f32;
    if length > 0. {
        v * (1. / length)
    } else {
        Vec3::X
    }
}
fn lerp_color(a: [u8; 4], b: [u8; 4], alpha: f32) -> [u8; 4] {
    std::array::from_fn(|i| {
        (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * alpha)
            .round()
            .clamp(0., 255.) as u8
    })
}
fn vertices_between(
    previous: &[Particle],
    next: &[Particle],
    alpha: f32,
    direction: Vec3,
) -> Vec<sc_core::Vertex> {
    let right = normalized(direction.cross(Vec3::Y));
    let up = normalized(right.cross(direction));
    let mut output = Vec::new();
    for (prev, curr) in previous.iter().zip(next) {
        if !prev.active {
            continue;
        }
        let center = Vec3::from_array(prev.position).lerp(Vec3::from_array(curr.position), alpha);
        let color = if alpha == 0. {
            prev.color
        } else {
            let target = if curr.active { curr.color } else { [0; 4] };
            lerp_color(prev.color, target, alpha)
        };
        let r = right * prev.size;
        let u = up * prev.size;
        let positions = [
            center + (-r - u),
            center + (r - u),
            center + (r + u),
            center + (-r + u),
        ];
        let x = (prev.slot % 32) as f32;
        let y = (prev.slot / 32) as f32;
        for (point, uv) in
            positions
                .into_iter()
                .zip([[x, y + 1.], [x + 1., y + 1.], [x + 1., y], [x, y]])
        {
            output.push(sc_core::Vertex {
                p: point.to_array(),
                uv: uv.map(|v| v * (1. / 32.)),
                color,
            });
        }
    }
    output
}
pub fn vertices(pool: &Pool, direction: Vec3) -> Vec<sc_core::Vertex> {
    vertices_between(&pool.particles, &pool.particles, 0., direction)
}
fn mesh_at(system: &System, direction: Vec3) -> Mesh {
    let v = vertices_between(
        &system.previous,
        &system.pool.particles,
        system.alpha(),
        direction,
    );
    vertices_mesh(&v, direction)
}
pub fn vertices_mesh(v: &[sc_core::Vertex], direction: Vec3) -> Mesh {
    let indices: Vec<u32> = (0..v.len() as u32 / 4)
        .flat_map(|i| [4 * i, 4 * i + 1, 4 * i + 2, 4 * i + 2, 4 * i + 3, 4 * i])
        .collect();
    let normal = (-direction).to_array();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        v.iter().map(|p| p.p).collect::<Vec<_>>(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_UV_0,
        v.iter().map(|p| p.uv).collect::<Vec<_>>(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![normal; v.len()])
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_COLOR,
        v.iter()
            .map(|p| {
                let c = Color::srgba_u8(p.color[0], p.color[1], p.color[2], p.color[3]).to_linear();
                [c.red, c.green, c.blue, c.alpha]
            })
            .collect::<Vec<_>>(),
    )
    .with_inserted_indices(Indices::U32(indices))
}
#[cfg(not(target_arch = "wasm32"))]
pub fn warmup_mesh() -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.; 3]; 4])
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 0., 1.]; 4])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.; 2]; 4])
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.; 4]; 4])
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 2, 3, 0]))
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w> {
    game: Res<'w, Session>,
    world: Res<'w, sc_world::terrain::Terrain>,
    time: Res<'w, Time>,
    assets: Res<'w, AssetServer>,
    display: ResMut<'w, Presentation>,
}
pub fn update(
    mut commands: Commands,
    view: View,
    camera: Single<&Transform, With<Player>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SplashMaterial>>,
    mut previous_direction: Local<Option<Vec3>>,
) {
    let View {
        game,
        world,
        time,
        assets,
        mut display,
    } = view;
    if display.material.is_none() {
        let material = crate::weather_splash_view::particle_material(StandardMaterial {
            base_color_texture: Some(assets.load("imported/Textures/Blocks.png")),
            alpha_mode: AlphaMode::Premultiplied,
            cull_mode: None,
            perceptual_roughness: 1.,
            reflectance: 0.,
            unlit: true,
            ..default()
        });
        let material = materials.add(material);
        // Queue the actual pipeline before the first short-lived burst. This
        // transparent degenerate quad rasterizes no pixels and consumes no RNG.
        #[cfg(not(target_arch = "wasm32"))]
        commands.spawn((
            Fragments,
            Name::new("Block fragment pipeline warmup"),
            Mesh3d(meshes.add(warmup_mesh())),
            MeshMaterial3d(material.clone()),
            Transform::default(),
            bevy::camera::visibility::NoFrustumCulling,
        ));
        display.material = Some(material);
    }
    let Some(particle_material) = display.material.clone() else {
        return;
    };
    display.clock = Some(game.game_time);
    let delta = if game.world_view_animating() {
        time.delta_secs().min(0.1)
    } else {
        0.
    };
    if delta > 0. {
        display.systems.retain(|_, s| {
            if s.step(delta, |a, b| sc_world::block_debris::ray(&world, a, b)) {
                commands.entity(s.entity).despawn();
                meshes.remove(s.mesh.id());
                false
            } else {
                true
            }
        });
    }
    let direction = *camera.forward();
    let changed_direction = previous_direction.replace(direction) != Some(direction);
    if delta > 0. || changed_direction {
        for s in display.systems.values() {
            if let Some(mut geometry) = meshes.get_mut(&s.mesh) {
                *geometry = mesh_at(s, direction);
            }
        }
    }
    for event in std::mem::take(&mut display.pending) {
        if event.id <= display.last {
            continue;
        }
        display.last = event.id;
        display.received += 1;
        let center = Vec3::from_array(event.position);
        let light = neighbor_light(&world, center.floor().as_ivec3());
        let pool = Pool::new(
            event.seed,
            center,
            event.spec,
            crate::render::light_intensity(light),
        );
        display.created_particles += pool.particles.len();
        if event.spec.strength == 0.35 {
            display.partial_hits += 1;
            display.partial_particles += pool.particles.len();
        } else if event.spec.strength == 1. {
            display.completed_breaks += 1;
            display.completed_particles += pool.particles.len();
        }
        if pool.particles.is_empty() {
            continue;
        }
        let handle = meshes.add(vertices_mesh(&vertices(&pool, direction), direction));
        let material = particle_material.clone();
        let entity = commands
            .spawn((
                Fragments,
                Mesh3d(handle.clone()),
                MeshMaterial3d(material),
                Transform::default(),
                bevy::camera::visibility::NoFrustumCulling,
            ))
            .id();
        display.systems.insert(
            event.id,
            System::new(pool, handle, entity, |a, b| {
                sc_world::block_debris::ray(&world, a, b)
            }),
        );
    }
}
impl Presentation {
    pub fn active_particles(&self) -> usize {
        self.systems
            .values()
            .flat_map(|system| &system.previous)
            .filter(|particle| particle.active)
            .count()
    }

    pub fn report(&self) -> serde_json::Value {
        serde_json::json!({"received":self.received,"created_particles":self.created_particles,"partial_hits":self.partial_hits,"partial_particles":self.partial_particles,"completed_breaks":self.completed_breaks,"completed_particles":self.completed_particles,"systems":self.systems.len(),"active_particles":self.active_particles(),"clock":self.clock,"last":self.last})
    }
}

pub fn verify() -> Result<serde_json::Value, String> {
    #[derive(serde::Deserialize)]
    struct Batch {
        vertices: Vec<sc_core::Vertex>,
        indices: Vec<u32>,
        depth_write: bool,
        source_blend: i32,
        destination_blend: i32,
    }
    #[derive(serde::Deserialize)]
    struct Sample {
        direction: [f32; 3],
        steps: usize,
        particles: Vec<sc_world::block_debris::Particle>,
        batches: Vec<Batch>,
    }
    #[derive(serde::Deserialize)]
    struct Reference {
        samples: Vec<Sample>,
    }
    let data: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        &sc_core::test_fixtures::include_fixture_bytes!("blockdebris24/draw.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut total = 0;
    for (i, s) in data.samples.iter().enumerate() {
        let mut pool = Pool::new(
            42,
            Vec3::new(0.5, 65.5, 0.5),
            sc_world::block_debris::Spec {
                strength: 1.,
                scale: 0.8,
                color: [255, 128, 17, 123],
                slot: 42,
            },
            1.,
        );
        for _ in 0..s.steps {
            pool.simulate(sc_world::protocol::DT, |_, _| None);
        }
        if pool.particles != s.particles {
            differences.push(format!("draw {i} simulation"));
        }
        let v = vertices(&pool, Vec3::from_array(s.direction));
        total += v.len();
        if s.batches.len() != 1 {
            differences.push(format!("draw {i} batch count"));
            continue;
        }
        let expected = &s.batches[0];
        let indices: Vec<u32> = (0..v.len() as u32 / 4)
            .flat_map(|i| [4 * i, 4 * i + 1, 4 * i + 2, 4 * i + 2, 4 * i + 3, 4 * i])
            .collect();
        if expected.source_blend != 1
            || expected.destination_blend != 7
            || !expected.depth_write
            || expected.indices != indices
            || v.len() != expected.vertices.len()
        {
            differences.push(format!("draw {i} state/count/indices"));
        }
        for (a, b) in v.iter().zip(&expected.vertices) {
            if a.p != b.p || a.uv != b.uv || a.color != b.color {
                differences.push(format!("draw {i}: {a:?} versus {b:?}"));
                break;
            }
        }
    }
    Ok(serde_json::json!({"samples":data.samples.len(),"vertices":total,"differences":differences}))
}
fn neighbor_light_with(cell: IVec3, mut sample: impl FnMut(IVec3) -> u8) -> u8 {
    [
        IVec3::X,
        IVec3::NEG_X,
        IVec3::Y,
        IVec3::NEG_Y,
        IVec3::Z,
        IVec3::NEG_Z,
    ]
    .into_iter()
    .map(|d| sample(cell + d))
    .max()
    .unwrap_or(0)
}
fn neighbor_light(world: &sc_world::terrain::Terrain, cell: IVec3) -> u8 {
    neighbor_light_with(cell, |p| world.display_light_at(p))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_fragment_billboards_uvs_colors_and_depth() {
        let r = super::verify().unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
    #[test]
    fn neighbor_light_uses_six_face_neighbors_excluding_center() {
        let center = IVec3::new(4, 10, 4);
        let light = neighbor_light_with(center, |p| {
            if p == center {
                15
            } else if p == center + IVec3::Y {
                6
            } else {
                0
            }
        });
        assert_eq!(light, 6);
    }
    #[test]
    fn fixed_step_debris_interpolates_at_120_hz_with_refresh_rate_independent_fade() {
        let spec = sc_world::block_debris::Spec {
            strength: 1.,
            scale: 0.8,
            color: [220, 180, 140, 255],
            slot: 1,
        };
        let make = || {
            System::new(
                Pool::new(7, Vec3::new(0.5, 65.5, 0.5), spec, 1.),
                Handle::default(),
                Entity::PLACEHOLDER,
                |_, _| None,
            )
        };

        let mut at_30hz = make();
        let mut at_120hz = make();
        let mut at_irregular = make();

        // Initial rendered frame matches Pool::new exactly.
        let initial_pool = Pool::new(7, Vec3::new(0.5, 65.5, 0.5), spec, 1.);
        assert_eq!(
            vertices_between(&at_120hz.previous, &at_120hz.pool.particles, 0., Vec3::NEG_Z),
            vertices(&initial_pool, Vec3::NEG_Z),
        );

        let mut last_y =
            vertices_between(&at_120hz.previous, &at_120hz.pool.particles, 0., Vec3::NEG_Z)[0].p[1];
        // Four 120 Hz frames within a single 30 Hz DT must move every frame.
        for _ in 0..4 {
            assert!(!at_120hz.step(DT / 4., |_, _| None));
            let y = vertices_between(
                &at_120hz.previous,
                &at_120hz.pool.particles,
                at_120hz.alpha(),
                Vec3::NEG_Z,
            )[0]
            .p[1];
            assert!((y - last_y).abs() > 1e-5);
            last_y = y;
        }
        assert!(!at_30hz.step(DT, |_, _| None));

        // After 1.5 seconds (into TTL < 1 fade window), 30 Hz, 120 Hz, and irregular 0.1s steps match.
        for _ in 0..45 {
            at_30hz.step(DT, |_, _| None);
            for _ in 0..4 {
                at_120hz.step(DT / 4., |_, _| None);
            }
        }
        for _ in 0..15 {
            at_irregular.step(0.1, |_, _| None);
        }
        at_irregular.step(DT, |_, _| None);
        assert_eq!(at_30hz.previous, at_120hz.previous);
        assert_eq!(at_30hz.previous, at_irregular.previous);
        assert_eq!(
            vertices_between(
                &at_30hz.previous,
                &at_30hz.pool.particles,
                at_30hz.alpha(),
                Vec3::NEG_Z,
            ),
            vertices_between(
                &at_120hz.previous,
                &at_120hz.pool.particles,
                at_120hz.alpha(),
                Vec3::NEG_Z,
            ),
        );

        // Retires cleanly right after the final active particle dies (no extra invisible tick).
        let mut retired = false;
        for _ in 0..200 {
            if at_30hz.step(DT, |_, _| None) {
                retired = true;
                break;
            }
        }
        assert!(retired);
        assert!(at_30hz.previous.iter().all(|p| !p.active));
    }
}
