use super::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, TaskPoolBuilder, futures::check_ready};
use sc_world::{
    horizon::{LiveSettings as Settings, Samples, Tile, TileKey},
    regions::SourceWorld,
    terrain::Terrain,
};

const SEND_TIME: Duration = Duration::from_millis(3);
const TILES_PER_TICK: usize = 64;
const MAX_TILES: usize = 16_384;
const MAX_JOBS: usize = 32;
const INTERVAL: Duration = Duration::from_millis(500);

// Only persisted edits justify reconstructing an unloaded procedural chunk.
fn extract(world: &Terrain, k: IVec2) -> impl FnOnce() -> Result<Samples, String> + Send + 'static {
    let resident = world.chunks.get(&k).cloned();
    let store = world
        .storage()
        .snapshot(std::iter::once(k).filter(|_| resident.is_none()));
    let source = world.source.as_ref().map(|s| s.path.clone());
    let (seed, flat, continent) = (world.seed, world.flat, world.continent());
    move || {
        if let Some(chunk) = resident {
            return Ok(Samples::from_chunk(&chunk));
        }
        let mut chunk = match source {
            Some(path) => SourceWorld::read_chunk(&path, k).map_err(|e| e.to_string())?,
            None => None,
        };
        store.visit_edits(k, |x, y, z, v| {
            chunk
                .get_or_insert_with(|| {
                    let geo = sc_core::noise::Geography::new(seed, continent);
                    if flat {
                        sc_world::generation::flat(&geo, k)
                    } else {
                        sc_world::generation::continent(&geo, seed, k)
                    }
                })
                .set_value(x, y, z, v);
        })?;
        Ok(chunk.as_ref().map(Samples::from_chunk).unwrap_or_default())
    }
}

#[derive(Default)]
pub(super) struct View {
    center: IVec2,
    wanted: Vec<(TileKey, u64)>,
    scan: (usize, i32),
}

impl View {
    fn next_chunk(&mut self) -> Option<IVec2> {
        let (tile, offset) = &mut self.scan;
        let key = self.wanted.get(*tile)?.0;
        let side = i32::from(key.step);
        let k = key.tile_xz * side + IVec2::new(*offset % side, *offset / side);
        *offset += 1;
        if *offset == side * side {
            *offset = 0;
            *tile += 1;
        }
        Some(k)
    }

    // Keep the inputs and ancestors intersecting the subscribed window.
    fn covers(&self, key: TileKey, settings: Settings, pressure: bool) -> bool {
        let window = if pressure {
            self.wanted.first()
        } else {
            self.wanted.last()
        };
        window.is_some_and(|(outer, _)| {
            let side = i32::from(key.step);
            let lo = key.tile_xz * side;
            let nearest = self.center.clamp(lo, lo + IVec2::splat(side - 1));
            settings.contains(self.center, TileKey::at(nearest * 16, outer.step))
        })
    }

    pub(super) fn update(&mut self, center: IVec2, settings: Settings) {
        let Some(last) = settings.steps().last() else {
            self.wanted.clear();
            self.scan = (0, 0);
            return;
        };
        if center == self.center
            && let Some((key, _)) = self.wanted.last()
        {
            // tiles() groups complete windows by increasing step.
            if key.step < last {
                let skip = self.wanted.len();
                self.wanted
                    .extend(settings.tiles(center).skip(skip).map(|k| (k, 0)));
            } else if key.step > last {
                self.scan = (0, 0);
                self.wanted
                    .truncate(self.wanted.partition_point(|(k, _)| k.step <= last));
            }
            return;
        }
        self.scan = (0, 0);
        self.center = center;
        let sent: HashMap<_, _> = self.wanted.drain(..).collect();
        self.wanted.extend(
            settings
                .tiles(center)
                .map(|k| (k, sent.get(&k).copied().unwrap_or(0))),
        );
    }
}

struct Dirty {
    deadline: Instant,
    next: Instant,
}

impl Dirty {
    fn new(now: Instant) -> Self {
        Self {
            deadline: now + Duration::from_secs(2),
            next: now + INTERVAL,
        }
    }
}

#[derive(Default)]
pub(super) struct Cache {
    pub(super) settings: Settings,
    tiles: HashMap<TileKey, Arc<Tile>>,
    jobs: HashMap<TileKey, Task<Result<Samples, String>>>,
    dirty: HashMap<TileKey, Dirty>,
    revision: u64,
}

impl Cache {
    fn mark(&mut self, chunk: IVec2, now: Instant) {
        let key = TileKey::at(chunk * 16, 1);
        if self.jobs.contains_key(&key)
            || self.tiles.contains_key(&key)
            || self
                .settings
                .steps()
                .any(|step| self.tiles.contains_key(&TileKey::at(chunk * 16, step)))
        {
            let dirty = self.dirty.entry(key).or_insert_with(|| Dirty::new(now));
            dirty.next = dirty.deadline.min(now + INTERVAL);
        }
    }

    fn start(&mut self, world: &Terrain, key: TileKey) {
        let build = extract(world, key.tile_xz);
        let pool =
            AsyncComputeTaskPool::get_or_init(|| TaskPoolBuilder::new().num_threads(1).build());
        self.jobs.insert(key, pool.spawn(async move { build() }));
        self.dirty.remove(&key);
    }

    fn finish(&mut self, key: TileKey, samples: Samples) {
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

    fn propagate(&mut self, mut changed: Vec<TileKey>) {
        let Some(last) = self.settings.steps().last() else {
            return;
        };
        if changed.is_empty() {
            return;
        }
        let empty = Samples::default();
        while !changed.is_empty() && changed[0].step < last {
            let mut groups = HashMap::<TileKey, Vec<TileKey>>::new();
            for key in changed.drain(..) {
                groups.entry(key.parent()).or_default().push(key);
            }
            for (parent, children) in groups {
                let previous = self.tiles.get(&parent).map_or(&empty, |t| &t.samples);
                let inputs = children.iter().map(|k| self.tiles[k].as_ref());
                if let Some(samples) = previous.updated(parent, inputs) {
                    self.finish(parent, samples);
                    changed.push(parent);
                }
            }
        }
    }

    fn refresh(&mut self, world: &Terrain, now: Instant) {
        let mut complete = Vec::new();
        self.jobs.retain(|&key, task| {
            let Some(result) = check_ready(task) else {
                return true;
            };
            complete.push((key, result));
            false
        });
        let mut changed = Vec::new();
        for (key, result) in complete {
            match result {
                Ok(samples) => {
                    if samples.complete()
                        && self.tiles.get(&key).is_none_or(|t| t.samples != samples)
                    {
                        self.finish(key, samples);
                        changed.push(key);
                    }
                }
                Err(e) => {
                    warn!("Failed to sample terrain {key:?}: {e}");
                    self.dirty.insert(key, Dirty::new(now));
                }
            }
        }
        self.propagate(changed);
        while self.jobs.len() < MAX_JOBS {
            let Some((&key, _)) = self
                .dirty
                .iter()
                .filter(|(k, d)| d.next <= now && !self.jobs.contains_key(k))
                .min_by_key(|(_, d)| d.deadline)
            else {
                break;
            };
            self.start(world, key);
        }
    }

    fn available(&self) -> bool {
        self.jobs.len() < MAX_JOBS && self.tiles.len() + self.jobs.len() < MAX_TILES
    }

    fn missing(&self, key: TileKey) -> bool {
        !self.tiles.contains_key(&key)
            && !self.jobs.contains_key(&key)
            && !self.dirty.contains_key(&key)
    }

    fn prefetch(&mut self, world: &Terrain, view: &mut View) {
        // Resident leaves take priority over background reads from saved regions.
        for &k in world.chunks.keys() {
            if !self.available() {
                return;
            }
            let key = TileKey::at(k * 16, 1);
            if self.missing(key) && view.covers(key, self.settings, false) {
                self.start(world, key);
            }
        }
        // Only probe persisted regions, with bounded work even for the coarsest window.
        let store = world.storage();
        if world.source.is_none() && store.pending.is_empty() && store.index.is_empty() {
            return;
        }
        let mut pending = Vec::new();
        for _ in 0..256 {
            if self.jobs.len() + pending.len() >= MAX_JOBS {
                break;
            }
            let Some(k) = view.next_chunk() else { break };
            let key = TileKey::at(k * 16, 1);
            if self.missing(key)
                && (world.source.is_some()
                    || store.pending.contains_key(&k)
                    || store
                        .index
                        .location(&sc_world::region_store::region_name(k >> 4))
                        .is_some())
            {
                pending.push(key);
            }
        }
        drop(store);
        for key in pending {
            if self.available() && self.missing(key) {
                self.start(world, key);
            }
        }
    }

    fn send(
        &self,
        peers: &mut [Peer],
        mut turns: Vec<(usize, usize)>,
        egress: &mut EgressBudget,
        dead: &mut Vec<usize>,
        deadline: Instant,
    ) {
        // Each turn visits at most one unsent tile. The cache is fixed for the tick.
        for _ in 0..TILES_PER_TICK {
            if turns.is_empty() || Instant::now() >= deadline {
                break;
            }
            turns.retain_mut(|(i, cursor)| {
                let peer = &mut peers[*i];
                if Instant::now() >= deadline || peer.io.terrain_backlogged() {
                    return false;
                }
                let tcp = matches!(peer.io, ServerIo::Tcp(_));
                let view = &mut peer.sync.horizon;
                while let Some((key, sent)) = view.wanted.get_mut(*cursor) {
                    *cursor += 1;
                    let Some(tile) = self.tiles.get(key) else {
                        continue;
                    };
                    if *sent == tile.revision || !tile.samples.complete() {
                        continue;
                    }
                    if tcp && !peer.sync.bulk.admit(egress) {
                        return false;
                    }
                    let frame = ServerMessage::HorizonTile(tile.clone());
                    match peer.io.send_replaceable_counted(&frame) {
                        Ok(Some(bytes)) => {
                            *sent = tile.revision;
                            if tcp {
                                peer.sync.bulk.charge(egress, bytes);
                            }
                            return true;
                        }
                        Ok(None) => return false,
                        Err(e) => {
                            warn!("Terrain send failed: {e}");
                            dead.push(*i);
                            return false;
                        }
                    }
                }
                false
            });
        }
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
    pub(super) fn configure_horizon(&mut self, settings: Settings) {
        if self.horizon.settings != settings {
            self.horizon = Cache {
                settings,
                revision: self.horizon.revision,
                ..Default::default()
            };
            for peer in &mut self.peers {
                peer.sync.horizon = View::default();
                peer.force_state_sync = true;
            }
        }
    }

    pub(super) fn stream_horizon(
        &mut self,
        ready: &mut [(usize, PlayerId, IVec2)],
        dead: &mut Vec<usize>,
    ) {
        let cache = &mut self.horizon;
        let now = self.egress.last;
        for chunk in self.core.simulation.drain_surface_changes() {
            cache.mark(chunk, now);
        }
        if !cache.settings.enabled || ready.is_empty() || self.core.simulation_error.is_some() {
            return;
        }
        let tick = self.core.tick() as usize;
        ready.rotate_left(tick % ready.len());
        if tick.is_multiple_of(HZ as usize) {
            // Under pressure keep the finest subscribed windows and their ancestors,
            // so background reads cannot permanently lock out new resident chunks.
            let pressure = cache.tiles.len() + cache.jobs.len() >= MAX_TILES;
            let keep = |k: &TileKey| {
                self.peers
                    .iter()
                    .any(|p| p.sync.horizon.covers(*k, cache.settings, pressure))
            };
            cache.tiles.retain(|k, _| keep(k));
            cache.dirty.retain(|k, _| keep(k));
            cache.jobs.retain(|k, _| keep(k));
        }
        let world = self.core.simulation.terrain();
        cache.refresh(world, now);
        let mut turns = Vec::new();
        for &(i, _, center) in ready.iter() {
            let peer = &mut self.peers[i];
            if !peer.sync.horizon.wanted.is_empty()
                && !dead.contains(&i)
                && peer.horizon_ready(center)
            {
                cache.prefetch(world, &mut peer.sync.horizon);
                turns.push((i, 0));
            }
        }
        cache.send(
            &mut self.peers,
            turns,
            &mut self.egress,
            dead,
            Instant::now() + SEND_TIME,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_world::{
        horizon::{Cover, HorizonQuality, LiveDistance, Sample},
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
        let samples = extract(&world, IVec2::ZERO)().unwrap();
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
    fn horizon_unloaded_saved_pending_and_resident() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("world.json");
        std::fs::create_dir(region_store::directory(&path)).unwrap();
        let mut world = Terrain::new(42, true);
        *world.storage_mut() = Store::open(&path, Default::default()).unwrap();
        let p = IVec3::new(-1, 150, -1);
        let k = key(p);
        let height = |w: &Terrain| extract(w, k)().unwrap().top(255).unwrap().height;
        assert!(!extract(&world, k)().unwrap().known(255));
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
        let snow = extract(&world, k)().unwrap().top(255).unwrap();
        assert_eq!(
            (snow.height, snow.block_value, snow.cover),
            (159, ground, Cover::Snow)
        );
        assert_eq!(snow.top_value(), 61);
        world.chunks.get_mut(&k).unwrap().set(15, 160, 15, 20);
        let bare = extract(&world, k)().unwrap().top(255).unwrap();
        assert_eq!(
            bare,
            Sample {
                cover: Cover::None,
                ..snow
            }
        );
        assert_eq!(bare.top_value(), ground);
    }

    fn drain_jobs(cache: &mut Cache, world: &Terrain, now: Instant) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !cache.jobs.is_empty() {
            assert!(Instant::now() < deadline);
            cache.refresh(world, now);
            thread::yield_now();
        }
    }

    #[test]
    fn horizon_resize_only_forgets_tiles_evicted_since_the_last_snapshot() {
        let (_dir, mut runtime, mut client, id) = local_snapshot_peer();
        let peer = &mut runtime.peers[0];
        peer.id = Some(id);
        let (_, center, _) = peer
            .send_snapshot(&runtime.core.snapshot(id))
            .unwrap()
            .unwrap();
        let world = runtime.horizon.settings;
        let request = |live_m| ClientMessage::ViewRadius {
            chunks: VIEW_RADIUS,
            live_m,
        };
        for (requests, retained) in [
            (&[4096][..], 0),
            (&[512, 4096], 512),
            (&[4096], 4096),
            (&[0, 4096], 0),
            (&[0], 0),
        ] {
            for &m in requests {
                client.send(&request(m)).unwrap();
            }
            runtime.poll_io();
            let peer = &mut runtime.peers[0];
            assert_eq!(peer.live_m, *requests.last().unwrap());
            let wanted = &mut peer.sync.horizon.wanted;
            assert!(
                wanted
                    .iter()
                    .map(|v| v.0)
                    .eq(world.limited_to(peer.live_m).tiles(center))
            );
            for (key, revision) in wanted {
                assert_eq!(
                    *revision,
                    u64::from(world.limited_to(retained).contains(center, *key))
                );
                *revision = 1;
            }
        }
    }

    #[test]
    fn horizon_priority_and_shared_delivery() {
        let (io, mut receiver) = local_pair();
        let mut peer = Peer::new(io);
        let center = IVec2::ZERO;
        let mut budget = EgressBudget::new(64. * 1024.);
        assert!(!peer.horizon_ready(center));
        peer.known.extend(peer.view_offsets.iter().map(|&k| (k, 1)));
        peer.sync.streaming = true;
        assert!(!peer.horizon_ready(center));
        peer.sync.streaming = false;
        peer.sync.lag.pressure = 1;
        assert!(!peer.horizon_ready(center));
        peer.sync.lag.pressure = 0;
        assert!(peer.horizon_ready(center));

        let settings = Settings {
            enabled: true,
            quality: HorizonQuality::Low,
            distance: LiveDistance::M4096,
        };
        assert_eq!(
            settings.steps().collect::<Vec<_>>(),
            [8, 16, 32, 64, 128, 256, 512]
        );
        let mut cache = Cache {
            settings,
            ..default()
        };
        peer.sync.horizon.update(center, settings);
        assert!(settings.tiles(center).all(|k| settings.contains(center, k)));
        let mut world = Terrain::new(42, true);
        for z in 0..8 {
            for x in 0..8 {
                world.chunks.insert(IVec2::new(x, z), Chunk::empty());
            }
        }
        for _ in 0..2 {
            cache.prefetch(&world, &mut peer.sync.horizon);
            assert_eq!(cache.jobs.len(), MAX_JOBS);
            drain_jobs(&mut cache, &world, Instant::now());
        }
        cache.send(
            std::slice::from_mut(&mut peer),
            vec![(0, 0)],
            &mut budget,
            &mut vec![],
            Instant::now() + Duration::from_secs(1),
        );
        let messages = receiver.receive().unwrap();
        assert_eq!(messages.len(), 1);
        let ServerMessage::HorizonTile(tile) = &messages[0] else {
            panic!()
        };
        assert!(Arc::ptr_eq(tile, &cache.tiles[&tile.key]));
        assert!(tile.samples.complete());
        assert_eq!(tile.key.step, 8);
    }

    #[test]
    fn horizon_tcp_charges_only_compressed_frame() {
        let (io, _client) = transport_tests::tcp_pair().unwrap();
        let mut peer = Peer::new(io);
        peer.io.compress_output();
        let center = IVec2::ZERO;
        peer.known.extend(peer.view_offsets.iter().map(|&k| (k, 1)));
        let mut budget = EgressBudget::new(64. * 1024.);
        let mut cache = Cache::default();
        let key = TileKey::at(center, 4);
        peer.sync.horizon.wanted.push((key, 0));
        peer.sync.streaming = true;
        let total = budget.tokens;
        cache.finish(key, Samples::from_chunk(&Chunk::empty()));
        let send = |peer: &mut Peer, budget: &mut EgressBudget| {
            cache.send(
                std::slice::from_mut(peer),
                vec![(0, 0)],
                budget,
                &mut vec![],
                Instant::now() + Duration::from_secs(1),
            );
        };
        send(&mut peer, &mut budget);
        assert_eq!(budget.tokens, total);
        assert!(peer.sync.bulk.limited);
        peer.sync.bulk.refill(1. / HZ);
        let credit = peer.sync.bulk.credit;
        send(&mut peer, &mut budget);
        let bytes = total - budget.tokens;
        assert!(bytes > 0. && bytes < (Tile::SINGLE_BYTES + 4) as f64);
        assert_eq!(credit - bytes, peer.sync.bulk.credit);
        assert_eq!(budget.terrain_cursor, 0);
        assert!(budget.streamed);
    }

    #[test]
    fn horizon_turns_share_tokens_and_stop_at_deadline_or_tile_limit() {
        let mut peers = Vec::new();
        let mut clients = Vec::new();
        let mut cache = Cache::default();
        let mut budget = EgressBudget::new(MAX_TCP_EGRESS_BPS);
        for x in 0..TILES_PER_TICK + 2 {
            cache.finish(
                TileKey::at(IVec2::new(x as i32 * 16, 0), 1),
                Samples::from_chunk(&Chunk::empty()),
            );
        }
        for _ in 0..2 {
            let (io, client) = transport_tests::tcp_pair().unwrap();
            clients.push(client);
            let mut peer = Peer::new(io);
            peer.io.compress_output();
            peer.sync.bulk.credit = budget.tokens;
            peer.sync
                .horizon
                .wanted
                .extend(cache.tiles.keys().map(|&k| (k, 0)));
            peers.push(peer);
        }
        let sent = |p: &Peer| {
            p.sync
                .horizon
                .wanted
                .iter()
                .filter(|(_, rev)| *rev != 0)
                .count()
        };
        let mut send = |budget: &mut EgressBudget, time| {
            let mut dead = vec![];
            cache.send(
                &mut peers,
                vec![(0, 0), (1, 0)],
                budget,
                &mut dead,
                Instant::now() + time,
            );
            assert!(dead.is_empty());
            [sent(&peers[0]), sent(&peers[1])]
        };
        let tick = Duration::from_secs(1);
        assert_eq!(send(&mut budget, Duration::ZERO), [0, 0]);
        budget.tokens = 1.;
        assert_eq!(send(&mut budget, tick), [1, 0]);
        assert!(budget.limited && budget.streamed);
        let frame = 1. - budget.tokens;
        budget.tokens = 1.5 * frame;
        assert_eq!(send(&mut budget, tick), [2, 1]);
        budget.tokens = 1024. * 1024.;
        assert_eq!(
            send(&mut budget, tick),
            [TILES_PER_TICK + 2, TILES_PER_TICK + 1]
        );
    }

    #[test]
    fn horizon_prefetch_skips_a_ready_prefix() {
        let mut cache = Cache::default();
        let mut view = View::default();
        view.update(IVec2::ZERO, cache.settings);
        let mut world = Terrain::new(1, true);
        cache.prefetch(&world, &mut view);
        assert!(cache.jobs.is_empty());
        for x in 0..=MAX_JOBS {
            world.chunks.insert(IVec2::new(x as i32, 0), Chunk::empty());
        }
        let ready = TileKey::at(IVec2::ZERO, 1);
        cache.finish(ready, Samples::from_chunk(&Chunk::empty()));
        cache.prefetch(&world, &mut view);
        assert_eq!(cache.jobs.len(), MAX_JOBS);
        assert!(!cache.jobs.contains_key(&ready));
    }

    #[test]
    fn horizon_edits_propagate_off_grid_and_stop_at_unchanged_content() {
        let mut sim = sc_sim::simulation::AuthorityWorld::new().unwrap();
        let mut cache = Cache::default();
        let now = Instant::now();
        let p = IVec3::new(-3, 8001, -5);
        let leaf = TileKey::at(p.xz(), 1);
        let parent = TileKey::at(p.xz(), 4);
        sim.terrain_mut().ensure(key(p));
        cache.start(sim.terrain(), leaf);
        drain_jobs(&mut cache, sim.terrain(), now);
        let before = cache.tiles[&parent].revision;
        assert!(sim.stage_terrain_edit(p, 3));
        let mut fault = None;
        sim.flush_terrain_changes(Default::default(), false, &mut fault);
        assert_eq!(fault, None);
        for chunk in sim.drain_surface_changes() {
            cache.mark(chunk, now);
        }
        let due = now + INTERVAL;
        cache.refresh(sim.terrain(), due);
        drain_jobs(&mut cache, sim.terrain(), due);
        assert!(cache.tiles[&parent].revision > before);
        assert_eq!(
            cache.tiles[&parent]
                .samples
                .top(14 * 16 + 15)
                .unwrap()
                .height,
            8001
        );
        let revision = cache.revision;
        cache.start(sim.terrain(), leaf);
        drain_jobs(&mut cache, sim.terrain(), due);
        assert_eq!(cache.revision, revision);
    }

    #[test]
    fn horizon_coalesces_continuous_edits() {
        let mut cache = Cache::default();
        let mut world = Terrain::new(42, true);
        let now = Instant::now();
        let key = TileKey::at(IVec2::ZERO, 1);
        cache.start(&world, key);
        world.edit(IVec3::new(0, 150, 0), 3);
        for i in 0..5 {
            let t = now + Duration::from_millis(i * 400);
            cache.mark(IVec2::ZERO, t);
            assert!(cache.dirty[&key].next > t);
            assert!(cache.dirty[&key].next <= t + INTERVAL);
        }
        assert_eq!(cache.dirty.len(), 1);
        let due = now + Duration::from_secs(2);
        assert_eq!(cache.dirty[&key].next, due);
        drain_jobs(&mut cache, &world, due);
        assert!(cache.dirty.is_empty());
        assert_eq!(cache.tiles[&key].samples.top(0).unwrap().height, 150);
    }
}
