use super::*;
use sc_transport::pyramid;
use bevy::tasks::{AsyncComputeTaskPool, Task, TaskPoolBuilder, futures::check_ready};
use sc_world::{
    horizon::{FRAGMENT, IN_FLIGHT, LiveDistance, Reply, TileKey},
    regions::SourceWorld,
    terrain::Terrain,
};
use std::collections::HashSet;

const SEND_TIME: Duration = Duration::from_millis(3);
const FRAGMENTS_PER_TICK: usize = 64;

const MAX_JOBS: usize = 32;

// Only persisted edits justify reconstructing an unloaded procedural chunk.
fn extract(
    world: &Terrain,
    k: IVec2,
) -> impl FnOnce() -> Result<Option<sc_world::terrain::Chunk>, String> + Send + 'static {
    let resident = world.chunks.get(&k).cloned();
    let store = world
        .storage()
        .snapshot(std::iter::once(k).filter(|_| resident.is_none()));
    let source = world.source.as_ref().map(|s| s.path.clone());
    let (seed, flat) = (world.seed, world.flat);
    let geo = world.geography().clone();
    move || {
        if let Some(chunk) = resident {
            return Ok(Some(chunk));
        }
        let mut chunk = match source {
            Some(path) => SourceWorld::read_chunk(&path, k).map_err(|e| e.to_string())?,
            None => None,
        };
        store.visit_edits(k, |x, y, z, v| {
            chunk
                .get_or_insert_with(|| sc_world::generation::generate_chunk(&geo, seed, flat, k))
                .set_value(x, y, z, v);
        })?;
        Ok(chunk)
    }
}

struct Request {
    id: u64,
    key: TileKey,
    cached: u64,
    offset: usize,
    busy: bool,
    expires: Instant,
}
#[derive(Default)]
pub(super) struct View {
    pending: VecDeque<Request>,
    starts: VecDeque<Instant>,
}
impl View {
    pub(super) fn request(
        &mut self,
        center: IVec2,
        limit: u16,
        requests: Vec<(u64, TileKey, u64)>,
        cancel: Vec<u64>,
        now: Instant,
    ) {
        if requests.len() > IN_FLIGHT || cancel.len() > IN_FLIGHT {
            return;
        }
        self.pending.retain(|r| !cancel.contains(&r.id));
        while self
            .starts
            .front()
            .is_some_and(|t| now.duration_since(*t) >= Duration::from_secs(1))
        {
            self.starts.pop_front();
        }
        for (id, key, cached) in requests {
            if self.pending.len() >= IN_FLIGHT {
                break;
            }
            if !key.allowed(center, limit)
                || self.pending.iter().any(|r| r.id == id || r.key == key)
            {
                continue;
            }
            let busy = self.starts.len() >= 64;
            if !busy {
                self.starts.push_back(now);
            }
            self.pending.push_back(Request {
                id,
                key,
                cached,
                offset: 0,
                busy,
                expires: now + Duration::from_secs(10),
            });
        }
    }
}

struct Payload {
    revision: u64,
    data: Vec<u8>,
}
impl Payload {
    fn reply(&self, r: &Request) -> Reply {
        if r.cached == self.revision {
            return Reply::Unchanged;
        }
        let end = (r.offset + FRAGMENT).min(self.data.len());
        Reply::Part {
            revision: self.revision,
            total: self.data.len() as u16,
            offset: r.offset as u16,
            bytes: self.data[r.offset..end].to_vec(),
        }
    }
}
enum Job {
    Reading(Task<Option<Payload>>),
    Ready(Option<Payload>),
}

#[derive(Default)]
struct SharedStore {
    generation: std::sync::atomic::AtomicU64,
    db: Mutex<Option<pyramid::Store>>,
}

impl SharedStore {
    fn lock(&self, generation: u64) -> Option<std::sync::MutexGuard<'_, Option<pyramid::Store>>> {
        // A reader queued before reset may acquire the lock after the reset writer.
        let db = self.db.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        (self.generation.load(Ordering::Acquire) == generation).then_some(db)
    }
}

#[derive(Default)]
pub(super) struct Cache {
    pub(super) limit: u16,
    store: Arc<SharedStore>,
    writer: Option<Task<()>>,
    dirty: HashSet<IVec2>,
    jobs: HashMap<TileKey, Job>,
    reset: bool,
}
impl Cache {
    pub(super) fn reset_world(&mut self) {
        self.store.generation.fetch_add(1, Ordering::AcqRel);
        self.limit = 0;
        self.reset = true;
        self.jobs.clear();
        self.dirty.clear();
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn finish(&mut self, core: &Core) {
        if let Some(writer) = self.writer.take() {
            bevy::tasks::block_on(writer);
        }
        if self.reset {
            let mut state = self.store.db.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let db = state.insert(pyramid::Store::server(
                &core.storage.save.with_extension("horizon.sqlite"),
                core.world_id,
                core.simulation.terrain().landform_hash(),
            ));
            db.reset();
            db.flush();
            self.reset = false;
        }
    }

    fn schedule(&mut self, core: &Core, keys: &HashMap<TileKey, u64>) {
        let pool =
            AsyncComputeTaskPool::get_or_init(|| TaskPoolBuilder::new().num_threads(1).build());
        self.poll();
        self.jobs.retain(|k, job| {
            let Some(&cached) = keys.get(k) else {
                return false;
            };
            // A cold subscriber may have joined an unchanged-only lookup.
            !matches!(job, Job::Ready(Some(p)) if p.data.is_empty() && p.revision != cached)
        });
        if let Some(writer) = &mut self.writer {
            if check_ready(writer).is_none() {
                return;
            }
            self.writer = None;
        }
        let world = core.simulation.terrain();
        let landform_hash = world.landform_hash();
        let generation = self.store.generation.load(Ordering::Acquire);
        if self.reset || !self.dirty.is_empty() {
            let inputs: Vec<_> = self
                .dirty
                .extract_if(|_| true)
                .take(MAX_JOBS)
                .map(|k| (k, extract(world, k)))
                .collect();
            let reset = std::mem::take(&mut self.reset);
            let store = self.store.clone();
            let path = core.storage.save.with_extension("horizon.sqlite");
            let id = core.world_id;
            self.writer = Some(pool.spawn(async move {
                let snapshots = inputs
                    .into_iter()
                    .filter_map(|(k, f)| Some((k, (0, f().ok()??))))
                    .collect();
                let Some(mut state) = store.lock(generation) else { return };
                let open = || pyramid::Store::server(&path, id, landform_hash);
                let db = if reset {
                    let db = state.insert(open());
                    db.reset();
                    db
                } else {
                    state.get_or_insert_with(open)
                };
                db.process(pyramid::Batch {
                    snapshots,
                    ..default()
                });
                db.flush();
            }));
            if reset {
                return;
            }
        }
        for (&key, &cached) in keys {
            if self.jobs.len() >= MAX_JOBS {
                break;
            }
            if self.jobs.contains_key(&key) {
                continue;
            }
            let store = self.store.clone();
            let path = core.storage.save.with_extension("horizon.sqlite");
            let id = core.world_id;
            let load = (key.step == 1).then(|| extract(world, key.tile_xz));
            let task = pool.spawn(async move {
                let tile = {
                    let mut state = store.lock(generation)?;
                    let db = state
                        .get_or_insert_with(|| pyramid::Store::server(&path, id, landform_hash));
                    db.load(key);
                    if !db.tiles.contains_key(&key)
                        && let Some(load) = load
                        && let Ok(Some(chunk)) = load()
                    {
                        db.process(pyramid::Batch {
                            snapshots: HashMap::from([(key.tile_xz, (0, chunk))]),
                            ..default()
                        });
                        db.flush();
                    }
                    db.fetch(key)?
                };
                let (revision, data) = tile.samples.encode_if_changed(cached).ok()?;
                (store.generation.load(Ordering::Acquire) == generation)
                    .then_some(Payload { revision, data })
            });
            self.jobs.insert(key, Job::Reading(task));
        }
    }
    fn poll(&mut self) {
        for job in self.jobs.values_mut() {
            if let Job::Reading(task) = job
                && let Some(result) = check_ready(task)
            {
                *job = Job::Ready(result);
            }
        }
    }
    fn send_one(&self, peer: &mut Peer, egress: &mut EgressBudget) -> Result<bool, String> {
        if peer.io.terrain_backlogged() || peer.io.backlogged() {
            return Ok(false);
        }
        let pending = &mut peer.horizon.pending;
        let Some(index) = pending
            .iter()
            .position(|r| r.busy || matches!(self.jobs.get(&r.key), Some(Job::Ready(_))))
        else {
            return Ok(false);
        };
        let tcp = matches!(peer.io, ServerIo::Tcp(_));
        if tcp && !peer.sync.bulk.admit(egress) {
            return Ok(false);
        }
        let r = &mut pending[index];
        let reply = match self.jobs.get(&r.key) {
            Some(Job::Ready(Some(data))) if !r.busy => data.reply(r),
            Some(Job::Ready(None)) if !r.busy => Reply::Missing,
            _ => Reply::Busy,
        };
        let next = match &reply {
            Reply::Part { bytes, total, .. } if r.offset + bytes.len() < usize::from(*total) => {
                Some(r.offset + bytes.len())
            }
            _ => None,
        };
        let Some(bytes) = peer
            .io
            .send_replaceable_counted(&ServerMessage::Horizon(r.id, reply))?
        else {
            return Ok(false);
        };
        if tcp {
            peer.sync.bulk.charge(egress, bytes)
        }
        if let Some(offset) = next {
            r.offset = offset;
        } else {
            pending.remove(index);
        }
        Ok(!pending.is_empty())
    }
}

impl Peer {
    fn horizon_ready(&self, center: IVec2) -> bool {
        (!self.sync.streaming || matches!(self.io, ServerIo::Tcp(_)))
            && self.sync.lag.pressure == 0
            && !self.io.backlogged()
            && !self.io.terrain_backlogged()
            && self
                .view_offsets
                .iter()
                .take_while(|&&p| in_entry(p))
                .all(|&p| self.known.contains_key(&(center + p)))
    }
}

impl Runtime {
    pub(super) fn configure_horizon(&mut self, limit: LiveDistance) {
        if self.horizon.limit != limit as u16 {
            self.horizon.limit = limit as u16;
            for p in &mut self.peers {
                p.force_state_sync = true;
                p.horizon.pending.retain(|r| {
                    p.last_center
                        .is_some_and(|c| r.key.allowed(c, limit as u16))
                });
            }
            if limit == LiveDistance::Off {
                self.horizon.jobs.clear();
                self.horizon.dirty.clear();
            } else {
                self.horizon
                    .dirty
                    .extend(self.core.simulation.terrain().chunks.keys().copied());
            }
        }
    }
    pub(super) fn stream_horizon(
        &mut self,
        ready: &mut [(usize, PlayerId, IVec2)],
        dead: &mut Vec<usize>,
        observed: Vec<IVec2>,
    ) {
        let cache = &mut self.horizon;
        let edits = self.core.simulation.drain_surface_changes();
        if cache.limit == 0 {
            drop(edits);
            if cache.reset {
                cache.schedule(&self.core, &HashMap::new());
            }
            return;
        }
        cache.dirty.extend(edits);
        cache.dirty.extend(observed);
        let mut keys = HashMap::new();
        let now = Instant::now();
        for peer in &mut self.peers {
            peer.horizon.pending.retain(|r| {
                r.expires > now
                    && peer
                        .last_center
                        .is_some_and(|center| r.key.allowed(center, cache.limit))
            });
            for r in peer.horizon.pending.iter().filter(|r| !r.busy) {
                let rev = keys.entry(r.key).or_insert(r.cached);
                if *rev != r.cached {
                    *rev = 0;
                }
            }
        }
        cache.schedule(&self.core, &keys);
        if ready.is_empty() {
            return;
        }
        let deadline = Instant::now() + SEND_TIME;
        ready.rotate_left(self.core.tick() as usize % ready.len());
        let mut turns: Vec<_> = ready
            .iter()
            .filter_map(|&(i, _, center)| {
                let p = &self.peers[i];
                (!dead.contains(&i) && !p.horizon.pending.is_empty() && p.horizon_ready(center))
                    .then_some(i)
            })
            .collect();
        for _ in 0..FRAGMENTS_PER_TICK {
            if turns.is_empty() || Instant::now() >= deadline {
                break;
            }
            turns.retain(|&i| {
                if Instant::now() >= deadline {
                    return false;
                }
                cache
                    .send_one(&mut self.peers[i], &mut self.egress)
                    .unwrap_or_else(|_| {
                        dead.push(i);
                        false
                    })
            });
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use sc_world::{
        horizon::{Cover, Sample, Samples},
        region_store::{self, Store},
        terrain::Chunk,
    };

    #[test]
    fn horizon_separates_canopies_bridges_and_sparse_overhangs() {
        let mut world = Terrain::new(42, true);
        let mut chunk = Chunk::empty();
        for y in 0..=15 {
            chunk.set(0, y, 0, 3);
        }
        chunk.set(0, 16, 0, 8);
        for y in 17..=21 {
            chunk.set(0, y, 0, 9);
        }
        chunk.set_value(0, 22, 0, 12 | (2 << 14));
        chunk.set(0, 23, 0, 13);
        chunk.set(0, 24, 0, 61);
        chunk.set(0, 25, 0, 19);
        chunk.set(2, 25, 0, 197);
        chunk.set(0, 8000, 0, 4);
        for (lo, hi) in [
            (0, 48),
            (60, 61),
            (80, 87),
            (100, 100),
            (120, 124),
            (16000, 16000),
        ] {
            for y in lo..=hi {
                chunk.set(1, y, 0, 3);
            }
        }
        world.chunks.insert(IVec2::ZERO, chunk);
        let samples = Samples::from_chunk(&extract(&world, IVec2::ZERO)().unwrap().unwrap());
        let spans = |i| {
            samples
                .layers(i)
                .map(|(lo, s)| (lo, s.height))
                .collect::<Vec<_>>()
        };
        assert_eq!(spans(0), [(8000, 8000), (22, 23), (17, 21), (0, 16)]);
        let (_, leaves) = samples.layers(0).nth(1).unwrap();
        assert_eq!((leaves.block_value, leaves.cover), (13, Cover::Snow));
        assert_eq!(spans(1), [(16000, 16000), (120, 124), (80, 87), (0, 48)]);
        assert_eq!(samples.top(2), None);
    }

    #[test]
    fn canyon_unloaded_edit_rebuilds_the_same_base() {
        let program = serde_json::from_str(include_str!(
            "../../../../examples/canyon_mod/package/terrain.json"
        ))
        .unwrap();
        let mut world = Terrain::with_landform(42, false, default(), Some(Arc::new(program)));
        let p = IVec3::new(-1, 150, -1);
        world.edit(p, 3);
        let k = key(p);
        let resident = world.chunks.remove(&k).unwrap();
        let rebuilt = extract(&world, k)().unwrap().unwrap();
        assert_eq!(rebuilt.value(15, 150, 15), 3);
        for x in 0..16 {
            for z in 0..16 {
                for y in 0..256 {
                    assert_eq!(rebuilt.value(x, y, z), resident.value(x, y, z));
                }
            }
        }
    }

    #[test]
    fn horizon_unloaded_saved_pending_and_resident() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("world.json");
        std::fs::create_dir(region_store::directory(&path)).unwrap();
        let mut world = Terrain::new(42, true);
        *world.storage_mut() = Store::open(&path, Default::default()).unwrap();
        let p = IVec3::new(-1, 150, -1);
        let k = key(p);
        let height = |w: &Terrain| {
            Samples::from_chunk(&extract(w, k)().unwrap().unwrap())
                .top(255)
                .unwrap()
                .height
        };
        assert!(extract(&world, k)().unwrap().is_none());
        world
            .storage_mut()
            .pending
            .entry(k)
            .or_default()
            .insert(p, 3);
        let index = world.storage().stage().unwrap();
        *world.storage_mut() = Store::open(&path, index).unwrap();
        assert_eq!(height(&world), 150);
        world
            .storage_mut()
            .pending
            .entry(k)
            .or_default()
            .extend([(p, 0), (p - IVec3::Y, 3)]);
        assert_eq!(height(&world), 149);
        assert!(world.chunks.is_empty());
        let mut chunk = Chunk::empty();
        let ground = 8 | (1 << 14);
        chunk.set_value(15, 159, 15, ground);
        chunk.set(15, 160, 15, 61);
        chunk.set(15, 8000, 15, 19);
        world.chunks.insert(k, chunk);
        let snow = Samples::from_chunk(&extract(&world, k)().unwrap().unwrap())
            .top(255)
            .unwrap();
        assert_eq!(
            (snow.height, snow.block_value, snow.cover),
            (159, ground, Cover::Snow)
        );
        assert_eq!(snow.top_value(), 61);
        world.chunks.get_mut(&k).unwrap().set(15, 160, 15, 20);
        let bare = Samples::from_chunk(&extract(&world, k)().unwrap().unwrap())
            .top(255)
            .unwrap();
        assert_eq!(
            bare,
            Sample {
                cover: Cover::None,
                ..snow
            }
        );
        assert_eq!(bare.top_value(), ground);
    }

    #[test]
    fn horizon_finish_persists_pending_and_in_flight_resets() {
        let (_dir, mut runtime, _client, _) = local_snapshot_peer();
        let path = runtime.core.storage.save.with_extension("horizon.sqlite");
        let id = runtime.core.world_id;
        let open = || pyramid::Store::server(&path, id, [0; 32]);
        let key = TileKey::at(IVec2::ZERO, 1);
        for scheduled in [false, true] {
            let mut db = open();
            let mut chunk = Chunk::empty();
            chunk.set(0, 70, 0, 3);
            db.process(pyramid::Batch {
                snapshots: HashMap::from([(IVec2::ZERO, (0, chunk))]),
                ..default()
            });
            db.flush();
            let mut before = open();
            before.load(key);
            assert!(before.fetch(key).is_some());
            runtime.horizon.reset_world();
            if scheduled {
                runtime.horizon.schedule(&runtime.core, &HashMap::new());
            }
            runtime.finish().unwrap();
            let mut after = open();
            after.load(key);
            assert!(after.fetch(key).is_none());
        }
    }

    #[test]
    fn horizon_reset_rejects_delayed_snapshot_in_same_namespace() {
        let dir = tempfile::tempdir().unwrap();
        let mut cache = Cache::default();
        let store = cache.store.clone();
        let generation = store.generation.load(Ordering::Acquire);
        let path = dir.path().join("horizon.sqlite");
        let key = TileKey::at(IVec2::ZERO, 1);
        let open = || pyramid::Store::server(&path, [7; 16], [3; 32]);
        let write = |height| {
            let mut state = store.lock(generation)?;
            let db = state.get_or_insert_with(open);
            let mut chunk = Chunk::empty();
            chunk.set(0, height, 0, 3);
            db.process(pyramid::Batch {
                snapshots: HashMap::from([(IVec2::ZERO, (0, chunk))]),
                ..default()
            });
            db.flush();
            Some(())
        };
        assert!(write(70).is_some());
        let mut before = open();
        before.load(key);
        assert!(before.fetch(key).is_some());
        std::thread::scope(|scope| {
            let (resume, wait) = std::sync::mpsc::channel();
            let delayed = scope.spawn(move || {
                wait.recv().unwrap();
                write(80)
            });
            cache.reset_world();
            let mut state = cache.store.lock(generation + 1).unwrap();
            state.as_mut().unwrap().reset();
            resume.send(()).unwrap();
            drop(state);
            assert!(delayed.join().unwrap().is_none());
        });
        let mut db = open();
        db.load(key);
        assert!(db.fetch(key).is_none());
    }

    #[test]
    fn shared_job_serves_data_and_revision_only_then_releases() {
        let (_dir, mut runtime, mut first, _) = local_snapshot_peer();
        let mut second = runtime.attach_local();
        let center = IVec2::ZERO;
        let key = TileKey::at(center, 1);
        runtime.core.simulation.terrain_mut().ensure(center);
        let samples = Samples::from_chunk(&runtime.core.simulation.terrain().chunks[&center]);
        let rev = samples.content_revision().unwrap();
        assert!(samples.encode_if_changed(rev).unwrap().1.is_empty());
        let cache = &mut runtime.horizon;
        for (i, peer) in runtime.peers.iter_mut().enumerate() {
            peer.horizon.request(
                center,
                512,
                vec![(1, key, if i == 0 { 0 } else { rev })],
                vec![],
                Instant::now(),
            );
        }
        let keys = HashMap::from([(key, 0)]);
        cache.schedule(&runtime.core, &keys);
        cache.schedule(&runtime.core, &keys);
        assert_eq!(cache.jobs.len(), 1);
        let until = Instant::now() + Duration::from_secs(5);
        while matches!(cache.jobs[&key], Job::Reading(_)) {
            assert!(Instant::now() < until);
            cache.poll();
            std::thread::yield_now();
        }
        for peer in &mut runtime.peers {
            cache.send_one(peer, &mut runtime.egress).unwrap();
        }
        assert!(matches!(
            first.receive().unwrap().as_slice(),
            [ServerMessage::Horizon(1, Reply::Part {revision, ..})] if *revision == rev
        ));
        assert!(matches!(
            second.receive().unwrap().as_slice(),
            [ServerMessage::Horizon(1, Reply::Unchanged)]
        ));
        cache.schedule(&runtime.core, &HashMap::new());
        assert!(cache.jobs.is_empty());
    }

    #[test]
    fn fragment_debits_both_budgets_only_on_enqueue() {
        let (io, _client) = transport_tests::tcp_pair().unwrap();
        let mut peer = Peer::new(io);
        peer.io.compress_output();
        let mut budget = EgressBudget::new(64. * 1024.);
        let mut cache = Cache::default();
        let center = IVec2::ZERO;
        let key = TileKey::at(center, 4);
        peer.horizon
            .request(center, 512, vec![(1, key, 0)], vec![], Instant::now());
        cache.jobs.insert(
            key,
            Job::Ready(Some(Payload {
                revision: 1,
                data: vec![0; 5000],
            })),
        );
        let total = budget.tokens;
        assert!(!cache.send_one(&mut peer, &mut budget).unwrap());
        assert_eq!(total, budget.tokens);
        peer.sync.bulk.refill(1. / HZ);
        let credit = peer.sync.bulk.credit;
        assert!(cache.send_one(&mut peer, &mut budget).unwrap());
        assert_eq!(peer.horizon.pending[0].offset, FRAGMENT);
        let bytes = (FRAGMENT + 26) as f64;
        assert_eq!(total - budget.tokens, bytes);
        assert_eq!(credit - peer.sync.bulk.credit, bytes);
    }

    #[test]
    fn admission_bounds_rate_and_cancellation() {
        let mut v = View::default();
        let now = Instant::now();
        let center = IVec2::ZERO;
        let k = TileKey::at(center, 1);
        v.request(center, 0, vec![(1, k, 0)], vec![], now);
        v.request(
            center,
            512,
            vec![(2, TileKey::at(IVec2::splat(512), 1), 0)],
            vec![],
            now,
        );
        assert!(v.pending.is_empty());
        for n in 1..=65 {
            v.request(center, 512, vec![(n, k, 0)], vec![n - 1], now);
            assert_eq!(v.pending[0].busy, n == 65);
        }
        v.request(center, 512, vec![], vec![65], now);
        assert!(v.pending.is_empty());
        v.request(center, 512, vec![(1, k, 0); 17], vec![], now);
        assert!(v.pending.is_empty());
    }
}
