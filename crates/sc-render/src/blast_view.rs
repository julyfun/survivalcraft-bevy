//! Client-only presentation of server-owned projectiles and explosion effects.
use sc_client::{
    Player,
    Session,
    client::Client,
};
use sc_world::{
    blast::Effect,
    projectiles::Projectile,
};
use crate::{
    dropped::{self, DropMeshes},
    explosion_particles::Pool,
};
use bevy::{
    asset::RenderAssetUsages,
    ecs::system::SystemParam,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Component)]
pub struct Flight(u64, Handle<crate::weather_splash_view::SplashMaterial>);
#[derive(Component)]
pub struct ExplosionSprite(usize);
struct Graphics {
    fire: Handle<crate::weather_splash_view::SplashMaterial>,
    quads: Vec<Handle<Mesh>>,
}
struct PendingSound {
    at: f64,
    path: String,
    pitch: f32,
    volume: f32,
}
#[derive(Resource)]
pub struct Presentation {
    pool: Pool,
    graphics: Option<Graphics>,
    audio: Vec<PendingSound>,
    random: sc_core::noise::Random,
}
impl Default for Presentation {
    fn default() -> Self {
        Self {
            pool: Pool::new(9217),
            graphics: None,
            audio: Vec::new(),
            random: sc_core::noise::Random::new(31415),
        }
    }
}
#[derive(Resource, Default)]
pub struct SoundChoices(BTreeMap<String, Vec<String>>);
impl SoundChoices {
    pub fn load(asset_directory: &std::path::Path) -> Result<Self, String> {
        let path = asset_directory.join("imported/catalog.json");
        let bytes = match sc_core::asset_files::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => return Err(format!("Cannot read {}: {error}", path.display())),
        };
        Self::from_json(&bytes).map_err(|error| format!("Invalid {}: {error}", path.display()))
    }

    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        #[derive(serde::Deserialize)]
        struct Asset {
            name: String,
            file: String,
        }
        let mut choices: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let assets: Vec<Asset> =
            serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
        for asset in assets
            .into_iter()
            .filter(|asset| asset.name.starts_with("Audio/"))
        {
            let Some((directory, _)) = asset.name.rsplit_once('/') else {
                continue;
            };
            choices
                .entry(directory.to_owned())
                .or_default()
                .push(format!("imported/{}", asset.file));
        }
        Ok(Self(choices))
    }
}
#[derive(SystemParam)]
pub struct View<'w> {
    profiles: Res<'w, sc_world::projectiles::Profiles>,
    client: ResMut<'w, Client>,
    game: Res<'w, Session>,
    catalog: Res<'w, sc_world::catalog::Catalog>,
    assets: Res<'w, AssetServer>,
    sound_choices: Res<'w, SoundChoices>,
    time: Res<'w, Time>,
    display: ResMut<'w, Presentation>,
    burnt: ResMut<'w, crate::burnt_view::Presentation>,
    killed: ResMut<'w, crate::kill_view::Presentation>,
    fragments: ResMut<'w, crate::block_debris_view::Presentation>,
    smoke: ResMut<'w, crate::gun_smoke_view::Presentation>,
    fireworks: ResMut<'w, crate::fireworks_view::Presentation>,
}
pub fn quad(slot: usize) -> Mesh {
    let x = (slot % 3) as f32 / 3.;
    let y = (slot / 3) as f32 / 3.;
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
        vec![
            [x, y + 1. / 3.],
            [x + 1. / 3., y + 1. / 3.],
            [x + 1. / 3., y],
            [x, y],
        ],
    )
    // Match the warmed particle layout. White preserves the texture and fog tint.
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.; 4]; 4])
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}
fn pose(p: &Projectile, camera: &Transform, profiles: &sc_world::projectiles::Profiles) -> Transform {
    let position = Vec3::from_array(p.position);
    let velocity = Vec3::from_array(p.velocity);
    let rotation = if profiles.get(p.value).align {
        let up = sc_world::explosions::normalized(velocity);
        let right = sc_world::explosions::normalized(up.cross(Vec3::Y));
        let backward = -sc_world::explosions::normalized(up.cross(right));
        Quat::from_mat3(&Mat3::from_cols(right, up, backward))
    } else if dropped::flat(p.value) {
        camera.rotation
    } else {
        let r = Vec3::from_array(p.rotation);
        if r != Vec3::ZERO {
            Quat::from_axis_angle(
                sc_world::explosions::normalized(r),
                sc_world::explosions::length(r),
            )
        } else {
            Quat::IDENTITY
        }
    };
    let scale = if crate::draw_models::model(p.value).is_some() {
        1.
    } else {
        0.3
    };
    Transform::from_translation(position)
        .with_rotation(rotation)
        .with_scale(Vec3::splat(scale))
}
type Flights<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Flight,
        &'static mut Transform,
        &'static mut Visibility,
    ),
    (Without<Player>, Without<ExplosionSprite>),
>;
type Sprites<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static ExplosionSprite,
        &'static mut Transform,
        &'static mut Visibility,
        &'static mut Mesh3d,
    ),
    (Without<Player>, Without<Flight>),
>;
pub fn update(
    mut commands: Commands,
    view: View,
    camera: Single<&Transform, With<Player>>,
    mut cache: ResMut<DropMeshes>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: crate::world_fog_view::ParticleAndItems,
    mut queries: ParamSet<(Flights, Sprites)>,
) {
    let View {
        profiles,
        mut client,
        game,
        catalog,
        assets,
        sound_choices,
        time,
        mut display,
        mut burnt,
        mut killed,
        mut fragments,
        mut smoke,
        mut fireworks,
    } = view;
    if display.graphics.is_none() {
        let quads = (0..9).map(|i| meshes.add(quad(i))).collect();
        let fire = materials
            .particles
            .add(crate::weather_splash_view::particle_material(
                StandardMaterial {
                    base_color_texture: Some(assets.load("imported/Textures/FireParticle.png")),
                    unlit: true,
                    alpha_mode: AlphaMode::Premultiplied,
                    cull_mode: None,
                    ..default()
                },
            ));
        display.graphics = Some(Graphics { fire, quads });
    }
    for effect in std::mem::take(&mut client.blast_effects) {
        let immediate = matches!(&effect, Effect::CreatureSound { .. });
        match effect {
            Effect::GunSmoke {
                position,
                direction,
                seed,
                serial,
            } => smoke.pending.push((position, direction, seed, serial)),
            Effect::BurntDebris { cell, batch } => burnt.pending.push((cell, batch)),
            Effect::Fireworks {
                position,
                data,
                seed,
                serial,
            } => fireworks.pending.push((position, data, seed, serial)),
            Effect::DeathParticles {
                position,
                size,
                seed,
                serial,
            } => killed.pending.push((position, size, seed, serial)),
            Effect::Debris(event) => fragments.pending.push(event),
            Effect::Explosion {
                particles,
                sound,
                pitch,
                sound_position,
                ..
            } => {
                for (p, strength) in particles {
                    display.pool.set(p, strength);
                }
                if let Some(pitch) = pitch {
                    let position = IVec3::from_array(sound_position).as_vec3();
                    let minimum = [0., 20., 23., 27., 32., 38., 45., 53.][sound as usize];
                    let distance = sc_world::explosions::length(position - camera.translation);
                    let volume = if distance > minimum {
                        minimum / (minimum + 2. * (distance - minimum))
                    } else {
                        1.
                    };
                    display.audio.push(PendingSound {
                        at: game.elapsed + f64::from((distance / 120.).min(3.)),
                        path: format!("imported/Audio/Explosion{sound}.wav"),
                        pitch,
                        volume,
                    });
                }
            }
            Effect::Sound {
                directory,
                pitch,
                position,
                minimum,
            }
            | Effect::CreatureSound {
                directory,
                pitch,
                position,
                minimum,
            } => {
                let fallback;
                let paths = if let Some(paths) = sound_choices.0.get(&directory) {
                    paths.as_slice()
                } else {
                    fallback = [format!("imported/{directory}.wav")];
                    &fallback
                };
                if !paths.is_empty() {
                    let index = display.random.range(0, paths.len() as i32 - 1) as usize;
                    let distance =
                        sc_world::explosions::length(Vec3::from_array(position) - camera.translation);
                    let volume = if distance > minimum {
                        minimum / (minimum + 2. * (distance - minimum))
                    } else {
                        1.
                    };
                    display.audio.push(PendingSound {
                        at: game.elapsed
                            + if immediate {
                                0.
                            } else {
                                f64::from((distance / 120.).min(3.))
                            },
                        path: paths[index].clone(),
                        pitch,
                        volume,
                    });
                }
            }
            _ => {}
        }
    }
    let mut future = Vec::new();
    for audio in std::mem::take(&mut display.audio) {
        if audio.at > game.elapsed {
            future.push(audio);
        } else if game.sound {
            commands.spawn((
                AudioPlayer::new(assets.load(audio.path)),
                PlaybackSettings::DESPAWN
                    .with_volume(bevy::audio::Volume::Linear(
                        sc_audio::sound_settings::device_volume(audio.volume),
                    ))
                    .with_speed(2f64.powf(f64::from(audio.pitch)) as f32),
            ));
        }
    }
    display.audio = future;
    if game.world_view_animating() {
        display.pool.simulate(time.delta_secs());
    }
    let Some(graphics) = display.graphics.as_ref() else {
        return;
    };
    let visible = game.world_view_visible();
    let mut existing = BTreeSet::new();
    for (entity, flight, mut transform, mut visibility) in &mut queries.p0() {
        if let Some(p) = client.projectiles.iter().find(|p| p.id == flight.0) {
            existing.insert(p.id);
            let target = pose(p, &camera, &profiles);
            let t = (25. * time.delta_secs()).min(1.);
            transform.translation = transform.translation.lerp(target.translation, t);
            transform.rotation = transform.rotation.slerp(target.rotation, t);
            transform.scale = target.scale;
            if let Some(mut material) = materials.particles.get_mut(&flight.1) {
                let alpha = materials
                    .fog
                    .active
                    .as_ref()
                    .and_then(|f| {
                        crate::world_fog::item_alpha(
                            f,
                            camera.translation,
                            Vec3::from_array(p.position),
                            *camera.forward(),
                            false,
                            64.,
                        )
                    })
                    .unwrap_or(0);
                material.base.base_color = Color::srgba_u8(alpha, alpha, alpha, alpha);
            }
            *visibility = if visible && !p.no_chunk {
                Visibility::Visible
            } else {
                Visibility::Hidden
            };
        } else {
            commands.entity(entity).despawn();
        }
    }
    for p in client
        .projectiles
        .iter()
        .filter(|p| !existing.contains(&p.id))
    {
        let texture = crate::draw_models::model(p.value).map_or("Textures/Blocks.png", |m| {
            m.texture(crate::draw_models::Mode::World)
        });
        let material = materials
            .particles
            .add(crate::weather_splash_view::item_material(
                StandardMaterial {
                    fog_enabled: false,
                    base_color_texture: Some(assets.load(format!("imported/{texture}"))),
                    alpha_mode: AlphaMode::Premultiplied,
                    perceptual_roughness: 1.,
                    ..default()
                },
            ));
        commands.spawn((
            Flight(p.id, material.clone()),
            Mesh3d(dropped::mesh(
                p.value,
                &catalog,
                &mut cache,
                &mut meshes,
                [1.; 4],
            )),
            MeshMaterial3d(material),
            pose(p, &camera, &profiles),
            Visibility::Hidden,
        ));
    }
    let mut existing = BTreeSet::new();
    for (_, sprite, mut transform, mut visibility, mut mesh) in &mut queries.p1() {
        existing.insert(sprite.0);
        let p = &display.pool.particles[sprite.0];
        transform.translation = Vec3::from_array(p.position);
        transform.rotation = camera.rotation;
        transform.scale = Vec3::splat(p.size);
        *mesh = Mesh3d(graphics.quads[p.slot as usize].clone());
        *visibility = if visible && p.active {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    for (i, p) in display
        .pool
        .particles
        .iter()
        .enumerate()
        .filter(|(i, p)| p.active && !existing.contains(i))
    {
        commands.spawn((
            ExplosionSprite(i),
            Mesh3d(graphics.quads[p.slot as usize].clone()),
            MeshMaterial3d(graphics.fire.clone()),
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
