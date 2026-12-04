//! Read-only musket smoke, original simulation/atlas and Bevy lighting.
use crate::{
    Page, Player, Session,
    gun_smoke::Pool,
    weather_splash_view::{SplashMaterial, particle_material},
};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use std::collections::BTreeSet;
struct System {
    id: u64,
    pool: Pool,
}
#[derive(Component)]
pub struct Sprite(u64, usize);
#[derive(Resource, Default)]
pub struct Presentation {
    pub pending: Vec<([f32; 3], [f32; 3], u32, u64)>,
    systems: Vec<System>,
    seen: BTreeSet<u64>,
    meshes: Vec<Handle<Mesh>>,
    material: Option<Handle<SplashMaterial>>,
    pub emissions: usize,
    pub drawn_frames: usize,
    pub active: usize,
}
pub fn quad(slot: usize, flip_x: bool, flip_y: bool) -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![[-1., -1., 0.], [1., -1., 0.], [1., 1., 0.], [-1., 1., 0.]],
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 0., 1.]; 4])
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_UV_0,
        crate::gun_smoke::uv(slot, flip_x, flip_y).to_vec(),
    )
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w> {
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
        game,
        time,
        assets,
        mut display,
    } = view;
    if display.meshes.is_empty() {
        display.meshes = (0..36)
            .map(|i| meshes.add(quad(i / 4, i & 1 != 0, i & 2 != 0)))
            .collect();
        display.material = Some(materials.add(particle_material(StandardMaterial {
            base_color_texture: Some(assets.load("imported/Textures/GunSmokeParticle.png")),
            alpha_mode: AlphaMode::Premultiplied,
            cull_mode: None,
            reflectance: 0.,
            perceptual_roughness: 1.,
            ..default()
        })));
    }
    let Some(particle_material) = display.material.clone() else {
        return;
    };
    for (position, direction, seed, id) in std::mem::take(&mut display.pending) {
        if !display.seen.insert(id) {
            continue;
        }
        // Bound presentation memory independently of the authority and physics.
        if display.systems.len() >= 64 {
            display.systems.remove(0);
        }
        display.systems.push(System {
            id,
            pool: Pool::new(
                seed,
                Vec3::from_array(position),
                Vec3::from_array(direction),
            ),
        });
        display.emissions += 1;
    }
    if display.seen.len() > 4096 {
        let keep = display.seen.iter().rev().take(2048).copied().collect();
        display.seen = keep;
    }
    if game.playing || matches!(game.page, Page::Craft | Page::Stats) {
        display
            .systems
            .retain_mut(|s| !s.pool.simulate(time.delta_secs().min(0.1)));
    }
    let show = game.started
        && matches!(
            game.page,
            Page::Home | Page::Pause | Page::Craft | Page::Stats
        );
    let rotation = Transform::default()
        .looking_to(*camera.forward(), Vec3::Y)
        .rotation;
    let mut present = BTreeSet::new();
    let mut drawn = 0;
    for (entity, id, mut transform, mut visibility, mut mesh) in &mut sprites {
        let Some(system) = display.systems.iter().find(|s| s.id == id.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        let p = &system.pool.particles[id.1];
        present.insert((id.0, id.1));
        transform.translation = p.position;
        transform.rotation = rotation;
        transform.scale = Vec3::splat(p.size);
        *mesh = Mesh3d(
            display.meshes[p.slot * 4 + usize::from(p.flip_x) + 2 * usize::from(p.flip_y)].clone(),
        );
        *visibility = if show && p.active {
            drawn += 1;
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    if drawn > 0 {
        display.drawn_frames += 1;
    }
    display.active = drawn;
    for s in &display.systems {
        for (i, p) in s
            .pool
            .particles
            .iter()
            .enumerate()
            .filter(|(i, p)| p.active && !present.contains(&(s.id, *i)))
        {
            commands.spawn((
                Sprite(s.id, i),
                Mesh3d(
                    display.meshes[p.slot * 4 + usize::from(p.flip_x) + 2 * usize::from(p.flip_y)]
                        .clone(),
                ),
                MeshMaterial3d(particle_material.clone()),
                Transform::from_translation(p.position)
                    .with_rotation(rotation)
                    .with_scale(Vec3::splat(p.size)),
                if show {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                },
            ));
        }
    }
}
