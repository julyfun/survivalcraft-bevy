//! Firework burst particle rendering (single batched dynamic mesh).
use crate::weather_splash_view::{SplashMaterial, particle_material};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use sc_client::{Player, Session};
use sc_core::noise::Random;
use std::collections::BTreeSet;
use std::f32::consts::TAU;

struct Particle {
    position: Vec3,
    velocity: Vec3,
    size: f32,
    ttl: f32,
    fade_rate: f32,
    base_color: [f32; 3],
    color: [f32; 4],
    slot: u8,
    flicker: f32,
    trail_rate: f32,
    trail_acc: f32,
}

#[derive(Component)]
pub struct Batch;

#[derive(Resource, Default)]
pub struct Presentation {
    pub pending: Vec<([f32; 3], u32, u32, u64)>,
    particles: Vec<Particle>,
    seen: BTreeSet<u64>,
    batch: Option<(Entity, Handle<Mesh>)>,
    material: Option<Handle<SplashMaterial>>,
}

fn rand_f(rng: &mut Random, lo: f32, hi: f32) -> f32 {
    lo + (hi - lo) * rng.unit()
}

fn rand_dir(rng: &mut Random) -> Vec3 {
    loop {
        let v = Vec3::new(
            rng.unit() * 2. - 1.,
            rng.unit() * 2. - 1.,
            rng.unit() * 2. - 1.,
        );
        let len_sq = v.length_squared();
        if len_sq > 0.01 && len_sq <= 1. {
            return v / len_sq.sqrt();
        }
    }
}

fn spawn_burst(particles: &mut Vec<Particle>, origin: Vec3, data: u32, seed: u32) {
    let mut rng = Random::new(seed ^ 0x4657_524b);
    let shape = sc_world::fireworks::shape(data);
    let flicker = sc_world::fireworks::flickering(data);
    let scale = sc_world::fireworks::scale(data);
    let [r, g, b] = sc_world::fireworks::color(data);
    let base = Color::srgb_u8(r, g, b).to_linear().to_f32_array();
    let rgb = [base[0], base[1], base[2]];

    let (count, speed_min, speed_max, ttl_min, ttl_max, trail_rate) = match shape {
        0 => (100, 8., 16., 0.5, 2.0, 0.),
        1 => (200, 13., 26., 1.0, 3.0, 0.),
        2 => (150, 10., 22., 0.8, 2.5, 0.),
        3 => (90, 14., 22., 1.0, 2.5, 0.),
        4 => (160, 18., 22., 1.0, 2.5, 0.),
        5 => (40, 14., 22., 0.8, 1.8, 12.),
        6 => (40, 18., 28., 1.2, 2.8, 18.),
        _ => (24, 20., 26., 0.8, 2.5, 16.),
    };
    let disc_tilt = Quat::from_euler(
        EulerRot::XYZ,
        rand_f(&mut rng, -0.6, 0.6),
        rand_f(&mut rng, 0., TAU),
        rand_f(&mut rng, -0.6, 0.6),
    );
    let phase = rand_f(&mut rng, 0., TAU);

    for i in 0..count {
        if particles.len() >= 1200 {
            break;
        }
        let dir = match shape {
            3 => {
                let a = phase + TAU * i as f32 / count as f32;
                disc_tilt * Vec3::new(a.cos(), rand_f(&mut rng, -0.08, 0.08), a.sin()).normalize()
            }
            7 => {
                let a = phase + TAU * i as f32 / count as f32;
                Vec3::new(
                    a.sin() + rand_f(&mut rng, -0.1, 0.1),
                    0.,
                    a.cos() + rand_f(&mut rng, -0.1, 0.1),
                )
            }
            _ => rand_dir(&mut rng),
        };
        let speed = rand_f(&mut rng, speed_min, speed_max) * scale;
        let bright = rand_f(&mut rng, 0.5, 1.0);
        let c = [rgb[0] * bright, rgb[1] * bright, rgb[2] * bright];
        particles.push(Particle {
            position: origin,
            velocity: dir * speed,
            size: 0.22 * scale,
            ttl: rand_f(&mut rng, ttl_min, ttl_max),
            fade_rate: rand_f(&mut rng, 1.0, 3.0),
            base_color: c,
            color: [c[0], c[1], c[2], 1.],
            slot: (rng.unit() * 4.) as u8 & 3,
            flicker,
            trail_rate,
            trail_acc: 0.,
        });
    }
}

#[expect(clippy::too_many_arguments, reason = "Bevy system parameters")]
pub fn update(
    mut commands: Commands,
    game: Res<Session>,
    time: Res<Time>,
    assets: Res<AssetServer>,
    mut display: ResMut<Presentation>,
    camera: Single<&Transform, With<Player>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SplashMaterial>>,
) {
    let display = &mut *display;
    let material = display.material.get_or_insert_with(|| {
        materials.add(particle_material(StandardMaterial {
            base_color_texture: Some(assets.load("imported/Textures/FireworksParticle.png")),
            unlit: true,
            alpha_mode: AlphaMode::Add,
            cull_mode: None,
            ..default()
        }))
    });
    for (position, data, seed, serial) in std::mem::take(&mut display.pending) {
        if !display.seen.insert(serial) {
            continue;
        }
        spawn_burst(&mut display.particles, Vec3::from_array(position), data, seed);
    }
    if display.seen.len() > 2048 {
        display.seen = display.seen.iter().rev().take(1024).copied().collect();
    }

    if game.world_view_animating() {
        let dt = time.delta_secs().clamp(0., 0.1);
        let drag = 0.25_f32.powf(dt);
        let mut spawned = Vec::new();
        let t = time.elapsed_secs();
        display.particles.retain_mut(|p| {
            p.ttl -= dt;
            if p.ttl <= 0. {
                return false;
            }
            p.position += p.velocity * dt;
            p.velocity = p.velocity * drag + Vec3::new(0., -5. * dt, 0.);
            let alpha = (p.ttl * p.fade_rate).min(1.);
            let blink = if p.flicker > 0. && ((t * 25. + p.position.x * 7.).sin() < -0.2) {
                1. - p.flicker
            } else {
                1.
            };
            let k = alpha * blink;
            p.color = [
                p.base_color[0] * k,
                p.base_color[1] * k,
                p.base_color[2] * k,
                alpha,
            ];
            if p.trail_rate > 0. && spawned.len() < 120 {
                p.trail_acc += p.trail_rate * dt;
                while p.trail_acc >= 1. {
                    p.trail_acc -= 1.;
                    spawned.push(Particle {
                        position: p.position,
                        velocity: p.velocity * 0.15,
                        size: p.size * 0.6,
                        ttl: 0.35,
                        fade_rate: 3.0,
                        base_color: p.base_color,
                        color: p.color,
                        slot: p.slot,
                        flicker: 0.,
                        trail_rate: 0.,
                        trail_acc: 0.,
                    });
                }
            }
            true
        });
        display.particles.extend(spawned);
    }

    let n = display.particles.len();
    if n == 0 {
        if let Some((entity, _)) = display.batch.take() {
            commands.entity(entity).despawn();
        }
        return;
    }
    let right = camera.rotation * Vec3::X;
    let up = camera.rotation * Vec3::Y;
    let mut pos = Vec::with_capacity(n * 4);
    let mut normals = Vec::with_capacity(n * 4);
    let mut uv = Vec::with_capacity(n * 4);
    let mut colors = Vec::with_capacity(n * 4);
    let mut indices = Vec::with_capacity(n * 6);
    for (i, p) in display.particles.iter().enumerate() {
        let base = (i * 4) as u32;
        let rx = right * p.size;
        let uy = up * p.size;
        pos.extend_from_slice(&[
            (p.position - rx - uy).to_array(),
            (p.position + rx - uy).to_array(),
            (p.position + rx + uy).to_array(),
            (p.position - rx + uy).to_array(),
        ]);
        normals.extend_from_slice(&[[0., 0., 1.]; 4]);
        let sx = (p.slot & 1) as f32 * 0.5;
        let sy = ((p.slot >> 1) & 1) as f32 * 0.5;
        uv.extend_from_slice(&[
            [sx, sy + 0.5],
            [sx + 0.5, sy + 0.5],
            [sx + 0.5, sy],
            [sx, sy],
        ]);
        colors.extend_from_slice(&[p.color; 4]);
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    let geometry = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices));
    if let Some((_, handle)) = &display.batch {
        if let Some(mut mesh) = meshes.get_mut(handle) {
            *mesh = geometry;
        }
        return;
    }
    let mesh = meshes.add(geometry);
    let entity = commands
        .spawn((
            Batch,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::IDENTITY,
        ))
        .id();
    display.batch = Some((entity, mesh));
}
