use bevy::prelude::*;
use sc_client::{Session, client::Client};
use sc_world::{horizon::{Sample, Samples}, terrain::Terrain};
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
}

#[derive(Clone, Copy)]
pub struct Surface {
    pub sample: Sample,
    pub light: Option<u8>,
}

#[derive(Default)]
struct UploadState { dirty_upload: HashSet<IVec2>, last_upload: f64 }

fn observe(mut upload: Local<UploadState>, mut client: ResMut<Client>, game: Res<Session>, terrain: Res<Terrain>, time: Res<Time>, mut cache: ResMut<SurfaceCache>) {
    if !game.started || cache.world != Some(client.world_id) {
        cache.chunks.clear();
        cache.revisions.clear();
        upload.dirty_upload.clear();
        if !game.started {
            client.shared_map_players.clear();
            client.take_shared_map_chunks();
        }
        cache.world = game.started.then_some(client.world_id);
    }
    if !game.started { return; }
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
                Some(Surface { sample: Sample { block_value: s.block_value, height: s.height, climate: s.climate, cover }, light: s.light })
            }));
            cache.chunks.insert(key, Box::new(columns));
            cache.revisions.remove(&key);
        }
    }
    for (&key, chunk) in &terrain.chunks {
        if !chunk.complete() { continue; }
        let version = (client.revision(key), chunk.light_revision);
        if cache.revisions.get(&key) == Some(&version) { continue; }
        let samples = Samples::from_chunk(chunk);
        cache.chunks.insert(key, Box::new(std::array::from_fn(|i| samples.top(i).map(|sample| {
            let p = IVec3::new(key.x * 16 + (i % 16) as i32, (i32::from(sample.height) + 1).min(sc_core::WORLD_HEIGHT - 1), key.y * 16 + (i / 16) as i32);
            Surface { sample, light: terrain.try_light_at(p) }
        }))));
        cache.revisions.insert(key, version);
        if game.rules.share_map { upload.dirty_upload.insert(key); }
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
