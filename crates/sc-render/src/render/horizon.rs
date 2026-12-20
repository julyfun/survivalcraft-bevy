//! Seed-derived height rings. All samples live on the generator's world grid.
use super::Landscape;
use crate::air_fog_view::{self, FogMaterial};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, futures::check_ready},
};
use sc_client::{Player, client::Client, options::Options};
use sc_core::noise::Geography;
use sc_world::{
    horizon::{HorizonSettings, SeedDistance, sample},
    terrain::Terrain,
};

pub(crate) fn backdrop(distance: f32) -> f32 {
    (1.1 * distance / crate::air_fog::HORIZON_VERTICAL).max(4096.)
}

pub(crate) fn far(distance: f32) -> f32 {
    1.15 * backdrop(distance)
}

#[derive(Clone, Copy, PartialEq)]
enum Hole {
    Voxels(i32),
    Finer(IVec2),
}

#[derive(Clone, Copy, PartialEq)]
struct Ring {
    center: IVec2,
    half: i32,
    step: i32,
    hole: Hole,
}

fn rings(
    eye: Vec2,
    near: i32,
    settings: HorizonSettings<SeedDistance>,
) -> impl Iterator<Item = Ring> + Clone {
    let (half, mut step) = settings.quality.grid();
    while half * step < near {
        step *= 2;
    }
    // Snapping to the coarser grid can shift the square by one step.
    let mut last = step;
    while (half - 1) * last < settings.distance as i32 {
        last *= 2;
    }
    let mut hole = Hole::Voxels((near - 12 - 2 * step).max(0));
    std::iter::from_fn(move || {
        if step > last {
            return None;
        }
        let center = (eye / (2 * step) as f32).round().as_ivec2() * (2 * step);
        let ring = Ring {
            center,
            half,
            step,
            hole,
        };
        hole = Hole::Finer(center);
        step *= 2;
        Some(ring)
    })
}

// Only carve into the contiguous disk of meshed chunks. Chunk visibility
// uses center distance, so the hole also reserves a half-diagonal (12 m).
fn voxel_radius(eye: Vec2, radius: i32, ready: impl Fn(IVec2) -> bool) -> i32 {
    let center = (eye / 16.).floor().as_ivec2();
    if !ready(center) {
        return 0;
    }
    let mut limit = (radius * 16).pow(2) as f32;
    for z in -radius..=radius {
        for x in -radius..=radius {
            let key = center + IVec2::new(x, z);
            let distance = eye.distance_squared((key * 16 + IVec2::splat(8)).as_vec2());
            if distance < limit && !ready(key) {
                limit = distance;
            }
        }
    }
    // Snap down to avoid rebuilding the inner ring on every step.
    limit.sqrt() as i32 / 16 * 16
}

impl Ring {
    fn mesh(self, geo: &Geography, flat: bool) -> Mesh {
        let half = self.half;
        let side = (2 * half + 1) as usize;
        let mut positions = Vec::with_capacity(side * side);
        let mut colors = Vec::with_capacity(side * side);
        let mut indices = Vec::with_capacity(6 * side * side);
        for z in -half..=half {
            for x in -half..=half {
                let offset = IVec2::new(x, z) * self.step;
                let p = self.center + offset;
                let i = positions.len() as u16;
                let (height, color) = sample(geo, flat, p);
                positions.push([offset.x as f32, height, offset.y as f32]);
                colors.push(color);
                if x == half || z == half {
                    continue;
                }
                let inside = match self.hole {
                    Hole::Voxels(radius) => {
                        (offset.as_vec2() + Vec2::splat(self.step as f32 * 0.5)).length_squared()
                            < (radius * radius) as f32
                    }
                    Hole::Finer(center) => {
                        let local = p - center;
                        let radius = half * self.step / 2;
                        local.cmpge(IVec2::splat(-radius)).all()
                            && local.cmplt(IVec2::splat(radius)).all()
                    }
                };
                if !inside {
                    let j = i + side as u16;
                    indices.extend([i, j, i + 1, i + 1, j, j + 1]);
                }
            }
        }
        // Odd edge vertices lie halfway along the next coarser ring's edges.
        for i in (1..side - 1).step_by(2) {
            for (k, d) in [
                (i, 1),
                (side * (side - 1) + i, 1),
                (i * side, side),
                (i * side + side - 1, side),
            ] {
                positions[k][1] = (positions[k - d][1] + positions[k + d][1]) * 0.5;
                colors[k] = std::array::from_fn(|c| (colors[k - d][c] + colors[k + d][c]) * 0.5);
            }
        }
        for z in 1..side - 1 {
            for x in 1..side - 1 {
                let i = z * side + x;
                let slope = (positions[i - 1][1] - positions[i + 1][1] + positions[i - side][1]
                    - positions[i + side][1])
                    / (self.step as f32 * 2.);
                let shade = 0.78 + 0.22 * slope.clamp(-1., 1.);
                for c in &mut colors[i][..3] {
                    *c *= shade;
                }
            }
        }
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; side * side])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U16(indices))
    }
}

struct Batch {
    settings: HorizonSettings<SeedDistance>,
    plan: Vec<Ring>,
    meshes: Vec<(Ring, Mesh)>,
}

#[derive(Default)]
pub(super) struct Horizon {
    material: Handle<FogMaterial>,
    visible: Vec<(Ring, Entity)>,
    task: Option<Task<Batch>>,
}

impl Horizon {
    pub(super) fn clear(&mut self, commands: &mut Commands) {
        self.task = None;
        self.retain(&[], commands);
    }

    fn light(&mut self, world: &Terrain, materials: &mut Assets<FogMaterial>) {
        let light = 0.04 + 0.96 * world.environment.sky;
        let color = Color::srgb(light, light, light);
        if let Some(mut mat) = materials.get_mut(&self.material) {
            if mat.base.base_color != color {
                mat.base.base_color = color;
            }
        } else {
            self.material = materials.add(air_fog_view::material(StandardMaterial {
                base_color: color,
                unlit: true,
                ..default()
            }));
        }
    }

    fn retain(&mut self, plan: &[Ring], commands: &mut Commands) {
        self.visible.retain(|(ring, entity)| {
            if plan.contains(ring) {
                true
            } else {
                commands.entity(*entity).despawn();
                false
            }
        });
    }

    fn refresh(
        &mut self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        world: &Terrain,
        settings: HorizonSettings<SeedDistance>,
        eye: Vec2,
        near: impl FnOnce() -> i32,
    ) {
        if let Some(task) = &mut self.task {
            let Some(batch) = check_ready(task) else {
                return;
            };
            self.task = None;
            if batch.settings == settings {
                self.retain(&batch.plan, commands);
                for (ring, mesh) in batch.meshes {
                    let entity = commands
                        .spawn((
                            Mesh3d(meshes.add(mesh)),
                            MeshMaterial3d(self.material.clone()),
                            Transform::from_xyz(ring.center.x as f32, 0., ring.center.y as f32),
                        ))
                        .id();
                    self.visible.push((ring, entity));
                }
            }
        }

        let plan = rings(eye, near(), settings);
        let missing: Vec<_> = plan
            .clone()
            .filter(|ring| !self.visible.iter().any(|(r, _)| r == ring))
            .collect();
        if missing.is_empty() {
            if plan.clone().count() < self.visible.len() {
                self.retain(&plan.collect::<Vec<_>>(), commands);
            }
            return;
        }
        let plan = plan.collect();
        let geo = Geography::new(world.seed, world.continent());
        let flat = world.flat;
        self.task = Some(AsyncComputeTaskPool::get().spawn(async move {
            let meshes = missing
                .into_iter()
                .map(|ring| (ring, ring.mesh(&geo, flat)))
                .collect();
            Batch {
                settings,
                plan,
                meshes,
            }
        }));
    }

    fn ready_distance(&self, eye: Vec2, requested: SeedDistance) -> f32 {
        self.visible
            .iter()
            .max_by_key(|(ring, _)| ring.step)
            .map_or(0., |(ring, _)| {
                let offset = (eye - ring.center.as_vec2()).abs().max_element();
                let covered = (ring.half * ring.step) as f32 - offset.max(ring.step as f32);
                covered.clamp(0., requested as i32 as f32)
            })
    }
}

pub fn update(
    mut commands: Commands,
    (client, options): (Res<Client>, Res<Options>),
    world: Res<Terrain>,
    mut scene: ResMut<Landscape>,
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<FogMaterial>>),
    mut air: ResMut<air_fog_view::Presentation>,
    mut camera: Single<(&Transform, &mut Projection), With<Player>>,
) {
    let settings = options.seed_gen;
    let eye = camera.0.translation.xz();
    let Landscape {
        horizon,
        meshes: chunks,
        ..
    } = &mut *scene;
    if !settings.enabled || !client.seed_terrain_available || client.avatar.is_none() {
        horizon.clear(&mut commands);
    } else {
        horizon.light(&world, &mut materials);
        horizon.refresh(&mut commands, &mut meshes, &world, settings, eye, || {
            voxel_radius(eye, options.mesh_radius(&client), |key| {
                chunks.contains_key(&key)
                    && world.chunks.get(&key).is_some_and(|c| c.band.start == 0)
            })
        });
    }

    air.horizon_distance = horizon.ready_distance(eye, settings.distance);
    let far = far(air.horizon_distance);
    if let Projection::Perspective(p) = camera.1.bypass_change_detection()
        && p.far != far
    {
        p.far = far;
        camera.1.set_changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_world::horizon::VertexQuality::*;

    #[test]
    fn seed_rings_cover_each_preset_with_u16_indices() {
        let geo = Geography::new(1, default());
        let eye = Vec2::new(-1031.5, 511.9);
        for (quality, vertices) in [(Low, 625), (Medium, 1681), (High, 6561), (Ultra, 25921)] {
            for (i, distance) in SeedDistance::ALL.into_iter().enumerate() {
                let settings = HorizonSettings {
                    enabled: true,
                    quality,
                    distance,
                };
                let plan: Vec<_> = rings(eye, 64, settings).collect();
                assert_eq!(plan.len(), 6 + i);
                let outer = plan.last().unwrap();
                let target = distance as i32;
                let radius = (outer.half - 1) * outer.step;
                assert!(radius >= target && radius / 2 < target);
                assert!(far(target as f32) > backdrop(target as f32));
                for pair in plan.windows(2) {
                    assert_eq!(pair[0].step * 2, pair[1].step);
                    assert_eq!(pair[0].center % pair[1].step, IVec2::ZERO);
                    assert!(pair[1].hole == Hole::Finer(pair[0].center));
                }
                let mesh = outer.mesh(&geo, true);
                assert_eq!(mesh.count_vertices(), vertices);
                let Some(Indices::U16(indices)) = mesh.indices() else {
                    panic!()
                };
                assert_eq!(
                    indices.iter().copied().max().map(usize::from),
                    Some(vertices - 1)
                );
            }
        }
    }

    #[test]
    fn fog_range_tracks_committed_coverage_and_shrinks_immediately() {
        let settings = HorizonSettings {
            enabled: true,
            quality: Medium,
            distance: SeedDistance::M9728,
        };
        let mut horizon = Horizon::default();
        let ready = |h: &Horizon, d| h.ready_distance(Vec2::ZERO, d);
        assert_eq!(ready(&horizon, settings.distance), 0.);
        horizon.visible = rings(Vec2::ZERO, 64, settings)
            .map(|ring| (ring, Entity::PLACEHOLDER))
            .collect();
        assert_eq!(ready(&horizon, SeedDistance::M19456), 9728.);
        assert_eq!(ready(&horizon, SeedDistance::M2432), 2432.);
        assert_eq!(
            horizon.ready_distance(Vec2::splat(12000.), settings.distance),
            0.
        );
    }

    #[test]
    fn voxel_hole_stops_before_unmeshed_ground() {
        let eye = Vec2::new(-8., 8.);
        assert_eq!(voxel_radius(eye, 4, |_| true), 64);
        assert_eq!(voxel_radius(eye, 4, |_| false), 0);
        assert_eq!(voxel_radius(eye, 4, |k| k != IVec2::new(-3, 0)), 32);
    }
}
