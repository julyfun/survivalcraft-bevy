//! World flames follow replicated blocks; campfires drain and furnaces disappear immediately.
use crate::weather_splash_view::{SplashMaterial, particle_material};
use sc_client::{
    Player,
    Session,
    client::Client,
};
use sc_world::terrain::Terrain;
use crate::world_fire_effects::{Emitters, Kind};
use bevy::prelude::*;
use std::collections::{BTreeMap, HashMap};
#[derive(Component)]
pub struct Flame(u64, usize);
fn flame_kind(id: u16, data: u32) -> Option<Kind> {
    match id {
        17 => Some(Kind::WickerLamp),
        31 => Some(Kind::Torch(data)),
        65 => Some(Kind::Furnace),
        132 => Some(Kind::JackOLantern),
        209 if data != 0 => Some(Kind::Campfire(data)),
        _ => None,
    }
}
struct ChunkEffects {
    revision: u64,
    flames: Vec<([i32; 3], Kind)>,
    fires: Vec<[i32; 3]>,
}
type ChunkCells = HashMap<IVec2, ChunkEffects>;
#[derive(Resource, Default)]
pub struct Presentation {
    pub systems: Emitters,
    scan: sc_audio::fire_sound::Scan,
    pub fire_volume: f32,
    cached: ChunkCells,
    last_fuses: Vec<[i32; 3]>,
    campfires: Vec<[i32; 3]>,
    last_terrain_revision: Option<u64>,
    last_world_resets: u32,
    meshes: Vec<Handle<Mesh>>,
    material: Option<Handle<SplashMaterial>>,
    pub volume: f32,
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w> {
    world: Res<'w, Terrain>,
    client: Res<'w, Client>,
    game: Res<'w, Session>,
    time: Res<'w, Time>,
    assets: Res<'w, AssetServer>,
    display: ResMut<'w, Presentation>,
}
type Sprites<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Flame,
        &'static mut Transform,
        &'static mut Visibility,
        &'static mut Mesh3d,
    ),
    Without<Player>,
>;
pub fn update(
    mut commands: Commands,
    view: View,
    camera: Single<&Transform, With<Player>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SplashMaterial>>,
    mut sprites: Sprites,
) {
    let View {
        world,
        client,
        game,
        time,
        assets,
        mut display,
    } = view;
    if display.material.is_none() {
        display.meshes = (0..9)
            .map(|i| meshes.add(crate::blast_view::quad(i)))
            .collect();
        display.material = Some(materials.add(particle_material(StandardMaterial {
            base_color_texture: Some(assets.load("imported/Textures/FireParticle.png")),
            unlit: true,
            cull_mode: None,
            alpha_mode: AlphaMode::Premultiplied,
            ..default()
        })));
    }
    let Some(particle_material) = display.material.clone() else {
        return;
    };
    let world_reset = display.last_world_resets != client.world_resets;
    let rescan = world_reset
        || display.last_terrain_revision != Some(client.terrain_revision)
        || display.cached.len() != world.chunks.len();
    let fuses_changed = display.last_fuses != client.fuses;
    if rescan || fuses_changed {
        let mut changed = world_reset || fuses_changed;
        if world_reset {
            display.cached.clear();
            display.systems.clear();
            display.last_world_resets = client.world_resets;
        }
        if rescan {
            let before = display.cached.len();
            display.cached.retain(|k, _| world.chunks.contains_key(k));
            if display.cached.len() != before {
                changed = true;
            }
            for (&k, chunk) in &world.chunks {
                let revision = client.revision(k);
                if display
                    .cached
                    .get(&k)
                    .is_some_and(|c| c.revision == revision)
                {
                    continue;
                }
                changed = true;
                let origin = IVec3::new(k.x * 16, 0, k.y * 16);
                let mut flames = Vec::new();
                let mut fires = Vec::new();
                for (p, id) in chunk
                    .positions_matching(|id| matches!(id, 17 | 31 | 65 | 104 | 132 | 209))
                {
                    let point = (origin + p).to_array();
                    if id == 104 {
                        fires.push(point);
                        continue;
                    }
                    if let Some(kind) = flame_kind(id, chunk.data(p.x, p.y, p.z)) {
                        flames.push((point, kind));
                    }
                }
                display.cached.insert(
                    k,
                    ChunkEffects {
                        revision,
                        flames,
                        fires,
                    },
                );
            }
            display.last_terrain_revision = Some(client.terrain_revision);
        }
        if changed {
            display.last_fuses.clone_from(&client.fuses);
            let mut cells: BTreeMap<_, _> = display
                .cached
                .values()
                .flat_map(|c| c.flames.iter().copied())
                .collect();
            for &cell in &client.fuses {
                let offset = match world.get(IVec3::from_array(cell)) {
                    105 | 234 => Vec3::new(0.592289, 0.432572, 0.523557),
                    106 | 235 => Vec3::new(0.633512, 0.660302, 0.539465),
                    107 | 236 => Vec3::new(0.737635, 0.998464, 0.549800),
                    _ => continue,
                };
                cells.insert(cell, Kind::Fuse(offset));
            }
            let fires = display
                .cached
                .values()
                .flat_map(|c| c.fires.iter().copied())
                .collect();
            display.campfires.clear();
            display.campfires.extend(
                cells
                    .iter()
                    .filter_map(|(&p, k)| matches!(k, Kind::Campfire(_)).then_some(p)),
            );
            display.systems.sync(&cells);
            display.scan.reconcile(&fires);
        }
    }
    display.systems.sync_trails(&client.trails);
    let dt = time.delta_secs();
    let visible = game.world_view_visible();
    let animate = game.world_view_animating();
    if visible {
        display.scan.update(dt, camera.translation);
    }
    display.fire_volume = display.scan.volume;
    display.systems.items.retain_mut(|e| {
        if animate && e.pool.simulate(dt.min(0.1)) {
            return false;
        }
        e.drawable = e.pool.draw(camera.translation, *camera.forward());
        true
    });
    if sc_world::spread::periodic(time.elapsed_secs_f64(), dt, 0.5) {
        let d = display
            .campfires
            .iter()
            .map(|p| {
                camera
                    .translation
                    .distance_squared(IVec3::from_array(*p).as_vec3())
            })
            .fold(f32::MAX, f32::min)
            .sqrt();
        display.volume = if d > 2. {
            2. / (2. + 2. * (d - 2.))
        } else {
            1.
        };
    }
    if display.systems.items.is_empty() && sprites.is_empty() {
        return;
    }
    let mut existing = std::collections::BTreeSet::new();
    let by_serial: HashMap<_, _> = display
        .systems
        .items
        .iter()
        .enumerate()
        .map(|(i, e)| (e.serial, i))
        .collect();
    for (entity, id, mut transform, mut visibility, mut mesh) in &mut sprites {
        let Some(e) = by_serial.get(&id.0).map(|&i| &display.systems.items[i]) else {
            commands.entity(entity).despawn();
            continue;
        };
        existing.insert((id.0, id.1));
        let p = &e.pool.particles[id.1];
        transform.translation = Vec3::from_array(p.position);
        transform.rotation = camera.rotation;
        transform.scale = Vec3::new(
            if p.flip_x { -p.size } else { p.size },
            if p.flip_y { -p.size } else { p.size },
            p.size,
        );
        *mesh = Mesh3d(display.meshes[p.slot.min(8)].clone());
        *visibility = if visible && e.drawable && p.active {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    for e in &display.systems.items {
        for (i, p) in e
            .pool
            .particles
            .iter()
            .enumerate()
            .filter(|(i, p)| p.active && !existing.contains(&(e.serial, *i)))
        {
            commands.spawn((
                Flame(e.serial, i),
                Mesh3d(display.meshes[p.slot.min(8)].clone()),
                MeshMaterial3d(particle_material.clone()),
                Transform::from_translation(Vec3::from_array(p.position))
                    .with_rotation(camera.rotation)
                    .with_scale(Vec3::new(
                        if p.flip_x { -p.size } else { p.size },
                        if p.flip_y { -p.size } else { p.size },
                        p.size,
                    )),
                if visible && e.drawable {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                },
            ));
        }
    }
}
