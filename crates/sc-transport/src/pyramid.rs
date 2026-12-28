//! Shared, bounded storage for real terrain and its coarser levels.
use bevy::prelude::*;
use sc_world::{
    horizon::{Samples, Tile, TileKey},
    terrain::Chunk,
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

#[cfg(not(target_arch = "wasm32"))]
mod disk;
#[cfg(not(target_arch = "wasm32"))]
pub use disk::delete_local;

pub type Namespace = [u8; 49];
pub type Tiles = HashMap<TileKey, Arc<Tile>>;
pub type Snapshots = HashMap<IVec2, (u64, Chunk)>;
pub type Window = Vec<(u16, IVec2, IVec2)>;

pub fn namespace(
    id: [u8; 16],
    server: Option<std::net::SocketAddr>,
    seed: u32,
    flat: bool,
    continent: sc_world::geography::Continent,
    landform_hash: [u8; 32],
) -> Option<Namespace> {
    if id == [0; 16] {
        return None;
    }
    let mut ns = [0; 49];
    ns[0] = u8::from(server.is_some());
    ns[1..17].copy_from_slice(&id);
    let server = server.map(|addr| (addr.ip().to_canonical(), addr.port()));
    let data = serde_json::to_vec(&(1, server, seed, flat, continent, landform_hash)).ok()?;
    ns[17..].copy_from_slice(blake3::hash(&data).as_bytes());
    Some(ns)
}

#[derive(Default)]
pub struct Store {
    tiles: Tiles,
    window: HashSet<TileKey>,
    revision: u64,
    #[cfg(not(target_arch = "wasm32"))]
    disk: Option<disk::Disk>,
}

#[derive(Default)]
pub struct Batch {
    pub snapshots: Snapshots,
    pub window: Window,
    pub generation: u64,
}
pub struct Output {
    pub generation: u64,
    pub visible: Tiles,
    pub leaves: Vec<(u64, Arc<Tile>)>,
}

impl Store {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open(ns: Option<Namespace>) -> Self {
        Self {
            disk: ns.and_then(disk::Disk::connect),
            ..default()
        }
    }
    #[cfg(target_arch = "wasm32")]
    pub fn server(_: &std::path::Path, _: [u8; 16], _: [u8; 32]) -> Self {
        Self::default()
    }
    #[cfg(target_arch = "wasm32")]
    pub fn flush(&mut self) {}
    #[cfg(target_arch = "wasm32")]
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn server(path: &std::path::Path, id: [u8; 16], landform_hash: [u8; 32]) -> Self {
        let mut ns = [0; 49];
        ns[0] = 4;
        ns[1..17].copy_from_slice(&id);
        ns[17..49].copy_from_slice(&landform_hash);
        Self {
            disk: (id != [0; 16])
                .then(|| disk::Disk::open(path, ns).ok())
                .flatten(),
            ..default()
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn due(&self) -> bool {
        self.disk.as_ref().is_some_and(disk::Disk::due)
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn reset(&mut self) {
        self.tiles.clear();
        self.window.clear();
        if let Some(db) = &mut self.disk
            && db.reset().is_err()
        {
            self.disk = None;
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn remember(&mut self, tile: Arc<Tile>) {
        let key = tile.key;
        self.tiles.insert(key, tile);
        if let Some(db) = &mut self.disk {
            db.mark(key);
        }
        self.trim();
    }

    fn put(&mut self, key: TileKey, samples: Samples) {
        self.revision += 1;
        self.tiles.insert(
            key,
            Arc::new(Tile {
                key,
                revision: self.revision,
                samples,
            }),
        );
    }

    pub fn load(&mut self, key: TileKey) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if !self.tiles.contains_key(&key)
            && let Some(db) = &mut self.disk
        {
            match db.read(key) {
                Ok(Some(samples)) => self.put(key, samples),
                Ok(None) => (),
                Err(_) => self.disk = None,
            }
        }
        #[cfg(target_arch = "wasm32")]
        let _ = key;
        self.tiles.contains_key(&key)
    }

    fn change(&mut self, key: TileKey, samples: Samples) {
        self.put(key, samples);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(db) = &mut self.disk {
            db.mark(key)
        }
    }

    pub fn process(&mut self, batch: Batch) -> Output {
        let mut leaves = Vec::new();
        let mut changed = Vec::new();
        for (k, (seq, chunk)) in batch.snapshots {
            let key = TileKey::at(k * 16, 1);
            let samples = Samples::from_chunk(&chunk);
            if !samples.complete() {
                continue;
            }
            self.load(key);
            if self
                .tiles
                .get(&key)
                .is_none_or(|old| old.samples != samples)
            {
                self.change(key, samples);
                changed.push(key);
            }
            leaves.push((seq, self.tiles[&key].clone()));
        }
        let empty = Samples::default();
        while !changed.is_empty() && changed[0].step < 2048 {
            let mut parents = HashMap::<_, Vec<_>>::new();
            for key in changed.drain(..) {
                parents.entry(key.parent()).or_default().push(key);
            }
            for (key, children) in parents {
                self.load(key);
                let old = self.tiles.get(&key).map_or(&empty, |t| &t.samples);
                if let Some(samples) =
                    old.updated(key, children.iter().map(|k| self.tiles[k].as_ref()))
                {
                    self.change(key, samples);
                    changed.push(key);
                }
            }
        }
        if !batch.window.is_empty() {
            let mut next = HashSet::new();
            for (step, lo, hi) in batch.window {
                for z in lo.y..=hi.y {
                    for x in lo.x..=hi.x {
                        let key = TileKey {
                            step,
                            tile_xz: IVec2::new(x, z),
                        };
                        if !self.window.contains(&key) {
                            let _ = self.load(key);
                        }
                        next.insert(key);
                    }
                }
            }
            self.window = next;
        }
        let mut visible = Tiles::new();
        for &key in &self.window {
            if let Some(tile) = self.tiles.get(&key) {
                visible.insert(key, tile.clone());
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(db) = &mut self.disk {
                    db.touch(key)
                }
            }
        }
        self.trim();
        Output {
            generation: batch.generation,
            visible,
            leaves,
        }
    }

    pub fn fetch(&mut self, key: TileKey) -> Option<Arc<Tile>> {
        let tile = self.tiles.get(&key)?.clone();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(db) = &mut self.disk {
            db.touch(key);
            if db.due() {
                self.flush();
            }
        }
        self.trim();
        Some(tile)
    }

    fn trim(&mut self) {
        if self.tiles.len() > 4096 {
            #[cfg(not(target_arch = "wasm32"))]
            self.flush();
            let mut cold: Vec<_> = self
                .tiles
                .values()
                .filter(|t| !self.window.contains(&t.key))
                .map(|t| (t.revision, t.key))
                .collect();
            cold.sort_unstable_by_key(|t| t.0);
            for (_, key) in cold.into_iter().take(self.tiles.len() - 3072) {
                self.tiles.remove(&key);
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn flush(&mut self) {
        if let Some(db) = &mut self.disk
            && db.flush(&self.tiles).is_err()
        {
            self.disk = None
        }
    }
}
