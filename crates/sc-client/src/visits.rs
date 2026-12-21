//! Session-local observations. Only accepted terrain replicas enter the pyramid.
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

type Namespace = [u8; 49];
pub type Tiles = HashMap<TileKey, Arc<Tile>>;
type Snapshots = HashMap<IVec2, (u64, Chunk)>;
pub type Window = Vec<(u16, IVec2, IVec2)>;

pub(crate) fn namespace(
    id: [u8; 16],
    server: Option<std::net::SocketAddr>,
    seed: u32,
    flat: bool,
    continent: sc_core::noise::Continent,
) -> Option<Namespace> {
    if id == [0; 16] {
        return None;
    }
    let mut ns = [0; 49];
    ns[0] = u8::from(server.is_some());
    ns[1..17].copy_from_slice(&id);
    let server = server.map(|addr| (addr.ip().to_canonical(), addr.port()));
    let data = serde_json::to_vec(&(1, server, seed, flat, continent)).ok()?;
    ns[17..].copy_from_slice(blake3::hash(&data).as_bytes());
    Some(ns)
}

#[derive(Default)]
struct Store {
    tiles: Tiles,
    window: HashSet<TileKey>,
    revision: u64,
    #[cfg(not(target_arch = "wasm32"))]
    disk: Option<disk::Disk>,
}

#[derive(Default)]
struct Batch {
    snapshots: Snapshots,
    window: Window,
    generation: u64,
}
struct Output {
    generation: u64,
    visible: Tiles,
    leaves: Vec<(u64, Arc<Tile>)>,
}

impl Store {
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

    fn load(&mut self, key: TileKey) {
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
    }

    fn change(&mut self, key: TileKey, samples: Samples) {
        self.put(key, samples);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(db) = &mut self.disk {
            db.mark(key)
        }
    }

    fn process(&mut self, batch: Batch) -> Output {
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
                            self.load(key)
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
        Output {
            generation: batch.generation,
            visible,
            leaves,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn flush(&mut self) {
        if let Some(db) = &mut self.disk
            && db.flush(&self.tiles).is_err()
        {
            self.disk = None
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod worker {
    use super::*;
    use std::{
        sync::{Mutex, mpsc},
        time::{Duration, Instant},
    };
    pub(super) enum Job {
        Run(Batch),
        Reset,
        Finish(Snapshots, mpsc::Sender<()>),
    }
    pub(super) struct Worker {
        pub tx: mpsc::Sender<Job>,
        pub rx: Mutex<mpsc::Receiver<Output>>,
    }
    impl Worker {
        pub fn start(ns: Option<Namespace>) -> Self {
            let (tx, jobs) = mpsc::channel();
            let (send, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let mut store = Store {
                    disk: ns.and_then(disk::Disk::connect),
                    ..default()
                };
                let mut last = Instant::now();
                let interval = Duration::from_secs(1);
                loop {
                    match jobs.recv_timeout(interval.saturating_sub(last.elapsed())) {
                        Ok(Job::Run(batch)) => {
                            let _ = send.send(store.process(batch));
                        }
                        Ok(Job::Reset) => {
                            store.tiles.clear();
                            store.window.clear();
                            if let Some(db) = &mut store.disk
                                && db.reset().is_err()
                            {
                                store.disk = None
                            }
                        }
                        Ok(Job::Finish(snapshots, done)) => {
                            if !snapshots.is_empty() {
                                store.process(Batch {
                                    snapshots,
                                    ..default()
                                });
                            }
                            store.flush();
                            let _ = done.send(());
                            break;
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => (),
                    }
                    if last.elapsed() >= interval
                        || store.disk.as_ref().is_some_and(disk::Disk::due)
                    {
                        store.flush();
                        last = Instant::now();
                    }
                }
            });
            Self {
                tx,
                rx: Mutex::new(rx),
            }
        }
    }
}
#[cfg(not(target_arch = "wasm32"))]
use worker::{Job, Worker};

#[derive(Default)]
pub struct Visits {
    pub current: Tiles,
    pub visible: Tiles,
    pub(crate) namespace: Option<Namespace>,
    pending: Snapshots,
    catch_up: bool,
    resident: HashMap<IVec2, u64>,
    seq: u64,
    generation: u64,
    window: Window,
    #[cfg(not(target_arch = "wasm32"))]
    worker: Option<Worker>,
    #[cfg(not(target_arch = "wasm32"))]
    busy: bool,
    #[cfg(target_arch = "wasm32")]
    store: Store,
}

impl Visits {
    pub(crate) fn observe(&mut self, k: IVec2, chunk: &Chunk) {
        self.current.remove(&TileKey::at(k * 16, 1));
        if !chunk.complete() {
            self.resident.remove(&k);
            return;
        }
        if self.pending.len() == 64
            && !self.pending.contains_key(&k)
            && let Some((&old, _)) = self
                .pending
                .iter()
                .min_by_key(|(key, (seq, _))| (self.resident.contains_key(*key), *seq))
        {
            self.pending.remove(&old);
            self.catch_up |= self.resident.remove(&old).is_some();
        }
        self.seq += 1;
        self.resident.insert(k, self.seq);
        let mut copy = chunk.clone();
        copy.light = None;
        self.pending.insert(k, (self.seq, copy));
    }

    pub(crate) fn resume(
        &mut self,
        world: &sc_world::terrain::Terrain,
        revisions: &HashMap<IVec2, u64>,
    ) {
        if !self.catch_up || self.pending.len() >= 64 {
            return;
        }
        for k in revisions.keys() {
            if self.pending.len() >= 64 {
                return;
            }
            if !self.resident.contains_key(k)
                && let Some(chunk) = world.chunks.get(k)
                && chunk.complete()
            {
                self.observe(*k, chunk);
            }
        }
        self.catch_up = false;
    }

    pub fn retain_resident(&mut self, keep: impl Fn(&IVec2) -> bool) {
        // Pending snapshots already own the section Arcs, independent of mesh eviction.
        self.resident.retain(|k, _| keep(k));
        self.current.retain(|k, _| keep(&k.tile_xz));
    }

    pub(crate) fn reset(&mut self) {
        self.stop();
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = self.worker().tx.send(Job::Reset);
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.store = Store::default();
        }
    }

    pub(crate) fn stop(&mut self) {
        if self.catch_up && self.window.is_empty() && self.pending.is_empty() {
            return;
        }
        self.catch_up = true;
        self.generation += 1;
        self.current.clear();
        self.visible.clear();
        self.pending.clear();
        self.resident.clear();
        self.window.clear();
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn worker(&mut self) -> &mut Worker {
        self.worker
            .get_or_insert_with(|| Worker::start(self.namespace))
    }

    fn accept(&mut self, out: Output) {
        if out.generation != self.generation {
            return;
        }
        self.visible = out.visible;
        for (seq, tile) in out.leaves {
            if self.resident.get(&tile.key.tile_xz) == Some(&seq) {
                self.current.insert(tile.key, tile);
            }
        }
    }

    pub fn update(&mut self, window: Window) {
        #[cfg(not(target_arch = "wasm32"))]
        if self.busy {
            let Ok(out) = self
                .worker()
                .rx
                .get_mut()
                .unwrap_or_else(|e| e.into_inner())
                .try_recv()
            else {
                return;
            };
            self.busy = false;
            self.accept(out);
        }
        let moved = self.window != window;
        if !moved && self.pending.is_empty() {
            return;
        }
        let mut batch = Batch {
            generation: self.generation,
            ..default()
        };
        if moved {
            self.window = window;
            batch.window = self.window.clone();
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            batch.snapshots = std::mem::take(&mut self.pending);
            self.busy = self.worker().tx.send(Job::Run(batch)).is_ok();
        }
        #[cfg(target_arch = "wasm32")]
        {
            if let Some(&k) = self.pending.keys().next()
                && let Some(snapshot) = self.pending.remove(&k)
            {
                batch.snapshots.insert(k, snapshot);
            }
            let out = self.store.process(batch);
            self.accept(out);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Visits {
    fn drop(&mut self) {
        if self.worker.is_some() || !self.pending.is_empty() {
            let (tx, rx) = std::sync::mpsc::channel();
            let pending = std::mem::take(&mut self.pending);
            let _ = self.worker().tx.send(Job::Finish(pending, tx));
            let _ = rx.recv_timeout(std::time::Duration::from_millis(200));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_latest_complete_replica_survives_eviction() {
        let mut visits = Visits::default();
        let mut chunk = Chunk::empty();
        let k = IVec2::ZERO;
        visits.observe(k, &chunk);
        chunk.set(0, 80, 0, 3);
        visits.observe(k, &chunk);
        chunk.band = 5..10;
        visits.observe(k, &chunk);
        assert_eq!(visits.pending.len(), 1);
        visits.retain_resident(|_| false);
        let mut store = Store::default();
        let batch = Batch {
            snapshots: std::mem::take(&mut visits.pending),
            window: vec![(1, k, k)],
            ..default()
        };
        let out = store.process(batch);
        visits.accept(out);
        let key = TileKey::at(k, 1);
        assert_eq!(visits.visible[&key].samples.top(0).unwrap().height, 80);
        assert!(visits.current.is_empty());
        chunk = Chunk::empty();
        chunk.hidden.push(3);
        let out = store.process(Batch {
            snapshots: HashMap::from([(k, (3, chunk))]),
            ..default()
        });
        assert_eq!(out.visible[&key].samples.top(0).unwrap().height, 80);
        visits.stop();
        visits.accept(out);
        assert!(visits.visible.is_empty());
    }

    #[test]
    fn bounded_pending_drops_old_nonresident_first() {
        let mut visits = Visits::default();
        for x in 0..64 {
            visits.observe(IVec2::X * x, &Chunk::empty());
        }
        visits.retain_resident(|k| k.x != 33);
        visits.observe(IVec2::X * 64, &Chunk::empty());
        assert_eq!(visits.pending.len(), 64);
        assert!(!visits.pending.contains_key(&(IVec2::X * 33)));
        visits.stop();
        let mut world = sc_world::terrain::Terrain::new(42, true);
        world.chunks.insert(IVec2::X, Chunk::empty());
        visits.resume(&world, &HashMap::from([(IVec2::X, 1)]));
        assert_eq!(visits.pending.len(), 1);
        visits.stop();
    }
}
