//! Read-only client presentation of authoritative burn-away events.
use crate::weather_splash_view::{SplashMaterial, particle_material};
use sc_client::{
    Player,
    Session,
};
use crate::burnt_debris::{Budget, Pool};
use sc_world::terrain::Terrain;
use bevy::prelude::*;
use std::collections::{BTreeSet, HashMap};
struct System {
    serial: u64,
    pool: Pool,
}
#[derive(Component)]
pub struct Sprite(u64, usize);
#[derive(Resource, Default)]
pub struct Presentation {
    pub pending: Vec<([i32; 3], u64)>,
    systems: Vec<System>,
    budget: Budget,
    next: u64,
    meshes: Vec<Handle<Mesh>>,
    materials: HashMap<[u8; 4], Handle<SplashMaterial>>,
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w> {
    world: Res<'w, Terrain>,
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
        &'static Sprite,
        &'static mut Transform,
        &'static mut Visibility,
        &'static mut Mesh3d,
        &'static mut MeshMaterial3d<SplashMaterial>,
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
        game,
        time,
        assets,
        mut display,
    } = view;
    if display.meshes.is_empty() {
        display.meshes = (0..9)
            .map(|i| meshes.add(crate::blast_view::quad(i)))
            .collect();
    }
    for (cell, batch) in std::mem::take(&mut display.pending) {
        let point = IVec3::from_array(cell).as_vec3();
        if !display.budget.accept(batch, point, camera.translation) {
            continue;
        }
        let serial = display.next;
        display.next += 1;
        // Original per-particle byte fade is retained. Bevy PBR supplies the approved
        // enhanced lighting; terrain simulation light propagation is still pending.
        display.systems.push(System {
            serial,
            pool: Pool::new(9217 ^ serial as u32, point + Vec3::splat(0.5), [255; 4]),
        });
    }
    if game.world_view_animating() {
        display.systems.retain_mut(|s| {
            !s.pool.simulate(time.delta_secs(), |a, b| {
                sc_world::raycast::segment(&world, a, b).map(|hit| hit.face)
            })
        });
    }
    let colors: BTreeSet<_> = display
        .systems
        .iter()
        .flat_map(|s| {
            s.pool
                .particles
                .iter()
                .filter(|p| p.active)
                .map(|p| p.color)
        })
        .collect();
    for color in colors {
        display.materials.entry(color).or_insert_with(|| {
            materials.add(particle_material(StandardMaterial {
                base_color: Color::srgba_u8(color[0], color[1], color[2], color[3]),
                base_color_texture: Some(assets.load("imported/Textures/FireParticle.png")),
                alpha_mode: AlphaMode::Premultiplied,
                cull_mode: None,
                perceptual_roughness: 1.,
                reflectance: 0.,
                ..default()
            }))
        });
    }
    let visible = game.world_view_visible();
    let mut existing = BTreeSet::new();
    for (entity, id, mut transform, mut visibility, mut mesh, mut material) in &mut sprites {
        let Some(s) = display.systems.iter().find(|s| s.serial == id.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        let p = &s.pool.particles[id.1];
        existing.insert((id.0, id.1));
        transform.translation = Vec3::from_array(p.position);
        transform.rotation = camera.rotation;
        transform.scale = Vec3::splat(p.size);
        *mesh = Mesh3d(display.meshes[p.slot.min(8)].clone());
        if let Some(handle) = display.materials.get(&p.color) {
            *material = MeshMaterial3d(handle.clone());
        }
        *visibility = if visible && p.active {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    for s in &display.systems {
        for (i, p) in s
            .pool
            .particles
            .iter()
            .enumerate()
            .filter(|(i, p)| p.active && !existing.contains(&(s.serial, *i)))
        {
            commands.spawn((
                Sprite(s.serial, i),
                Mesh3d(display.meshes[p.slot.min(8)].clone()),
                MeshMaterial3d(display.materials[&p.color].clone()),
                Transform::from_translation(Vec3::from_array(p.position))
                    .with_rotation(camera.rotation)
                    .with_scale(Vec3::splat(p.size)),
                if visible {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                },
            ));
        }
    }
}
