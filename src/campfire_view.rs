//! World flames follow replicated blocks; campfires drain and furnaces disappear immediately.
use crate::weather_splash_view::{SplashMaterial, particle_material};
use crate::{
    Player, Session,
    client::Client,
    terrain::Terrain,
    world_fire_effects::{Emitters, Kind},
};
use bevy::prelude::*;
use std::collections::{BTreeMap, HashMap};
#[derive(Component)]
pub struct Flame(u64, usize);
struct ChunkEffects {
    revision: u64,
    flames: Vec<([i32; 3], Kind)>,
    fires: Vec<[i32; 3]>,
}
type ChunkCells = HashMap<IVec2, ChunkEffects>;
#[derive(Resource, Default)]
pub struct Presentation {
    pub(crate) systems: Emitters,
    scan: crate::fire_sound::Scan,
    pub fire_volume: f32,
    cached: ChunkCells,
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
    display.cached.retain(|k, _| world.chunks.contains_key(k));
    for (&k, chunk) in &world.chunks {
        let revision = client.revision(k);
        if display
            .cached
            .get(&k)
            .is_some_and(|c| c.revision == revision)
        {
            continue;
        }
        let origin = IVec3::new(k.x * 16, 0, k.y * 16);
        let mut flames: Vec<_> = chunk
            .positions_of(209)
            .into_iter()
            .filter_map(|p| {
                let data = chunk.data(p.x, p.y, p.z);
                (data > 0).then_some(((origin + p).to_array(), Kind::Campfire(data)))
            })
            .collect();
        flames.extend(
            chunk
                .positions_of(65)
                .into_iter()
                .map(|p| ((origin + p).to_array(), Kind::Furnace)),
        );
        flames.extend(chunk.positions_of(31).into_iter().map(|p| {
            (
                (origin + p).to_array(),
                Kind::Torch(chunk.data(p.x, p.y, p.z)),
            )
        }));
        flames.extend(
            chunk
                .positions_of(132)
                .into_iter()
                .map(|p| ((origin + p).to_array(), Kind::Lantern)),
        );
        let fires = chunk
            .positions_of(104)
            .into_iter()
            .map(|p| (origin + p).to_array())
            .collect();
        display.cached.insert(
            k,
            ChunkEffects {
                revision,
                flames,
                fires,
            },
        );
    }
    let cells: BTreeMap<_, _> = display
        .cached
        .values()
        .flat_map(|c| c.flames.iter().copied())
        .collect();
    let fires = display
        .cached
        .values()
        .flat_map(|c| c.fires.iter().copied())
        .collect();
    display.systems.sync(&cells);
    display.scan.reconcile(&fires);
    let dt = time.delta_secs();
    if game.playing {
        display.scan.update(dt, camera.translation);
    }
    display.fire_volume = display.scan.volume;
    display.systems.items.retain_mut(|e| {
        if game.playing && e.pool.simulate(dt.min(0.1)) {
            return false;
        }
        e.drawable = e.pool.draw(camera.translation, *camera.forward());
        true
    });
    if crate::spread::periodic(time.elapsed_secs_f64(), dt, 0.5) {
        let d = cells
            .iter()
            .filter_map(|(p, k)| matches!(k, Kind::Campfire(_)).then_some(p))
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
        *visibility = if game.playing && e.drawable && p.active {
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
                if game.playing && e.drawable {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                },
            ));
        }
    }
}
