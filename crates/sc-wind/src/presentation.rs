//! One world-space batch and one ambient loop share the lifetime of the active snapshot.
use crate::{ENABLED, WindRegion, region::LIMIT};
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    mesh::{PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use sc_audio::sound_settings;
use sc_client::{Player, Session, bridge::ambient_gain, client::Client};
use sc_core::noise::Random;
use sc_render::{air_fog_view, weather_view};
use sc_world::protocol::HZ;
use serde::Deserialize;
use serde_json::Value;

const RANGE: f32 = 32.;
const MAX_STREAKS: usize = 384;

pub fn install(app: &mut App) {
    app.add_systems(
        Update,
        (sync, animate.run_if(any_with_component::<Batch>))
            .chain()
            .after(weather_view::update),
    );
}

#[derive(Component)]
struct Batch {
    source: Value,
    regions: Vec<WindRegion>,
    tick: f64,
    volume: f32,
}

type BatchAssets<'w> = (
    ResMut<'w, Assets<Mesh>>,
    ResMut<'w, Assets<air_fog_view::FogMaterial>>,
    ResMut<'w, Assets<AudioSource>>,
);

fn sync(
    mut commands: Commands,
    client: Res<Client>,
    game: Res<Session>,
    camera: Query<(), With<Player>>,
    mut batches: Query<(Entity, &mut Batch)>,
    assets: BatchAssets,
) {
    let current = batches.single_mut().ok();
    let source = client.extensions.get(ENABLED.id).filter(|_| {
        client.connected
            && game.started
            && game.world_view_visible()
            && !camera.is_empty()
            && ENABLED.enabled(&game.rules.extensions)
    });
    if let Some(data) = source {
        if let Some((_, batch)) = &current
            && batch.source == *data
        {
            if batch.regions.iter().any(|r| r.end_tick > client.tick) {
                return;
            }
        } else if data.as_array().is_some_and(|a| a.len() <= LIMIT)
            && let Ok(regions) = Vec::<WindRegion>::deserialize(data)
            && regions.iter().all(WindRegion::valid)
            && regions.iter().any(|r| r.end_tick > client.tick)
        {
            if let Some((_, mut batch)) = current {
                batch.source = data.clone();
                batch.regions = regions;
                return;
            }
            spawn(
                &mut commands,
                assets,
                Batch {
                    source: data.clone(),
                    regions,
                    tick: client.tick as f64,
                    volume: 0.,
                },
            );
            return;
        }
    }
    if let Some((entity, _)) = current {
        commands.entity(entity).despawn();
    }
}

fn spawn(
    commands: &mut Commands,
    (mut meshes, mut materials, mut sounds): BatchAssets,
    batch: Batch,
) {
    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.; 3]; 3])
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.; 4]; 3]);
    let material = air_fog_view::material(weather_view::shaft_material(None));
    let mut entity = commands.spawn((
        batch,
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(materials.add(material)),
        Transform::IDENTITY,
        NoFrustumCulling,
        Visibility::Hidden,
    ));
    match noise_loop() {
        Ok(sound) => {
            entity.insert((
                AudioPlayer::new(sounds.add(sound)),
                PlaybackSettings::LOOP
                    .with_volume(bevy::audio::Volume::Linear(0.))
                    .paused(),
            ));
        }
        Err(error) => warn!("Cannot synthesize ambient loop: {error}"),
    }
}

fn animate(
    time: Res<Time<Virtual>>,
    game: Res<Session>,
    client: Res<Client>,
    camera: Single<&Transform, With<Player>>,
    batch: Single<(&mut Batch, &Mesh3d, &mut Visibility, Option<&mut AudioSink>)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let (mut batch, handle, mut visibility, sink) = batch.into_inner();
    let dt = time.delta_secs().min(0.1);
    let tick = client.tick as f64;
    if game.world_view_animating() {
        // Interpolate between snapshots without running away during a network stall.
        batch.tick = (batch.tick + f64::from(dt) * HZ).clamp(tick, tick + 2.);
    }
    if let Some(mut sink) = sink {
        let listener = client.avatar.as_ref().map_or(camera.translation, |a| a.eye);
        let strength = batch
            .regions
            .iter()
            .map(|r| {
                let remaining = (r.end_tick.saturating_sub(client.tick) as f64 / HZ) as f32;
                // Leave one second for the shared mixer to decay before the entity is removed.
                r.sample(listener, client.tick) * ((remaining - 1.) * 2.).clamp(0., 1.)
            })
            .sum::<f32>()
            .min(1.);
        let gain = ambient_gain(&game);
        let (volume, audible) = sound_settings::mix_ambient(batch.volume, strength, dt, gain);
        batch.volume = volume;
        sound_settings::update_ambient_loop(
            &mut sink,
            volume,
            audible && gain > 0. && !time.is_paused(),
        );
    }
    let mut lines = batch
        .regions
        .iter()
        .filter(|r| {
            let delta = Vec3::from_array(r.center) - camera.translation;
            delta.y.abs() < r.half_height + RANGE
                && delta.xz().length_squared() < (r.radius + RANGE).powi(2)
                && delta.dot(*camera.forward()) > -r.radius.hypot(r.half_height)
        })
        .flat_map(|r| streaks(r, batch.tick, &camera))
        .take(MAX_STREAKS)
        .peekable();
    if lines.peek().is_none() {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    }
    let Some(mut mesh) = meshes.get_mut(handle) else {
        return;
    };
    let Ok(
        [
            Some((_, VertexAttributeValues::Float32x3(positions))),
            Some((_, VertexAttributeValues::Float32x4(colors))),
        ],
    ) = mesh.try_disjoint_attributes_mut([&Mesh::ATTRIBUTE_POSITION.id, &Mesh::ATTRIBUTE_COLOR.id])
    else {
        return;
    };
    positions.clear();
    colors.clear();
    let light = 0.35 + 0.65 * game.environment.sky;
    for (tail, left, right, tip, alpha) in lines {
        // The precipitation material expects premultiplied vertex colors.
        let value = light * alpha;
        let mid = [0.78 * value, 0.91 * value, value, alpha];
        let end = [0.; 4];
        positions.extend([tail, left, right, right, left, tip].map(|v| v.to_array()));
        colors.extend([end, mid, mid, mid, mid, end]);
    }
    visibility.set_if_neq(Visibility::Visible);
}

// Each seed defines parallel chords through the cylinder. Position is a function
// of authority time, so a late join does not restart the stream.
fn streaks<'a>(
    r: &'a WindRegion,
    tick: f64,
    camera: &'a Transform,
) -> impl Iterator<Item = (Vec3, Vec3, Vec3, Vec3, f32)> + 'a {
    let age = ((tick - r.start_tick as f64) / HZ) as f32;
    let remaining = ((r.end_tick as f64 - tick) / HZ) as f32;
    let fade = (age * 3.).min(remaining * 2.).clamp(0., 1.);
    let direction = Vec3::from_array(r.direction);
    let across = direction.cross(Vec3::Y);
    let mut random = Random::new(r.seed);
    (0..(180. * r.strength) as usize).filter_map(move |_| {
        let offset = (random.unit() * 2. - 1.) * r.radius;
        let height = (random.unit() * 2. - 1.) * r.half_height;
        let speed = (5. + random.unit() * 7.) * r.strength;
        let length = 0.7 + 1.6 * random.unit();
        let opacity = 0.3 + 0.55 * random.unit();
        let phase = random.unit();
        let half = (r.radius * r.radius - offset * offset).sqrt();
        if half <= f32::EPSILON {
            return None;
        }
        let along = (phase * 2. * half + speed * age).rem_euclid(2. * half) - half;
        let p = Vec3::from_array(r.center) + across * offset + Vec3::Y * height + direction * along;
        let ray = p - camera.translation;
        if ray.dot(*camera.forward()) < -length || ray.length_squared() > RANGE * RANGE {
            return None;
        }
        let distance = ray.length();
        let proximity = ((RANGE - distance) / 8.).min(distance - 0.4).clamp(0., 1.);
        let alpha = opacity * fade * proximity * r.sample(p, tick as u64);
        if alpha < 0.01 {
            return None;
        }
        let width = direction.cross(ray).normalize_or_zero() * (0.012 + 0.012 * r.strength);
        let tail = p - direction * (0.75 * length).min(half + along);
        let tip = p + direction * (0.25 * length).min(half - along);
        Some((tail, p - width, p + width, tip, alpha))
    })
}

fn noise_loop() -> hound::Result<AudioSource> {
    const RATE: u32 = 16_000;
    const SAMPLES: u32 = RATE * 4;
    let mut bytes = Vec::with_capacity(44 + 2 * SAMPLES as usize);
    let mut wav = hound::WavWriter::new(
        std::io::Cursor::new(&mut bytes),
        hound::WavSpec {
            channels: 1,
            sample_rate: RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )?;
    // Prime the filter with the last noise samples so the loop joins seamlessly.
    const SEED: u32 = 731;
    let mut random = Random::new(SEED);
    let (mut bass, mut body, mut air) = (0., 0., 0.);
    for i in 0..SAMPLES + 1024 {
        if i == SAMPLES {
            random = Random::new(SEED);
        }
        let white = 2. * random.unit() - 1.;
        bass += 0.022 * (white - bass);
        body += 0.105 * (white - body);
        air += 0.38 * (white - air);
        if i >= 1024 {
            let phase = std::f32::consts::TAU * (i - 1024) as f32 / SAMPLES as f32;
            let swell = 0.75 + 0.15 * phase.sin() + 0.1 * (3. * phase).sin();
            let sample = (body - bass + 0.18 * (air - body)) * swell;
            wav.write_sample((sample * 28_000.) as i16)?;
        }
    }
    wav.finalize()?;
    Ok(AudioSource {
        bytes: bytes.into(),
    })
}
