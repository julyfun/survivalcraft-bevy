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

#[derive(Resource, Default)]
pub struct SurfaceCache {
    world: Option<[u8; 16]>,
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

fn occupied_mask(chunk: &Chunk) -> u16 {
    let sections = sc_core::WORLD_HEIGHT / 16;
    let known_top = (0..sections).rev().find(|&sy| !chunk.known(sy * 16)).map_or(0, |sy| sy + 1);
    chunk.matching_sections(occupies).filter(|&sy| sy >= known_top).fold(0u16, |m, sy| m | (1 << sy))
}

fn top_sample(chunk: &Chunk, mask: u16, i: usize) -> Option<Sample> {
    let (x, z) = ((i % 16) as i32, (i / 16) as i32);
    let mut bits = mask;
    while bits != 0 {
        let sy = (15 - bits.leading_zeros()) as i32;
        bits &= !(1 << sy);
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
    let mask = occupied_mask(&chunk);
    let horizon = sc_world::horizon::Samples::from_chunk(&chunk);
    for i in 0..256 { assert_eq!(top_sample(&chunk, mask, i), horizon.top(i)); }
    chunk.hidden.push(2);
    assert_eq!(top_sample(&chunk, occupied_mask(&chunk), 0).map(|s| s.height), Some(80));
    chunk.hidden.push(10);
    assert!(top_sample(&chunk, occupied_mask(&chunk), 0).is_none());
}

#[derive(Default)]
struct UploadState { dirty_upload: HashSet<IVec2>, last_upload: f64 }

fn observe(mut upload: Local<UploadState>, mut client: ResMut<Client>, game: Res<Session>, terrain: Res<Terrain>, time: Res<Time>, mut cache: ResMut<SurfaceCache>) {
    if !game.started || cache.world != Some(client.world_id) {
        cache.chunks.clear();
        cache.revisions.clear();
        cache.dirty_chunks.clear();
        upload.dirty_upload.clear();
        if !game.started {
            client.shared_map_players.clear();
            client.take_shared_map_chunks();
        }
        cache.world = game.started.then_some(client.world_id);
    }
    if !game.started { return; }
    if !game.map_open && !cache.dirty_chunks.is_empty() { cache.dirty_chunks.clear(); }
    if !game.rules.share_map {
        if !upload.dirty_upload.is_empty() { upload.dirty_upload.clear(); }
        if !client.shared_map_players.is_empty() { client.shared_map_players.clear(); }
        client.take_shared_map_chunks();
    } else {
        for chunk in client.take_shared_map_chunks() {
            if chunk.columns.len() != 256 { continue; }
            let key = IVec2::from_array(chunk.key);
            if terrain.chunks.contains_key(&key) || upload.dirty_upload.contains(&key) { continue; }
            let columns = std::array::from_fn(|i| chunk.columns[i].as_ref().and_then(|s| {
                let cover = match s.cover { 0 => sc_world::horizon::Cover::None, 1 => sc_world::horizon::Cover::Snow, _ => return None };
                Some(Surface { sample: Sample { block_value: s.block_value, height: s.height, climate: s.climate, cover }, light: None })
            }));
            cache.chunks.insert(key, Box::new(columns));
            cache.revisions.remove(&key);
            if game.map_open { cache.dirty_chunks.push(key); }
        }
    }
    if cache.revisions.keys().any(|k| !terrain.chunks.contains_key(k)) {
        let cache = &mut *cache;
        cache.revisions.retain(|k, _| {
            if terrain.chunks.contains_key(k) { return true; }
            if let Some(columns) = cache.chunks.get_mut(k) {
                for slot in columns.iter_mut().flatten() { slot.light = None; }
                if game.map_open { cache.dirty_chunks.push(*k); }
            }
            false
        });
    }
    let start = bevy::platform::time::Instant::now();
    for (&key, chunk) in &terrain.chunks {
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
            let mask = occupied_mask(chunk);
            let previous = cache.chunks.get(&key);
            let complete = chunk.complete();
            let columns = std::array::from_fn(|i| {
                top_sample(chunk, mask, i).map(|sample| Surface {
                    sample,
                    light: chunk_light(chunk, (i % 16) as i32, sample.height, (i / 16) as i32),
                }).or_else(|| (!complete).then(|| previous.and_then(|c| c[i])).flatten())
            });
            cache.chunks.insert(key, Box::new(columns));
        }
        cache.revisions.insert(key, version);
        if game.map_open { cache.dirty_chunks.push(key); }
        if game.rules.share_map { upload.dirty_upload.insert(key); }
        if start.elapsed().as_secs_f32() >= OBSERVE_BUDGET_SECS { break; }
    }
    if game.rules.share_map && client.connected && !upload.dirty_upload.is_empty() && time.elapsed_secs_f64() - upload.last_upload >= 2.5 {
        let keys: Vec<_> = upload.dirty_upload.iter().copied().take(8).collect();
        let chunks = keys.iter().filter_map(|key| cache.chunks.get(key).map(|columns| sc_world::protocol::SharedMapChunk {
            key: key.to_array(),
            columns: columns.iter().map(|column| column.map(|s| sc_world::protocol::SharedMapSurface { block_value: s.sample.block_value, height: s.sample.height, climate: s.sample.climate, cover: s.sample.cover as u8, light: s.light })).collect(),
        })).collect();
        if client.send_shared_map_chunks(chunks).is_ok() { for key in keys { upload.dirty_upload.remove(&key); } }
        upload.last_upload = time.elapsed_secs_f64();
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
        .init_resource::<MapMarkers>()
        .add_systems(Update, observe);
}
