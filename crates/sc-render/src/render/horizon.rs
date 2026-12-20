//! One snapped grid for streamed and seed-derived terrain.
use super::Landscape;
use crate::air_fog_view::{self, FogMaterial};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, futures::check_ready},
};
use sc_client::{Player, Session, client::Client, options::Options};
use sc_core::noise::Geography;
use sc_world::{
    horizon::{HorizonSettings, LiveDistance, SeedDistance, Tile, TileKey, VertexQuality, sample},
    terrain::Terrain,
};

use std::{collections::HashMap, sync::Arc};

pub(crate) fn backdrop(distance: f32) -> f32 {
    (1.1 * distance / crate::air_fog::HORIZON_VERTICAL).max(4096.)
}

pub(crate) fn far(distance: f32) -> f32 {
    1.15 * backdrop(distance)
}

type Tiles = HashMap<TileKey, Arc<Tile>>;
type Revisions = HashMap<TileKey, Option<u64>>;

#[derive(Clone, Copy)]
struct Sources {
    seed: HorizonSettings<SeedDistance>,
    live: HorizonSettings<LiveDistance>,
}

impl Sources {
    fn distance(self) -> i32 {
        (self.seed.enabled as i32 * self.seed.distance as i32)
            .max(self.live.enabled as i32 * self.live.distance as i32)
    }

    fn rings(self, eye: Vec2, near: i32) -> Vec<Ring> {
        let target = self.distance();
        let Some((half, base)) = [
            self.seed.enabled.then_some(self.seed.quality.grid()),
            self.live.enabled.then_some(self.live.quality.grid()),
        ]
        .into_iter()
        .flatten()
        .max() else {
            return Vec::new();
        };
        let mut step = base;
        while half * step < near {
            step *= 2;
        }
        let mut hole = Hole::Voxels(voxel_hole(near, step, Vec2::splat(step as f32)));
        let mut plan = Vec::new();
        loop {
            // Match the native ring that spans this footprint, even on a denser mesh.
            let layer = |enabled, quality: VertexQuality, distance| {
                (enabled && (half - 1) * step / 2 < distance).then_some(Layer {
                    step: quality.grid().1 * (step / base),
                    radius: if distance == target {
                        half * step
                    } else {
                        distance
                    },
                })
            };
            let grid = Grid {
                seed: layer(
                    self.seed.enabled,
                    self.seed.quality,
                    self.seed.distance as i32,
                ),
                live: layer(
                    self.live.enabled,
                    self.live.quality,
                    self.live.distance as i32,
                ),
            };
            let center = (eye / (2 * step) as f32).round().as_ivec2() * (2 * step);
            plan.push(Ring {
                center,
                half,
                step,
                hole,
                grid,
            });
            if (half - 1) * step >= target {
                return plan;
            }
            hole = Hole::Finer(center, grid);
            step *= 2;
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Layer {
    step: i32,
    radius: i32,
}

#[derive(Clone, Copy, PartialEq)]
struct Grid {
    seed: Option<Layer>,
    live: Option<Layer>,
}

#[derive(Clone, Copy, PartialEq)]
enum Hole {
    Voxels(i32),
    Finer(IVec2, Grid),
}

#[derive(Clone, Copy, PartialEq)]
struct Ring {
    center: IVec2,
    half: i32,
    step: i32,
    hole: Hole,
    grid: Grid,
}

// Never require a neighboring tile when its interpolation weight is zero.
fn interpolate(p: IVec2, step: i32, mut point: impl FnMut(IVec2) -> Option<Vec4>) -> Option<Vec4> {
    let offset = p.rem_euclid(IVec2::splat(step));
    let base = p - offset;
    let mut row = |q| {
        let a = point(q)?;
        Some(if offset.x == 0 {
            a
        } else {
            a.lerp(point(q + IVec2::X * step)?, offset.x as f32 / step as f32)
        })
    };
    let a = row(base)?;
    Some(if offset.y == 0 {
        a
    } else {
        a.lerp(row(base + IVec2::Y * step)?, offset.y as f32 / step as f32)
    })
}

struct Surface<'a> {
    tiles: &'a Tiles,
    geo: &'a Geography,
    flat: bool,
    seeds: HashMap<IVec2, Vec4>,
}

impl Surface<'_> {
    fn at(&mut self, ring: Ring, p: IVec2, revisions: &mut Revisions) -> Option<Vec4> {
        let (center, grid) = ring.grid_at(p)?;
        let distance = (p - center).abs().max_element();
        if let Some(layer) = grid.live.filter(|l| distance <= l.radius)
            && let Some(value) = interpolate(p, layer.step, |q| {
                let key = TileKey::at(q, layer.step as u16);
                let tile = self.tiles.get(&key);
                revisions.insert(key, tile.map(|t| t.revision));
                let local = (q - key.origin()) / layer.step;
                let [height, rgb] = tile?.samples[(local.x + 16 * local.y) as usize];
                Some(Vec4::new(
                    (rgb >> 11) as f32 / 31.,
                    ((rgb >> 5) & 63) as f32 / 63.,
                    (rgb & 31) as f32 / 31.,
                    height as f32,
                ))
            })
        {
            return Some(value);
        }
        let layer = grid.seed.filter(|l| distance <= l.radius)?;
        let generate = |q| {
            let (height, [r, g, b, _]) = sample(self.geo, self.flat, q);
            Vec4::new(r, g, b, height)
        };
        if layer.step <= ring.step {
            return Some(generate(p));
        }
        interpolate(p, layer.step, |q| {
            Some(*self.seeds.entry(q).or_insert_with(|| generate(q)))
        })
    }
}

// Carving tests cell centers and visibility tests chunk centers. Reserve
// both half-widths plus the ring's offset from the eye on each axis.
fn voxel_hole(near: i32, step: i32, offset: Vec2) -> i32 {
    let margin = offset.abs() + Vec2::splat(8. + step as f32 * 0.5);
    (near - margin.length().ceil() as i32).max(0)
}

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
    // Coarse inner edges reuse the fine ring's exact source and spacing.
    fn grid_at(self, p: IVec2) -> Option<(IVec2, Grid)> {
        match self.hole {
            Hole::Finer(center, grid) => {
                let d = (p - center).abs().max_element();
                let radius = self.half * self.step / 2;
                if d <= radius {
                    return (d == radius).then_some((center, grid));
                }
            }
            Hole::Voxels(radius) => {
                let inner = (radius - self.step).max(0);
                if (p - self.center).length_squared() < inner * inner {
                    return None;
                }
            }
        }
        Some((self.center, self.grid))
    }

    fn carved(self, offset: IVec2) -> bool {
        match self.hole {
            Hole::Voxels(radius) => {
                (offset.as_vec2() + Vec2::splat(self.step as f32 * 0.5)).length_squared()
                    < (radius * radius) as f32
            }
            Hole::Finer(center, _) => {
                let local = self.center + offset - center;
                let radius = self.half * self.step / 2;
                local.cmpge(IVec2::splat(-radius)).all() && local.cmplt(IVec2::splat(radius)).all()
            }
        }
    }

    fn mesh(self, surface: &mut Surface) -> (Coverage, Option<Mesh>) {
        let half = self.half;
        let side = (2 * half + 1) as usize;
        let mut vertices = Vec::with_capacity(side * side);
        let mut revisions = Revisions::new();
        for z in -half..=half {
            for x in -half..=half {
                let p = self.center + IVec2::new(x, z) * self.step;
                vertices.push(surface.at(self, p, &mut revisions));
            }
        }
        for i in (1..side - 1).step_by(2) {
            for (k, d) in [
                (i, 1),
                (side * (side - 1) + i, 1),
                (i * side, side),
                (i * side + side - 1, side),
            ] {
                vertices[k] = vertices[k - d]
                    .zip(vertices[k + d])
                    .map(|(a, b)| (a + b) * 0.5);
            }
        }
        let mut indices = Vec::with_capacity(6 * side * side);
        let mut gap = f32::INFINITY;
        let mut positions = Vec::with_capacity(vertices.len());
        let mut colors = Vec::with_capacity(vertices.len());
        for (i, vertex) in vertices.iter().enumerate() {
            let (x, z) = (i % side, i / side);
            let offset = (IVec2::new(x as i32, z as i32) - IVec2::splat(half)) * self.step;
            let v = vertex.unwrap_or_default();
            let slope = if x > 0
                && z > 0
                && x + 1 < side
                && z + 1 < side
                && let [Some(a), Some(b), Some(c), Some(d)] = [
                    vertices[i - 1],
                    vertices[i + 1],
                    vertices[i - side],
                    vertices[i + side],
                ] {
                (a.w - b.w + c.w - d.w) / (self.step as f32 * 2.)
            } else {
                0.
            };
            let shade = 0.78 + 0.22 * slope.clamp(-1., 1.);
            positions.push([offset.x as f32, v.w, offset.y as f32]);
            colors.push([v.x * shade, v.y * shade, v.z * shade, 1.]);
            if x + 1 == side || z + 1 == side || self.carved(offset) {
                continue;
            }
            let j = i + side;
            if [i, i + 1, j, j + 1].iter().all(|&k| vertices[k].is_some()) {
                indices.extend([i, j, i + 1, i + 1, j, j + 1].map(|k| k as u16));
            } else {
                // Distance from the snapped center to the closest missing cell.
                gap = gap.min(
                    offset
                        .max(-offset - IVec2::splat(self.step))
                        .max(IVec2::ZERO)
                        .as_vec2()
                        .length(),
                );
            }
        }
        let mesh = (!indices.is_empty()).then(|| {
            Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::RENDER_WORLD,
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; side * side])
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
            .with_inserted_indices(Indices::U16(indices))
        });
        (
            Coverage {
                ring: self,
                revisions,
                gap,
            },
            mesh,
        )
    }
}

struct Coverage {
    ring: Ring,
    revisions: Revisions,
    gap: f32,
}

impl Coverage {
    fn current(&self, tiles: &Tiles) -> bool {
        self.revisions
            .iter()
            .all(|(k, revision)| tiles.get(k).map(|t| t.revision) == *revision)
    }

    // Ring equality includes the finer grid at the seam. Its samples also
    // participate in the revision check, including missing tiles.
    fn claim(&self, missing: &mut Vec<Ring>, tiles: &Tiles) -> bool {
        if let Some(i) = missing.iter().position(|&r| r == self.ring)
            && self.current(tiles)
        {
            missing.swap_remove(i);
            return true;
        }
        false
    }
}

type Batch = Vec<(Coverage, Option<Mesh>)>;

#[derive(Default)]
pub(super) struct Horizon {
    material: Handle<FogMaterial>,
    visible: Vec<(Coverage, Option<Entity>)>,
    task: Option<Task<Batch>>,
}

impl Horizon {
    pub(super) fn clear(&mut self, commands: &mut Commands) {
        self.task = None;
        self.retain(&[], commands);
    }

    fn light(&mut self, world: &Terrain, materials: &mut Assets<FogMaterial>) {
        let env = &world.environment;
        let light = super::light_intensity(sc_world::lighting::sky(env.sky, env.moon));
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
        self.visible.retain(|(coverage, entity)| {
            let keep = plan.contains(&coverage.ring);
            if !keep && let Some(e) = entity {
                commands.entity(*e).despawn();
            }
            keep
        });
    }

    fn refresh(
        &mut self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        world: &Terrain,
        tiles: &Tiles,
        mut missing: Vec<Ring>,
    ) {
        let mut keep = Vec::new();
        for (coverage, _) in &self.visible {
            if coverage.claim(&mut missing, tiles) {
                keep.push(coverage.ring);
            }
        }
        let mut batch = match &mut self.task {
            Some(task) if !missing.is_empty() => {
                let Some(mut batch) = check_ready(task) else {
                    return;
                };
                batch.retain(|(c, _)| c.claim(&mut missing, tiles));
                batch
            }
            _ => Vec::new(),
        };
        if missing.is_empty() {
            self.task = None;
            if keep.len() != self.visible.len() {
                self.retain(&keep, commands);
            }
            for (coverage, mesh) in batch {
                let center = coverage.ring.center;
                let entity = mesh.map(|mesh| {
                    commands
                        .spawn((
                            Mesh3d(meshes.add(mesh)),
                            MeshMaterial3d(self.material.clone()),
                            Transform::from_xyz(center.x as f32, 0., center.y as f32),
                        ))
                        .id()
                });
                self.visible.push((coverage, entity));
            }
            return;
        }
        let tiles = tiles.clone();
        let geo = Geography::new(world.seed, world.continent());
        let flat = world.flat;
        self.task = Some(AsyncComputeTaskPool::get().spawn(async move {
            let mut surface = Surface {
                tiles: &tiles,
                geo: &geo,
                flat,
                seeds: HashMap::new(),
            };
            batch.extend(missing.into_iter().map(|ring| ring.mesh(&mut surface)));
            batch
        }));
    }

    fn ready_distance(&self, eye: Vec2, near: i32, requested: i32) -> f32 {
        let Some((outer, _)) = self
            .visible
            .iter()
            .filter(|(_, e)| e.is_some())
            .max_by_key(|(c, _)| c.ring.step)
        else {
            return 0.;
        };
        let ring = outer.ring;
        let offset = (eye - ring.center.as_vec2()).abs().max_element();
        let mut covered = (ring.half * ring.step) as f32 - offset.max(ring.step as f32);
        for (c, _) in &self.visible {
            let offset = eye - c.ring.center.as_vec2();
            if let Hole::Voxels(radius) = c.ring.hole
                && radius > voxel_hole(near, c.ring.step, offset)
                && c.ring.carved(IVec2::ZERO)
            {
                return 0.;
            }
            covered = covered.min(c.gap - offset.length());
        }
        covered.clamp(0., requested as f32)
    }
}

pub fn update(
    mut commands: Commands,
    (client, options, game): (Res<Client>, Res<Options>, Res<Session>),
    world: Res<Terrain>,
    mut scene: ResMut<Landscape>,
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<FogMaterial>>),
    mut air: ResMut<air_fog_view::Presentation>,
    mut camera: Single<(&Transform, &mut Projection), With<Player>>,
) {
    let mut sources = Sources {
        seed: options.seed_gen,
        live: game.rules.live_terrain,
    };
    sources.seed.enabled &= client.seed_terrain_available;
    let eye = camera.0.translation.xz();
    let requested = sources.distance();
    let Landscape {
        horizon,
        meshes: chunks,
        cutout_meshes,
        ..
    } = &mut *scene;
    air.horizon_distance = if requested == 0 || client.avatar.is_none() {
        horizon.clear(&mut commands);
        0.
    } else {
        if horizon.visible.iter().any(|(c, _)| {
            (!sources.seed.enabled && c.ring.grid.seed.is_some())
                || (!sources.live.enabled && c.ring.grid.live.is_some())
        }) {
            horizon.clear(&mut commands);
        }
        horizon.light(&world, &mut materials);
        let eye_section =
            (camera.0.translation.y as i32).clamp(0, sc_core::WORLD_HEIGHT - 1) as u16 / 16;
        let near = voxel_radius(eye, options.mesh_radius(&client), |key| {
            let Some((chunk, sections)) = world.chunks.get(&key).zip(chunks.get(&key)) else {
                return false;
            };
            // fade_chunks applies this frame's center distance after the horizon update.
            chunk.light.is_some()
                && chunk.band.start == 0
                && chunk.band.contains(&eye_section)
                && (!sections.is_empty()
                    || cutout_meshes.contains_key(&key)
                    || !world.mesh_pending(key))
        });
        horizon.refresh(
            &mut commands,
            &mut meshes,
            &world,
            &client.horizon_tiles,
            sources.rings(eye, near),
        );
        horizon.ready_distance(eye, near, requested)
    };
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
                let plan = Sources {
                    seed: settings,
                    ..sources(true, false)
                }
                .rings(eye, 64);
                assert_eq!(plan.len(), 6 + i);
                let outer = plan.last().unwrap();
                let target = distance as i32;
                let radius = (outer.half - 1) * outer.step;
                assert!(radius >= target && radius / 2 < target);
                assert!(far(target as f32) > backdrop(target as f32));
                for pair in plan.windows(2) {
                    assert_eq!(pair[0].step * 2, pair[1].step);
                    assert_eq!(pair[0].center % pair[1].step, IVec2::ZERO);
                    assert!(pair[1].hole == Hole::Finer(pair[0].center, pair[0].grid));
                }
                let mesh = outer.mesh(&mut surface(&geo, &Tiles::new())).1.unwrap();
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

    fn sources(seed: bool, live: bool) -> Sources {
        Sources {
            seed: HorizonSettings {
                enabled: seed,
                quality: Medium,
                distance: SeedDistance::M9728,
            },
            live: HorizonSettings {
                enabled: live,
                quality: Low,
                distance: LiveDistance::M2048,
            },
        }
    }

    fn surface<'a>(geo: &'a Geography, tiles: &'a Tiles) -> Surface<'a> {
        Surface {
            geo,
            tiles,
            flat: true,
            seeds: HashMap::new(),
        }
    }

    fn tile(key: TileKey, revision: u64, height: u16) -> Arc<Tile> {
        Arc::new(Tile {
            key,
            revision,
            samples: [[height, 0xf81f]; 256],
        })
    }

    #[test]
    fn switches_and_live_priority() {
        let geo = Geography::new(1, default());
        let p = IVec2::new(4, 4);
        let key = TileKey::at(p, 8);
        let mut tiles = Tiles::from([(key, tile(key, 1, 180))]);
        let read = |seed, live, tiles: &Tiles| {
            let plan = sources(seed, live).rings(Vec2::ZERO, 0);
            let ring = *plan.first()?;
            surface(&geo, tiles).at(ring, p, &mut Revisions::new())
        };
        assert!(read(false, false, &tiles).is_none());
        let seed = read(true, false, &tiles).unwrap();
        assert_ne!(seed.w, 180.);
        let live = Vec4::new(1., 0., 1., 180.);
        assert_eq!(read(false, true, &tiles), Some(live));
        assert_eq!(read(true, true, &tiles), Some(live));
        tiles.clear();
        assert_eq!(read(true, true, &tiles), Some(seed));
        assert_eq!(read(false, true, &tiles), None);
        let near = sources(true, true).rings(Vec2::ZERO, 64)[0];
        assert!(near.carved(IVec2::ZERO));
        assert!(near.grid_at(near.center).is_none());
        assert!(!near.carved(IVec2::splat(64)));
    }

    #[test]
    fn mixed_grids_stay_on_subscribed_steps_and_share_edges() {
        let eye = Vec2::new(-917.5, 31.8);
        let center = (eye / 16.).floor().as_ivec2();
        for seed in [Low, Medium, High, Ultra] {
            for live in [Low, Medium, High, Ultra] {
                for distance in LiveDistance::ALL {
                    let mut s = sources(true, true);
                    s.seed.quality = seed;
                    s.live.quality = live;
                    s.live.distance = distance;
                    let mut prev = None;
                    for ring in s.rings(eye, 64) {
                        if let Some(layer) = ring.grid.live {
                            let step = layer.step;
                            assert_eq!(step % ring.step, 0);
                            for sign in [-1, 1] {
                                let corner =
                                    ring.center + IVec2::splat(sign * ring.half * ring.step);
                                let q = corner.div_euclid(IVec2::splat(step)) * step;
                                let far = if sign > 0 {
                                    q + (corner - q).signum() * step
                                } else {
                                    q
                                };
                                assert!(s.live.contains(center, TileKey::at(far, step as u16)));
                            }
                        }
                        if let Some((p, grid)) = prev {
                            assert!(ring.grid_at(p) == grid);
                        }
                        let p = ring.center + IVec2::X * ring.half * ring.step;
                        prev = Some((p, ring.grid_at(p)));
                    }
                }
            }
        }
    }

    #[test]
    fn revisions_and_missing_neighbors_invalidate_pending_meshes() {
        let geo = Geography::new(1, default());
        let p = IVec2::new(-4, 0);
        let left = TileKey::at(p, 8);
        let right = TileKey::at(IVec2::ZERO, 8);
        let mut tiles = Tiles::from([(left, tile(left, 1, 100))]);
        let plan = &sources(true, true).rings(Vec2::ZERO, 0)[..3];
        let build = |tiles: &Tiles| {
            let mut sampler = surface(&geo, tiles);
            plan.iter().map(|r| r.mesh(&mut sampler)).collect::<Batch>()
        };
        let remaining = |batch: &Batch, tiles: &Tiles| {
            let mut missing = plan.to_vec();
            for (coverage, _) in batch {
                coverage.claim(&mut missing, tiles);
            }
            missing
        };
        let old = build(&tiles);
        assert!(remaining(&old, &tiles).is_empty());
        tiles.insert(right, tile(right, 2, 200));
        assert!(remaining(&old, &tiles) == plan[..2]);
        let mut deps = Revisions::new();
        let v = surface(&geo, &tiles).at(plan[0], p, &mut deps).unwrap();
        assert_eq!(v.w, 150.);
        assert_eq!(deps.len(), 2);
        let old = build(&tiles);
        let outside = TileKey::at(IVec2::splat(4096), 8);
        tiles.insert(outside, tile(outside, 3, 250));
        assert!(remaining(&old, &tiles).is_empty());
        tiles.insert(right, tile(right, 4, 220));
        assert!(remaining(&old, &tiles) == plan[..2]);
        tiles.clear();
        assert!(remaining(&old, &tiles) == plan[..2]);
    }

    #[test]
    fn pending_rings_follow_snapped_edges_and_source_settings() {
        let geo = Geography::new(1, default());
        let tiles = Tiles::new();
        let mut sampler = surface(&geo, &tiles);
        let s = sources(true, true);
        let plan = s.rings(Vec2::ZERO, 0);
        let mut moved = s.rings(Vec2::X * 5., 0);
        let mut seed = sources(true, false).rings(Vec2::ZERO, 0);
        for (i, ring) in plan[..3].iter().enumerate() {
            let (coverage, _) = ring.mesh(&mut sampler);
            assert_eq!(coverage.claim(&mut moved, &tiles), i == 2);
            assert!(!coverage.claim(&mut seed, &tiles));
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn clearing_horizon_drops_pending_batch() {
        let executor = bevy::tasks::ThreadExecutor::new();
        let mut h = Horizon {
            task: Some(executor.spawn(std::future::pending())),
            ..default()
        };
        h.clear(&mut World::new().commands());
        assert!(h.task.is_none());
    }

    #[test]
    fn fog_range_tracks_committed_coverage_and_stops_at_holes() {
        let geo = Geography::new(1, default());
        let mut h = Horizon::default();
        let ready = |h: &Horizon, d| h.ready_distance(Vec2::ZERO, 0, d);
        assert_eq!(ready(&h, 9728), 0.);
        let build = |s: Sources, tiles: &Tiles, near| {
            let mut sampler = surface(&geo, tiles);
            s.rings(Vec2::ZERO, near)
                .into_iter()
                .map(|ring| {
                    let (coverage, mesh) = ring.mesh(&mut sampler);
                    (coverage, mesh.map(|_| Entity::PLACEHOLDER))
                })
                .collect()
        };
        let mut tiles = Tiles::new();
        let live = sources(false, true);
        h.visible = build(live, &tiles, 0);
        assert_eq!(ready(&h, 2048), 0.);
        for key in live.live.tiles(IVec2::ZERO) {
            tiles.insert(key, tile(key, 1, 90));
        }
        h.visible = build(live, &tiles, 0);
        assert_eq!(ready(&h, 2048), 2048.);
        tiles.remove(&TileKey::at(IVec2::ZERO, 32));
        h.visible = build(live, &tiles, 0);
        assert!((160.0..384.).contains(&ready(&h, 2048)));
        h.visible = build(sources(true, true), &tiles, 0);
        assert_eq!(ready(&h, 19456), 9728.);
        assert_eq!(ready(&h, 2432), 2432.);
        assert_eq!(h.ready_distance(Vec2::splat(12000.), 0, 9728), 0.);

        h.visible = build(sources(true, false), &tiles, 64);
        h.visible.reverse();
        assert_eq!(h.ready_distance(Vec2::splat(4.), 64, 9728), 9728.);
        assert_eq!(h.ready_distance(Vec2::splat(5.), 64, 9728), 0.);
        assert_eq!(h.ready_distance(Vec2::ZERO, 48, 9728), 0.);
        assert_eq!(h.ready_distance(Vec2::ZERO, 64, 9728), 9728.);

        let mut low = sources(true, false);
        low.seed.quality = Low;
        h.visible = build(low, &tiles, 32);
        assert_eq!(ready(&h, 9728), 9728.);
    }
    #[test]
    fn voxel_hole_stops_before_unmeshed_ground() {
        let eye = Vec2::new(-8., 8.);
        assert_eq!(voxel_radius(eye, 4, |_| true), 64);
        assert_eq!(voxel_radius(eye, 4, |_| false), 0);
        assert_eq!(voxel_radius(eye, 4, |k| k != IVec2::new(-3, 0)), 32);
    }
}
