use super::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, TaskPoolBuilder, futures::check_ready};
use sc_world::{
    horizon::{LiveSettings as Settings, Samples, Tile, TileKey, sample},
    regions::SourceWorld,
    terrain::Terrain,
};

const SEND_TIME: Duration = Duration::from_millis(3);
const TILES_PER_TICK: usize = 64;
const MAX_TILES: usize = 16_384;
const MAX_JOBS: usize = 32;
const INTERVAL: Duration = Duration::from_millis(500);

// Group samples by chunk so only one reconstructed chunk lives at a time.
fn extract(
    world: &Terrain,
    key: TileKey,
) -> impl FnOnce() -> Result<Samples, String> + Send + 'static {
    let step = i32::from(key.step);
    let span = (16 / step).max(1);
    let groups = (0..16 / span).flat_map(move |z| {
        (0..16 / span).map(move |x| {
            let first = IVec2::new(x, z) * span;
            (first, (key.origin() + first * step) >> 4)
        })
    });
    let mut resident = HashMap::new();
    let store = world
        .storage()
        .snapshot(groups.clone().filter_map(|(_, k)| {
            if let Some(chunk) = world.chunks.get(&k) {
                resident.insert(k, chunk.clone());
                None
            } else {
                Some(k)
            }
        }));
    let source = world.source.as_ref().map(|s| s.path.clone());
    let (seed, flat, continent) = (world.seed, world.flat, world.continent());
    move || {
        let geo = sc_core::noise::Geography::new(seed, continent);
        let mut samples = Samples::default();
        for (first, k) in groups {
            let mut chunk = resident.remove(&k);
            if chunk.is_none() {
                if let Some(path) = &source {
                    chunk = SourceWorld::read_chunk(path, k).map_err(|e| e.to_string())?;
                }
                store.visit_edits(k, |x, y, z, v| {
                    chunk
                        .get_or_insert_with(|| {
                            if flat {
                                sc_world::generation::flat(&geo, k)
                            } else {
                                sc_world::generation::continent(&geo, seed, k)
                            }
                        })
                        .set_value(x, y, z, v);
                })?;
            }
            for z in first.y..first.y + span {
                for x in first.x..first.x + span {
                    let p = key.origin() + IVec2::new(x, z) * step;
                    let i = (z * 16 + x) as usize;
                    if let Some(c) = &chunk {
                        samples.extract(i, c, p);
                    } else {
                        let s = sample(&geo, flat, p);
                        samples.insert(i, s.climate, &[(0, s)]);
                    }
                }
            }
        }
        Ok(samples)
    }
}

#[derive(Default)]
pub(super) struct View {
    center: IVec2,
    wanted: Vec<(TileKey, u64)>,
}

impl View {
    pub(super) fn update(&mut self, center: IVec2, settings: Settings) {
        let Some(last) = settings.steps().last() else {
            self.wanted.clear();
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
                self.wanted
                    .truncate(self.wanted.partition_point(|(k, _)| k.step <= last));
            }
            return;
        }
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
    fn mark(&mut self, chunk: IVec2, max_level: u32, now: Instant) {
        for step in self.settings.steps().take_while(|s| s.ilog2() <= max_level) {
            let k = TileKey::at(chunk * 16, step);
            if self.tiles.contains_key(&k) || self.jobs.contains_key(&k) {
                let dirty = self.dirty.entry(k).or_insert_with(|| Dirty::new(now));
                dirty.next = dirty.deadline.min(now + INTERVAL);
            }
        }
    }

    fn start(&mut self, world: &Terrain, key: TileKey) {
        let build = extract(world, key);
        let pool =
            AsyncComputeTaskPool::get_or_init(|| TaskPoolBuilder::new().num_threads(1).build());
        self.jobs.insert(key, pool.spawn(async move { build() }));
        self.dirty.remove(&key);
    }

    fn finish(&mut self, key: TileKey, samples: Samples) {
        if self.tiles.get(&key).is_none_or(|t| t.samples != samples) {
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
        for (key, result) in complete {
            match result {
                Ok(samples) => self.finish(key, samples),
                Err(e) => {
                    warn!("Failed to sample terrain {key:?}: {e}");
                    self.dirty.insert(key, Dirty::new(now));
                }
            }
        }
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

    fn prefetch(&mut self, world: &Terrain, view: &View) {
        for &(key, _) in &view.wanted {
            if self.jobs.len() >= MAX_JOBS
                || self.tiles.len() + self.jobs.len() + self.dirty.len() >= MAX_TILES
            {
                break;
            }
            if !self.tiles.contains_key(&key)
                && !self.jobs.contains_key(&key)
                && !self.dirty.contains_key(&key)
            {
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
                    if *sent == tile.revision {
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
        for (chunk, max_level) in self.core.simulation.drain_surface_changes() {
            cache.mark(chunk, max_level, now);
        }
        if !cache.settings.enabled || ready.is_empty() || self.core.simulation_error.is_some() {
            return;
        }
        let tick = self.core.tick() as usize;
        ready.rotate_left(tick % ready.len());
        if tick.is_multiple_of(HZ as usize) {
            let wanted: std::collections::HashSet<_> = self
                .peers
                .iter()
                .flat_map(|peer| peer.sync.horizon.wanted.iter().map(|&(k, _)| k))
                .collect();
            cache.tiles.retain(|k, _| wanted.contains(k));
            cache.dirty.retain(|k, _| wanted.contains(k));
            cache.jobs.retain(|k, _| wanted.contains(k));
        }
        let world = self.core.simulation.terrain();
        cache.refresh(world, now);
        let mut turns = Vec::new();
        for &(i, _, center) in ready.iter() {
            let peer = &self.peers[i];
            if !peer.sync.horizon.wanted.is_empty()
                && !dead.contains(&i)
                && peer.horizon_ready(center)
            {
                cache.prefetch(world, &peer.sync.horizon);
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
        let samples = extract(&world, TileKey::at(IVec2::ZERO, 1))().unwrap();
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
        let tile = TileKey::at(p.xz(), 1);
        let height = |w: &Terrain| extract(w, tile)().unwrap().top(255).unwrap().height;
        assert!(height(&world) < 150);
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
        let snow = extract(&world, tile)().unwrap().top(255).unwrap();
        assert_eq!(
            (snow.height, snow.block_value, snow.cover),
            (159, ground, Cover::Snow)
        );
        assert_eq!(snow.top_value(), 61);
        world.chunks.get_mut(&k).unwrap().set(15, 160, 15, 20);
        let bare = extract(&world, tile)().unwrap().top(255).unwrap();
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
        let mut cache = Cache::default();
        peer.sync.horizon.update(center, settings);
        assert!(settings.tiles(center).all(|k| settings.contains(center, k)));
        let world = Terrain::new(42, true);
        cache.prefetch(&world, &peer.sync.horizon);
        let expected = settings.tiles(center).count().min(MAX_JOBS);
        assert_eq!(cache.jobs.len(), expected);
        drain_jobs(&mut cache, &world, Instant::now());
        assert_eq!(cache.tiles.len(), expected);
        cache.send(
            std::slice::from_mut(&mut peer),
            vec![(0, 0)],
            &mut budget,
            &mut vec![],
            Instant::now() + Duration::from_secs(1),
        );
        let messages = receiver.receive().unwrap();
        assert_eq!(messages.len(), expected.min(LOCAL_TERRAIN_INFLIGHT_LIMIT));
        let ServerMessage::HorizonTile(tile) = &messages[0] else {
            panic!()
        };
        assert!(Arc::ptr_eq(tile, &cache.tiles[&tile.key]));
        cache.finish(tile.key, tile.samples.clone());
        assert!(Arc::ptr_eq(tile, &cache.tiles[&tile.key]));
        cache.finish(tile.key, Samples::default());
        assert!(cache.tiles[&tile.key].revision > tile.revision);
    }

    #[test]
    fn horizon_tcp_charges_only_compressed_frame() {
        let (io, _client) = transport_tests::tcp_pair().unwrap();
        let mut peer = Peer::new(io);
        peer.io.compress_output();
        let center = IVec2::ZERO;
        peer.known.extend(peer.view_offsets.iter().map(|&k| (k, 1)));
        let mut budget = EgressBudget::new(64. * 1024.);
        let world = Terrain::new(1, true);
        let mut cache = Cache::default();
        let key = TileKey::at(center, 4);
        peer.sync.horizon.wanted.push((key, 0));
        peer.sync.streaming = true;
        let total = budget.tokens;
        cache.prefetch(&world, &peer.sync.horizon);
        assert!(cache.jobs.contains_key(&key));
        drain_jobs(&mut cache, &world, budget.last);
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
                Samples::default(),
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
        view.update(
            IVec2::ZERO,
            Settings {
                enabled: true,
                quality: HorizonQuality::Ultra,
                ..default()
            },
        );
        cache.finish(view.wanted[0].0, Samples::default());
        cache.prefetch(&Terrain::new(1, true), &view);
        assert_eq!(cache.jobs.len(), MAX_JOBS);
        assert!(cache.jobs.contains_key(&view.wanted[MAX_JOBS].0));
    }

    #[test]
    fn horizon_dirty_tiles_match_resampling() {
        let mut sim = sc_sim::simulation::AuthorityWorld::new().unwrap();
        let mut cache = Cache::default();
        let cells = [(-24, 8), (-32, 0), (-31, 1), (-16, -8), (1, -16), (0, 0)]
            .map(|(x, z)| IVec3::new(x, 150, z));
        for p in cells {
            sim.terrain_mut().ensure(key(p));
        }
        for &chunk in sim.terrain().chunks.keys() {
            for step in cache.settings.steps() {
                let k = TileKey::at(chunk * 16, step);
                cache.finish(k, extract(sim.terrain(), k)().unwrap());
            }
        }
        for p in cells {
            assert!(sim.stage_terrain_edit(p, 3));
        }
        let mut fault = None;
        sim.flush_terrain_changes(Default::default(), false, &mut fault);
        assert_eq!(fault, None);
        let changes = sim.drain_surface_changes().collect::<Vec<_>>();
        assert_eq!(changes.len(), 4);
        for (chunk, level) in changes {
            cache.mark(chunk, level, Instant::now());
        }
        for (&k, tile) in &cache.tiles {
            let changed = tile.samples != extract(sim.terrain(), k)().unwrap();
            assert_eq!(cache.dirty.contains_key(&k), changed, "{k:?}");
        }
    }

    #[test]
    fn horizon_coalesces_continuous_edits() {
        let mut cache = Cache::default();
        let mut world = Terrain::new(42, true);
        let now = Instant::now();
        let key = TileKey::at(IVec2::ZERO, 8);
        cache.start(&world, key);
        world.edit(IVec3::new(0, 150, 0), 3);
        for i in 0..5 {
            let t = now + Duration::from_millis(i * 400);
            cache.mark(IVec2::ZERO, key.step.ilog2(), t);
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
