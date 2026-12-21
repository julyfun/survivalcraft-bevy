//! One snapped grid for streamed and seed-derived terrain.
use super::{Landscape, TerrainMaterial};
use crate::{air_fog_view, world_texture::WorldAtlas};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::{render_resource::AsBindGroup, storage::ShaderBuffer},
    shader::ShaderRef,
    tasks::{AsyncComputeTaskPool, Task, futures::check_ready},
};
use sc_client::{
    Player, Session,
    client::Client,
    options::{HorizonOptions, Options},
};
use sc_core::noise::Geography;
use sc_world::{
    horizon::{HorizonQuality, LiveSettings, Sample, Tile, TileKey, sample_with_footprint},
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
    options: HorizonOptions,
    live: LiveSettings,
    subscription: IVec2,
}

impl Sources {
    fn distance(self) -> i32 {
        let limit = self.options.distance as i32;
        if self.options.seed_fill {
            limit
        } else if self.live.enabled {
            limit.min(self.live.distance as i32)
        } else {
            0
        }
    }

    fn rings(self, eye: Vec2, near: i32) -> Vec<Ring> {
        let target = self.distance();
        if target == 0 {
            return Vec::new();
        }
        let (half, mut step) = match self.options.quality {
            HorizonQuality::Low => (12, 8),
            HorizonQuality::Medium | HorizonQuality::High => (20, 4),
            HorizonQuality::Ultra => (40, 2),
        };
        while half * step < near {
            step *= 2;
        }
        let mut hole = Hole::None;
        let mut plan = Vec::new();
        loop {
            let center = (eye / (2 * step) as f32).round().as_ivec2() * (2 * step);
            let dense = self.options.detailed() && plan.len() < 2;
            let factor = if dense { 2 } else { 1 };
            // Allow for the snapped center at the fog limit, without requiring
            // the server to cover the unused corners of an oversized outer ring.
            let live = self.live.distance as i32;
            let radius = (half * step).min(if target <= live { target + step } else { live });
            let grid = Grid {
                seed_step: self.options.seed_fill.then_some(step / factor),
                live: if self.live.enabled && (half - 1) * step / 2 < live {
                    let extent = IVec2::splat(radius);
                    self.live
                        .covering_step(self.subscription, center - extent, center + extent)
                        .map(|s| Layer {
                            step: i32::from(s),
                            radius,
                        })
                } else {
                    None
                },
            };
            plan.push(Ring {
                center,
                half: half * factor,
                step: step / factor,
                edge_stride: if dense && plan.len() == 1 { 4 } else { 2 },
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
    seed_step: Option<i32>,
    live: Option<Layer>,
}

#[derive(Clone, Copy, PartialEq)]
enum Hole {
    None,
    Finer(IVec2, Grid),
}

#[derive(Clone, Copy, PartialEq)]
struct Ring {
    center: IVec2,
    half: i32,
    step: i32,
    edge_stride: usize,
    hole: Hole,
    grid: Grid,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Vertex {
    height: f32,
    rgb: Vec3,
    land: f32,
    slot: u32,
}

impl Vertex {
    fn lerp(self, other: Self, t: f32) -> Self {
        Self {
            height: self.height.lerp(other.height, t),
            rgb: self.rgb.lerp(other.rgb, t),
            land: self.land.lerp(other.land, t),
            slot: if t < 0.5 { self.slot } else { other.slot },
        }
    }
}

// Never require a neighboring tile when its interpolation weight is zero.
fn interpolate(
    p: IVec2,
    step: i32,
    mut point: impl FnMut(IVec2) -> Option<Vertex>,
) -> Option<Vertex> {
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

struct Palette {
    averages: Arc<[Vec3]>,
    slots: [u8; 1024],
    season: (i32, i32),
}

impl Palette {
    fn vertex(&self, p: IVec2, sample: Sample) -> Vertex {
        let value = sample.top_value();
        let cell = IVec3::new(p.x, sample.height as i32, p.y);
        let climate = sc_world::terrain::unpack_climate(sample.climate);
        let (t, h) = sc_world::terrain::seasonal_climate(climate, self.season);
        let (slot, tint) =
            super::fixed_material(value, cell, || Some((t, h))).unwrap_or_else(|| {
                let id = super::tint_id(value, true);
                (
                    super::face_slot(&self.slots, value, 4),
                    sc_world::terrain::tint_color(id, t, h, cell.y, true),
                )
            });
        let [r, g, b, _] = tint;
        let rgb = Color::linear_rgb(r, g, b).to_srgba().to_vec3() * self.averages[slot as usize];
        Vertex {
            slot,
            height: f32::from(sample.height),
            rgb: Color::srgb(rgb.x, rgb.y, rgb.z).to_linear().to_vec3(),
            land: if sc_world::fluids::is_water((value & 1023) as u16) {
                0.
            } else {
                1.
            },
        }
    }
}

struct Surface<'a> {
    palette: Palette,
    tiles: &'a Tiles,
    geo: &'a Geography,
    flat: bool,
    high: bool,
}

impl Surface<'_> {
    fn at(&self, ring: Ring, p: IVec2, revisions: &mut Revisions) -> Option<Vertex> {
        let (center, grid) = ring.grid_at(p)?;
        let distance = (p - center).abs().max_element();
        if let Some(layer) = grid.live.filter(|l| distance <= l.radius)
            && let Some(value) = interpolate(p, layer.step, |q| {
                let key = TileKey::at(q, layer.step as u16);
                let tile = self.tiles.get(&key);
                revisions.insert(key, tile.map(|t| t.revision));
                let local = (q - key.origin()) / layer.step;
                let sample = tile?.samples[(local.x + 16 * local.y) as usize];
                Some(self.palette.vertex(q, sample))
            })
        {
            return Some(value);
        }
        let step = grid.seed_step?;
        let seed = sample_with_footprint(self.geo, self.flat, p, self.high.then_some(step));
        Some(self.palette.vertex(p, seed))
    }
}

impl Ring {
    fn inner_distance(self, p: IVec2, center: IVec2) -> i32 {
        (p - center).abs().max_element() - self.half * self.step / 2
    }

    // Coarse inner edges reuse the fine ring's exact source and spacing.
    fn grid_at(self, p: IVec2) -> Option<(IVec2, Grid)> {
        if let Hole::Finer(center, grid) = self.hole {
            let d = self.inner_distance(p, center);
            if d <= 0 {
                return (d == 0).then_some((center, grid));
            }
        }
        Some((self.center, self.grid))
    }

    fn carved(self, offset: IVec2) -> bool {
        let Hole::Finer(center, _) = self.hole else {
            return false;
        };
        let local = self.center + offset - center;
        let radius = self.half * self.step / 2;
        local.cmpge(IVec2::splat(-radius)).all() && local.cmplt(IVec2::splat(radius)).all()
    }

    fn mesh(self, surface: &Surface) -> (Coverage, Option<Mesh>) {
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
        let stride = self.edge_stride;
        for i in 1..side - 1 {
            let rem = i % stride;
            if rem == 0 {
                continue;
            }
            for (k, d) in [
                (i, 1),
                (side * (side - 1) + i, 1),
                (i * side, side),
                (i * side + side - 1, side),
            ] {
                vertices[k] = vertices[k - rem * d]
                    .zip(vertices[k + (stride - rem) * d])
                    .map(|(a, b)| a.lerp(b, rem as f32 / stride as f32));
            }
        }
        let mut indices = Vec::with_capacity(6 * side * side);
        let mut cells = vec![0u32; ((side - 1).pow(2)).div_ceil(32)];
        let mut positions = Vec::with_capacity(vertices.len());
        let mut colors = Vec::with_capacity(vertices.len());
        for (i, vertex) in vertices.iter().enumerate() {
            let (x, z) = (i % side, i / side);
            let offset = (IVec2::new(x as i32, z as i32) - IVec2::splat(half)) * self.step;
            let v = vertex.unwrap_or_default();
            // Fade the slope term to zero on both sides of each shared edge.
            let mut edge = half * self.step - offset.abs().max_element();
            if let Hole::Finer(center, _) = self.hole {
                edge = edge.min(self.inner_distance(self.center + offset, center));
            }
            let shade = if edge > 0
                && let [Some(a), Some(b), Some(c), Some(d)] = [
                    vertices[i - 1],
                    vertices[i + 1],
                    vertices[i - side],
                    vertices[i + side],
                ] {
                let span = 2. * self.step as f32;
                let dx = (b.height - a.height) / span;
                let dz = (d.height - c.height) / span;
                let normal = Vec3::new(-dx, 1., -dz).normalize();
                let contrast = (normal - Vec3::Y).dot(Vec3::new(0.12, 0.16, 0.08));
                1. + contrast * (edge as f32 / span).min(1.)
            } else {
                1.
            };
            positions.push([offset.x as f32, v.height, offset.y as f32]);
            colors.push((v.rgb * shade).extend(v.land).to_array());
            if x + 1 == side || z + 1 == side || self.carved(offset) {
                continue;
            }
            let j = i + side;
            if let [Some(a), Some(b), Some(c), Some(d)] =
                [vertices[i], vertices[i + 1], vertices[j], vertices[j + 1]]
            {
                let triangles = if (a.height - d.height).abs() < (b.height - c.height).abs() {
                    [i, j, j + 1, i, j + 1, i + 1]
                } else {
                    [i, j, i + 1, i + 1, j, j + 1]
                };
                indices.extend(triangles.map(|k| k as u16));
                let cell = z * (side - 1) + x;
                cells[cell / 32] |= 1 << (cell % 32);
            }
        }
        let mesh = (!indices.is_empty()).then(|| {
            let mut mesh = Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::RENDER_WORLD,
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
            .with_inserted_indices(Indices::U16(indices));
            if surface.high {
                let tiles: Vec<_> = vertices
                    .iter()
                    .map(|v| {
                        let slot = v.unwrap_or_default().slot;
                        let mean = surface.palette.averages[slot as usize].element_sum() / 3.;
                        [slot as f32, mean]
                    })
                    .collect();
                mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, tiles);
            }
            mesh
        });
        (
            Coverage {
                ring: self,
                revisions,
                cells,
            },
            mesh,
        )
    }
}

struct Coverage {
    ring: Ring,
    revisions: Revisions,
    cells: Vec<u32>,
}

impl Coverage {
    // Only emitted quads count. A live tile can be missing on one side of a seam.
    fn overlaps(&self, key: IVec2) -> bool {
        let ring = self.ring;
        let side = 2 * ring.half;
        let pos = key * 16 - ring.center + IVec2::splat(ring.half * ring.step);
        let cell = |p: IVec2| p.div_euclid(IVec2::splat(ring.step));
        let lo = cell(pos).max(IVec2::ZERO);
        let hi = cell(pos + IVec2::splat(15)).min(IVec2::splat(side - 1));
        (lo.y..=hi.y).any(|z| {
            (lo.x..=hi.x).any(|x| {
                let i = (z * side + x) as usize;
                self.cells[i / 32] & (1 << (i % 32)) != 0
            })
        })
    }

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

// Two 64-bit chunk rows per uniform vector, centered on the camera chunk.
#[derive(Clone, Copy, Default, PartialEq, bevy::render::render_resource::ShaderType)]
pub(crate) struct ChunkMask {
    origin: IVec2,
    rows: [UVec4; 32],
}

impl ChunkMask {
    pub(crate) fn new(eye: Vec2) -> Self {
        Self {
            origin: (eye / 16.).floor().as_ivec2() - IVec2::splat(32),
            rows: default(),
        }
    }

    pub(crate) fn cover(&mut self, key: IVec2) {
        let p = (key - self.origin).as_uvec2();
        if p.max_element() < 64 {
            self.rows[(p.y / 2) as usize][(2 * (p.y % 2) + p.x / 32) as usize] |= 1 << (p.x % 32);
        }
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct HorizonMaterial {
    #[uniform(0)]
    mask: ChunkMask,
    #[uniform(1)]
    light: f32,
    #[texture(2)]
    #[sampler(3)]
    atlas: Handle<Image>,
    from: f32,
    target: f32,
    start: f32,
    #[storage(102, read_only, visibility(fragment))]
    shared_fog: Handle<ShaderBuffer>,
}

impl Material for HorizonMaterial {
    fn vertex_shader() -> ShaderRef {
        Self::fragment_shader()
    }
    fn fragment_shader() -> ShaderRef {
        "shaders/horizon.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

impl Landscape {
    pub(crate) fn is_ground(&self, material: &MeshMaterial3d<TerrainMaterial>) -> bool {
        material.0 != self.fire_material
    }

    pub(crate) fn has_backdrop(&self, key: IVec2) -> bool {
        self.horizon
            .visible
            .iter()
            .any(|(c, e)| e.is_some() && c.overlaps(key))
    }

    pub(crate) fn set_mask(&self, materials: &mut Assets<HorizonMaterial>, mask: ChunkMask) {
        if let Some(mut mat) = materials.get_mut(&self.horizon.material)
            && mat.mask != mask
        {
            mat.mask = mask;
        }
    }
}

type Batch = Vec<(Coverage, Option<Mesh>)>;

#[derive(Default)]
pub(super) struct Horizon {
    material: Handle<HorizonMaterial>,
    visible: Vec<(Coverage, Option<Entity>)>,
    task: Option<Task<Batch>>,
    season: (i32, i32),
    high: bool,
    recolor: bool,
}

impl Horizon {
    pub(super) fn clear(&mut self, commands: &mut Commands) {
        self.material = Handle::default();
        self.task = None;
        self.retain(&[], commands);
    }

    fn update_inputs(&mut self, season: (i32, i32), atlas_changed: bool, high: bool) {
        if atlas_changed || self.season != season || self.high != high {
            self.season = season;
            self.high = high;
            self.task = None;
            self.recolor = true;
        }
    }

    fn light(
        &mut self,
        world: &Terrain,
        materials: &mut Assets<HorizonMaterial>,
        atlas: &Handle<Image>,
        now: f32,
    ) {
        let env = &world.environment;
        let light = super::light_intensity(sc_world::lighting::sky(env.sky, env.moon));
        if let Some(mut mat) = materials.get_mut(&self.material) {
            if mat.atlas != *atlas {
                mat.atlas = atlas.clone();
            }
            if mat.target != light {
                mat.from = mat.light;
                mat.start = now;
                mat.target = light;
            }
            if mat.light != light {
                mat.light = light.lerp(mat.from, super::relight::remaining(mat.start, now));
            }
        } else {
            self.material = materials.add(HorizonMaterial {
                mask: default(),
                atlas: atlas.clone(),
                light,
                from: light,
                target: light,
                start: now,
                shared_fog: Handle::default(),
            });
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
        atlas: &WorldAtlas,
        mut missing: Vec<Ring>,
    ) {
        let mut keep = Vec::new();
        for (coverage, _) in &self.visible {
            if !self.recolor && coverage.claim(&mut missing, tiles) {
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
            self.recolor = false;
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
        let high = self.high;
        let palette = Palette {
            averages: atlas.averages.clone(),
            slots: world.tiles,
            season: self.season,
        };
        self.task = Some(AsyncComputeTaskPool::get().spawn(async move {
            let surface = Surface {
                palette,
                tiles: &tiles,
                geo: &geo,
                flat,
                high,
            };
            batch.extend(missing.into_iter().map(|ring| ring.mesh(&surface)));
            batch
        }));
    }

    fn ready_distance(&self, eye: Vec2, requested: i32) -> f32 {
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
        let covered = (ring.half * ring.step) as f32 - offset.max(ring.step as f32);
        covered.clamp(0., requested as f32)
    }
}

pub fn update(
    mut commands: Commands,
    (client, options, game): (Res<Client>, Res<Options>, Res<Session>),
    (world, atlas, time): (Res<Terrain>, Res<WorldAtlas>, Res<Time<Real>>),
    mut scene: ResMut<Landscape>,
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<HorizonMaterial>>),
    mut air: ResMut<air_fog_view::Presentation>,
    mut camera: Single<(&Transform, &mut Projection), With<Player>>,
) {
    let eye = camera.0.translation.xz();
    let horizon = &mut scene.horizon;
    let mut settings = options.horizon;
    settings.seed_fill &= client.seed_terrain_available;
    air.horizon_distance = if let Some(subscription) = client.terrain_center()
        && !atlas.averages.is_empty()
        && settings.distance as i32 != 0
        && (settings.seed_fill || game.rules.live_terrain.enabled)
    {
        let sources = Sources {
            options: settings,
            live: game.rules.live_terrain,
            subscription,
        };
        if horizon.visible.iter().any(|(c, _)| {
            (!settings.seed_fill && c.ring.grid.seed_step.is_some())
                || (!sources.live.enabled && c.ring.grid.live.is_some())
        }) {
            horizon.clear(&mut commands);
        }
        horizon.update_inputs(world.season(), atlas.is_changed(), settings.detailed());
        horizon.light(&world, &mut materials, &atlas.image, time.elapsed_secs());
        horizon.refresh(
            &mut commands,
            &mut meshes,
            &world,
            &client.horizon_tiles,
            &atlas,
            sources.rings(eye, options.mesh_radius(&client) * 16),
        );
        horizon.ready_distance(eye, sources.distance())
    } else {
        horizon.clear(&mut commands);
        0.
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
    use sc_client::options::HorizonDistance;
    use sc_world::horizon::{HorizonQuality::*, LiveDistance};

    #[test]
    fn seed_rings_cover_each_preset_with_u16_indices() {
        let geo = Geography::new(1, default());
        let eye = Vec2::new(-1031.5, 511.9);
        for (quality, vertices) in [(Low, 625), (Medium, 1681), (High, 1681), (Ultra, 6561)] {
            for distance in HorizonDistance::ALL {
                let mut s = sources(true, false);
                s.options.quality = quality;
                s.options.distance = distance;
                let plan = s.rings(eye, 64);
                if distance == HorizonDistance::Off {
                    assert!(plan.is_empty());
                    continue;
                }
                let outer = plan.last().unwrap();
                let target = distance as i32;
                let radius = (outer.half - 1) * outer.step;
                assert!(radius >= target && radius / 2 < target);
                assert!(far(target as f32) > backdrop(target as f32));
                for pair in plan.windows(2) {
                    assert_eq!(pair[0].step * pair[0].edge_stride as i32, pair[1].step);
                    assert_eq!(pair[0].center % pair[1].step, IVec2::ZERO);
                    assert!(pair[1].hole == Hole::Finer(pair[0].center, pair[0].grid));
                }
                let mesh = outer.mesh(&surface(&geo, &Tiles::new())).1.unwrap();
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
            subscription: IVec2::ZERO,
            options: HorizonOptions {
                seed_fill: seed,
                quality: Medium,
                distance: HorizonDistance::M9728,
            },
            live: LiveSettings {
                enabled: live,
                quality: Low,
                distance: LiveDistance::M2048,
            },
        }
    }

    fn surface<'a>(geo: &'a Geography, tiles: &'a Tiles) -> Surface<'a> {
        let mut averages = vec![Vec3::ONE; 256];
        averages[18] = Vec3::X;
        let mut slots = [0; 1024];
        slots[7] = 18;
        Surface {
            palette: Palette {
                averages: averages.into(),
                slots,
                season: (0, 0),
            },
            geo,
            tiles,
            flat: true,
            high: false,
        }
    }

    fn tile(key: TileKey, revision: u64, height: u16) -> Arc<Tile> {
        Arc::new(Tile {
            key,
            revision,
            samples: [Sample {
                height,
                block_value: 7,
                climate: 0xcc,
                cover: sc_world::horizon::Cover::None,
            }; 256],
        })
    }

    #[test]
    fn detail_refines_near_rings_without_changing_live_or_shared_edges() {
        let geo = Geography::new(1, default());
        let tiles = Tiles::new();
        let mut sampler = surface(&geo, &tiles);
        let eye = Vec2::new(-917.5, 31.8);
        let mut s = sources(true, true);
        s.subscription = (eye / 16.).floor().as_ivec2();
        let low = s.rings(eye, 64);
        let mesh = low[0].mesh(&sampler).1.unwrap();
        assert!(!mesh.contains_attribute(Mesh::ATTRIBUTE_UV_0));
        s.options.quality = High;
        sampler.high = true;
        sampler.flat = false;
        let high = s.rings(eye, 64);
        assert!(low[3..] == high[3..]);
        for (i, (&a, &b)) in low.iter().zip(&high).enumerate() {
            assert!(a.grid.live == b.grid.live);
            assert_eq!(a.half * a.step, b.half * b.step);
            assert_eq!(b.step, if i < 2 { a.step / 2 } else { a.step });
        }
        for rings in high.windows(2) {
            let [a, b] = [rings[0], rings[1]];
            assert_eq!(a.step * a.edge_stride as i32, b.step);
            let p = a.center + IVec2::X * a.half * a.step;
            let mut deps = Revisions::new();
            assert_eq!(sampler.at(a, p, &mut deps), sampler.at(b, p, &mut deps));
        }
        let mesh = high[1].mesh(&sampler).1.unwrap();
        assert!(mesh.contains_attribute(Mesh::ATTRIBUTE_UV_0));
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
        assert_ne!(seed.height, 180.);
        let live = Vertex {
            slot: 18,
            height: 180.,
            rgb: Vec3::X,
            land: 1.,
        };
        assert_eq!(read(false, true, &tiles), Some(live));
        assert_eq!(read(true, true, &tiles), Some(live));
        let mut s = sources(true, true);
        s.options.quality = High;
        let ring = s.rings(Vec2::ZERO, 0)[0];
        let mut sampler = surface(&geo, &tiles);
        sampler.high = true;
        assert_eq!(sampler.at(ring, p, &mut Revisions::new()), Some(live));
        tiles.clear();
        assert_eq!(read(true, true, &tiles), Some(seed));
        assert_eq!(read(false, true, &tiles), None);
        let near = sources(true, true).rings(Vec2::ZERO, 64)[0];
        assert!(!near.carved(IVec2::ZERO));
        assert!(near.grid_at(near.center).is_some());
        assert!(!near.carved(IVec2::splat(64)));
    }

    #[test]
    fn distance_caps_live_and_seed_independently() {
        let mut s = sources(false, true);
        assert_eq!(s.distance(), 2048);
        s.options.seed_fill = true;
        assert_eq!(s.distance(), 9728);
        for fill in [false, true] {
            s.options.seed_fill = fill;
            s.options.distance = HorizonDistance::M512;
            assert_eq!(s.distance(), 512);
            s.options.distance = HorizonDistance::Off;
            assert!(s.rings(Vec2::ZERO, 64).is_empty());
        }
    }

    #[test]
    fn mixed_grids_stay_on_subscribed_steps_and_share_edges() {
        for eye in [Vec2::ZERO, Vec2::new(-917.5, 31.8), Vec2::new(63.9, -32.1)] {
            for quality in HorizonQuality::ALL {
                let mut s = sources(true, false);
                s.subscription = (eye / 16.).floor().as_ivec2();
                s.options.quality = quality;
                let seed = s.rings(eye, 64);
                for precision in HorizonQuality::ALL {
                    for distance in LiveDistance::ALL {
                        s.live = LiveSettings {
                            enabled: true,
                            quality: precision,
                            distance,
                        };
                        for fill in [false, true] {
                            s.options.seed_fill = fill;
                            let plan = s.rings(eye, 64);
                            let mut prev = None;
                            for (i, ring) in plan.iter().enumerate() {
                                assert_eq!((ring.half, ring.step), (seed[i].half, seed[i].step));
                                assert_eq!(ring.grid.seed_step.is_some(), fill);
                                if !fill {
                                    assert!(ring.grid.live.is_some());
                                }
                                if let Some(layer) = ring.grid.live {
                                    let step = layer.step;
                                    for sign in [-1, 1] {
                                        let corner =
                                            ring.center + IVec2::splat(sign * layer.radius);
                                        interpolate(corner, step, |q| {
                                            assert!(s.live.contains(
                                                s.subscription,
                                                TileKey::at(q, step as u16)
                                            ));
                                            Some(Vertex::default())
                                        });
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
            let sampler = surface(&geo, tiles);
            plan.iter().map(|r| r.mesh(&sampler)).collect::<Batch>()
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
        assert_eq!(v.height, 150.);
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
        let sampler = surface(&geo, &tiles);
        let s = sources(true, true);
        let plan = s.rings(Vec2::ZERO, 0);
        let mut moved = s.rings(Vec2::X * 5., 0);
        let mut seed = sources(true, false).rings(Vec2::ZERO, 0);
        for (i, ring) in plan[..3].iter().enumerate() {
            let (coverage, _) = ring.mesh(&sampler);
            assert_eq!(coverage.claim(&mut moved, &tiles), i == 2);
            assert!(!coverage.claim(&mut seed, &tiles));
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn input_changes_cancel_pending_meshes() {
        let executor = bevy::tasks::ThreadExecutor::new();
        let mut h = Horizon {
            task: Some(executor.spawn(std::future::pending())),
            ..default()
        };
        h.update_inputs((0, 0), false, false);
        assert!(h.task.is_some() && !h.recolor);
        h.update_inputs((0, 0), true, false);
        assert!(h.task.is_none() && h.recolor);
        h.task = Some(executor.spawn(std::future::pending()));
        h.update_inputs((1, 0), false, false);
        assert!(h.task.is_none());
        for high in [true, false] {
            h.recolor = false;
            h.task = Some(executor.spawn(std::future::pending()));
            h.update_inputs((1, 0), false, high);
            assert!(h.task.is_none() && h.recolor);
        }
        h.task = Some(executor.spawn(std::future::pending()));
        h.clear(&mut World::new().commands());
        assert!(h.task.is_none());
    }

    #[test]
    fn fog_range_tracks_the_outer_ring_independently_of_local_gaps() {
        let geo = Geography::new(1, default());
        let mut h = Horizon::default();
        let ready = |h: &Horizon, d| h.ready_distance(Vec2::ZERO, d);
        assert_eq!(ready(&h, 9728), 0.);
        let build = |s: Sources, tiles: &Tiles, near| {
            let sampler = surface(&geo, tiles);
            s.rings(Vec2::ZERO, near)
                .into_iter()
                .map(|ring| {
                    let (coverage, mesh) = ring.mesh(&sampler);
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
        assert_eq!(ready(&h, 2048), 2048.);
        assert!(!h.visible.iter().any(|(c, _)| c.overlaps(IVec2::splat(16))));
        h.visible = build(sources(true, true), &tiles, 0);
        assert_eq!(ready(&h, 19456), 9728.);
        assert_eq!(ready(&h, 2432), 2432.);
        assert_eq!(h.ready_distance(Vec2::splat(12000.), 9728), 0.);

        h.visible = build(sources(true, false), &tiles, 64);
        h.visible.reverse();
        for x in [4., 5.] {
            assert_eq!(h.ready_distance(Vec2::splat(x), 9728), 9728.);
        }
        assert!(h.visible.iter().any(|(c, _)| c.overlaps(IVec2::ZERO)));

        let mut low = sources(true, false);
        low.options.quality = Low;
        h.visible = build(low, &tiles, 32);
        assert_eq!(ready(&h, 9728), 9728.);
    }
}
