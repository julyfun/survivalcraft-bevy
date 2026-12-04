//! Client-only body flame pools. Stopped emitters drain independently of a new ignition.
use crate::weather_splash_view::{SplashMaterial, particle_material};
use crate::{Player, Session, client::Client, locomotion::BodyId, on_fire_particles::Pool};
use bevy::prelude::*;
struct Emitter {
    id: BodyId,
    serial: u64,
    pool: Pool,
    drawable: bool,
    sound_volume: f32,
}
#[derive(Component)]
pub struct Flame(u64, usize);
#[derive(Component)]
pub struct FireLoop;
#[derive(Resource)]
pub struct Presentation {
    systems: Vec<Emitter>,
    next: u64,
    meshes: Vec<Handle<Mesh>>,
    material: Option<Handle<SplashMaterial>>,
    loop_started: bool,
    volume: f32,
    smoothed: f32,
}
impl Default for Presentation {
    fn default() -> Self {
        Self {
            systems: Vec::new(),
            next: 1,
            meshes: Vec::new(),
            material: None,
            loop_started: false,
            volume: 0.,
            smoothed: 0.,
        }
    }
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w> {
    client: Res<'w, Client>,
    game: Res<'w, Session>,
    assets: Res<'w, AssetServer>,
    time: Res<'w, Time>,
    display: ResMut<'w, Presentation>,
    campfire: Res<'w, crate::campfire_view::Presentation>,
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
    (Without<Player>, Without<FireLoop>),
>;
pub fn update(
    mut commands: Commands,
    view: View,
    camera: Single<&Transform, With<Player>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SplashMaterial>>,
    mut sprites: Sprites,
    mut loops: Query<&mut AudioSink, With<FireLoop>>,
) {
    let View {
        client,
        game,
        assets,
        time,
        mut display,
        campfire,
    } = view;
    let dt = time.delta_secs();
    if display.material.is_none() {
        display.meshes = (0..10)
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
    if !display.loop_started {
        commands.spawn((
            FireLoop,
            AudioPlayer::new(assets.load("imported/Audio/Fire.wav")),
            PlaybackSettings::LOOP.with_volume(bevy::audio::Volume::Linear(0.)),
        ));
        display.loop_started = true;
    }
    for e in &mut display.systems {
        if let Some(v) = client.burning.iter().find(|v| v.id == e.id && v.emitting)
            && !e.pool.stopped
        {
            e.pool.position = Vec3::from_array(v.position);
            e.pool.radius = v.radius;
        } else {
            e.pool.stopped = true;
        }
    }
    for v in client.burning.iter().filter(|v| v.emitting) {
        if display
            .systems
            .iter()
            .any(|e| e.id == v.id && !e.pool.stopped)
        {
            continue;
        }
        let serial = display.next;
        display.next += 1;
        let mut pool = Pool::new(9217 ^ serial as u32);
        pool.position = Vec3::from_array(v.position);
        pool.radius = v.radius;
        display.systems.push(Emitter {
            id: v.id,
            serial,
            pool,
            drawable: false,
            sound_volume: 0.,
        });
    }
    display.systems.retain_mut(|e| {
        if game.playing && e.pool.simulate(dt.min(0.1)) {
            return false;
        }
        e.drawable = e.pool.draw(camera.translation, *camera.forward());
        true
    });
    let check_sound = crate::spread::periodic(time.elapsed_secs_f64(), dt, 0.5);
    for e in &mut display.systems {
        if let Some(v) = client.burning.iter().find(|v| v.id == e.id && v.emitting)
            && !e.pool.stopped
        {
            if check_sound {
                e.sound_volume = {
                    let d =
                        crate::explosions::length(Vec3::from_array(v.feet) - camera.translation);
                    if d > 2. {
                        2. / (2. + 5. * (d - 2.))
                    } else {
                        1.
                    }
                };
            }
        } else {
            e.sound_volume = 0.;
        }
    }
    display.volume = display
        .systems
        .iter()
        .map(|e| e.sound_volume)
        .fold(campfire.volume.max(campfire.fire_volume), f32::max);
    let target = if game.playing && game.sound {
        display.volume
    } else {
        0.
    };
    let old = display.smoothed;
    let (smoothed, audible) =
        crate::fire_sound::mix(old, target, dt, crate::sound_settings::gain(game.sound));
    display.smoothed = smoothed;
    for mut sink in &mut loops {
        sink.set_volume(bevy::audio::Volume::Linear(display.smoothed));
        if audible && game.playing && game.sound {
            sink.play();
        } else {
            sink.pause();
        }
    }
    let mut existing = std::collections::BTreeSet::new();
    for (entity, id, mut transform, mut visibility, mut mesh) in &mut sprites {
        let Some(e) = display.systems.iter().find(|e| e.serial == id.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        let p = &e.pool.particles[id.1];
        existing.insert((id.0, id.1));
        transform.translation = Vec3::from_array(p.position);
        transform.rotation = camera.rotation;
        transform.scale = Vec3::new(
            if p.flip_x { -p.size } else { p.size },
            if p.flip_y { -p.size } else { p.size },
            p.size,
        );
        *mesh = Mesh3d(display.meshes[p.slot.min(9)].clone());
        *visibility = if game.playing && e.drawable && p.active {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    for e in &display.systems {
        for (i, p) in e
            .pool
            .particles
            .iter()
            .enumerate()
            .filter(|(i, p)| p.active && !existing.contains(&(e.serial, *i)))
        {
            commands.spawn((
                Flame(e.serial, i),
                Mesh3d(display.meshes[p.slot.min(9)].clone()),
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
