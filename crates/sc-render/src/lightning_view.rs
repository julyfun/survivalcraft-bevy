//! Read-only client presentation of the server flash and one-shot thunder events.
use sc_client::{
    Player,
    Session,
    client::Client,
};
use sc_world::lightning;
use crate::{
    lightning_draw,
    sky_material::SkyMaterial,
};
use sc_core::noise::Random;
use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology, prelude::*};
#[derive(Component)]
pub struct Bolt;
#[derive(Component)]
pub struct ThunderSound;
#[derive(Clone, Copy)]
pub struct Probe {
    pub input: lightning_draw::Input,
    pub seed: u32,
}
/// Explicit isolated renderer probe, never sent through ClientMessage.
#[derive(Resource, Default)]
pub struct Override(pub Option<Probe>);
struct Pending {
    at: f64,
    path: String,
    volume: f32,
    pitch: f32,
}
#[derive(Resource)]
pub struct Presentation {
    pub vertices: usize,
    pub sounds: usize,
    pub received: usize,
    pub audio_sink_observed: bool,
    pub last_sound: Option<serde_json::Value>,
    pub last: u64,
    visual: u64,
    random: Random,
    mesh: Handle<Mesh>,
    material: Handle<SkyMaterial>,
    pending: Vec<Pending>,
}
pub fn mesh(vertices: &[sc_core::Vertex]) -> Mesh {
    let fallback = [sc_core::Vertex {
        p: [0.; 3],
        uv: [0.; 2],
        color: [0; 4],
    }; 2];
    let vertices = if vertices.is_empty() {
        &fallback[..]
    } else {
        vertices
    };
    Mesh::new(
        PrimitiveTopology::LineList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vertices.iter().map(|v| v.p).collect::<Vec<_>>(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; vertices.len()])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.; 2]; vertices.len()])
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_COLOR,
        vertices
            .iter()
            // Preserve the normalized line intensity for additive blending.
            .map(|v| v.color.map(|c| f32::from(c) / 255.))
            .collect::<Vec<_>>(),
    )
}
pub fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SkyMaterial>>,
    existing: Option<Res<Presentation>>,
) {
    let (mesh_handle, material) = if let Some(display) = existing {
        (display.mesh.clone(), display.material.clone())
    } else {
        let handle = meshes.add(mesh(&[]));
        let material = materials.add(crate::sky_material::material(None, AlphaMode::Add));
        commands.insert_resource(Presentation {
            vertices: 0,
            sounds: 0,
            received: 0,
            audio_sink_observed: false,
            last_sound: None,
            last: 0,
            visual: 0,
            random: Random::new(1),
            mesh: handle.clone(),
            material: material.clone(),
            pending: Vec::new(),
        });
        (handle, material)
    };
    commands.spawn((
        sc_client::bridge::WorldScoped,
        Bolt,
        Mesh3d(mesh_handle),
        MeshMaterial3d(material),
        Transform::default(),
        Visibility::Hidden,
        bevy::camera::visibility::NoFrustumCulling,
    ));
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w> {
    game: Res<'w, Session>,
    client: ResMut<'w, Client>,
    air: Res<'w, crate::air_fog_view::Presentation>,
    assets: Res<'w, AssetServer>,
    qa: Res<'w, Override>,
}
pub fn update(
    mut commands: Commands,
    view: View,
    camera: Single<(&Transform, &Camera), With<Player>>,
    mut bolt: Single<&mut Visibility, With<Bolt>>,
    mut display: ResMut<Presentation>,
    mut meshes: ResMut<Assets<Mesh>>,
    sounds: Query<&AudioSink, With<ThunderSound>>,
) {
    let View {
        game,
        mut client,
        air,
        assets,
        qa,
    } = view;
    display.audio_sink_observed |= !sounds.is_empty();
    for view in std::mem::take(&mut client.lightning_events) {
        if view.id <= display.last {
            continue;
        }
        display.last = view.id;
        display.received += 1;
        let distance =
            lightning::listener_distance(view.position, [camera.0.translation.to_array()]);
        if let (Some((near, volume, delay)), Some(pitch)) =
            (lightning::thunder(distance), view.pitch)
        {
            let directory = if near { "ThunderNear" } else { "ThunderFar" };
            // Audio playback has a separate directory-selection RNG.
            let variant = 1 + (sc_core::noise::hash(view.visual_seed ^ 0x415544) % 2);
            display.pending.push(Pending {
                at: view.started + f64::from(delay),
                path: format!("imported/Audio/{directory}/{directory}{variant}.wav"),
                volume,
                pitch,
            });
        }
    }
    let mut future = Vec::new();
    for sound in std::mem::take(&mut display.pending) {
        if sound.at > game.game_time {
            future.push(sound);
        } else if game.sound {
            display.last_sound = Some(
                serde_json::json!({"path":sound.path,"volume":sound.volume,"pitch":sound.pitch,"scheduled":sound.at,"played":game.game_time}),
            );
            commands.spawn((
                ThunderSound,
                AudioPlayer::new(assets.load(sound.path)),
                PlaybackSettings::DESPAWN
                    .with_volume(bevy::audio::Volume::Linear(
                        sc_audio::sound_settings::device_volume(sound.volume),
                    ))
                    .with_speed(2f64.powf(f64::from(sound.pitch)) as f32),
            ));
            display.sounds += 1;
        }
    }
    display.pending = future;
    let Some(mut geometry) = meshes.get_mut(&display.mesh) else {
        display.vertices = 0;
        **bolt = Visibility::Hidden;
        return;
    };
    if let Some(probe) = qa.0 {
        let vertices = lightning_draw::geometry(probe.input, &mut Random::new(probe.seed));
        display.vertices = vertices.len();
        *geometry = mesh(&vertices);
        **bolt = Visibility::Visible;
        return;
    }
    let Some(view) = &game.lightning else {
        if display.vertices > 0 {
            *geometry = mesh(&[]);
        }
        **bolt = Visibility::Visible;
        display.vertices = 0;
        return;
    };
    if display.visual != view.id {
        display.visual = view.id;
        display.random = Random::new(view.visual_seed);
    }
    let projection = camera.1.clip_from_view();
    let clip =
        projection * camera.0.to_matrix().inverse() * Vec3::from_array(view.position).extend(1.);
    let width = camera.1.physical_viewport_size().map_or(1180, |v| v.x) as f32;
    let sky_fog = air
        .active
        .as_ref()
        .map_or(0., |f| f.sky_factor(camera.0.translation.to_array()));
    let vertices = lightning_draw::geometry(
        lightning_draw::Input {
            position: view.position,
            brightness: view.brightness,
            direction: (*camera.0.forward()).to_array(),
            scale: clip.w * 2. / (width * projection.x_axis.x),
            sky_fog,
        },
        &mut display.random,
    );
    display.vertices = vertices.len();
    *geometry = mesh(&vertices);
    **bolt = Visibility::Visible;
}

impl Presentation {
    pub fn reset(&mut self) {
        self.last = 0;
        self.visual = 0;
        self.pending.clear();
        self.last_sound = None;
    }
}
