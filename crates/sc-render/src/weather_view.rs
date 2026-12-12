//! Client precipitation shafts use the original particle simulation and source textures.
use sc_client::{
    Player,
    Session,
};
use crate::precipitation::{Pool, Splash, Vertex};
use sc_world::terrain::Terrain;
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use std::collections::BTreeMap;
#[derive(Resource)]
pub struct Presentation {
    pools: BTreeMap<(i32, i32), Pool>,
    random: sc_core::noise::Random,
    last_position: Option<Vec2>,
    meshes: Vec<Handle<Mesh>>,
    entities: Vec<Entity>,
    visible: [bool; 2],
    pub vertices: [usize; 2],
    pub shafts: usize,
    pub splash_events: Vec<Splash>,
    pub sound: sc_audio::rain_sound::State,
    loop_started: bool,
    pub sound_playing: bool,
}
impl Default for Presentation {
    fn default() -> Self {
        Self {
            pools: BTreeMap::new(),
            random: sc_core::noise::Random::new(42),
            last_position: None,
            meshes: Vec::new(),
            entities: Vec::new(),
            visible: [false; 2],
            vertices: [0; 2],
            shafts: 0,
            splash_events: Vec::new(),
            sound: Default::default(),
            loop_started: false,
            sound_playing: false,
        }
    }
}
pub fn mesh(mut vertices: Vec<Vertex>, kind: usize) -> Mesh {
    let mut positions = Vec::new();
    let mut uv = Vec::new();
    let mut colors = Vec::new();
    let mut indices = Vec::new();
    let group = if kind == 0 { 3 } else { 4 };
    if vertices.is_empty() {
        vertices = vec![
            Vertex {
                p: [0.; 3],
                uv: [0.; 2],
                color: [0; 4]
            };
            group
        ];
    }
    for v in vertices {
        positions.push(v.p);
        uv.push(v.uv);
        let c = Color::srgba_u8(v.color[0], v.color[1], v.color[2], v.color[3]).to_linear();
        colors.push([c.red, c.green, c.blue, c.alpha]);
    }
    for n in (0..positions.len()).step_by(group) {
        let n = n as u32;
        indices.extend([n, n + 1, n + 2]);
        if kind == 1 {
            indices.extend([n + 2, n + 3, n]);
        }
    }
    let count = positions.len();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; count])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w> {
    time: Res<'w, Time>,
    real: Res<'w, Time<Real>>,
    game: Res<'w, Session>,
    world: Res<'w, Terrain>,
    display: ResMut<'w, Presentation>,
    assets: Res<'w, AssetServer>,
}
#[derive(Component)]
pub struct RainLoop;
pub fn shaft_material(texture: Option<Handle<Image>>) -> StandardMaterial {
    StandardMaterial {
        base_color_texture: texture,
        unlit: true,
        fog_enabled: true,
        alpha_mode: AlphaMode::Premultiplied,
        cull_mode: None,
        ..default()
    }
}
pub fn update(
    mut commands: Commands,
    view: View,
    camera: Single<&Transform, With<Player>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<crate::air_fog_view::FogMaterial>>,
    mut sound: Query<&mut AudioSink, With<RainLoop>>,
) {
    let View {
        time,
        real,
        game,
        world,
        mut display,
        assets,
    } = view;
    if display.entities.is_empty() {
        display.random = sc_core::noise::Random::new(world.seed);
        for (kind, name) in ["RainParticle", "SnowParticle"].into_iter().enumerate() {
            let handle = meshes.add(mesh(Vec::new(), kind));
            let material = materials.add(crate::air_fog_view::material(shaft_material(Some(
                assets.load(format!("imported/Textures/{name}.png")),
            ))));
            let entity = commands
                .spawn((
                    Mesh3d(handle.clone()),
                    MeshMaterial3d(material),
                    Transform::IDENTITY,
                    Visibility::Hidden,
                ))
                .id();
            display.entities.push(entity);
            display.meshes.push(handle);
        }
    }
    if !display.loop_started {
        commands.spawn((
            RainLoop,
            AudioPlayer::new(assets.load("imported/Audio/Rain.wav")),
            PlaybackSettings::LOOP.with_volume(bevy::audio::Volume::Linear(0.)),
        ));
        display.loop_started = true;
    }
    let visible = game.world_view_visible();
    let gain = sc_client::bridge::ambient_gain(&game);
    let audible = if visible {
        display.sound.update(
            sc_audio::rain_sound::Input {
                time: real.elapsed_secs_f64(),
                frame_dt: real.delta_secs(),
                dt: time.delta_secs().min(0.1),
                settings: gain,
                intensity: game.weather.precipitation,
                listeners: &[camera.translation],
            },
            |x, z| sc_world::weather::column(&world, x, z),
        )
    } else {
        false
    };
    display.sound_playing = audible && gain > 0.;
    for mut sink in &mut sound {
        sc_audio::sound_settings::update_ambient_loop(
            &mut sink,
            display.sound.volume,
            display.sound_playing,
        );
    }
    display.splash_events.clear();
    if !visible {
        let display = &mut *display;
        for (&entity, shown) in display.entities.iter().zip(&mut display.visible) {
            if *shown {
                *shown = false;
                commands.entity(entity).insert(Visibility::Hidden);
            }
        }
        return;
    }
    let position = camera.translation.xz();
    let radius = 8.;
    if display
        .last_position
        .is_none_or(|p| p.distance_squared(position) > 1.)
    {
        display.last_position = Some(position);
        display.pools.retain(|&(x, z), _| {
            (x as f32 + 0.5 - position.x).powi(2) + (z as f32 + 0.5 - position.y).powi(2)
                <= radius * radius + 1.
        });
        let center = position.floor().as_ivec2();
        for x in center.x - 8..=center.x + 8 {
            for z in center.y - 8..=center.y + 8 {
                if (x as f32 + 0.5 - position.x).powi(2) + (z as f32 + 0.5 - position.y).powi(2)
                    <= radius * radius
                    && !display.pools.contains_key(&(x, z))
                {
                    let pool = Pool::with_random(&*world, IVec2::new(x, z), display.random.clone());
                    display.random = pool.random.clone();
                    display.pools.insert((x, z), pool);
                }
            }
        }
    }
    // Visual particles follow the render frame clock, independently of 30 Hz
    // authority snapshots. Polling climate still uses the authoritative time.
    let dt = if game.world_view_animating() {
        time.delta_secs().min(0.1)
    } else {
        0.
    };
    let mut all: [Vec<Vertex>; 2] = [Vec::new(), Vec::new()];
    let mut random = display.random.clone();
    let mut splashes = Vec::new();
    let shade = (255. * (0.15 + 0.85 * game.environment.sky)) as u8;
    let color = [shade, shade, shade, 255];
    for pool in display.pools.values_mut() {
        if dt > 0. {
            pool.random = random;
            splashes.extend(pool.simulate(
                &*world,
                game.elapsed,
                dt,
                camera.translation,
                *camera.forward(),
            ));
            random = pool.random.clone();
        }
        all[pool.kind as usize].extend(pool.vertices(camera.translation, *camera.forward(), color));
    }
    display.random = random;
    display.splash_events = splashes;
    display.shafts = display.pools.len();
    for (kind, vertices) in all.into_iter().enumerate() {
        display.vertices[kind] = vertices.len();
        let show = !vertices.is_empty();
        if display.visible[kind] != show {
            display.visible[kind] = show;
            commands.entity(display.entities[kind]).insert(if show {
                Visibility::Visible
            } else {
                Visibility::Hidden
            });
        }
        if !show {
            continue;
        }
        if let Some(mut target) = meshes.get_mut(&display.meshes[kind]) {
            *target = mesh(vertices, kind);
        }
    }
}
impl Presentation {
    pub fn rain_entity(&self) -> Option<Entity> {
        self.entities.first().copied()
    }
    pub fn report(&self) -> serde_json::Value {
        let splashes:Vec<_>=self.splash_events.iter().map(|s|serde_json::json!({"kind":s.kind,"value":s.value,"position":s.position.to_array(),"size":s.size.to_array(),"slot":s.slot})).collect();
        serde_json::json!({"shafts":self.shafts,"rain_vertices":self.vertices[0],"snow_vertices":self.vertices[1],"splash_events":splashes,"rain_sound":self.sound,"rain_sound_playing":self.sound_playing})
    }
}

/// End the view lifetime before a different world can reuse its IDs.
pub fn clear(world: &mut World) {
    let old = world.remove_resource::<Presentation>().unwrap_or_default();
    for entity in old.entities {
        world.despawn(entity);
    }
    world.insert_resource(Presentation::default());
}
