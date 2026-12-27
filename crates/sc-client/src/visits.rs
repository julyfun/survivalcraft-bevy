//! Session-local observations. Only accepted terrain replicas enter the pyramid.
use bevy::prelude::{IVec2, default};
#[cfg(not(target_arch = "wasm32"))]
pub use sc_transport::pyramid::delete_local;
use sc_transport::pyramid::{Batch, Namespace, Output, Snapshots, Store, Window};
pub use sc_transport::pyramid::{Tiles, namespace};
use sc_world::{horizon::TileKey, terrain::Chunk};
use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
mod worker {
    use super::*;
    use std::{
        sync::{Mutex, mpsc},
        time::{Duration, Instant},
    };
    pub(super) enum Job {
        Run(Batch, bool),
        Save(std::sync::Arc<sc_world::horizon::Tile>),
        Reset,
        Finish(Snapshots, mpsc::Sender<()>),
    }
    pub(super) struct Worker {
        pub tx: mpsc::Sender<Job>,
        pub rx: Mutex<mpsc::Receiver<(Output, Tiles)>>,
    }
    impl Worker {
        pub fn start(ns: Option<Namespace>) -> Self {
            let (tx, jobs) = mpsc::channel();
            let (send, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let mut store = Store::open(ns);
                let mut remote = Store::open(ns.map(|mut n| {
                    n[0] += 2;
                    n
                }));
                let mut last = Instant::now();
                let interval = Duration::from_secs(1);
                loop {
                    match jobs.recv_timeout(interval.saturating_sub(last.elapsed())) {
                        Ok(Job::Run(batch, enabled)) => {
                            let warm = if enabled && !batch.window.is_empty() {
                                remote
                                    .process(Batch {
                                        window: batch.window.clone(),
                                        ..default()
                                    })
                                    .visible
                            } else {
                                Tiles::new()
                            };
                            let _ = send.send((store.process(batch), warm));
                        }
                        Ok(Job::Save(tile)) => remote.remember(tile),
                        Ok(Job::Reset) => {
                            store.reset();
                            remote.reset();
                        }
                        Ok(Job::Finish(snapshots, done)) => {
                            if !snapshots.is_empty() {
                                store.process(Batch {
                                    snapshots,
                                    ..default()
                                });
                            }
                            store.flush();
                            remote.flush();
                            let _ = done.send(());
                            break;
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => (),
                    }
                    if last.elapsed() >= interval || store.due() || remote.due() {
                        store.flush();
                        remote.flush();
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
    pub(crate) changed: bool,
    /// Incremented whenever `current` or `visible` is modified through `Visits`.
    pub revision: u64,
    pub current: Tiles,
    pub(crate) warm: Tiles,
    remote: bool,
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
    fn mark_changed(&mut self, changed: bool) {
        if changed {
            self.changed = true;
            self.revision = self.revision.wrapping_add(1);
        }
    }

    pub(crate) fn observe(&mut self, k: IVec2, chunk: &Chunk) {
        let removed = self.current.remove(&TileKey::at(k * 16, 1)).is_some();
        self.mark_changed(removed);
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
        let before = self.current.len();
        self.current.retain(|k, _| keep(&k.tile_xz));
        self.mark_changed(self.current.len() != before);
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
        self.mark_changed(true);
        self.current.clear();
        self.warm.clear();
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
        self.mark_changed(true);
        self.visible = out.visible;
        for (seq, tile) in out.leaves {
            if self.resident.get(&tile.key.tile_xz) == Some(&seq) {
                self.current.insert(tile.key, tile);
            }
        }
    }

    pub(crate) fn remember(&mut self, tile: std::sync::Arc<sc_world::horizon::Tile>) {
        #[cfg(not(target_arch = "wasm32"))]
        let _ = self.worker().tx.send(Job::Save(tile.clone()));
        if self.warm.len() >= 4096 {
            self.warm.clear();
        }
        self.warm.insert(tile.key, tile);
    }
    pub fn update(&mut self, window: Window, remote: bool) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if self.busy {
            let Ok((out, warm)) = self
                .worker()
                .rx
                .get_mut()
                .unwrap_or_else(|e| e.into_inner())
                .try_recv()
            else {
                return false;
            };
            self.busy = false;
            if out.generation == self.generation && remote {
                for (k, t) in warm {
                    self.warm.entry(k).or_insert(t);
                }
            }
            self.accept(out);
        }
        let moved = self.window != window || self.remote != remote;
        self.remote = remote;
        if !moved && self.pending.is_empty() {
            return true;
        }
        let mut batch = Batch {
            generation: self.generation,
            ..default()
        };
        if moved {
            self.warm.retain(|key, _| {
                window.iter().any(|&(step, lo, hi)| {
                    step == key.step && key.tile_xz.cmpge(lo).all() && key.tile_xz.cmple(hi).all()
                })
            });
            self.window = window;
            batch.window = self.window.clone();
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            batch.snapshots = std::mem::take(&mut self.pending);
            self.busy = self.worker().tx.send(Job::Run(batch, remote)).is_ok();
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
        !moved || cfg!(target_arch = "wasm32")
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
