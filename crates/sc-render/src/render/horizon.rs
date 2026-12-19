//! Seed-derived height rings. All samples live on the generator's world grid.
use super::Landscape;
use crate::air_fog_view::{self, FogMaterial};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, futures::check_ready},
};
use sc_client::{client::Client, options::Options};
use sc_core::noise::Geography;
use sc_world::terrain::{Terrain, tint_color};

const HALF: i32 = 20;
const STEP_LIMIT: i32 = 1024;
// The outer square can move by one grid step relative to the eye.
pub(crate) const DISTANCE: f32 = ((HALF - 1) * STEP_LIMIT) as f32;

#[derive(Clone, Copy, PartialEq)]
enum Hole {
    Voxels(i32),
    Finer(IVec2),
}

#[derive(Clone, Copy, PartialEq)]
struct Ring {
    center: IVec2,
    step: i32,
    hole: Hole,
}

fn rings(eye: Vec2, near: i32) -> impl Iterator<Item = Ring> {
    let mut step = 4;
    while HALF * step < near {
        step *= 2;
    }
    let mut hole = Hole::Voxels((near - 12 - 2 * step).max(0));
    std::iter::from_fn(move || {
        if step > STEP_LIMIT {
            return None;
        }
        let center = (eye / (2 * step) as f32).round().as_ivec2() * (2 * step);
        let ring = Ring { center, step, hole };
        hole = Hole::Finer(center);
        step *= 2;
        Some(ring)
    })
}

fn sample(geo: &Geography, flat: bool, p: IVec2) -> (f32, [f32; 4]) {
    let [x, z] = p.as_vec2().to_array();
    let settings = geo.continent();
    let sea = settings.ocean_level() as f32;
    let (height, climate) = if flat {
        let height = if geo.flat_shore(x, z) >= 0. {
            settings.terrain_level as f32
        } else {
            1.
        };
        (height, (12, 12))
    } else {
        (geo.height(x, z, geo.shore(x, z)), geo.climate(x, z))
    };
    let (t, h) = climate;
    let color = if height < sea {
        if flat && settings.ocean_block == 92 {
            [0.8, 0.16, 0.02, 1.]
        } else {
            tint_color(18, t, h, sea as i32, true)
        }
    } else if height > 120. && sc_world::generation::frozen(t, height as i32) {
        [0.72, 0.79, 0.84, 1.]
    } else if (t > 8 && h < 8) || (flat && settings.terrain_block == 7) {
        [0.57, 0.45, 0.26, 1.]
    } else {
        tint_color(8, t, h, height as i32, true)
    };
    // Voxel top faces are at y + 1. Keep overlapping terrain below them.
    (height.max(sea), color)
}

impl Ring {
    fn mesh(self, geo: &Geography, flat: bool) -> Mesh {
        const SIDE: usize = (2 * HALF + 1) as usize;
        let mut positions = Vec::with_capacity(SIDE * SIDE);
        let mut colors = Vec::with_capacity(SIDE * SIDE);
        let mut indices = Vec::with_capacity(6 * SIDE * SIDE);
        for z in -HALF..=HALF {
            for x in -HALF..=HALF {
                let offset = IVec2::new(x, z) * self.step;
                let p = self.center + offset;
                let i = positions.len() as u16;
                let (height, color) = sample(geo, flat, p);
                positions.push([offset.x as f32, height, offset.y as f32]);
                colors.push(color);
                if x == HALF || z == HALF {
                    continue;
                }
                let inside = match self.hole {
                    Hole::Voxels(radius) => {
                        (offset.as_vec2() + Vec2::splat(self.step as f32 * 0.5)).length_squared()
                            < (radius * radius) as f32
                    }
                    Hole::Finer(center) => {
                        let local = p - center;
                        let radius = HALF * self.step / 2;
                        local.cmpge(IVec2::splat(-radius)).all()
                            && local.cmplt(IVec2::splat(radius)).all()
                    }
                };
                if !inside {
                    let j = i + SIDE as u16;
                    indices.extend([i, j, i + 1, i + 1, j, j + 1]);
                }
            }
        }
        // Odd edge vertices lie halfway along the next coarser ring's edges.
        for i in (1..SIDE - 1).step_by(2) {
            for (k, d) in [
                (i, 1),
                (SIDE * (SIDE - 1) + i, 1),
                (i * SIDE, SIDE),
                (i * SIDE + SIDE - 1, SIDE),
            ] {
                positions[k][1] = (positions[k - d][1] + positions[k + d][1]) * 0.5;
                colors[k] = std::array::from_fn(|c| (colors[k - d][c] + colors[k + d][c]) * 0.5);
            }
        }
        for z in 1..SIDE - 1 {
            for x in 1..SIDE - 1 {
                let i = z * SIDE + x;
                let slope = (positions[i - 1][1] - positions[i + 1][1] + positions[i - SIDE][1]
                    - positions[i + SIDE][1])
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
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; SIDE * SIDE])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U16(indices))
    }
}

struct Batch {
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
        for (_, entity) in self.visible.drain(..) {
            commands.entity(entity).despawn();
        }
    }
}

pub fn update(
    mut commands: Commands,
    client: Res<Client>,
    options: Res<Options>,
    world: Res<Terrain>,
    mut scene: ResMut<Landscape>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<FogMaterial>>,
) {
    let horizon = &mut scene.horizon;
    let Some(avatar) = client.avatar.filter(|_| client.seed_lod) else {
        horizon.clear(&mut commands);
        return;
    };
    let light = 0.04 + 0.96 * world.environment.sky;
    let color = Color::srgb(light, light, light);
    if let Some(mut mat) = materials.get_mut(&horizon.material) {
        if mat.base.base_color != color {
            mat.base.base_color = color;
        }
    } else {
        horizon.material = materials.add(air_fog_view::material(StandardMaterial {
            base_color: color,
            unlit: true,
            ..default()
        }));
    }

    if let Some(task) = &mut horizon.task {
        let Some(batch) = check_ready(task) else {
            return;
        };
        horizon.task = None;
        horizon.visible.retain(|(ring, entity)| {
            if batch.plan.contains(ring) {
                true
            } else {
                commands.entity(*entity).despawn();
                false
            }
        });
        for (ring, mesh) in batch.meshes {
            let entity = commands
                .spawn((
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(horizon.material.clone()),
                    Transform::from_xyz(ring.center.x as f32, 0., ring.center.y as f32),
                ))
                .id();
            horizon.visible.push((ring, entity));
        }
    }
    let center = sc_world::terrain::key(avatar.eye.floor().as_ivec3());
    let Some(chunk) = world.chunks.get(&center) else {
        return;
    };
    // In high flight the ground may be entirely below the voxel subscription.
    let near = if chunk.band.start == 0 {
        options.mesh_radius(&client) * 16
    } else {
        0
    };
    let eye = avatar.eye.xz();
    let missing: Vec<_> = rings(eye, near)
        .filter(|ring| !horizon.visible.iter().any(|(r, _)| r == ring))
        .collect();
    if missing.is_empty() {
        return;
    }
    let geo = Geography::new(world.seed, world.continent());
    let flat = world.flat;
    horizon.task = Some(AsyncComputeTaskPool::get().spawn(async move {
        let parts = missing
            .into_iter()
            .map(|ring| (ring, ring.mesh(&geo, flat)))
            .collect();
        Batch {
            plan: rings(eye, near).collect(),
            meshes: parts,
        }
    }));
}
