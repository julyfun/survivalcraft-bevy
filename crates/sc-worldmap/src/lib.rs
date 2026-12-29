use bevy::prelude::*;
use sc_client::{Session, client::Client};
use sc_world::{horizon::{Cover, Sample}, terrain::{Chunk, Terrain}};
use std::collections::{HashMap, HashSet};
pub mod view;

#[derive(Clone, Copy, Debug)]
pub enum MarkerSource {
    Terrain,
    Custom,
    Shared,
}

pub struct MapMarker {
    pub position: Vec2,
    pub icon: String,
    pub source: MarkerSource,
}

#[derive(Resource, Default)]
pub struct MapMarkers(pub Vec<MapMarker>);

#[derive(Clone, Copy, PartialEq)]
struct CacheKey {
    world: [u8; 16],
    resets: u32,
    seed: u32,
    flat: bool,
    continent: sc_world::geography::Continent,
    landform: [u8; 32],
}

#[derive(Resource, Default)]
pub struct SurfaceCache {
    world: Option<CacheKey>,
    dirty_upload: HashSet<IVec2>,
    last_upload: f64,
    pub chunks: HashMap<IVec2, Box<[Option<Surface>; 256]>>,
    revisions: HashMap<IVec2, (u64, u64)>,
    pub(crate) dirty_chunks: Vec<IVec2>,
}

#[derive(Clone, Copy)]
pub struct Surface {
    pub sample: Sample,
    pub light: Option<u8>,
}

const OBSERVE_BUDGET_SECS: f32 = 0.0015;

fn occupies(id: u16) -> bool {
    !matches!(id, 0 | 61 | 197) && !sc_world::raycast::cross(id)
}

fn chunk_light(chunk: &Chunk, x: i32, height: u16, z: i32) -> Option<u8> {
    let y = (i32::from(height) + 1).min(sc_core::WORLD_HEIGHT - 1);
    if !chunk.known(y) { return None; }
    chunk.light.as_ref().map(|l| l.get(x as usize, y, z as usize))
}

fn occupied_sections(chunk: &Chunk) -> Vec<i32> {
    let sections = sc_core::WORLD_HEIGHT / 16;
    let known_top = (0..sections).rev().find(|&sy| !chunk.known(sy * 16)).map_or(0, |sy| sy + 1);
    chunk.matching_sections(occupies).filter(|&sy| sy >= known_top).collect()
}

fn top_sample(chunk: &Chunk, sections: &[i32], i: usize) -> Option<Sample> {
    let (x, z) = ((i % 16) as i32, (i / 16) as i32);
    for &sy in sections.iter().rev() {
        for (dy, id) in chunk.section_column(sy, x, z).into_iter().enumerate().rev() {
            if !occupies(id) { continue; }
            let y = sy * 16 + dy as i32;
            return Some(Sample {
                height: y as u16,
                block_value: chunk.value(x, y, z),
                climate: (chunk.climate[i].0 << 4) | chunk.climate[i].1,
                cover: if y + 1 < sc_core::WORLD_HEIGHT && chunk.id(x, y + 1, z) == 61 { Cover::Snow } else { Cover::None },
            });
        }
    }
    None
}

#[cfg(test)]
#[test]
fn top_sample_requires_known_space_above_and_matches_horizon() {
    let mut chunk = Chunk::empty();
    chunk.set(0, 80, 0, 3);
    chunk.set(1, 255, 0, 8);
    chunk.set(2, 60, 0, 8);
    chunk.set(2, 61, 0, 61);
    chunk.set(3, 300, 0, 3);
    let sections = occupied_sections(&chunk);
    let horizon = sc_world::horizon::Samples::from_chunk(&chunk);
    for i in 0..256 { assert_eq!(top_sample(&chunk, &sections, i), horizon.top(i)); }
    assert_eq!(top_sample(&chunk, &sections, 3).map(|s| s.height), Some(300));
    chunk.hidden.push(2);
    assert_eq!(top_sample(&chunk, &occupied_sections(&chunk), 0).map(|s| s.height), Some(80));
    chunk.hidden.push(10);
    assert!(top_sample(&chunk, &occupied_sections(&chunk), 0).is_none());
}

impl SurfaceCache {
    fn bind(&mut self, client: &mut Client, terrain: &Terrain, started: bool) {
        let world = (started && client.connected).then(|| CacheKey {
            world: client.world_id,
            resets: client.world_resets,
            seed: terrain.seed,
            flat: terrain.flat,
            continent: terrain.continent(),
            landform: terrain.landform_hash(),
        });
        // Reconnecting can replace the replica without changing the world key.
        if self.world != world || (world.is_some() && !client.watching_map_chunks()) {
            *self = Self { world, ..default() };
            if world.is_some() { client.watch_map_chunks(terrain); }
        }
    }
}

fn observe(mut client: ResMut<Client>, game: Res<Session>, terrain: Res<Terrain>, time: Res<Time>, mut cache: ResMut<SurfaceCache>) {
    let cache = &mut *cache;
    cache.bind(&mut client, &terrain, game.started);
    if cache.world.is_none() {
        client.shared_map_players.clear();
        client.take_shared_map_chunks();
        return;
    }
    if !game.map_open && !cache.dirty_chunks.is_empty() { cache.dirty_chunks.clear(); }
    if !game.rules.share_map {
        if !cache.dirty_upload.is_empty() { cache.dirty_upload.clear(); }
        if !client.shared_map_players.is_empty() { client.shared_map_players.clear(); }
        client.take_shared_map_chunks();
    } else {
        for chunk in client.take_shared_map_chunks() {
            if chunk.columns.len() != 256 { continue; }
            let key = IVec2::from_array(chunk.key);
            if terrain.chunks.contains_key(&key) || cache.dirty_upload.contains(&key) { continue; }
            let columns = std::array::from_fn(|i| chunk.columns[i].as_ref().and_then(|s| {
                let cover = match s.cover { 0 => sc_world::horizon::Cover::None, 1 => sc_world::horizon::Cover::Snow, _ => return None };
                Some(Surface { sample: Sample { block_value: s.block_value, height: s.height, climate: s.climate, cover }, light: None })
            }));
            cache.chunks.insert(key, Box::new(columns));
            cache.revisions.remove(&key);
            if game.map_open { cache.dirty_chunks.push(key); }
        }
    }
    let start = bevy::platform::time::Instant::now();
    while let Some(key) = client.next_map_change() {
        let Some(chunk) = terrain.chunks.get(&key) else {
            if cache.revisions.remove(&key).is_some()
                && let Some(columns) = cache.chunks.get_mut(&key)
            {
                for slot in columns.iter_mut().flatten() { slot.light = None; }
                if game.map_open { cache.dirty_chunks.push(key); }
            }
            continue;
        };
        let version = (client.revision(key), chunk.light_revision);
        let prev_version = cache.revisions.get(&key).copied();
        if prev_version == Some(version) { continue; }
        if prev_version.is_some_and(|(rev, _)| rev == version.0)
            && let Some(columns) = cache.chunks.get_mut(&key)
        {
            for (i, slot) in columns.iter_mut().enumerate() {
                if let Some(surface) = slot {
                    surface.light = chunk_light(chunk, (i % 16) as i32, surface.sample.height, (i / 16) as i32);
                }
            }
        } else {
            let sections = occupied_sections(chunk);
            let previous = cache.chunks.get(&key);
            let complete = chunk.complete();
            let columns = std::array::from_fn(|i| {
                top_sample(chunk, &sections, i).map(|sample| Surface {
                    sample,
                    light: chunk_light(chunk, (i % 16) as i32, sample.height, (i / 16) as i32),
                }).or_else(|| (!complete).then(|| previous.and_then(|c| c[i])).flatten())
            });
            cache.chunks.insert(key, Box::new(columns));
        }
        cache.revisions.insert(key, version);
        if game.map_open { cache.dirty_chunks.push(key); }
        if game.rules.share_map { cache.dirty_upload.insert(key); }
        if start.elapsed().as_secs_f32() >= OBSERVE_BUDGET_SECS { break; }
    }
    if game.rules.share_map && !cache.dirty_upload.is_empty() && time.elapsed_secs_f64() - cache.last_upload >= 2.5 {
        let keys: Vec<_> = cache.dirty_upload.iter().copied().take(8).collect();
        let chunks = keys.iter().filter_map(|key| cache.chunks.get(key).map(|columns| sc_world::protocol::SharedMapChunk {
            key: key.to_array(),
            columns: columns.iter().map(|column| column.map(|s| sc_world::protocol::SharedMapSurface { block_value: s.sample.block_value, height: s.sample.height, climate: s.sample.climate, cover: s.sample.cover as u8, light: s.light })).collect(),
        })).collect();
        if client.send_shared_map_chunks(chunks).is_ok() { for key in keys { cache.dirty_upload.remove(&key); } }
        cache.last_upload = time.elapsed_secs_f64();
    }
}

pub fn client(app: &mut App) {
    view::install(app);
    sc_ui_hud::time_controls::MoreMenu::register_local(app, &sc_ui_hud::time_controls::LocalActionSpec {
        action: sc_client::keybindings::MAP,
        icon: "ui/world_map_button.png",
        activate: |game, client| {
            if sc_ui_hud::survival_hud::available(game) {
                game.toggle_world_map(client);
            }
        },
    });
    app.init_resource::<SurfaceCache>()
        .init_resource::<MapMarkers>();
}

#[test]
fn closed_map_tracks_lighting_and_preserves_unloaded_surfaces_for_upload() {
    let key = IVec2::X;
    let mut client = Client::dormant();
    client.connected = true;
    let mut game = Session::from_welcome(&sc_client::client::Welcome::menu());
    game.started = true;
    game.rules.share_map = true;
    let mut terrain = Terrain::new(42, true);
    let mut chunk = Chunk::empty();
    chunk.set(0, 80, 0, 3);
    terrain.chunks.insert(key, chunk);
    let mut app = App::new();
    app.insert_resource(client)
        .insert_resource(game)
        .insert_resource(terrain)
        .init_resource::<Time>()
        .init_resource::<SurfaceCache>()
        .add_systems(Update, observe);
    app.update();
    let world = app.world_mut();
    assert_eq!(world.resource::<SurfaceCache>().chunks[&key][0].unwrap().light, None);
    world.resource_mut::<SurfaceCache>().dirty_upload.clear();
    let mut terrain = world.resource_mut::<Terrain>();
    let chunk = terrain.chunks.get_mut(&key).unwrap();
    chunk.light = Some(sc_world::sections::LightSections::uniform(7));
    chunk.light_revision += 1;
    app.update();
    assert!(app.world().resource::<SurfaceCache>().dirty_upload.is_empty());
    let notify = |world: &mut World| {
        world.resource_scope(|world, mut client: Mut<Client>| {
            client.watch_map_chunks(world.resource::<Terrain>());
        });
    };
    notify(app.world_mut());
    app.update();
    let cache = app.world().resource::<SurfaceCache>();
    assert_eq!(cache.chunks[&key][0].unwrap().light, Some(7));
    assert!(cache.dirty_upload.contains(&key) && cache.dirty_chunks.is_empty());
    notify(app.world_mut());
    app.world_mut().resource_mut::<Terrain>().chunks.remove(&key);
    app.update();
    let cache = app.world().resource::<SurfaceCache>();
    let surface = cache.chunks[&key][0].unwrap();
    assert_eq!((surface.sample.height, surface.light), (80, None));
    assert!(!cache.revisions.contains_key(&key) && cache.dirty_upload.contains(&key));
}

#[test]
fn worldmap_surface_and_uploads_follow_the_session() {
    use sc_world::geography::{FieldInput, FieldOp, HeightProgram};
    let mut client = Client::dormant();
    client.connected = true;
    client.world_id = [7; 16];
    let mut terrain = Terrain::new(42, false);
    let mut cache = SurfaceCache::default();
    cache.bind(&mut client, &terrain, true);
    for transition in 0..4 {
        let k = IVec2::ZERO;
        cache.chunks.insert(k, Box::new([None; 256]));
        cache.revisions.insert(k, (1, 1));
        cache.dirty_upload.insert(k);
        cache.dirty_chunks.push(k);
        cache.last_upload = 90.;
        cache.bind(&mut client, &terrain, true);
        assert!(cache.chunks.contains_key(&k));
        match transition {
            0 => terrain = Terrain::with_landform(42, false, default(), Some(HeightProgram {
                version: 1, nodes: vec![FieldOp::Input(FieldInput::Sea)], height: 0, ridge: None,
            }.into())),
            1 => client.world_resets += 1,
            2 => {
                let mut replacement = Client::dormant();
                replacement.connected = true;
                replacement.world_id = client.world_id;
                replacement.world_resets = client.world_resets;
                client = replacement;
            }
            _ => {
                client.connected = false;
                cache.bind(&mut client, &terrain, true);
                client.connected = true;
            }
        }
        cache.bind(&mut client, &terrain, true);
        assert!(cache.chunks.is_empty() && cache.revisions.is_empty());
        assert!(cache.dirty_upload.is_empty() && cache.dirty_chunks.is_empty());
        assert_eq!(cache.last_upload, 0.);
    }
}
