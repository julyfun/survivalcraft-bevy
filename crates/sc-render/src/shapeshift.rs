//! Blue flames follow the interpolated body until the authority ends the shift.
use crate::{
    particle_atlas,
    weather_splash_view::{SplashMaterial, particle_material},
    wildlife::Grazer,
};
use bevy::prelude::*;
use sc_client::{Player, Session};
use sc_core::noise::Random;
use sc_world::catalog::Catalog;
use std::collections::HashMap;

const CAPACITY: usize = 40;

struct Particle {
    position: Vec3,
    rise: f32,
    age: f32,
    lifetime: f32,
    frame: usize,
}

struct Emitter {
    random: Random,
    rate: f32,
    carry: f32,
    particles: Vec<Particle>,
}

impl Emitter {
    fn advance(&mut self, dt: f32, body: Option<(Vec3, Vec3)>) -> bool {
        let random = &mut self.random;
        self.particles.retain_mut(|p| {
            p.age += dt;
            if p.age >= p.lifetime {
                return false;
            }
            p.position.y += p.rise * dt;
            let slot = ((9.9 * p.age / p.lifetime) as usize).min(8);
            p.frame = slot * 4 + (random.integer() & 3) as usize;
            true
        });
        let Some((feet, size)) = body else {
            self.rate = 0.;
            self.carry = 0.;
            return !self.particles.is_empty();
        };
        self.rate = (self.rate + 15. * dt).min(35.);
        self.carry += self.rate * dt;
        let count = (self.carry as usize).min(CAPACITY - self.particles.len());
        self.carry = self.carry.fract();
        for _ in 0..count {
            let offset = Vec3::new(random.unit() - 0.5, random.unit(), random.unit() - 0.5);
            self.particles.push(Particle {
                position: feet + size * offset,
                rise: 0.5 + random.unit(),
                age: 0.,
                lifetime: 0.75 + 0.75 * random.unit(),
                frame: (random.integer() & 3) as usize,
            });
        }
        true
    }
}

#[derive(Component)]
pub struct Sprite;

#[derive(Resource, Default)]
pub struct Presentation {
    emitters: HashMap<Entity, Emitter>,
    frames: Vec<Handle<Mesh>>,
    material: Handle<SplashMaterial>,
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w> {
    game: Res<'w, Session>,
    time: Res<'w, Time>,
    catalog: Res<'w, Catalog>,
    assets: Res<'w, AssetServer>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<SplashMaterial>>,
}

type Sprites<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut Transform,
        &'static mut Mesh3d,
        &'static mut Visibility,
    ),
    (With<Sprite>, Without<Player>, Without<Grazer>),
>;

pub fn update(
    mut commands: Commands,
    mut view: View,
    mut display: ResMut<Presentation>,
    camera: Single<&Transform, With<Player>>,
    herd: Query<(Entity, &Transform, &Grazer)>,
    mut sprites: Sprites,
) {
    if view.game.world_view_animating() {
        let dt = view.time.delta_secs().min(0.1);
        for (entity, _, animal) in &herd {
            if animal.pose().transforming {
                display.emitters.entry(entity).or_insert_with(|| Emitter {
                    random: Random::new(entity.to_bits() as u32),
                    rate: 0.,
                    carry: 0.,
                    particles: Vec::with_capacity(CAPACITY),
                });
            }
        }
        display.emitters.retain(|&entity, emitter| {
            let body = herd.get(entity).ok().and_then(|(_, transform, animal)| {
                if !animal.pose().transforming {
                    return None;
                }
                let size = view.catalog.creatures.bodies.get(&animal.template)?.size;
                Some((transform.translation, Vec3::from_array(size)))
            });
            emitter.advance(dt, body)
        });
    }
    if display.emitters.is_empty() && sprites.is_empty() {
        return;
    }
    if display.frames.is_empty() {
        display.frames = particle_atlas::meshes(&mut view.meshes, 3);
        display.material = view.materials.add(particle_material(StandardMaterial {
            base_color_texture: Some(view.assets.load("imported/Textures/ShapeshiftParticle.png")),
            unlit: true,
            alpha_mode: AlphaMode::Premultiplied,
            cull_mode: None,
            ..default()
        }));
    }
    let visibility = if view.game.world_view_visible() {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    // Sprites are interchangeable. Reuse them across emitters as particles expire.
    let mut available = sprites.iter_mut();
    for p in display.emitters.values().flat_map(|e| &e.particles) {
        let mesh = Mesh3d(display.frames[p.frame].clone());
        let transform = Transform::from_translation(p.position)
            .with_rotation(camera.rotation)
            .with_scale(Vec3::splat(0.4));
        if let Some((_, mut t, mut m, mut visible)) = available.next() {
            *t = transform;
            *m = mesh;
            *visible = visibility;
        } else {
            commands.spawn((
                Sprite,
                mesh,
                MeshMaterial3d(display.material.clone()),
                transform,
                visibility,
            ));
        }
    }
    for (entity, ..) in available {
        commands.entity(entity).despawn();
    }
}
