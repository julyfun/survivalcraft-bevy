use super::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, TaskPoolBuilder, futures::check_ready};
use sc_world::{
    horizon::{HorizonSettings, LiveDistance, Tile, TileKey, sample},
    regions::SourceWorld,
    terrain::{Chunk, Terrain},
};

type Settings = HorizonSettings<LiveDistance>;
type Samples = [[u16; 2]; 256];
pub(super) const FRAME: usize = Tile::BYTES + 4;
const MAX_TILES: usize = 16_384;
const MAX_JOBS: usize = 4;
const INTERVAL: Duration = Duration::from_millis(500);

fn surface(chunk: &Chunk, p: IVec2) -> (f32, [f32; 4]) {
    let [x, z] = (p & IVec2::splat(15)).to_array();
    let Some(y) = chunk.top_y(x, z) else {
        return (0., [0.; 4]);
    };
    let id = chunk.id(x, y, z);
    let color =
        if let Some((_, paint)) = sc_world::block_properties::terrain_paint(chunk.value(x, y, z)) {
            paint
        } else {
            match id {
                7 => [0.57, 0.45, 0.26, 1.],
                92 => [0.8, 0.16, 0.02, 1.],
                61 | 62 => [0.72, 0.79, 0.84, 1.],
                _ => match chunk.tint(x, y, z, id, true) {
                    [1., 1., 1., 1.] => [0.32, 0.30, 0.27, 1.],
                    tint => tint,
                },
            }
        };
    (y as f32, color)
}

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
        let mut samples = [[0; 2]; 256];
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
                    let (height, [r, g, b, _]) = match &chunk {
                        Some(c) => surface(c, p),
                        None => sample(&geo, flat, p),
                    };
                    let channel = |v: f32, max: f32| (v.clamp(0., 1.) * max).round() as u16;
                    let rgb = channel(r, 31.) << 11 | channel(g, 63.) << 5 | channel(b, 31.);
                    samples[(z * 16 + x) as usize] = [height as u16, rgb];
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
    credit: f64,
}

impl View {
    pub(super) fn refill(&mut self, elapsed: f64) {
        self.credit = (self.credit + elapsed * 24. * 1024.).min(2. * FRAME as f64);
    }

    pub(super) fn update(&mut self, center: IVec2, settings: Settings) {
        if settings.enabled && (center != self.center || self.wanted.is_empty()) {
            self.center = center;
            let sent: HashMap<_, _> = self.wanted.drain(..).collect();
            self.wanted.extend(
                settings
                    .tiles(center)
                    .map(|k| (k, sent.get(&k).copied().unwrap_or(0))),
            );
        }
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
}

impl Peer {
    fn horizon_ready(&self, center: IVec2, egress: &EgressBudget) -> bool {
        (!self.sync.streaming
            || (matches!(self.io, ServerIo::Tcp(_)) && self.sync.terrain_credit >= FRAME as f64))
            && self.sync.lag.pressure == 0
            && !self.io.backlogged()
            && !self.io.terrain_backlogged()
            && (matches!(self.io, ServerIo::Local { .. })
                || (egress.has(FRAME)
                    && egress.horizon_credit >= FRAME as f64
                    && self.sync.horizon.credit >= FRAME as f64))
            && self
                .view_offsets
                .iter()
                .take_while(|&&p| in_entry(p))
                .all(|&p| self.known.contains_key(&(center + p)))
    }

    fn send_horizon(
        &mut self,
        world: &Terrain,
        cache: &mut Cache,
        egress: &mut EgressBudget,
    ) -> Result<(), String> {
        let view = &mut self.sync.horizon;
        for (key, sent) in &mut view.wanted {
            if let Some(tile) = cache.tiles.get(key) {
                if *sent == tile.revision {
                    continue;
                }
                if let Some(bytes) = self
                    .io
                    .send_replaceable_counted(&ServerMessage::HorizonTile(tile.clone()))?
                {
                    *sent = tile.revision;
                    if self.sync.streaming {
                        self.sync.terrain_credit -= bytes as f64;
                    }
                    view.credit -= bytes as f64;
                    egress.horizon_credit -= bytes as f64;
                    egress.charge(bytes);
                }
                break;
            }
            if cache.jobs.len() < MAX_JOBS
                && cache.tiles.len() + cache.jobs.len() + cache.dirty.len() < MAX_TILES
                && !cache.jobs.contains_key(key)
                && !cache.dirty.contains_key(key)
            {
                cache.start(world, *key);
            }
        }
        Ok(())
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
        for &(i, _, center) in ready.iter() {
            let peer = &mut self.peers[i];
            if !dead.contains(&i)
                && peer.horizon_ready(center, &self.egress)
                && let Err(e) = peer.send_horizon(world, cache, &mut self.egress)
            {
                warn!("Terrain send failed: {e}");
                dead.push(i);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_world::{
        horizon::VertexQuality,
        region_store::{self, Store},
    };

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
        let height = |w: &Terrain| extract(w, tile)().unwrap()[255][0];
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
        world
            .chunks
            .entry(k)
            .or_insert_with(Chunk::empty)
            .set(15, 160, 15, 3);
        assert_eq!(height(&world), 160);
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
    fn horizon_priority_and_shared_delivery() {
        let (io, mut receiver) = local_pair();
        let mut peer = Peer::new(io);
        let center = IVec2::ZERO;
        let mut budget = EgressBudget::new(64. * 1024.);
        assert!(!peer.horizon_ready(center, &budget));
        peer.known.extend(peer.view_offsets.iter().map(|&k| (k, 1)));
        peer.sync.streaming = true;
        assert!(!peer.horizon_ready(center, &budget));
        peer.sync.streaming = false;
        peer.sync.lag.pressure = 1;
        assert!(!peer.horizon_ready(center, &budget));
        peer.sync.lag.pressure = 0;
        assert!(peer.horizon_ready(center, &budget));

        let settings = Settings {
            enabled: true,
            quality: VertexQuality::Low,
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
        peer.send_horizon(&world, &mut cache, &mut budget).unwrap();
        assert_eq!(cache.jobs.len(), MAX_JOBS);
        drain_jobs(&mut cache, &world, Instant::now());
        assert_eq!(cache.tiles.len(), MAX_JOBS);
        peer.send_horizon(&world, &mut cache, &mut budget).unwrap();
        let messages = receiver.receive().unwrap();
        let [ServerMessage::HorizonTile(tile)] = messages.as_slice() else {
            panic!()
        };
        assert!(Arc::ptr_eq(tile, &cache.tiles[&tile.key]));
        cache.finish(tile.key, tile.samples);
        assert!(Arc::ptr_eq(tile, &cache.tiles[&tile.key]));
        cache.finish(tile.key, [[1; 2]; 256]);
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
        let now = budget.last;
        let dt = budget.refill(now + Duration::from_millis(50));
        peer.sync.horizon.refill(dt);
        assert_eq!(peer.sync.horizon.credit, 0.05 * 24. * 1024.);
        assert!(!peer.horizon_ready(center, &budget));
        budget.refill(now + Duration::from_millis(110));
        assert_eq!(budget.horizon_credit, 0.11 * 64. * 1024. * 0.15);
        assert!(peer.horizon_ready(center, &budget));
        peer.sync.streaming = true;
        peer.sync.terrain_credit = (FRAME - 1) as f64;
        assert!(!peer.horizon_ready(center, &budget));
        peer.sync.terrain_credit = FRAME as f64;
        assert!(peer.horizon_ready(center, &budget));
        let world = Terrain::new(1, true);
        let mut cache = Cache::default();
        let key = TileKey::at(center, 4);
        peer.sync.horizon.wanted.push((key, 0));
        let (global, player, total) = (
            budget.horizon_credit,
            peer.sync.horizon.credit,
            budget.tokens,
        );
        peer.send_horizon(&world, &mut cache, &mut budget).unwrap();
        assert!(cache.jobs.contains_key(&key));
        assert_eq!(budget.tokens, total);
        assert_eq!(peer.sync.terrain_credit, FRAME as f64);
        drain_jobs(&mut cache, &world, budget.last);
        peer.send_horizon(&world, &mut cache, &mut budget).unwrap();
        let bytes = total - budget.tokens;
        assert!(bytes > 0. && bytes < FRAME as f64);
        assert_eq!(FRAME as f64 - bytes, peer.sync.terrain_credit);
        assert_eq!(budget.terrain_cursor, 0);
        assert!(!budget.streamed);
        assert_eq!(global - bytes, budget.horizon_credit);
        assert_eq!(player - bytes, peer.sync.horizon.credit);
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
        assert_eq!(cache.tiles[&key].samples[0][0], 150);
    }
}
