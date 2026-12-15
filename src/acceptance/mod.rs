//! Executable headless acceptance. Real TCP sockets and local queues use the production runtime.
#[cfg(test)]
#[path = "animal_eating_acceptance.rs"]
mod animal_eating_scenarios;
#[cfg(test)]
#[path = "bird_acceptance.rs"]
mod bird_scenarios;
#[cfg(test)]
#[path = "death_inventory_acceptance.rs"]
mod death_inventory_scenarios;
#[cfg(test)]
#[path = "eggs_acceptance.rs"]
mod eggs_scenarios;
#[cfg(test)]
#[path = "electric_acceptance.rs"]
mod electric_scenarios;
#[cfg(test)]
#[path = "escape_acceptance.rs"]
mod escape_scenarios;
#[path = "feeding_acceptance.rs"]
mod feeding_scenarios;
#[cfg(test)]
#[path = "fish_acceptance.rs"]
mod fish_scenarios;
#[cfg(test)]
#[path = "herding_acceptance.rs"]
mod herding_scenarios;
#[cfg(test)]
#[path = "item_processing_acceptance.rs"]
mod item_processing_scenarios;
#[cfg(test)]
#[path = "lighting_acceptance.rs"]
mod lighting_scenarios;
#[cfg(test)]
#[path = "milking_acceptance.rs"]
mod milking_scenarios;
#[cfg(test)]
#[path = "natural_acceptance.rs"]
mod natural_scenarios;
#[cfg(test)]
#[path = "pickup_acceptance.rs"]
mod pickup_scenarios;
#[cfg(test)]
#[path = "random_feed_acceptance.rs"]
mod random_feed_scenarios;
#[cfg(test)]
#[path = "ranged_acceptance.rs"]
mod ranged_scenarios;
#[cfg(test)]
#[path = "roaming_acceptance.rs"]
mod roaming_scenarios;
#[cfg(test)]
#[path = "terrain_support_acceptance.rs"]
mod terrain_support_scenarios;
#[cfg(test)]
#[path = "time_controls_acceptance.rs"]
mod time_controls_scenarios;
#[cfg(test)]
#[path = "vital_stats_acceptance.rs"]
mod vital_stats_scenarios;
use sc_sim::authority::{Config, Core};
use sc_world::{
    catalog::{Block, Catalog, Recipe},
    protocol::*,
    terrain::{Terrain, key},
};
use sc_client::client::apply_chunk;
use sc_server::server::{ClientIo, Runtime};
use bevy::math::{IVec2, IVec3, Vec3};
pub use feeding_scenarios::verify as feeding;
use std::{
    collections::HashMap,
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};
fn require(ok: bool, what: &str) -> Result<(), String> {
    if ok { Ok(()) } else { Err(what.into()) }
}
fn catalog() -> Catalog {
    let mut blocks = HashMap::new();
    for id in [0, 1, 2, 3, 4, 8, 9, 21, 23, 27, 29, 45, 49, 52, 73, 131] {
        blocks.insert(
            id,
            Block {
                name: format!("fixture-{id}"),
                drop_id: if id == 8 { 2 } else { id },
                crafting: match id {
                    9 => "wood",
                    21 => "planks",
                    _ => "other",
                }
                .into(),
                tile: 0,
                collidable: id != 0,
                friction: 1.,
                no_smooth_rise: false,
                fluid_blocker: id != 0,
                drop_count: 1.,
                experience_count: 0.,
                required_tool: 0,
                tool_level: 0,
                ray_flags: 3,
                placeable: id != 0,
                dig: 2,
                resilience: DT * 0.5,
                power: [1.; 3],
                in_hand: sc_world::catalog::InHand {
                    scale: 0.3,
                    offset: [0., 0.12, 0.],
                    rotation: [0., 0., 45.],
                },
            },
        );
    }
    let mut bodies = sc_validation::body_parity::reference_profiles().unwrap().clone();
    // This small transport fixture includes the concrete default-skin aliases
    // used by the legacy resident migration. Their inherited Body is unchanged.
    for (base, variant) in [("Cow", "Cow_Brown"), ("Horse", "Horse_Bay")] {
        if let Some(p) = bodies.get(base).copied() {
            bodies.insert(variant.into(), p);
        }
    }
    Catalog {
        blocks,
        bodies,
        database: None,
        recipes: vec![Recipe {
            identity: Some(0),
            pattern: vec![vec!["wood".into()]],
            result: 21,
            count: 4,
            message: None,
            remains: None,
            heat: 0.,
            level: 1.,
        }],
    }
}
fn core(dir: &std::path::Path, survival: bool) -> Result<Core, String> {
    let mut c = Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival,
            save: dir.join("world.server.json"),
            source: None,
        },
        catalog(),
    )?;
    c.simulation
        .set_spawn_point([0.5, 65.0 + sc_world::locomotion::EYE, 0.5]);
    c.simulation.time_mut().weather.enabled = false;
    Ok(c)
}
struct Peer {
    stats: Option<sc_world::vital_stats::View>,
    rules: Option<sc_world::world_rules::Rules>,
    resets: u32,
    game_time: f64,
    lightning: Option<sc_world::lightning::View>,
    strikes: Vec<sc_world::lightning::View>,
    material_sounds: Vec<sc_world::material_audio::Sound>,
    io: ClientIo,
    id: u64,
    token: String,
    seq: u64,
    ready: bool,
    save_after_tick: Option<u64>,
    tick: u64,
    you: Option<PlayerView>,
    environment: Option<sc_world::calendar::View>,
    weather: Option<sc_world::weather::View>,
    others: Vec<RemotePlayerView>,
    creatures: Vec<CreatureView>,
    creature_wire: sc_world::creature_wire::Receiver,
    entity_wire: sc_world::entity_wire::Receiver,
    results: Vec<(u64, bool, String)>,
    chunks: HashMap<IVec2, ChunkData>,
    lights: HashMap<IVec2, sc_world::lighting_wire::Packet>,
    cached_lights: HashMap<IVec2, (u64, String)>,
    saved: bool,
    saved_tick: u64,
    errors: Vec<String>,
    pickables: Vec<sc_world::pickables::Pickable>,
    projectiles: Vec<sc_world::projectiles::Projectile>,
    burning: Vec<sc_world::on_fire::View>,
    thermometers: Vec<sc_core::meters::View>,
    blasts: Vec<sc_world::blast::Effect>,
    workbench: Option<BenchView>,
    furnace: Option<FurnaceView>,
    chest: Option<ChestView>,
    weapon_notices: Vec<sc_world::weapon_aim::Notice>,
    creature_notices: Vec<sc_world::eggs::Notice>,
    vital_notices: Vec<String>,
    physiology_notices: Vec<sc_world::sickness::Notice>,
}
impl Peer {
    fn new(mut io: ClientIo, name: &str, token: Option<String>) -> Result<Self, String> {
        io.send(&ClientMessage::Hello {
            capabilities: sc_world::extensions::capabilities(),
            version: VERSION,
            name: name.into(),
            token,
            update_name: false,
            female: false,
            skin: String::new(),
            join_password: None,
        })?;
        Ok(Self {
            stats: None,
            rules: None,
            resets: 0,
            game_time: 0.,
            lightning: None,
            strikes: Vec::new(),
            material_sounds: Vec::new(),
            io,
            id: 0,
            token: String::new(),
            seq: 0,
            ready: false,
            save_after_tick: None,
            tick: 0,
            you: None,
            environment: None,
            weather: None,
            others: Vec::new(),
            creatures: Vec::new(),
            creature_wire: Default::default(),
            entity_wire: Default::default(),
            results: Vec::new(),
            chunks: HashMap::new(),
            lights: HashMap::new(),
            cached_lights: HashMap::new(),
            saved: false,
            saved_tick: 0,
            errors: Vec::new(),
            pickables: Vec::new(),
            projectiles: Vec::new(),
            burning: Vec::new(),
            thermometers: Vec::new(),
            blasts: Vec::new(),
            workbench: None,
            furnace: None,
            chest: None,
            weapon_notices: Vec::new(),
            creature_notices: Vec::new(),
            vital_notices: Vec::new(),
            physiology_notices: Vec::new(),
        })
    }
    fn receive(&mut self) -> Result<(), String> {
        for m in self.io.receive()? {
            match m {
                ServerMessage::WorldReset { tick } => {
                    self.tick = tick;
                    self.resets += 1;
                    self.chunks.clear();
                    self.lights.clear();
                    self.cached_lights.clear();
                    self.creatures.clear();
                    self.creature_wire = Default::default();
                    self.entity_wire = Default::default();
                    self.burning.clear();
                    self.thermometers.clear();
                    self.pickables.clear();
                    self.projectiles.clear();
                    self.workbench = None;
                    self.furnace = None;
                    self.chest = None;
                }
                ServerMessage::Welcome {
                    stats,
                    rules,
                    lightning,
                    game_time,
                    weather,
                    environment,
                    player,
                    token,
                    tick,
                    you,
                    ..
                } => {
                    self.stats = stats;
                    self.rules = Some(rules);
                    self.id = player;
                    self.game_time = game_time;
                    self.lightning = lightning;
                    self.environment = Some(environment);
                    self.weather = Some(weather);
                    self.token = token;
                    self.seq = you.acknowledged;
                    self.tick = tick;
                    self.you = Some(you);
                }
                ServerMessage::PlayerInventory {
                    inventory,
                    personal_crafting,
                    clothes,
                } => {
                    if let Some(you) = &mut self.you {
                        you.inventory = inventory;
                        you.personal_crafting = personal_crafting;
                        you.clothes = clothes;
                    }
                }
                ServerMessage::PlayerStatus {
                    name,
                    female,
                    skin,
                    level,
                    life,
                    vitals,
                    metabolism,
                    sickness,
                    sleep,
                    stats,
                    lightning_strikes,
                } => {
                    self.stats = stats;
                    if let Some(you) = &mut self.you {
                        you.name = name;
                        you.female = female;
                        you.skin = skin;
                        you.level = level;
                        you.life = life;
                        you.vitals = vitals;
                        you.metabolism = metabolism;
                        you.sickness = sickness;
                        you.sleep = sleep;
                        you.lightning_strikes = lightning_strikes;
                    }
                }
                ServerMessage::WorldState {
                    rules,
                    weather,
                    environment,
                    lightning,
                } => {
                    self.rules = Some(rules);
                    self.lightning = lightning;
                    self.environment = Some(environment);
                    self.weather = Some(weather);
                }
                ServerMessage::ContainerState {
                    workbench,
                    furnace,
                    chest,
                } => {
                    self.workbench = workbench;
                    self.furnace = furnace;
                    self.chest = chest;
                }
                ServerMessage::Creatures(data) => {
                    self.creature_wire.apply(&mut self.creatures, &data)?;
                }
                ServerMessage::LocalCreatures(views) => self.creatures = views,
                ServerMessage::WorldEntities {
                    burning,
                    thermometers,
                    ..
                } => {
                    self.burning = burning;
                    self.thermometers = thermometers;
                }
                ServerMessage::EntityDelta(data) => {
                    self.entity_wire.apply(
                        &mut self.pickables,
                        &mut self.projectiles,
                        &data,
                    )?;
                }
                ServerMessage::LocalEntities {
                    pickables,
                    projectiles,
                } => {
                    self.pickables = pickables;
                    self.projectiles = projectiles;
                }
                ServerMessage::Snapshot {
                    game_time,
                    tick,
                    you,
                    others,
                    ..
                } => {
                    self.tick = tick;
                    self.game_time = game_time;
                    if let Some(current) = &mut self.you {
                        current.id = you.id;
                        current.position = you.position;
                        current.yaw = you.yaw;
                        current.pitch = you.pitch;
                        current.flying = you.flying;
                        current.crouch = you.crouch;
                        current.can_mount = you.can_mount;
                        current.riding = you.riding;
                        current.health = you.health;
                        current.food = you.food;
                        current.air = you.air;
                        current.selected = you.selected;
                        current.mining = you.mining;
                        current.poking = you.poking;
                        current.dig_time = you.dig_time;
                        current.acknowledged = you.acknowledged;
                        current.aim = you.aim;
                        current.ranged = you.ranged;
                    }
                    self.others = others;
                }
                ServerMessage::Result {
                    sequence,
                    accepted,
                    reason,
                } => {
                    self.results.push((sequence, accepted, reason));
                }
                ServerMessage::Chunk(c) => {
                    self.accept_chunk(c);
                }
                ServerMessage::ChunkDelta {
                    key,
                    base_revision,
                    revision,
                    edits,
                } => {
                    let k = IVec2::from_array(key);
                    if let Some(base) = self.chunks.get(&k)
                        && revision > base_revision
                        && base.revision == base_revision
                    {
                        let mut chunk = sc_world::terrain_wire::decode_chunk(&base.data)?;
                        for (idx, value) in edits {
                            let (x, y, z) = sc_world::terrain_wire::cell_coords(idx);
                            chunk.set_value(x, y, z, value);
                        }
                        self.accept_chunk(ChunkData {
                            key,
                            revision,
                            data: sc_world::terrain_wire::encode_chunk(
                                &chunk.network_runs(),
                                &chunk.climate,
                            ),
                        });
                    } else {
                        let _ = self.io.send(&ClientMessage::ResyncChunk { key });
                    }
                }
                ServerMessage::LocalChunk {
                    key,
                    revision,
                    chunk,
                } => {
                    self.accept_chunk(ChunkData {
                        key,
                        revision,
                        data: sc_world::terrain_wire::encode_chunk(
                            &chunk.network_runs(),
                            &chunk.climate,
                        ),
                    });
                }
                ServerMessage::ChunkLight(c) => {
                    self.accept_light(c)?;
                }
                ServerMessage::LightReuse {
                    key,
                    revision,
                    terrain_revision,
                } => {
                    let k = IVec2::from_array(key);
                    if let Some((cached_rev, data)) = self.cached_lights.get(&k).cloned()
                        && cached_rev == revision
                    {
                        self.accept_light(sc_world::lighting_wire::Packet {
                            key,
                            revision,
                            terrain_revision,
                            data,
                        })?;
                    } else {
                        let _ = self.io.send(&ClientMessage::ResyncChunk { key });
                    }
                }
                ServerMessage::LocalLight {
                    key,
                    revision,
                    terrain_revision,
                    light,
                } => {
                    self.accept_light(sc_world::lighting_wire::Packet {
                        key,
                        revision,
                        terrain_revision,
                        data: sc_world::terrain_wire::encode_light(&light.to_runs()),
                    })?;
                }
                ServerMessage::Saved { tick } => {
                    self.saved = self.save_after_tick.is_none_or(|before| tick > before);
                    self.saved_tick = tick;
                }
                ServerMessage::Lightning(view) => self.strikes.push(view),
                ServerMessage::MaterialSound(sound) => self.material_sounds.push(sound),
                ServerMessage::BlastEffect(effect) => self.blasts.push(effect),
                ServerMessage::DebrisBatch(events) => self
                    .blasts
                    .extend(events.into_iter().map(sc_world::blast::Effect::Debris)),
                ServerMessage::Error(e) => self.errors.push(e),
                ServerMessage::WeaponNotice(reason) => self.weapon_notices.push(reason),
                ServerMessage::CreatureNotice(reason) => self.creature_notices.push(reason),
                ServerMessage::VitalNotice { text, .. } => self.vital_notices.push(text),
                ServerMessage::PhysiologyNotice(reason) => self.physiology_notices.push(reason),
                _ => {}
            }
        }
        Ok(())
    }
    fn accept_chunk(&mut self, c: ChunkData) {
        let k = IVec2::from_array(c.key);
        if self.chunks.get(&k).is_some_and(|old| old.revision >= c.revision) {
            return;
        }
        if let Some(prev) = self.lights.remove(&k) {
            self.cached_lights.insert(k, (prev.revision, prev.data));
        }
        self.chunks.insert(k, c);
    }
    fn accept_light(&mut self, c: sc_world::lighting_wire::Packet) -> Result<(), String> {
        c.decode()?;
        let k = IVec2::from_array(c.key);
        if self
            .chunks
            .get(&k)
            .is_some_and(|p| p.revision == c.terrain_revision)
            && self
                .lights
                .get(&k)
                .is_none_or(|old| old.revision < c.revision)
        {
            self.cached_lights.insert(k, (c.revision, c.data.clone()));
            self.lights.insert(k, c);
        }
        Ok(())
    }
    fn send(&mut self, intent: Intent) -> Result<u64, String> {
        self.seq += 1;
        if matches!(intent, Intent::Input(_)) {
            self.ready = true;
        }
        if matches!(intent, Intent::Save) {
            self.saved = false;
            self.save_after_tick = Some(self.tick);
        }
        self.io.send(&ClientMessage::Command {
            sequence: self.seq,
            tick: self.tick,
            intent,
        })?;
        Ok(self.seq)
    }
    #[cfg(test)]
    fn replicated(&self, source: &sc_sim::simulation::residents::ViewRead<'_>) -> bool {
        let Some(actual) = self.creatures.iter().find(|v| v.id == source.id) else {
            return false;
        };
        if matches!(self.io, ClientIo::Local { .. }) {
            return *actual == source.owned();
        }
        // Compare accumulated deltas with a fresh full spawn. Only the anchor differs.
        let mut full = Vec::new();
        sc_world::creature_wire::Sender::default()
            .send(vec![(0., source.owned())], 0, |_, _| true, |data| {
                sc_world::creature_wire::Receiver::default().apply(&mut full, &data)?;
                Ok(0)
            })
            .is_ok_and(|_| {
                let expected = &mut full[0];
                let error = Vec3::from_array(expected.position) - Vec3::from_array(actual.position);
                expected.position = actual.position;
                error.abs().max_element() <= 0.002 && actual == expected
            })
    }

    fn accepted(&self, seq: u64) -> Option<bool> {
        self.results
            .iter()
            .rev()
            .find(|(n, _, _)| *n == seq)
            .map(|(_, ok, _)| *ok)
            // Successful inputs only receive a cumulative snapshot acknowledgement.
            .or_else(|| (self.you.as_ref()?.acknowledged >= seq).then_some(true))
    }
}
struct Harness {
    runtime: Runtime,
    peers: Vec<Peer>,
    _dir: tempfile::TempDir,
}
impl Harness {
    fn new() -> Result<Self, String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let c = core(dir.path(), true)?;
        let runtime = Runtime::new(
            c,
            Some("127.0.0.1:0".parse().unwrap()),
            Arc::new(AtomicBool::new(false)),
            None,
        )?;
        Ok(Self {
            runtime,
            peers: Vec::new(),
            _dir: dir,
        })
    }
    fn pump(&mut self) -> Result<(), String> {
        // An accelerated test tick is not a real network tick. Wait for the
        // actual ordered commands before stepping, then consume that tick's
        // snapshot before testing state. Socket scheduling must not add hidden
        // physics steps or make an operation Result stand in for a Snapshot.
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            self.runtime.poll_io();
            for p in &mut self.peers {
                p.receive()?;
            }
            // A snapshot cannot arrive until cycle(), so check admission here.
            if self.peers.iter().all(|p| {
                p.id != 0 && (p.results.last().is_some_and(|r| r.0 == p.seq)
                    || self.runtime.core.player(p.id).is_some_and(|a| a.view.acknowledged >= p.seq))
            }) {
                break;
            }
            if Instant::now() >= deadline {
                return Err("Timed out receiving test commands before simulation step".into());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        self.runtime.cycle();
        let tick = self.runtime.core.tick();
        if let Some(error) = self.runtime.core.simulation_error.as_ref() {
            return Err(format!("Test simulation failed at tick {tick}: {error}"));
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            for p in &mut self.peers {
                p.receive()?;
            }
            if self.peers.iter().all(|p| !p.ready || p.tick == tick) {
                break;
            }
            if Instant::now() >= deadline {
                return Err("Timed out receiving test simulation snapshot".into());
            }
            // Flush partial writes / replies, without advancing another tick.
            self.runtime.poll_io();
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(())
    }
    fn wait(&mut self, f: impl Fn(&Self) -> bool) -> Result<(), String> {
        for _ in 0..200 {
            self.pump()?;
            if f(self) {
                return Ok(());
            }
        }
        Err("Acceptance timed out".into())
    }
    fn add(&mut self, tcp: bool, resume: Option<String>) -> Result<usize, String> {
        let io = if tcp {
            ClientIo::connect(self.runtime.address().unwrap())?
        } else {
            self.runtime.attach_local()
        };
        let i = self.peers.len();
        self.peers
            .push(Peer::new(io, if tcp { "TCP" } else { "Local" }, resume)?);
        self.wait(|h| h.peers[i].id != 0)?;
        Ok(i)
    }
    fn target(&self, p: IVec3) -> Target {
        Target {
            cell: p.to_array(),
            value: self.runtime.core.simulation.terrain().value(p),
            revision: self
                .runtime
                .core
                .simulation
                .chunk_revisions()
                .get(&key(p))
                .copied()
                .unwrap_or(0),
        }
    }
}
fn container_intent(
    core: &Core,
    id: u64,
    bench: Option<[i32; 3]>,
    from: u8,
    to: u8,
    single: bool,
    split: bool,
) -> Intent {
    let a = &core.player(id).unwrap();
    let table: &dyn sc_world::crafting_table::Container =
        if let Some(c) = bench.and_then(|p| core.simulation.chest(&p)) {
            c
        } else if let Some(f) = bench.and_then(|p| core.simulation.furnace(&p)) {
            f
        } else {
            bench
                .and_then(|p| core.simulation.table(&p))
                .unwrap_or(a.view.personal_crafting)
        };
    let slot = |index: u8| {
        if index < 26 {
            a.view.inventory.slot(index as usize)
        } else {
            table
                .index(index as usize)
                .map_or(Default::default(), |i| table.slot(i))
        }
    };
    Intent::ContainerMove {
        bench: bench.map(|cell| BenchTarget {
            cell,
            identity: core
                .simulation
                .chest(&cell)
                .map(|c| c.identity)
                .unwrap_or_else(|| {
                    core.simulation.furnace(&cell).map_or_else(
                        || core.simulation.table(&cell).map_or(0, |t| t.identity),
                        |f| f.identity,
                    )
                }),
        }),
        from,
        to,
        source: slot(from),
        target: slot(to),
        single,
        split,
    }
}
fn concurrency(tcp_first: bool) -> Result<serde_json::Value, String> {
    let mut h = Harness::new()?;
    h.add(tcp_first, None)?;
    h.add(true, None)?;
    for player_id in h
        .runtime
        .core
        .simulation
        .player_ids()
        .collect::<Vec<_>>()
        .into_iter()
    {
        h.runtime
            .core
            .simulation
            .configure_player(player_id, |actor| {
                actor.view.position = [0.5, 65.0 + sc_world::locomotion::EYE, 0.5];
            })
            .unwrap();
    }
    let target = IVec3::new(0, 66, -3);
    h.runtime.core.edit(target, 9);
    let request = Input {
        active: true,
        yaw: 0.,
        pitch: 0.,
        dig: true,
        target: Some(h.target(target)),
        ..Default::default()
    };
    let a = h.peers[0].send(Intent::Input(request.clone()))?;
    let b = h.peers[1].send(Intent::Input(request))?;
    h.wait(|h| h.peers[0].accepted(a).is_some() && h.peers[1].accepted(b).is_some())?;
    // Even this deliberately soft fixture completes only on a source poke hit.
    h.wait(|h| h.runtime.core.simulation.terrain().get(target) == 0)?;
    // Digging spawns a point-body item. Both peers approach it through normal
    // input while the original half-second collection delay elapses.
    for _ in 0..45 {
        if h.runtime
            .core
            .players()
            .map(|a| a.view.inventory.counts().get(&9).copied().unwrap_or(0))
            .sum::<u32>()
            == 1
        {
            break;
        }
        let mut sent = Vec::new();
        for i in 0..h.peers.len() {
            let seq = h.peers[i].send(Intent::Input(Input {
                active: true,
                axes: [0., 0., -1.],
                yaw: 0.,
                ..Default::default()
            }))?;
            sent.push((i, seq));
        }
        h.wait(|h| {
            sent.iter()
                .all(|(i, seq)| h.peers[*i].accepted(*seq) == Some(true))
        })
        .map_err(|e| {
            format!(
                "Pickup approach {e}: {:?}",
                h.peers.iter().map(|p| p.results.last()).collect::<Vec<_>>()
            )
        })?;
    }
    for p in &mut h.peers {
        p.send(Intent::Input(Input {
            yaw: 0.,
            ..Default::default()
        }))?;
    }
    h.wait(|h| {
        h.runtime
            .core
            .players()
            .map(|a| a.view.inventory.counts().get(&9).copied().unwrap_or(0))
            .sum::<u32>()
            == 1
    })
    .map_err(|e| {
        format!(
            "Pickup {e}: time {}, actors {:?}, items {:?}",
            h.runtime.core.simulation.time().elapsed,
            h.runtime
                .core
                .players()
                .map(|a| a.view.position)
                .collect::<Vec<_>>(),
            h.runtime.core.simulation.pickable_snapshot().items
        )
    })?;
    require(
        h.runtime.core.simulation.terrain().get(target) == 0,
        "Concurrent dig did not remove target",
    )?;
    let total = h
        .runtime
        .core
        .players()
        .map(|a| a.view.inventory.counts().get(&9).copied().unwrap_or(0))
        .sum::<u32>();
    require(total == 1, "Concurrent dig duplicated block drop")?;
    // Reset the independent placement/crafting fixture after the pickup approach.
    for (index, player_id) in h
        .runtime
        .core
        .simulation
        .player_ids()
        .collect::<Vec<_>>()
        .into_iter()
        .enumerate()
    {
        h.runtime
            .core
            .simulation
            .configure_player(player_id, |a| {
                a.view.position = [0.25 + index as f32 * 0.5, 65. + sc_world::locomotion::EYE, 0.5];
                a.body = None;
            })
            .unwrap();
    }
    let winner = h
        .peers
        .iter()
        .position(|p| {
            h.runtime
                .core
                .player(p.id)
                .unwrap()
                .view
                .inventory
                .counts()
                .contains_key(&9)
        })
        .ok_or("No dig winner")?;
    let id = h.peers[winner].id;
    let source = h
        .runtime
        .core
        .player(id)
        .unwrap()
        .view
        .inventory
        .slots
        .iter()
        .position(|s| s.value == 9 && s.count > 0)
        .ok_or("No wood stack")? as u8;
    let stage = container_intent(&h.runtime.core, id, None, source, 26, true, false);
    inventory_command(&mut h, winner, stage, true)?;
    let request = container_intent(&h.runtime.core, id, None, 35, source, false, false);
    let craft = h.peers[winner].send(request.clone())?;
    h.wait(|h| h.peers[winner].accepted(craft).is_some())?;
    require(
        h.peers[winner].accepted(craft) == Some(true),
        "Valid result transfer rejected",
    )?;
    require(
        h.runtime.core.player(id).unwrap().view.inventory.count(21) == 4,
        "Craft result incorrect",
    )?;
    let replay = ClientMessage::Command {
        sequence: craft,
        tick: h.peers[winner].tick,
        intent: request.clone(),
    };
    h.peers[winner].io.send(&replay)?;
    h.wait(|h| {
        h.peers[winner]
            .results
            .iter()
            .filter(|(s, _, _)| *s == craft)
            .count()
            >= 2
    })?;
    require(
        h.peers[winner].accepted(craft) == Some(false),
        "Duplicate craft accepted",
    )?;
    require(
        h.runtime
            .core
            .player(id)
            .unwrap()
            .view
            .inventory
            .counts()
            .get(&21)
            == Some(&4),
        "Replay duplicated craft",
    )?;
    let forged = h.peers[winner].send(Intent::Equip { slot: 0, item: 999 })?;
    h.wait(|h| h.peers[winner].accepted(forged).is_some())?;
    require(
        h.peers[winner].accepted(forged) == Some(false),
        "Forged item equipped",
    )?;
    let missing = h.peers[winner].send(request)?;
    h.wait(|h| h.peers[winner].accepted(missing).is_some())?;
    require(
        h.peers[winner].accepted(missing) == Some(false),
        "Crafted without ingredients",
    )?;
    let request = container_intent(&h.runtime.core, id, None, source, 28, true, false);
    let wide = h.peers[winner].send(request)?;
    let request = container_intent(
        &h.runtime.core,
        id,
        Some([9000, 64, 9000]),
        source,
        26,
        true,
        false,
    );
    let far = h.peers[winner].send(request)?;
    h.wait(|h| h.peers[winner].accepted(far).is_some())?;
    require(
        h.peers[winner].accepted(wide) == Some(false)
            && h.peers[winner].accepted(far) == Some(false),
        "Crafting range/size bypass",
    )?;
    // Server-owned fixture grants one building material to each player.
    for p in &h.peers {
        let mut a = h.runtime.core.player(p.id).unwrap().saved();
        a.view.inventory.add(21, 1);
        assert!(a.view.inventory.equip(0, 21));
        h.runtime.core.put_player(a.view.id, a);
    }
    let anchor = IVec3::new(0, 66, -4);
    h.runtime.core.edit(anchor, 3);
    // Body separation moves the two eyes onto opposite x edges of this block.
    // Aim at the same face interior: original rays exactly on an edge can select
    // its side face, producing two distinct (valid) placement destinations.
    let requests: Vec<_> = h
        .peers
        .iter()
        .map(|p| {
            let eye = Vec3::from_array(h.runtime.core.player(p.id).unwrap().view.position);
            let d = anchor.as_vec3() + Vec3::splat(0.5) - eye;
            Input {
                active: true,
                yaw: (-d.x).atan2(-d.z),
                pitch: d.y.atan2(Vec3::new(d.x, 0., d.z).length()),
                use_item: true,
                target: Some(h.target(anchor)),
                ..Default::default()
            }
        })
        .collect();
    let before: u32 = h
        .runtime
        .core
        .players()
        .map(|a| a.view.inventory.counts().get(&21).copied().unwrap_or(0))
        .sum();
    let a = h.peers[0].send(Intent::Input(requests[0].clone()))?;
    let b = h.peers[1].send(Intent::Input(requests[1].clone()))?;
    h.wait(|h| h.peers[0].accepted(a).is_some() && h.peers[1].accepted(b).is_some())?;
    require(
        h.runtime.core.simulation.terrain().get(target) == 21,
        "Concurrent place failed",
    )?;
    let after: u32 = h
        .runtime
        .core
        .players()
        .map(|a| a.view.inventory.counts().get(&21).copied().unwrap_or(0))
        .sum();
    require(
        before - after == 1,
        &format!(
            "Concurrent placement material count: before {before}, after {after}; target {}",
            h.runtime.core.simulation.terrain().value(target)
        ),
    )?;
    for p in &mut h.peers {
        p.send(Intent::Input(Input {
            yaw: 0.,
            ..Default::default()
        }))?;
    }
    let revision = h.runtime.core.simulation.chunk_revisions()[&key(target)];
    h.wait(|h| {
        h.peers.iter().all(|p| {
            p.chunks
                .get(&key(target))
                .is_some_and(|c| c.revision == revision)
        })
    })?;
    for p in &h.peers {
        let mut replica = Terrain::new(42, true);
        replica.replica = true;
        replica.ensure(key(target));
        require(replica.chunks.is_empty(), "Client generated terrain")?;
        apply_chunk(&mut replica, p.chunks[&key(target)].clone())?;
        require(
            replica.value(target) == 21,
            "Client chunk revision not synchronized",
        )?;
    }
    let save = h.peers[winner].send(Intent::Save)?;
    h.wait(|h| h.peers[winner].accepted(save).is_some() && h.peers[winner].saved)?;
    let token = h.peers[winner].token.clone();
    let expected = h.runtime.core.player(id).unwrap().view.inventory.clone();
    h.peers[winner].io.send(&ClientMessage::Goodbye)?;
    // Remove disconnected client; the production runtime retains its offline actor.
    h.peers.remove(winner);
    h.wait(|h| !h.runtime.core.simulation.connected().contains(&id))?;
    let rejoined = h.add(true, Some(token))?;
    require(
        h.peers[rejoined].id == id && h.peers[rejoined].you.as_ref().unwrap().inventory == expected,
        "Reconnect lost identity/inventory",
    )?;
    h.runtime.core.save()?;
    let reloaded = Core::open(h.runtime.core.launch_config(), catalog())?;
    require(
        *reloaded.player(id).unwrap().view.inventory == expected,
        "Reload lost inventory",
    )?;
    let mut reloaded = reloaded;
    reloaded.simulation.terrain_mut().ensure(key(target));
    require(
        reloaded.simulation.terrain().value(target) == 21
            && reloaded.revision() == h.runtime.core.revision(),
        "Reload lost authoritative edits",
    )?;
    Ok(
        serde_json::json!({"clients":[if tcp_first {"TCP loopback"} else {"in-process"},"TCP loopback"],"concurrent_dig_drops":total,"concurrent_place_consumed":before-after,"duplicate_craft_rejected":true,"forged_inventory_rejected":true,"craft_range_and_size_checked":true,"chunk_revisions_match":true,"reconnect_and_reload":true}),
    )
}
fn validation() -> Result<serde_json::Value, String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut c = core(dir.path(), true)?;
    let (id, credential) = c.join("test".into(), None)?;
    let mut seq = 0;
    let mut send = |c: &mut Core, intent: Intent| {
        seq += 1;
        c.command(id, seq, c.tick(), intent)
    };
    require(
        send(
            &mut c,
            Intent::Input(Input {
                active: true,
                axes: [99., 0., 0.],
                ..Default::default()
            }),
        )
        .is_err(),
        "Overspeed input accepted",
    )?;
    require(
        send(
            &mut c,
            Intent::Input(Input {
                active: true,
                axes: [f32::NAN, 0., 0.],
                ..Default::default()
            }),
        )
        .is_err(),
        "NaN input accepted",
    )?;
    require(
        send(
            &mut c,
            Intent::Input(Input {
                active: true,
                toggle_flight: true,
                ..Default::default()
            }),
        )
        .is_err(),
        "Survival flight accepted",
    )?;
    send(
        &mut c,
        Intent::Input(Input {
            active: true,
            ..Default::default()
        }),
    )?;
    c.step();
    let start = c.player(id).unwrap().view.position;
    for _ in 0..30 {
        send(
            &mut c,
            Intent::Input(Input {
                active: true,
                axes: [1., 0., 0.],
                yaw: 0.,
                ..Default::default()
            }),
        )?;
        c.step();
    }
    let end = c.player(id).unwrap().view.position;
    require(
        (end[0] - start[0] - sc_validation::metabolism_body::initial_walk_distance()?).abs() < 0.00003,
        "Movement is not fixed-step bounded",
    )?;
    // Stale commands are rejected but consume their envelope sequence, allowing recovery.
    c.simulation.set_tick(c.tick() + 200);
    let stale = send(&mut c, Intent::Input(Input::default()));
    require(stale.is_ok(), "Fresh command unexpectedly rejected")?;
    seq += 1;
    require(
        c.command(id, seq, 0, Intent::Save).is_err(),
        "Stale tick accepted",
    )?;
    seq += 1;
    c.command(id, seq, c.tick(), Intent::Save)?;
    require(
        c.join("duplicate".into(), Some(&credential)).is_err(),
        "Concurrent reuse of resume credential",
    )?;
    require(
        c.join("invalid".into(), Some("invalid")).is_err(),
        "Invalid credential accepted",
    )?;
    let mut forged = serde_json::to_value(ClientMessage::Command {
        sequence: seq + 1,
        tick: c.tick(),
        intent: Intent::Input(Input::default()),
    })
    .unwrap();
    forged["Command"]["intent"]["Input"]["position"] = serde_json::json!([1000, 1000, 1000]);
    forged["Command"]["intent"]["Input"]["inventory"] = serde_json::json!({"9":999});
    require(
        serde_json::from_value::<ClientMessage>(forged).is_err(),
        "Position/inventory injection decoded",
    )?;
    seq += 1;
    require(
        c.command(id, seq, c.tick() + 121, Intent::Save).is_err(),
        "Future tick accepted",
    )?;
    seq += 1;
    c.command(id, seq, c.tick(), Intent::Save)?;
    // Body collision remains authoritative even with a continuous legal movement input.
    let pos = Vec3::from_array(c.player(id).unwrap().view.position);
    let wall_x = pos.x.floor() as i32 + 2;
    for y in 65..=69 {
        c.edit(IVec3::new(wall_x, y, pos.z.floor() as i32), 3);
    }
    for _ in 0..60 {
        seq += 1;
        c.command(
            id,
            seq,
            c.tick(),
            Intent::Input(Input {
                active: true,
                axes: [1., 0., 0.],
                yaw: 0.,
                ..Default::default()
            }),
        )?;
        c.step();
    }
    require(
        c.player(id).unwrap().view.position[0] + sc_world::locomotion::WIDTH / 2.
            <= wall_x as f32 + 0.001,
        "Client passed through server collision",
    )?;
    Ok(
        serde_json::json!({"overspeed_nan_and_flight_rejected":true,"movement_30_ticks_metres":end[0]-start[0],"wall_collision":true,"stale_tick_recovery":true,"future_tick_recovery":true,"credential_checks":true,"position_and_inventory_injection_rejected":true}),
    )
}
fn deterministic() -> Result<serde_json::Value, String> {
    let a = tempfile::tempdir().map_err(|e| e.to_string())?;
    let b = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut local = core(a.path(), true)?;
    let mut remote = core(b.path(), true)?;
    local.join("Player".into(), None)?;
    remote.join("Player".into(), None)?;
    for i in 1..=120 {
        let input = Input {
            active: true,
            axes: [
                if i <= 60 { 1. } else { 0. },
                0.,
                if i > 60 { -1. } else { 0. },
            ],
            yaw: 0.2,
            pitch: -0.1,
            jump: i == 40,
            ..Default::default()
        };
        let message = ClientMessage::Command {
            sequence: i,
            tick: local.tick(),
            intent: Intent::Input(input.clone()),
        };
        let decoded: ClientMessage =
            serde_json::from_slice(&serde_json::to_vec(&message).unwrap()).unwrap();
        local.command(1, i, local.tick(), Intent::Input(input))?;
        if let ClientMessage::Command {
            sequence,
            tick,
            intent,
        } = decoded
        {
            remote.command(1, sequence, tick, intent)?;
        }
        local.step();
        remote.step();
        require(
            local.player(1).unwrap().view.owned() == remote.player(1).unwrap().view.owned()
                && local.simulation.time().elapsed == remote.simulation.time().elapsed,
            "Local/serialized command divergence",
        )?;
    }
    Ok(serde_json::json!({"ticks":120,"exact_player_and_clock_match":true}))
}
fn malformed_transport() -> Result<serde_json::Value, String> {
    use std::io::Write;
    let mut h = Harness::new()?;
    h.add(true, None)?;
    let mut oversized =
        std::net::TcpStream::connect(h.runtime.address().unwrap()).map_err(|e| e.to_string())?;
    oversized
        .write_all(&((sc_server::wire::MAX_FRAME + 1) as u32).to_le_bytes())
        .map_err(|e| e.to_string())?;
    let mut invalid =
        std::net::TcpStream::connect(h.runtime.address().unwrap()).map_err(|e| e.to_string())?;
    invalid
        .write_all(&[3, 0, 0, 0, b'b', b'a', b'd'])
        .map_err(|e| e.to_string())?;
    for _ in 0..5 {
        h.pump()?;
    }
    let seq = h.peers[0].send(Intent::Save)?;
    h.wait(|h| h.peers[0].accepted(seq) == Some(true))?;
    require(
        h.runtime.core.simulation.connected().len() == 1,
        "Malformed peer disturbed existing connection",
    )?;
    Ok(
        serde_json::json!({"oversized_and_invalid_frames_isolated":true,"healthy_client_continues":true}),
    )
}
fn framing_and_startup() -> Result<serde_json::Value, String> {
    use std::{
        io::Write,
        net::{TcpListener, TcpStream},
    };
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let mut sender =
        TcpStream::connect(listener.local_addr().unwrap()).map_err(|e| e.to_string())?;
    let (socket, _) = listener.accept().map_err(|e| e.to_string())?;
    let mut receiver = sc_server::wire::Wire::new(socket).map_err(|e| e.to_string())?;
    let body = serde_json::to_vec(&ClientMessage::Goodbye).unwrap();
    let mut frame = (body.len() as u32).to_le_bytes().to_vec();
    frame.extend(body);
    sender.write_all(&frame[..2]).map_err(|e| e.to_string())?;
    require(
        receiver
            .receive::<ClientMessage>()
            .map_err(|e| e.to_string())?
            .is_empty(),
        "Partial header parsed",
    )?;
    sender.write_all(&frame[2..5]).map_err(|e| e.to_string())?;
    require(
        receiver
            .receive::<ClientMessage>()
            .map_err(|e| e.to_string())?
            .is_empty(),
        "Partial body parsed",
    )?;
    sender.write_all(&frame[5..]).map_err(|e| e.to_string())?;
    sender.write_all(&frame).map_err(|e| e.to_string())?;
    drop(sender);
    let mut received = Vec::new();
    for _ in 0..100 {
        received.extend(
            receiver
                .receive::<ClientMessage>()
                .map_err(|e| e.to_string())?,
        );
        if received.len() == 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    require(
        received.len() == 2 && received.iter().all(|m| matches!(m, ClientMessage::Goodbye)),
        "Coalesced/EOF frames lost",
    )?;
    let mut h = Harness::new()?;
    h.add(false, None)?;
    for _ in 0..10 {
        h.pump()?;
    }
    require(
        h.peers[0].chunks.is_empty(),
        "Server streamed before client was ready",
    )?;
    h.peers[0].send(Intent::Input(Input::default()))?;
    h.wait(|h| !h.peers[0].chunks.is_empty())?;
    let second = Core::open(h.runtime.core.launch_config(), catalog())?;
    require(
        Runtime::new(second, None, Arc::new(AtomicBool::new(false)), None).is_err(),
        "Second server acquired same world",
    )?;
    Ok(
        serde_json::json!({"fragmented_headers_and_bodies":true,"coalesced_and_eof_frames":true,"startup_waits_for_client_ready":true,"exclusive_world_lock":true}),
    )
}
fn workbench_and_food() -> Result<serde_json::Value, String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut c = core(dir.path(), true)?;
    let (id, _) = c.join("fixture".into(), None)?;
    let pos = c.player(id).unwrap().view.position;
    c.simulation
        .configure_player(id, |actor| {
            actor.view.yaw = 0.;
        })
        .unwrap();
    c.simulation
        .configure_player(id, |actor| {
            actor.view.pitch = 0.;
        })
        .unwrap();
    c.simulation
        .configure_player(id, |actor| {
            actor.view.inventory.add(9, 2);
        })
        .unwrap();
    let bench = IVec3::new(0, 66, -3);
    c.edit(bench, 27);
    c.simulation
        .set_table(
            bench.to_array(),
            sc_world::crafting_table::Table::new(3, 1, 42),
        )
        .unwrap_or_else(|error| c.simulation_error = Some(error));
    c.simulation
        .configure_player(id, |actor| {
            actor.open_bench = Some(bench.to_array());
        })
        .unwrap();
    let request = container_intent(&c, id, None, 0, 34, true, false);
    require(
        c.command(id, 1, c.tick(), request).is_err(),
        "3x3 cell used without bench",
    )?;
    c.edit(IVec3::new(0, 66, -2), 3);
    let request = container_intent(&c, id, Some(bench.to_array()), 0, 34, true, false);
    require(
        c.command(id, 2, c.tick(), request).is_err(),
        "Crafted through occluding wall",
    )?;
    c.edit(IVec3::new(0, 66, -2), 0);
    let request = container_intent(&c, id, Some(bench.to_array()), 0, 34, true, false);
    c.command(id, 3, c.tick(), request)?;
    let request = container_intent(&c, id, Some(bench.to_array()), 35, 1, false, false);
    c.command(id, 4, c.tick(), request)?;
    require(
        c.player(id).unwrap().view.inventory.count(21) == 4,
        "Visible 3x3 bench failed",
    )?;
    let mut a = c.player(id).unwrap().saved();
    a.view.inventory.add(131, 1);
    assert!(a.view.inventory.equip(0, 131));
    a.view.food = 0.5;
    c.put_player(a.view.id, a);
    c.command(id, 5, c.tick(), Intent::CloseCrafting)?;
    let actor = &c.player(id).unwrap();
    let food_request = Intent::ClothingMove {
        from: 0,
        to: 49,
        source: actor.view.inventory.slot(0),
        target: actor.view.clothes.slot(1),
        single: true,
        split: false,
    };
    c.command(id, 6, c.tick(), food_request)?;
    c.step();
    require(
        c.player(id).unwrap().view.food > 0.64
            && !c
                .player(id)
                .unwrap()
                .view
                .inventory
                .counts()
                .contains_key(&131),
        "Food was not applied/consumed on server",
    )?;
    c.command(
        id,
        7,
        c.tick(),
        Intent::Input(Input {
            active: true,
            target: Some(Target {
                cell: [9000, 66, 0],
                value: 9,
                revision: 0,
            }),
            yaw: 0.,
            dig: true,
            ..Default::default()
        }),
    )?;
    c.step();
    require(
        c.simulation.terrain().get(bench) == 27 && c.player(id).unwrap().view.position[0] == pos[0],
        "Forged remote target altered world",
    )?;
    Ok(
        serde_json::json!({"occluded_workbench_rejected":true,"visible_3x3_workbench":true,"food_consumed_by_server":true,"food_through_body_slot":true,"forged_dig_target_rejected":true}),
    )
}
pub fn movement() -> Result<serde_json::Value, String> {
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let mut h = Harness::new()?;
        let i = h.add(tcp, None)?;
        let id = h.peers[i].id;
        // Deterministic server-owned course: floor y=64, platform top y=66.
        for x in -4..=12 {
            for z in -3..=3 {
                h.runtime.core.edit(IVec3::new(x, 64, z), 3);
            }
        }
        for x in 2..=10 {
            for z in -2..=2 {
                h.runtime.core.edit(IVec3::new(x, 65, z), 3);
            }
        }
        let mut a = h.runtime.core.player(id).unwrap().saved();
        a.view.position = [0.5, 65. + sc_world::locomotion::EYE, 0.5];
        a.body = Some(sc_world::locomotion::Body {
            position: [0.5, 65., 0.5],
            velocity: [0.; 3],
            standing: Some(3),
            ..Default::default()
        });
        h.runtime.core.put_player(a.view.id, a);
        let mut climbed = false;
        let mut max_height = 65f32;
        for frame in 1..=50 {
            let seq = h.peers[i].send(Intent::Input(Input {
                active: true,
                axes: [1., 0., 0.],
                yaw: 0.,
                jump: frame == 10,
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[i].accepted(seq) == Some(true))?;
            let body = h.runtime.core.player(id).unwrap().body.as_ref().unwrap();
            max_height = max_height.max(body.position[1]);
            if frame == 12 {
                let velocity = body.velocity;
                require(velocity[1] > 0., "Jump fixture was not airborne")?;
                h.runtime.core.save()?;
                let restored = Core::open(h.runtime.core.launch_config(), catalog())?;
                require(
                    restored.player(id).unwrap().body.as_ref().unwrap().velocity == velocity,
                    "Airborne velocity lost on reload",
                )?;
            }

            climbed |= body.position[0] >= 2.
                && (body.position[1] - 66.).abs() < 0.00002
                && body.standing.is_some();
        }
        for _ in 0..20 {
            let seq = h.peers[i].send(Intent::Input(Input {
                active: true,
                yaw: 0.,
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[i].accepted(seq) == Some(true))?;
        }
        require(climbed, "Authority did not jump onto a one-metre platform")?;
        let actual = &h.runtime.core.player(id).unwrap().view;
        let replica = h.peers[i].you.as_ref().unwrap();
        require(
            Vec3::from_array(replica.position).distance(Vec3::from_array(actual.position))
                < 0.00002,
            "Client did not receive authoritative jump result",
        )?;
        let body = h
            .runtime
            .core
            .player(id)
            .unwrap()
            .body
            .as_ref()
            .unwrap()
            .clone();
        h.runtime.core.save()?;
        let reloaded = Core::open(h.runtime.core.launch_config(), catalog())?;
        let restored = reloaded.player(id).unwrap().body.as_ref().unwrap();
        require(
            body.position == restored.position
                && body.velocity == restored.velocity
                && body.standing == restored.standing,
            "Physics state was not saved/restored",
        )?;
        reports.push(serde_json::json!({"transport":if tcp {"TCP"} else {"in-process"},"climbed_one_metre":climbed,"maximum_feet_y":max_height,"authoritative_position":actual.position,"replica_matches":true,"body_state_survives_reload":true,"airborne_velocity_survives_reload":true}));
    }
    Ok(serde_json::json!(reports))
}
pub fn spreading() -> Result<serde_json::Value, String> {
    use sc_world::locomotion::{Body, EYE};
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let mut h = Harness::new()?;
        h.runtime
            .core
            .simulation
            .set_catalog(Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?);
        let catalog = h.runtime.core.simulation.catalog().clone();
        for (&id, b) in &catalog.blocks {
            h.runtime.core.simulation.terrain_mut().collidable[id as usize] = b.collidable;
            h.runtime.core.simulation.terrain_mut().friction[id as usize] = b.friction;
        }
        sc_validation::movement_parity::prepare_course(&mut h.runtime.core);
        h.runtime.core.simulation.time_mut().elapsed = 0.;
        for x in -10..=15 {
            for z in -12..=12 {
                h.runtime.core.edit(IVec3::new(x, 64, z), 3);
                for y in 65..=72 {
                    h.runtime.core.edit(IVec3::new(x, y, z), 0);
                }
            }
        }
        let target = IVec3::new(0, 66, -3);
        h.runtime.core.edit(target, 3);
        *h.runtime.core.simulation.spread_state_mut() = Default::default();
        let owner = h.add(tcp, None)?;
        let observer = h.add(!tcp, None)?;
        let ids = [h.peers[owner].id, h.peers[observer].id];
        for (id, x) in ids.into_iter().zip([0.5, 12.5]) {
            let mut a = h.runtime.core.player(id).unwrap().saved();
            a.view.position = [x, 65. + EYE, 0.5];
            a.body = Some(Body {
                position: [x, 65., 0.5],
                standing: Some(3),
                ..Default::default()
            });
            h.runtime.core.put_player(a.view.id, a);
        }
        h.runtime
            .core
            .simulation
            .configure_player(ids[0], |actor| {
                actor.view.inventory.add(18, 1);
            })
            .unwrap();
        let observer_ready = h.peers[observer].send(Intent::Input(Input::default()))?;
        h.wait(|h| h.peers[observer].accepted(observer_ready) == Some(true))?;
        let observed = h.target(target);
        let seq = h.peers[owner].send(Intent::Input(Input {
            active: true,
            use_item: true,
            target: Some(observed),
            ..Default::default()
        }))?;
        h.wait(|h| h.peers[owner].accepted(seq) == Some(true))?;
        let source = IVec3::new(0, 66, -2);
        require(
            h.runtime.core.simulation.terrain().get(source) == 18,
            "Normal input did not place the carried fluid",
        )?;
        require(
            !h.runtime
                .core
                .player(ids[0])
                .unwrap()
                .view
                .inventory
                .counts()
                .contains_key(&18),
            "Fluid placement did not consume exactly one item",
        )?;
        h.runtime.core.save()?;
        let mut restored = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        restored
            .simulation
            .restore_connections(h.runtime.core.simulation.connected())
            .unwrap();
        for _ in 0..100 {
            for c in [&mut h.runtime.core, &mut restored] {
                for id in ids {
                    c.command(
                        id,
                        c.player(id).unwrap().view.acknowledged + 1,
                        c.tick(),
                        Intent::Input(Input {
                            active: true,
                            ..Default::default()
                        }),
                    )?;
                }
                c.step();
            }
            require(
                h.runtime.core.simulation.time().elapsed.to_bits()
                    == restored.simulation.time().elapsed.to_bits(),
                "Save changed exact propagation clock",
            )?;
            require(
                serde_json::to_value(h.runtime.core.simulation.spread_state()).unwrap()
                    == serde_json::to_value(restored.simulation.spread_state()).unwrap(),
                &format!(
                    "Save changed pending propagation order at time {}: original {} loaded {}",
                    h.runtime.core.simulation.time().elapsed,
                    serde_json::to_string(h.runtime.core.simulation.spread_state()).unwrap(),
                    serde_json::to_string(restored.simulation.spread_state()).unwrap()
                ),
            )?;
            for x in -8..=8 {
                for y in 64..=68 {
                    for z in -10..=5 {
                        let p = IVec3::new(x, y, z);
                        require(
                            h.runtime.core.simulation.terrain().value(p)
                                == restored.simulation.terrain().value(p),
                            "Reloaded fluid cells diverged",
                        )?;
                    }
                }
            }
        }
        let edge = IVec3::new(4, 65, -2);
        require(
            h.runtime.core.simulation.terrain().get(edge) == 18,
            "Placed water did not fall and spread horizontally",
        )?;
        for i in [owner, observer] {
            h.peers[i].seq = h
                .runtime
                .core
                .player(h.peers[i].id)
                .unwrap()
                .view
                .acknowledged;
        }
        let k = key(edge);
        h.wait(|h| {
            h.peers[observer]
                .chunks
                .get(&k)
                .is_some_and(|c| c.revision == h.runtime.core.simulation.chunk_revisions()[&k])
        })?;
        let mut replica = Terrain::new(0, false);
        replica.replica = true;
        apply_chunk(&mut replica, h.peers[observer].chunks[&k].clone())?;
        require(
            replica.value(edge) == h.runtime.core.simulation.terrain().value(edge),
            "Observer did not receive authoritative fluid level/top data",
        )?;
        reports.push(serde_json::json!({"transport":if tcp{"TCP owner + local observer"}else{"local owner + TCP observer"},"normal_input_places_fluid":true,"one_item_consumed":true,"fall_and_horizontal_spread":true,"observer_level_top_revision_match":true,"exact_clock_and_queue_100_tick_reload":true}));
    }
    Ok(serde_json::json!({"cohorts":reports}))
}
pub fn fluids() -> Result<serde_json::Value, String> {
    use sc_world::locomotion::{Body, EYE};
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let mut h = Harness::new()?;
        h.runtime
            .core
            .simulation
            .set_catalog(Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?);
        let catalog = h.runtime.core.simulation.catalog().clone();
        for (&id, b) in &catalog.blocks {
            h.runtime.core.simulation.terrain_mut().collidable[id as usize] = b.collidable;
            h.runtime.core.simulation.terrain_mut().friction[id as usize] = b.friction;
        }
        sc_validation::fluid_parity::prepare_course(&mut h.runtime.core);
        let i = h.add(tcp, None)?;
        let id = h.peers[i].id;
        let mut a = h.runtime.core.player(id).unwrap().saved();
        a.view.position = [0.5, 66. + EYE, 0.5];
        a.body = Some(Body {
            position: [0.5, 66., 0.5],
            ..Default::default()
        });
        h.runtime.core.put_player(a.view.id, a);
        let seq = h.peers[i].send(Intent::Input(Input {
            active: true,
            ..Default::default()
        }))?;
        h.wait(|h| h.peers[i].accepted(seq) == Some(true))?;
        for _ in 0..150 {
            let seq = h.peers[i].send(Intent::Input(Input {
                active: true,
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[i].accepted(seq) == Some(true))?;
        }
        let a = &h.runtime.core.player(id).unwrap();
        let body = a.body.as_ref().unwrap();
        let floating_y = body.position[1];
        require(
            floating_y > 67.4
                && floating_y < 68.1
                && body.immersion_factor > 0.6
                && body.immersion_factor < 1.,
            "Authoritative player did not float at the original waterline",
        )?;
        require(
            body.immersion_fluid == Some(18) && body.standing.is_none(),
            "Water was treated as solid or air",
        )?;
        h.wait(|h| {
            h.peers[i].you.as_ref().is_some_and(|v| {
                Vec3::from_array(v.position).distance(
                    h.runtime
                        .core
                        .player(id)
                        .unwrap()
                        .body
                        .as_ref()
                        .unwrap()
                        .eye_with_yaw(v.yaw),
                ) < 0.00002
            })
        })?;
        let seq = h.peers[i].send(Intent::Input(Input {
            active: true,
            jump: true,
            ..Default::default()
        }))?;
        h.wait(|h| h.peers[i].accepted(seq) == Some(true))?;
        require(
            h.runtime
                .core
                .player(id)
                .unwrap()
                .body
                .as_ref()
                .unwrap()
                .velocity[1]
                > 2.,
            "Water jump command did not use immersion support",
        )?;
        let seq = h.peers[i].send(Intent::Input(Input {
            active: true,
            axes: [0., 0., -1.],
            pitch: -1.1,
            ..Default::default()
        }))?;
        h.wait(|h| h.peers[i].accepted(seq) == Some(true))?;
        for _ in 0..70 {
            let seq = h.peers[i].send(Intent::Input(Input {
                active: true,
                axes: [0., 0., -1.],
                pitch: -1.1,
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[i].accepted(seq) == Some(true))?;
        }
        let submerged = h
            .runtime
            .core
            .player(id)
            .unwrap()
            .body
            .as_ref()
            .unwrap()
            .immersion_depth;
        require(
            submerged > 1.5 && h.runtime.core.player(id).unwrap().view.air < 1.,
            "Looking down and walking did not dive/consume air",
        )?;
        h.runtime.core.save()?;
        let mut restored = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        restored
            .simulation
            .restore_connections(h.runtime.core.simulation.connected())
            .unwrap();
        // Source load clears LastWalkOrder/LastJumpOrder; compare two real loads,
        // rather than expecting an uninterrupted live actor to keep the same fatigue.
        let mut loaded_twin = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        loaded_twin
            .simulation
            .restore_connections(restored.simulation.connected())
            .unwrap();
        require(
            serde_json::to_value(restored.simulation.fluid_samples()).unwrap()
                == serde_json::to_value(h.runtime.core.simulation.fluid_samples()).unwrap(),
            "Save lost shared water-flow cache",
        )?;
        for _ in 0..90 {
            for c in [&mut loaded_twin, &mut restored] {
                c.command(
                    id,
                    c.player(id).unwrap().view.acknowledged + 1,
                    c.tick(),
                    Intent::Input(Input {
                        active: true,
                        axes: [0.2, 0., -0.3],
                        pitch: 0.4,
                        ..Default::default()
                    }),
                )?;
                c.step();
            }
            require(
                serde_json::to_value(&restored.player(id).unwrap().body).unwrap()
                    == serde_json::to_value(&loaded_twin.player(id).unwrap().body).unwrap(),
                "Two loaded survival water bodies diverged",
            )?;
            require(
                serde_json::to_value(restored.simulation.fluid_samples()).unwrap()
                    == serde_json::to_value(loaded_twin.simulation.fluid_samples()).unwrap(),
                "Two loaded water-flow caches diverged",
            )?;
        }
        let mut old: serde_json::Value = serde_json::from_slice(
            &std::fs::read(&h.runtime.core.storage.save).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        old.as_object_mut().unwrap().remove("fluids");
        for actor in old["players"].as_object_mut().unwrap().values_mut() {
            let body = actor["body"].as_object_mut().unwrap();
            for field in ["immersion_depth", "immersion_factor", "immersion_fluid"] {
                body.remove(field);
            }
            let profile = body["profile"].as_object_mut().unwrap();
            profile.remove("density");
            profile.remove("water_drag");
        }
        let mut old_config = h.runtime.core.launch_config();
        old_config.save = old_config.save.with_file_name("pre-fluid.server.json");
        sc_core::save::write_atomic(&old_config.save, &old)?;
        let migrated = Core::open(
            old_config,
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        let migrated_body = migrated.player(id).unwrap().body.as_ref().unwrap();
        require(
            migrated_body.valid()
                && migrated_body.profile.density == 0.8
                && migrated_body.profile.water_drag == [5., 4.],
            "Old v2 body fields did not default compatibly",
        )?;
        reports.push(serde_json::json!({"transport":if tcp{"TCP"}else{"in-process"},"floating_y":floating_y,"dive_depth":submerged,"water_jump":true,"replica_matches":true,"air_consumed_when_submerged":true,"two_loaded_survival_copies_continue_identically_90_ticks":true,"pre_fluid_v2_save_loads":true}));
    }
    require(
        serde_json::from_value::<Input>(serde_json::json!({"immersion_factor":1.})).is_err(),
        "Input accepted client-owned immersion",
    )?;
    let report = serde_json::json!({"cohorts":reports,"client_cannot_set_immersion":true});
    Ok(report)
}
pub fn body_dynamics() -> Result<serde_json::Value, String> {
    use sc_world::locomotion::{Body, BodyId, EYE};
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let mut h = Harness::new()?;
        let a = h.add(false, None)?;
        let b = h.add(tcp, None)?;
        let ids = [h.peers[a].id, h.peers[b].id];
        for (id, x) in ids.into_iter().zip([0.5, 2.5]) {
            let mut actor = h.runtime.core.player(id).unwrap().saved();
            actor.view.position = [x, 65. + EYE, 0.5];
            actor.body = Some(Body {
                position: [x, 65., 0.5],
                standing: Some(3),
                ..Default::default()
            });
            h.runtime.core.put_player(actor.view.id, actor);
        }
        let mut contacts = 0;
        for _ in 0..100 {
            let sa = h.peers[a].send(Intent::Input(Input {
                active: true,
                axes: [1., 0., 0.],
                ..Default::default()
            }))?;
            let sb = h.peers[b].send(Intent::Input(Input {
                active: true,
                ..Default::default()
            }))?;
            h.wait(|h| {
                h.peers[a].accepted(sa) == Some(true) && h.peers[b].accepted(sb) == Some(true)
            })?;
            contacts += h.runtime.core.simulation.body_contacts().len();
            let bodies = ids.map(|id| h.runtime.core.player(id).unwrap().body.as_ref().unwrap());
            require(
                bodies[1].position[0] - bodies[0].position[0] >= 0.49998,
                "Connected player bodies penetrated each other",
            )?;
        }
        let pushed = h
            .runtime
            .core
            .player(ids[1])
            .unwrap()
            .body
            .as_ref()
            .unwrap()
            .position[0];
        require(
            contacts > 0 && pushed > 4.,
            "Normal input did not push the other authoritative player",
        )?;
        for _ in 0..50 {
            for index in [a, b] {
                let seq = h.peers[index].send(Intent::Input(Input {
                    active: true,
                    ..Default::default()
                }))?;
                h.wait(|h| h.peers[index].accepted(seq) == Some(true))?;
            }
        }
        for index in [a, b] {
            let body = h
                .runtime
                .core
                .player(h.peers[index].id)
                .unwrap()
                .body
                .as_ref()
                .unwrap();
            let replica = h.peers[index].you.as_ref().unwrap();
            require(
                Vec3::from_array(replica.position).distance(body.eye_with_yaw(replica.yaw))
                    < 0.00002,
                "Dynamic player replica diverged",
            )?;
        }
        h.runtime.core.save()?;
        let mut restored = Core::open(h.runtime.core.launch_config(), catalog())?;
        restored
            .simulation
            .restore_connections(h.runtime.core.simulation.connected())
            .unwrap();
        require(
            serde_json::to_value(restored.simulation.body_space()).map_err(|e| e.to_string())?
                == serde_json::to_value(h.runtime.core.simulation.body_space())
                    .map_err(|e| e.to_string())?,
            "Save lost body-area registration order",
        )?;
        // Same roster and inputs after load must continue the same physical state.
        for _ in 0..90 {
            for core in [&mut h.runtime.core, &mut restored] {
                for (j, id) in ids.iter().enumerate() {
                    let seq = core.player(*id).unwrap().view.acknowledged + 1;
                    core.command(
                        *id,
                        seq,
                        core.tick(),
                        Intent::Input(Input {
                            active: true,
                            axes: [if j == 0 { 1. } else { 0. }, 0., 0.],
                            ..Default::default()
                        }),
                    )?;
                }
                core.step();
            }
            for id in ids {
                let original = &h.runtime.core.player(id).unwrap();
                let loaded = &restored.player(id).unwrap();
                require(
                    serde_json::to_value(&original.body).unwrap()
                        == serde_json::to_value(&loaded.body).unwrap(),
                    "Dynamic save/resume changed body trajectory",
                )?;
            }
        }
        reports.push(serde_json::json!({"transport":if tcp {"in-process + TCP"}else{"two in-process peers"},"normal_input_pushes_other_player":true,"no_penetration":true,"replicas_match":true,"body_area_order_saved":true,"identical_90_tick_reload_continuation":true,"contacts":contacts,"pushed_player_x":pushed}));
    }
    // The existing grazing controller supplies zero intent during this interval.
    // Actual Cow size/mass/acceleration still participate in server contacts.
    let mut h = Harness::new()?;
    let i = h.add(true, None)?;
    let id = h.peers[i].id;
    let mut a = h.runtime.core.player(id).unwrap().saved();
    a.view.position = [0.5, 65. + EYE, 0.5];
    a.body = Some(Body {
        position: [0.5, 65., 0.5],
        standing: Some(3),
        ..Default::default()
    });
    h.runtime.core.put_player(a.view.id, a);
    h.runtime.core.import_creature(sc_sim::authority::Creature {
        constant_spawn: false,
        udder: None,
        navigation: None,
        model_state: None,
        loot: None,
        life: None,
        view: CreatureView {
            pose: None,
            id: 700,
            health: 1.,
            model: "Cow".into(),
            position: [2.5, 65., 0.5],
            yaw: 0.,
            phase: 0.,
            speed: 0.,
        },
        home: [4.5, 0.5],
        body: None,
    });
    let mut contacts = 0;
    for _ in 0..90 {
        let seq = h.peers[i].send(Intent::Input(Input {
            active: true,
            axes: [1., 0., 0.],
            ..Default::default()
        }))?;
        h.wait(|h| h.peers[i].accepted(seq) == Some(true))?;
        contacts += h
            .runtime
            .core
            .simulation
            .body_contacts()
            .iter()
            .filter(|(a, b)| *a == BodyId::Creature(700) || *b == BodyId::Creature(700))
            .count();
    }
    let cow = &h.runtime.core.creatures().next().unwrap();
    let body = cow.body.as_ref().unwrap();
    require(
        contacts > 0
            && body.profile.mass == 350.
            && body.profile.size == [1.3, 1.4, 1.3]
            && body.position[0] > 3.,
        "Actual server Cow did not use original physical profile",
    )?;
    h.runtime.core.save()?;
    let loaded = Core::open(h.runtime.core.launch_config(), catalog())?;
    require(
        serde_json::to_value(&loaded.creatures().next().unwrap().body).unwrap()
            == serde_json::to_value(&cow.body).unwrap(),
        "Creature velocity/profile lost on reload",
    )?;
    reports.push(serde_json::json!({"transport":"TCP player + server Cow","original_mass":body.profile.mass,"original_size":body.profile.size,"contacts":contacts,"pushed_cow_x":body.position[0],"body_saved":true}));
    Ok(serde_json::json!(reports))
}
pub fn stance() -> Result<serde_json::Value, String> {
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let mut h = Harness::new()?;
        let i = h.add(tcp, None)?;
        let id = h.peers[i].id;
        for x in 2..=6 {
            for z in -1..=1 {
                h.runtime.core.edit(IVec3::new(x, 66, z), 3);
            }
        }
        let mut a = h.runtime.core.player(id).unwrap().saved();
        a.view.position = [0.5, 65. + sc_world::locomotion::EYE, 0.5];
        a.body = Some(sc_world::locomotion::Body {
            position: [0.5, 65., 0.5],
            standing: Some(3),
            ..Default::default()
        });
        h.runtime.core.put_player(a.view.id, a);
        for frame in 0..65 {
            let seq = h.peers[i].send(Intent::Input(Input {
                active: true,
                axes: [1., 0., 0.],
                toggle_crouch: frame == 30,
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[i].accepted(seq) == Some(true))?;
            if frame == 29 {
                require(
                    (h.runtime
                        .core
                        .player(id)
                        .unwrap()
                        .body
                        .as_ref()
                        .unwrap()
                        .position[0]
                        - 1.75)
                        .abs()
                        < 0.00002,
                    "Standing body entered one-metre tunnel",
                )?;
            }
            if frame == 36 {
                let before = h
                    .runtime
                    .core
                    .player(id)
                    .unwrap()
                    .body
                    .as_ref()
                    .unwrap()
                    .clone();
                require(
                    before.crouch > 0. && before.crouch < 0.8,
                    "Stance fixture did not capture a transition",
                )?;
                h.runtime.core.save()?;
                let c = Core::open(h.runtime.core.launch_config(), catalog())?;
                let after = c.player(id).unwrap().body.as_ref().unwrap();
                require(
                    after.crouch == before.crouch
                        && after.target_crouch == before.target_crouch
                        && after.position == before.position,
                    "Save lost partial stance transition",
                )?;
            }
        }
        let inside = h.runtime.core.player(id).unwrap().body.as_ref().unwrap();
        require(
            inside.position[0] > 3.
                && inside.position[0] < 6.
                && inside.crouch == 1.
                && (inside.height() - 0.885).abs() < 0.00002,
            "Crouched body did not enter one-metre tunnel",
        )?;
        let seq = h.peers[i].send(Intent::Input(Input {
            active: true,
            toggle_crouch: true,
            ..Default::default()
        }))?;
        h.wait(|h| h.peers[i].accepted(seq) == Some(true))?;
        for _ in 0..20 {
            let seq = h.peers[i].send(Intent::Input(Input {
                active: true,
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[i].accepted(seq) == Some(true))?;
        }
        let body = h.runtime.core.player(id).unwrap().body.as_ref().unwrap();
        require(
            body.crouch == 1. && body.target_crouch == 1. && body.crushed == 0.,
            "Low ceiling did not force re-crouch",
        )?;
        let replica = h.peers[i].you.as_ref().unwrap();
        require(
            replica.crouch == body.crouch
                && Vec3::from_array(replica.position).distance(body.eye_with_yaw(replica.yaw))
                    < 0.00002,
            "Client stance or eye height differs from server",
        )?;
        for _ in 0..90 {
            let seq = h.peers[i].send(Intent::Input(Input {
                active: true,
                axes: [1., 0., 0.],
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[i].accepted(seq) == Some(true))?;
        }
        require(
            h.runtime
                .core
                .player(id)
                .unwrap()
                .body
                .as_ref()
                .unwrap()
                .position[0]
                > 7.5,
            "Could not leave low tunnel",
        )?;
        let seq = h.peers[i].send(Intent::Input(Input {
            active: true,
            toggle_crouch: true,
            ..Default::default()
        }))?;
        h.wait(|h| h.peers[i].accepted(seq) == Some(true))?;
        for _ in 0..20 {
            let seq = h.peers[i].send(Intent::Input(Input {
                active: true,
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[i].accepted(seq) == Some(true))?;
        }
        require(
            h.runtime
                .core
                .player(id)
                .unwrap()
                .body
                .as_ref()
                .unwrap()
                .crouch
                == 0.,
            "Could not stand after leaving tunnel",
        )?;
        // Server-created cliff: the client supplies only normal movement and toggle intent.
        for x in 10..=20 {
            for z in -2..=2 {
                h.runtime.core.edit(IVec3::new(x, 64, z), 0);
            }
        }
        let mut a = h.runtime.core.player(id).unwrap().saved();
        a.view.position = [9.5, 65. + sc_world::locomotion::EYE, 0.5];
        a.body = Some(sc_world::locomotion::Body {
            position: [9.5, 65., 0.5],
            standing: Some(3),
            ..Default::default()
        });
        h.runtime.core.put_player(a.view.id, a);
        for frame in 0..60 {
            let seq = h.peers[i].send(Intent::Input(Input {
                active: true,
                axes: [1., 0., 0.],
                toggle_crouch: frame == 0,
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[i].accepted(seq) == Some(true))?;
        }
        let b = h.runtime.core.player(id).unwrap().body.as_ref().unwrap();
        require(
            (b.position[0] - 10.17).abs() < 0.00002 && (b.position[1] - 65.).abs() < 0.00002,
            "Authoritative crouch ledge guard failed",
        )?;
        // An unavoidable enclosure accumulates crushed time and authoritative damage.
        for x in 22..=25 {
            for y in 65..=67 {
                for z in -2..=2 {
                    h.runtime.core.edit(IVec3::new(x, y, z), 3);
                }
            }
        }
        let mut a = h.runtime.core.player(id).unwrap().saved();
        a.view.position = [23.5, 65. + sc_world::locomotion::EYE, 0.5];
        a.view.health = 1.;
        a.body = Some(sc_world::locomotion::Body {
            position: [23.5, 65., 0.5],
            standing: Some(3),
            ..Default::default()
        });
        h.runtime.core.put_player(a.view.id, a);
        for _ in 0..65 {
            let seq = h.peers[i].send(Intent::Input(Input {
                active: true,
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[i].accepted(seq) == Some(true))?;
        }
        let a = &h.runtime.core.player(id).unwrap();
        require(
            a.body.as_ref().unwrap().crushed > 2. && a.view.health <= 0.8,
            "Crushing did not affect server health",
        )?;
        reports.push(serde_json::json!({"transport":if tcp {"TCP"} else {"in-process"},"standing_blocked":true,"crouch_tunnel_passed":true,"low_roof_forces_crouch":true,"stands_after_exit":true,"camera_snapshot_matches":true,"partial_stance_saved":true,"cliff_guard":true,"crushing_damage":true}));
    }
    Ok(serde_json::json!(reports))
}
pub fn shapes() -> Result<serde_json::Value, String> {
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let mut h = Harness::new()?;
        let i = h.add(tcp, None)?;
        let id = h.peers[i].id;
        // Two original half-step stair profiles, then a two-metre-high landing.
        for z in -2..=2 {
            h.runtime.core.edit(IVec3::new(2, 65, z), 49 | (3 << 14));
            h.runtime.core.edit(IVec3::new(3, 65, z), 3);
            h.runtime.core.edit(IVec3::new(3, 66, z), 49 | (3 << 14));
            for x in 4..=10 {
                for y in 65..=66 {
                    h.runtime.core.edit(IVec3::new(x, y, z), 3);
                }
            }
        }
        let mut a = h.runtime.core.player(id).unwrap().saved();
        a.view.position = [0.5, 65. + sc_world::locomotion::EYE, 0.5];
        a.body = Some(sc_world::locomotion::Body {
            position: [0.5, 65., 0.5],
            velocity: [0.; 3],
            standing: Some(3),
            ..Default::default()
        });
        h.runtime.core.put_player(a.view.id, a);
        for _ in 0..65 {
            let seq = h.peers[i].send(Intent::Input(Input {
                active: true,
                axes: [1., 0., 0.],
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[i].accepted(seq) == Some(true))?;
        }
        let b = h.runtime.core.player(id).unwrap().body.as_ref().unwrap();
        require(
            b.position[0] > 4. && (b.position[1] - 67.).abs() < 0.00002 && b.standing.is_some(),
            "Authority did not walk up two metres of stairs without jumping",
        )?;
        // A top-face click merges two slabs into one full block, consuming exactly one item.
        let target = IVec3::new(12, 65, 0);
        h.runtime.core.edit(target, 52);
        let mut a = h.runtime.core.player(id).unwrap().saved();
        a.view.position = [10.5, 67. + sc_world::locomotion::EYE, 0.5];
        a.body = Some(sc_world::locomotion::Body {
            position: [10.5, 67., 0.5],
            velocity: [0.; 3],
            standing: Some(3),
            ..Default::default()
        });
        a.view.inventory.add(52, 2);
        assert!(a.view.inventory.equip(0, 52));
        h.runtime.core.put_player(a.view.id, a);
        let pitch = -((67. + sc_world::locomotion::EYE - 65.5) / 2.).atan();
        let request = Input {
            active: true,
            yaw: -std::f32::consts::FRAC_PI_2,
            pitch,
            use_item: true,
            target: Some(h.target(target)),
            ..Default::default()
        };
        let seq = h.peers[i].send(Intent::Input(request))?;
        h.wait(|h| h.peers[i].accepted(seq) == Some(true))?;
        require(
            h.runtime.core.simulation.terrain().value(target) == 4,
            "Authority did not merge slabs into sandstone",
        )?;
        require(
            h.runtime
                .core
                .player(id)
                .unwrap()
                .view
                .inventory
                .counts()
                .get(&52)
                == Some(&1),
            "Slab merge consumed the wrong item count",
        )?;
        // Corner changes on the z=0/-1 chunk seam receive independent revisions.
        let corner = IVec3::new(15, 70, 0);
        let front = corner + IVec3::NEG_Z;
        h.runtime.core.edit(corner, 49);
        h.runtime.core.edit(front, 49 | (1 << 14));
        let expected = 49 | (9 << 14);
        require(
            h.runtime.core.simulation.terrain().value(corner) == expected,
            "Stair outer corner failed across chunk boundary",
        )?;
        h.runtime.core.edit(front, 0);
        require(
            h.runtime.core.simulation.terrain().value(corner) == expected,
            "Original persistent corner shape was lost",
        )?;
        let revision = h.runtime.core.simulation.chunk_revisions()[&key(corner)];
        h.wait(|h| {
            h.peers[i]
                .chunks
                .get(&key(corner))
                .is_some_and(|c| c.revision == revision)
        })?;
        let mut replica = Terrain::new(42, true);
        replica.replica = true;
        apply_chunk(&mut replica, h.peers[i].chunks[&key(corner)].clone())?;
        require(
            replica.value(corner) == expected && replica.value(target) == 4,
            "Client lost packed slab/corner state",
        )?;
        h.runtime.core.save()?;
        let mut reloaded = Core::open(h.runtime.core.launch_config(), catalog())?;
        reloaded.simulation.terrain_mut().ensure(key(corner));
        require(
            reloaded.simulation.terrain().value(corner) == expected
                && reloaded.simulation.terrain().value(target) == 4,
            "Slab/corner state did not survive reload",
        )?;
        reports.push(serde_json::json!({"transport":if tcp {"TCP"} else {"in-process"},"walk_up_two_metres_without_jump":true,"slab_merge_single_consumption":true,"corner_across_chunk_seam":true,"packed_replica_matches":true,"saved_shape_state":true}));
    }
    Ok(serde_json::json!(reports))
}
fn lifecycle() -> Result<serde_json::Value, String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let c = core(dir.path(), true)?;
    let path = c.storage.save.clone();
    let runtime = Runtime::new(c, None, Arc::new(AtomicBool::new(false)), Some(3))?;
    sc_server::server::run(runtime, false)?;
    let stored: serde_json::Value =
        serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    require(
        stored["tick"] == 3 && stored["version"] == sc_sim::authority::SAVE_VERSION,
        "ServerApp did not save on graceful shutdown",
    )?;
    Ok(
        serde_json::json!({"real_headless_server_app":true,"fixed_ticks":3,"saved_on_exit":true,"clean_shutdown":true}),
    )
}
pub fn buckets() -> Result<serde_json::Value, String> {
    use sc_world::locomotion::{Body, EYE};
    fn request(h: &Harness, index: usize, point: Vec3, target: IVec3) -> Input {
        let eye = Vec3::from_array(
            h.runtime
                .core
                .player(h.peers[index].id)
                .unwrap()
                .view
                .position,
        );
        let d = point - eye;
        Input {
            active: true,
            use_item: true,
            yaw: (-d.x).atan2(-d.z),
            pitch: d.y.atan2(Vec3::new(d.x, 0., d.z).length()),
            target: Some(h.target(target)),
            ..Default::default()
        }
    }
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let mut h = Harness::new()?;
        h.runtime
            .core
            .simulation
            .set_catalog(Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?);
        let catalog = h.runtime.core.simulation.catalog().clone();
        for (&id, b) in &catalog.blocks {
            h.runtime.core.simulation.terrain_mut().collidable[id as usize] = b.collidable;
            h.runtime.core.simulation.terrain_mut().friction[id as usize] = b.friction;
            h.runtime.core.simulation.terrain_mut().ray_flags[id as usize] = b.ray_flags;
        }
        sc_validation::bucket_parity::prepare_course(&mut h.runtime.core)?;
        h.runtime
            .core
            .simulation
            .restore_players(Default::default())
            .unwrap();
        h.runtime.core.local_owner = None;
        let owner = h.add(tcp, None)?;
        let observer = h.add(!tcp, None)?;
        let id = h.peers[owner].id;
        let other = h.peers[observer].id;
        for (id, x, foot, z) in [(id, 0.5, 66., -1.5), (other, 8.5, 65., 0.5)] {
            let mut a = h.runtime.core.player(id).unwrap().saved();
            a.view.position = [x, foot + EYE, z];
            a.body = Some(Body {
                position: [x, foot, z],
                standing: Some(3),
                ..Default::default()
            });
            h.runtime.core.put_player(a.view.id, a);
        }
        h.runtime
            .core
            .simulation
            .configure_player(id, |actor| {
                actor.view.inventory.add(90, 1);
            })
            .unwrap();
        let ready = h.peers[observer].send(Intent::Input(Input::default()))?;
        h.wait(|h| h.peers[observer].accepted(ready) == Some(true))?;
        let source = IVec3::new(0, 65, -3);
        let input = request(&h, owner, source.as_vec3() + Vec3::splat(0.5), source);
        let stale = input.target.clone();
        let seq = h.peers[owner].send(Intent::Input(input))?;
        h.wait(|h| {
            h.peers[owner]
                .you
                .as_ref()
                .is_some_and(|p| p.inventory.item(0) == Some(91))
        })?;
        require(
            h.runtime.core.simulation.terrain().get(source) == 0,
            "Bucket did not remove source water",
        )?;
        require(
            h.runtime
                .core
                .player(id)
                .unwrap()
                .view
                .inventory
                .counts()
                .len()
                == 1
                && h.runtime
                    .core
                    .player(id)
                    .unwrap()
                    .view
                    .inventory
                    .counts()
                    .get(&91)
                    == Some(&1),
            "Gather did not swap exactly one bucket in the selected slot",
        )?;
        let revision = h.runtime.core.simulation.chunk_revisions()[&key(source)];
        h.wait(|h| {
            h.peers[observer]
                .chunks
                .get(&key(source))
                .is_some_and(|c| c.revision == revision)
        })?;
        let mut replica = Terrain::new(42, true);
        replica.replica = true;
        apply_chunk(&mut replica, h.peers[observer].chunks[&key(source)].clone())?;
        require(
            replica.get(source) == 0,
            "Observer retained gathered source",
        )?;
        let replay_tick = h.peers[owner].tick;
        h.peers[owner].io.send(&ClientMessage::Command {
            sequence: seq,
            tick: replay_tick,
            intent: Intent::Input(Input {
                active: true,
                use_item: true,
                target: stale.clone(),
                ..Default::default()
            }),
        })?;
        h.wait(|h| h.peers[owner].accepted(seq) == Some(false))?;
        let mut stale_request = request(&h, owner, Vec3::new(0.5, 65., -2.5), source - IVec3::Y);
        stale_request.target = stale;
        let stale_seq = h.peers[owner].send(Intent::Input(stale_request))?;
        h.wait(|h| h.peers[owner].accepted(stale_seq) == Some(true))?;
        require(
            h.runtime.core.simulation.terrain().get(source) == 0
                && h.runtime.core.player(id).unwrap().view.inventory.item(0) == Some(91),
            "Stale observation poured/consumed a bucket",
        )?;
        h.runtime.core.save()?;
        let mut restored = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        restored
            .simulation
            .restore_connections(h.runtime.core.simulation.connected())
            .unwrap();
        restored.simulation.terrain_mut().ensure(key(source));
        require(
            restored.player(id).unwrap().view.inventory.item(0) == Some(91)
                && restored.simulation.terrain().get(source) == 0,
            "Filled bucket/source did not survive save",
        )?;
        h.runtime.core = restored;
        let input = request(&h, owner, Vec3::new(0.5, 65., -2.5), source - IVec3::Y);
        let poured = h.peers[owner].send(Intent::Input(input))?;
        h.wait(|h| h.peers[owner].accepted(poured) == Some(true))?;
        require(
            h.runtime.core.simulation.terrain().get(source) == 18
                && h.runtime.core.player(id).unwrap().view.inventory.item(0) == Some(90),
            "Saved filled bucket did not pour through normal input",
        )?;
        let revision = h.runtime.core.simulation.chunk_revisions()[&key(source)];
        h.wait(|h| {
            h.peers[observer]
                .chunks
                .get(&key(source))
                .is_some_and(|c| c.revision == revision)
        })?;
        apply_chunk(&mut replica, h.peers[observer].chunks[&key(source)].clone())?;
        require(
            replica.get(source) == 18,
            "Observer did not receive poured source",
        )?;
        // Two real peers race for one source with legal empty buckets.
        let mut a = h.runtime.core.player(other).unwrap().saved();
        a.view.position = [1.5, 66. + EYE, -1.5];
        a.body = Some(Body {
            position: [1.5, 66., -1.5],
            standing: Some(3),
            ..Default::default()
        });
        a.view.inventory.add(90, 1);
        h.runtime.core.put_player(a.view.id, a);
        let first = request(&h, owner, source.as_vec3() + Vec3::splat(0.5), source);
        let second = request(&h, observer, source.as_vec3() + Vec3::splat(0.5), source);
        let first = h.peers[owner].send(Intent::Input(first))?;
        let second = h.peers[observer].send(Intent::Input(second))?;
        h.wait(|h| {
            h.peers[owner].accepted(first) == Some(true)
                && h.peers[observer].accepted(second) == Some(true)
        })?;
        let count = |item| {
            [id, other]
                .iter()
                .map(|id| {
                    h.runtime
                        .core
                        .player(*id)
                        .unwrap()
                        .view
                        .inventory
                        .counts()
                        .get(&item)
                        .copied()
                        .unwrap_or(0)
                })
                .sum::<u32>()
        };
        require(
            count(91) == 1
                && count(90) == 1
                && h.runtime.core.simulation.terrain().get(source) == 0,
            "Concurrent gathering duplicated water or consumed both buckets",
        )?;
        reports.push(serde_json::json!({"transport":if tcp {"TCP"}else{"in-process"},"gather_source":true,"same_quick_slot":true,"observer_gather_and_pour":true,"replay_rejected":true,"stale_observation_no_mutation":true,"saved_filled_bucket_pours":true,"concurrent_single_source":true}));
    }
    Ok(serde_json::json!(reports))
}
pub fn pickables() -> Result<serde_json::Value, String> {
    use sc_world::locomotion::{Body, EYE};
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let mut h = Harness::new()?;
        h.runtime
            .core
            .simulation
            .set_catalog(Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?);
        let catalog = h.runtime.core.simulation.catalog().clone();
        for (&id, b) in &catalog.blocks {
            h.runtime.core.simulation.terrain_mut().collidable[id as usize] = b.collidable;
            h.runtime.core.simulation.terrain_mut().ray_flags[id as usize] = b.ray_flags;
        }
        sc_validation::movement_parity::prepare_course(&mut h.runtime.core);
        h.runtime.core.simulation.time_mut().elapsed = 0.;
        for x in -8..=12 {
            for z in -8..=8 {
                h.runtime.core.edit(IVec3::new(x, 64, z), 3);
                for y in 65..=72 {
                    h.runtime.core.edit(IVec3::new(x, y, z), 0);
                }
            }
        }
        let owner = h.add(tcp, None)?;
        let observer = h.add(!tcp, None)?;
        let id = h.peers[owner].id;
        let other = h.peers[observer].id;
        for (id, x) in [(id, 0.5), (other, 4.5)] {
            let mut a = h.runtime.core.player(id).unwrap().saved();
            a.view.position = [x, 65. + EYE, 0.5];
            a.body = Some(Body {
                position: [x, 65., 0.5],
                standing: Some(3),
                ..Default::default()
            });
            h.runtime.core.put_player(a.view.id, a);
        }
        let ready = h.peers[observer].send(Intent::Input(Input::default()))?;
        h.wait(|h| h.peers[observer].accepted(ready) == Some(true))?;
        let block = IVec3::new(0, 66, -2);
        h.runtime.core.edit(block, 2);
        for _ in 0..600 {
            let observed = h.target(block);
            let seq = h.peers[owner].send(Intent::Input(Input {
                active: true,
                dig: true,
                yaw: 0.,
                target: Some(observed),
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[owner].accepted(seq) == Some(true))?;
            if h.runtime.core.simulation.terrain().get(block) == 0 {
                break;
            }
        }
        require(
            h.runtime.core.simulation.terrain().get(block) == 0,
            "Normal mining did not destroy dirt",
        )?;
        require(
            h.runtime.core.simulation.pickable_count() == 1
                && h.runtime.core.simulation.pickable_snapshot().items[0].value == 2
                && h.runtime
                    .core
                    .player(id)
                    .unwrap()
                    .view
                    .inventory
                    .counts()
                    .is_empty(),
            "Mining did not create a separate server-owned drop",
        )?;
        let drop_id = h.runtime.core.simulation.pickable_snapshot().items[0].id;
        h.wait(|h| {
            h.peers[observer]
                .pickables
                .iter()
                .any(|p| p.id == drop_id && p.value == 2)
        })?;
        for _ in 0..35 {
            let seq = h.peers[owner].send(Intent::Input(Input {
                active: true,
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[owner].accepted(seq) == Some(true))?;
        }
        require(
            h.runtime
                .core
                .simulation
                .pickables()
                .any(|p| p.id == drop_id && p.position[1] < 65.1),
            "Mined drop did not fall and bounce on the floor",
        )?;
        h.runtime.core.save()?;
        let mut restored = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        restored
            .simulation
            .restore_connections(h.runtime.core.simulation.connected())
            .unwrap();
        for _ in 0..90 {
            for core in [&mut h.runtime.core, &mut restored] {
                for id in [id, other] {
                    core.command(
                        id,
                        core.player(id).unwrap().view.acknowledged + 1,
                        core.tick(),
                        Intent::Input(Input {
                            active: true,
                            ..Default::default()
                        }),
                    )?;
                }
                core.step();
            }
            require(
                h.runtime.core.simulation.time().elapsed.to_bits()
                    == restored.simulation.time().elapsed.to_bits()
                    && serde_json::to_value(h.runtime.core.simulation.pickable_snapshot()).unwrap()
                        == serde_json::to_value(restored.simulation.pickable_snapshot()).unwrap(),
                "Pickable state/RNG diverged after reload",
            )?;
        }
        h.runtime.core = restored;
        for p in &mut h.peers {
            p.seq = h.runtime.core.player(p.id).unwrap().view.acknowledged;
            p.tick = h.runtime.core.tick();
        }
        let drop_pos = h
            .runtime
            .core
            .simulation
            .pickables()
            .find(|p| p.id == drop_id)
            .unwrap()
            .position;
        for (id, x) in [(id, drop_pos[0] - 0.25), (other, drop_pos[0] + 0.25)] {
            let mut a = h.runtime.core.player(id).unwrap().saved();
            a.view.position = [x, 65. + EYE, drop_pos[2] + 1.];
            a.body = Some(Body {
                position: [x, 65., drop_pos[2] + 1.],
                standing: Some(3),
                ..Default::default()
            });
            h.runtime.core.put_player(a.view.id, a);
        }
        for i in [owner, observer] {
            h.peers[i].send(Intent::Input(Input {
                active: true,
                ..Default::default()
            }))?;
        }
        h.wait(|h| {
            h.runtime
                .core
                .simulation
                .pickables()
                .all(|p| p.id != drop_id)
        })?;
        let total = [id, other]
            .iter()
            .map(|id| {
                h.runtime
                    .core
                    .player(*id)
                    .unwrap()
                    .view
                    .inventory
                    .counts()
                    .get(&2)
                    .copied()
                    .unwrap_or(0)
            })
            .sum::<u32>();
        require(total == 1, "Two real peers duplicated a collected item")?;
        h.wait(|h| {
            h.peers[owner].pickables.iter().all(|p| p.id != drop_id)
                && h.peers[observer].pickables.iter().all(|p| p.id != drop_id)
        })?;
        h.runtime.core.configure_player(other, |actor| {
            actor.view.position = [10.5, 65. + EYE, 0.5];
            actor.body = None;
        });
        let pos = h
            .runtime
            .core
            .player(id)
            .unwrap()
            .body
            .as_ref()
            .unwrap()
            .position;
        h.runtime.core.simulation.add_pickable(
            248,
            4,
            [pos[0], 65.75, pos[2]],
            Some([0.; 3]),
            None,
            h.runtime.core.simulation.time().elapsed,
        );
        let initial = h.runtime.core.player(id).unwrap().view.level;
        for _ in 0..20 {
            let seq = h.peers[owner].send(Intent::Input(Input {
                active: true,
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[owner].accepted(seq) == Some(true))?;
        }
        require(
            (h.runtime.core.player(id).unwrap().view.level - (initial + 0.044)).abs() < 0.000001,
            "Experience pickup did not apply original level increments",
        )?;
        h.runtime.core.save()?;
        let loaded = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        require(
            loaded.player(id).unwrap().view.level == h.runtime.core.player(id).unwrap().view.level,
            "Collected experience did not survive save",
        )?;
        let mut incomplete: serde_json::Value = serde_json::from_slice(
            &std::fs::read(&h.runtime.core.storage.save).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        incomplete.as_object_mut().unwrap().remove("pickables");
        let mut config = h.runtime.core.launch_config();
        config.save = config.save.with_file_name("missing-pickables.server.json");
        let bytes = serde_json::to_vec(&incomplete).map_err(|e| e.to_string())?;
        std::fs::write(&config.save, &bytes).map_err(|e| e.to_string())?;
        require(
            matches!(Core::open(config.clone(), catalog), Err(error) if error.contains("missing field `pickables`"))
                && std::fs::read(&config.save).map_err(|e| e.to_string())? == bytes,
            "Save without pickable state must be rejected and preserved",
        )?;
        reports.push(serde_json::json!({"transport":if tcp{"TCP"}else{"in-process"},"normal_mining_spawns_entity":true,"observer_receives_drop":true,"falls_and_bounces":true,"reload_continuation_ticks":90,"complete_state_and_rng_equal":true,"single_collection_for_two_peers":true,"collection_removal_replicates":true,"experience_and_save":true,"missing_pickables_rejected":true}));
    }
    Ok(serde_json::json!(reports))
}
pub fn drop_overrides() -> Result<serde_json::Value, String> {
    use sc_world::locomotion::{Body, EYE};
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let mut h = Harness::new()?;
        h.runtime
            .core
            .simulation
            .set_catalog(Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?);
        let catalog = h.runtime.core.simulation.catalog().clone();
        for (&id, b) in &catalog.blocks {
            h.runtime.core.simulation.terrain_mut().collidable[id as usize] = b.collidable;
            h.runtime.core.simulation.terrain_mut().ray_flags[id as usize] = b.ray_flags;
        }
        sc_validation::movement_parity::prepare_course(&mut h.runtime.core);
        let peer = h.add(tcp, None)?;
        let observer = h.add(!tcp, None)?;
        let id = h.peers[peer].id;
        let other = h.peers[observer].id;
        for (id, x) in [(id, 0.5), (other, 7.5)] {
            let mut a = h.runtime.core.player(id).unwrap().saved();
            a.view.position = [x, 65. + EYE, 0.5];
            a.body = Some(Body {
                position: [x, 65., 0.5],
                standing: Some(3),
                ..Default::default()
            });
            a.view.inventory = Default::default();
            h.runtime.core.put_player(a.view.id, a);
        }
        let ready = h.peers[observer].send(Intent::Input(Input::default()))?;
        h.wait(|h| h.peers[observer].accepted(ready) == Some(true))?;
        let cell = IVec3::new(0, 66, -2);
        h.runtime.core.edit(cell - IVec3::Y, 8);
        let mut multiple = false;
        for _ in 0..8 {
            h.runtime.core.simulation.clear_pickable_items();
            h.runtime.core.edit(cell, 204 | (2 << 14));
            for _ in 0..100 {
                let target = h.target(cell);
                let sequence = h.peers[peer].send(Intent::Input(Input {
                    active: true,
                    dig: true,
                    yaw: 0.,
                    target: Some(target),
                    ..Default::default()
                }))?;
                h.wait(|h| h.peers[peer].accepted(sequence) == Some(true))?;
                if h.runtime.core.simulation.terrain().get(cell) == 0 {
                    break;
                }
            }
            require(
                h.runtime.core.simulation.terrain().get(cell) == 0,
                "Normal input did not harvest mature cotton",
            )?;
            let drops = &h.runtime.core.simulation.pickable_snapshot().items;
            require(
                drops.iter().all(|p| matches!(p.value, 98477 | 205 | 248))
                    && drops.iter().filter(|p| p.value == 98477).count() == 1
                    && (1..=2).contains(&drops.iter().filter(|p| p.value == 205).count()),
                "Cotton override did not produce seeds/lint/XP",
            )?;
            multiple |= drops.iter().any(|p| p.value == 98477 && p.count == 2);
            let expected: Vec<_> = drops.iter().map(|p| (p.id, p.value, p.count)).collect();
            h.wait(|h| {
                expected.iter().all(|&(id, value, count)| {
                    h.peers[observer]
                        .pickables
                        .iter()
                        .any(|p| (p.id, p.value, p.count) == (id, value, count))
                })
            })?;
        }
        require(
            multiple,
            "Cotton multi-count seed stack was never exercised",
        )?;
        h.runtime.core.save()?;
        let mut restored = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        for _ in 0..16 {
            for value in [204 | (2 << 14), 13, 258 | (3 << 14), 133 | (2047 << 14)] {
                let current = &mut h.runtime.core;
                let a = current.simulation.terrain_drop_values(value, 0, 0);
                let b = restored.simulation.terrain_drop_values(value, 0, 0);
                require(
                    a == b
                        && serde_json::to_value(current.simulation.spread_state()).unwrap()
                            == serde_json::to_value(restored.simulation.spread_state()).unwrap(),
                    "Shared block/leaf RNG or drops diverged after save",
                )?;
            }
        }
        reports.push(serde_json::json!({"transport":if tcp{"TCP"}else{"in-process"},"normal_input_harvests":8,"cotton_seeds_lint_xp":true,"multi_count_seed_entity":true,"observer_values_and_counts_match":true,"reload_continuation_operations":64,"complete_shared_rng_state_equal":true}));
    }
    Ok(serde_json::json!(reports))
}
fn inventory_command(
    h: &mut Harness,
    peer: usize,
    intent: Intent,
    accepted: bool,
) -> Result<(), String> {
    let sequence = h.peers[peer].send(intent)?;
    h.wait(|h| h.peers[peer].accepted(sequence).is_some())?;
    if h.peers[peer].accepted(sequence) != Some(accepted) {
        let reason = h.peers[peer]
            .results
            .iter()
            .rev()
            .find(|r| r.0 == sequence)
            .map(|r| r.2.as_str())
            .unwrap_or("missing result");
        return Err(format!("Unexpected inventory command result: {reason}"));
    }
    Ok(())
}
pub fn inventory() -> Result<serde_json::Value, String> {
    use sc_world::{
        inventory::{Inventory, Slot},
        item_damage,
    };
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let mut c = core(dir.path(), true)?;
        let (id, token) = c.join("Inventory".into(), None)?;
        let (other, observer_token) = c.join("Inventory observer".into(), None)?;
        c.simulation
            .configure_player(other, |actor| {
                actor.view.position[0] = 4.5;
            })
            .unwrap();
        {
            let mut a = c.player(id).unwrap().saved();
            a.view.yaw = 0.;
            a.view.pitch = 0.;
            a.view.position = [0.5, 65. + sc_world::locomotion::EYE, 0.5];
            // Durability fixture starts eligible for its stone axe. Low-level
            // tool denial is covered independently by actual source samples.
            a.view.level = sc_world::miner::profiles()[&29].level as f32;
            c.put_player(a.view.id, a);
        }
        let max = sc_world::pickables::properties(9).max_stack;
        let mut fixture_player = c.player(id).unwrap().saved();
        let inv = &mut fixture_player.view.inventory;
        inv.add_slot(0, 9, 5);
        inv.add_slot(1, 3, 12);
        inv.add_slot(2, 9, max - 1);
        inv.add_slot(6, item_damage::set(29, 39), 1);
        c.put_player(fixture_player.view.id, fixture_player);
        c.disconnect(id);
        c.disconnect(other);
        let runtime = Runtime::new(
            c,
            Some("127.0.0.1:0".parse().unwrap()),
            Arc::new(AtomicBool::new(false)),
            None,
        )?;
        let mut h = Harness {
            runtime,
            peers: Vec::new(),
            _dir: dir,
        };
        let peer = h.add(tcp, Some(token))?;
        let observer = h.add(!tcp, Some(observer_token))?;
        let move_intent =
            |inv: &Inventory, from: u8, to: u8, single, split| Intent::InventoryMove {
                from,
                to,
                source: inv.slot(from as usize),
                target: inv.slot(to as usize),
                single,
                split,
            };
        let request = move_intent(
            h.runtime.core.player(id).unwrap().view.inventory,
            0,
            2,
            false,
            false,
        );
        inventory_command(&mut h, peer, request.clone(), true)?;
        require(
            h.runtime
                .core
                .player(id)
                .unwrap()
                .view
                .inventory
                .slot(0)
                .count
                == 4
                && h.runtime
                    .core
                    .player(id)
                    .unwrap()
                    .view
                    .inventory
                    .slot(2)
                    .count
                    == max,
            "Stack merge lost items",
        )?;
        let before = h.runtime.core.player(id).unwrap().view.inventory.clone();
        inventory_command(&mut h, peer, request, false)?;
        require(
            *h.runtime.core.player(id).unwrap().view.inventory == before,
            "Stale drag mutated inventory",
        )?;
        let request = move_intent(&before, 0, 10, true, true);
        inventory_command(&mut h, peer, request, true)?;
        require(
            h.runtime.core.player(id).unwrap().view.inventory.slot(10)
                == Slot { value: 9, count: 1 },
            "Split click not single",
        )?;
        let before = h.runtime.core.player(id).unwrap().view.inventory.clone();
        let request = move_intent(&before, 1, 0, true, false);
        inventory_command(&mut h, peer, request, false)?;
        require(
            *h.runtime.core.player(id).unwrap().view.inventory == before,
            "Single drag swapped a partial stack",
        )?;
        let request = move_intent(&before, 1, 0, false, false);
        inventory_command(&mut h, peer, request, true)?;
        let inv = &h.runtime.core.player(id).unwrap().view.inventory;
        require(
            inv.slot(0)
                == Slot {
                    value: 3,
                    count: 12,
                }
                && inv.slot(1) == Slot { value: 9, count: 3 },
            "Whole stack swap differs",
        )?;
        let expected = inv.slot(0);
        inventory_command(&mut h, observer, Intent::Input(Input::default()), true)?;
        inventory_command(&mut h, peer, Intent::Input(Input::default()), true)?;
        inventory_command(&mut h, peer, Intent::Drop { slot: 0, expected }, true)?;
        let drop = h
            .runtime
            .core
            .simulation
            .pickables()
            .last()
            .ok_or("Drop entity missing")?;
        require(
            drop.count == 12
                && drop.value == 3
                && drop.velocity == [0., 0., -8.]
                && (drop.position[1] - (65. + 1.77 * 0.66)).abs() < 0.00001
                && h.runtime
                    .core
                    .player(id)
                    .unwrap()
                    .view
                    .inventory
                    .slot(0)
                    .count
                    == 0,
            "Q drop differs from original whole-stack throw",
        )?;
        let drop_id = drop.id;
        h.wait(|h| h.peers[observer].pickables.iter().any(|p| p.id == drop_id))?;
        inventory_command(&mut h, peer, Intent::Drop { slot: 0, expected }, false)?;
        // Mine through normal local/TCP inputs with a worn stone axe in the seventh slot.
        let block = IVec3::new(0, 66, -2);
        h.runtime.core.edit(block, 3);
        let target = h.target(block);
        inventory_command(
            &mut h,
            peer,
            Intent::Input(Input {
                selected: 6,
                active: true,
                dig: true,
                yaw: 0.,
                pitch: 0.,
                target: Some(target),
                ..Default::default()
            }),
            true,
        )?;
        h.wait(|h| h.runtime.core.simulation.terrain().get(block) == 0)?;
        let inv = &h.runtime.core.player(id).unwrap().view.inventory;
        require(
            item_damage::get(inv.slot(6).value) == 40 && inv.slot(6).count == 1,
            "Tool broke at Durability rather than after it",
        )?;
        h.runtime.core.save()?;
        let config = h.runtime.core.launch_config();
        let restored = Core::open(config.clone(), catalog())?;
        require(
            restored.player(id).unwrap().view.inventory
                == h.runtime.core.player(id).unwrap().view.inventory,
            "Slots/durability changed on reload",
        )?;
        h.runtime.core.edit(block, 3);
        let target = h.target(block);
        inventory_command(
            &mut h,
            peer,
            Intent::Input(Input {
                selected: 6,
                active: true,
                dig: true,
                yaw: 0.,
                pitch: 0.,
                target: Some(target),
                ..Default::default()
            }),
            true,
        )?;
        h.wait(|h| h.runtime.core.simulation.terrain().get(block) == 0)?;
        require(
            h.runtime
                .core
                .player(id)
                .unwrap()
                .view
                .inventory
                .slot(6)
                .count
                == 0,
            "Second normal dig did not break worn tool",
        )?;
        inventory_command(&mut h, peer, Intent::Input(Input::default()), true)?;
        // A full inventory must reject a craft atomically when its output cannot fit.
        let mut a = h.runtime.core.player(id).unwrap().saved();
        a.view.inventory = Inventory::default();
        for i in 0..26 {
            a.view.inventory.add_slot(i, 9, max);
        }
        h.runtime.core.put_player(a.view.id, a);
        let request = container_intent(&h.runtime.core, id, None, 0, 26, true, false);
        inventory_command(&mut h, peer, request, true)?;
        let before = h.runtime.core.player(id).unwrap().view.inventory.clone();
        let table_before = h
            .runtime
            .core
            .player(id)
            .unwrap()
            .view
            .personal_crafting
            .clone();
        let request = container_intent(&h.runtime.core, id, None, 35, 0, false, false);
        inventory_command(&mut h, peer, request, false)?;
        require(
            *h.runtime.core.player(id).unwrap().view.inventory == before
                && *h.runtime.core.player(id).unwrap().view.personal_crafting == table_before,
            "Full result transfer consumed staged ingredients",
        )?;
        h.runtime.core.save()?;
        let reloaded = Core::open(config, catalog())?;
        require(
            *reloaded.player(id).unwrap().view.inventory == before,
            "Inventory changed after reopening its save",
        )?;
        reports.push(serde_json::json!({"transport":if tcp{"TCP"}else{"in-process"},"merge_split_swap":true,"stale_slot_rejected":true,"single_drag_cannot_swap_partial_stack":true,"whole_stack_Q_drop_and_observer":true,"tool_boundary_and_save":true,"craft_output_capacity_without_consumption":true,"inventory_slots_survive_reload":true}));
    }
    Ok(serde_json::json!(reports))
}
pub fn creative() -> Result<serde_json::Value, String> {
    use sc_world::{
        creative,
        inventory::Slot,
    };
    let mut reports = Vec::new();
    let library = |value: u32| {
        creative::catalog()
            .entries
            .iter()
            .position(|e| e.value == value)
            .unwrap()
            + 26
    };
    for tcp in [false, true] {
        let mut h = Harness::new()?;
        h.runtime.core.simulation.set_survival(false);
        let owner = h.add(tcp, None)?;
        let other = h.add(!tcp, None)?;
        inventory_command(&mut h, other, Intent::Input(Input::default()), true)?;
        let id = h.peers[owner].id;
        let move_intent = |h: &Harness, from: usize, to: usize, single: bool| {
            let inv = &h.runtime.core.player(id).unwrap().view.inventory;
            Intent::CreativeMove {
                from: from as u16,
                to: to as u16,
                source: inv.slot(from),
                target: inv.slot(to),
                single,
                split: false,
            }
        };
        require(
            h.peers[owner].you.as_ref().unwrap().inventory.creative
                && h.peers[owner]
                    .you
                    .as_ref()
                    .unwrap()
                    .inventory
                    .counts()
                    .is_empty(),
            "Creative starts with empty original open slots",
        )?;
        let wood = library(9);
        let forged = Intent::CreativeMove {
            from: wood as u16,
            to: 0,
            source: Slot {
                value: 3,
                count: 9999,
            },
            target: Slot::default(),
            single: false,
            split: false,
        };
        inventory_command(&mut h, owner, forged, false)?;
        let intent = move_intent(&h, wood, 0, false);
        let stale = intent.clone();
        inventory_command(&mut h, owner, intent, true)?;
        inventory_command(&mut h, owner, stale, false)?;
        let intent = move_intent(&h, 0, 1, true);
        inventory_command(&mut h, owner, intent, true)?;
        require(
            h.runtime
                .core
                .player(id)
                .unwrap()
                .view
                .inventory
                .slot(0)
                .count
                == 9999
                && h.runtime
                    .core
                    .player(id)
                    .unwrap()
                    .view
                    .inventory
                    .slot(1)
                    .count
                    == 9999,
            "Single-item creative transfer must keep source",
        )?;
        let intent = move_intent(&h, 1, 2, false);
        inventory_command(&mut h, owner, intent, true)?;
        require(
            h.runtime
                .core
                .player(id)
                .unwrap()
                .view
                .inventory
                .slot(1)
                .count
                == 0,
            "Whole-stack creative transfer must clear source",
        )?;
        let intent = move_intent(&h, 2, wood, false);
        inventory_command(&mut h, owner, intent, true)?;
        require(
            h.runtime
                .core
                .player(id)
                .unwrap()
                .view
                .inventory
                .slot(2)
                .count
                == 0,
            "Dragging into catalog must dispose item",
        )?;
        // The final variant index is beyond the former u8 wire address range.
        let last = creative::catalog().entries.len() + 25;
        let intent = move_intent(&h, last, 9, false);
        inventory_command(&mut h, owner, intent, true)?;
        require(
            h.runtime
                .core
                .player(id)
                .unwrap()
                .view
                .inventory
                .slot(9)
                .value
                == creative::catalog().entries.last().unwrap().value,
            "Catalog data bits or wide slot index lost",
        )?;
        inventory_command(
            &mut h,
            owner,
            Intent::CreativePage {
                category: 11,
                page: 500,
            },
            true,
        )?;
        inventory_command(
            &mut h,
            owner,
            Intent::CreativePage {
                category: 11,
                page: 1,
            },
            true,
        )?;
        require(
            h.runtime.core.player(id).unwrap().view.inventory.page == 1,
            "Creative page did not persist",
        )?;
        // Normal production input places the chosen item, with no fixed preset fallback.
        inventory_command(
            &mut h,
            owner,
            Intent::Input(Input {
                active: true,
                ..Default::default()
            }),
            true,
        )?;
        let eye = Vec3::from_array(h.runtime.core.player(id).unwrap().view.position);
        let pitch = -0.65f32;
        let dir = bevy::math::Quat::from_rotation_x(pitch) * Vec3::NEG_Z;
        let hit = sc_world::raycast::cast(
            h.runtime.core.simulation.terrain(),
            eye,
            dir,
            sc_world::raycast::Mode::Interaction,
            8.,
        )
        .ok_or("Creative fixture ray missed")?;
        let destination = hit.adjacent;
        let target = h.target(hit.cell);
        inventory_command(
            &mut h,
            owner,
            Intent::Input(Input {
                active: true,
                use_item: true,
                selected: 0,
                pitch,
                target: Some(target),
                ..Default::default()
            }),
            true,
        )?;
        h.wait(|h| h.runtime.core.simulation.terrain().get(destination) == 9).map_err(|e|format!("{e}: creative placement at {destination:?}, eye {eye:?}, hit {:?}, now {:?}, value {}",hit.cell,h.runtime.core.player(id).unwrap().view.position,h.runtime.core.simulation.terrain().value(destination)))?;
        require(
            h.runtime
                .core
                .player(id)
                .unwrap()
                .view
                .inventory
                .slot(0)
                .count
                == 9999,
            "Creative placement consumed its infinite source",
        )?;
        h.wait(|h| {
            h.peers[other]
                .chunks
                .get(&key(destination))
                .is_some_and(|c| {
                    let mut replica = Terrain::new(42, true);
                    apply_chunk(&mut replica, c.clone()).unwrap();
                    replica.get(destination) == 9
                })
        })
        .map_err(|e| format!("{e}: creative observer placement"))?;
        let expected = h.runtime.core.player(id).unwrap().view.inventory.slot(0);
        inventory_command(&mut h, owner, Intent::Drop { slot: 0, expected }, true)?;
        require(
            h.runtime
                .core
                .player(id)
                .unwrap()
                .view
                .inventory
                .slot(0)
                .count
                == 0,
            "Creative whole-stack drop must clear the open slot",
        )?;
        h.wait(|h| {
            h.peers[other]
                .pickables
                .iter()
                .any(|p| p.value == 9 && p.count == 1)
        })?;
        h.runtime.core.save()?;
        let config = h.runtime.core.launch_config();
        let restored = Core::open(config.clone(), catalog())?;
        require(
            restored.player(id).unwrap().view.inventory
                == h.runtime.core.player(id).unwrap().view.inventory,
            "Creative toolbar/category/page changed on reload",
        )?;
        inventory_command(
            &mut h,
            owner,
            Intent::CreativePage {
                category: 15,
                page: 500,
            },
            true,
        )?;
        require(
            h.runtime.core.player(id).unwrap().view.inventory.page == 0,
            "Category switch must reset page",
        )?;
        let mut survival = Harness::new()?;
        let survival_owner = survival.add(tcp, None)?;
        let intent = Intent::CreativeMove {
            from: wood as u16,
            to: 3,
            source: Slot {
                value: 9,
                count: 9999,
            },
            target: Slot::default(),
            single: false,
            split: false,
        };
        inventory_command(&mut survival, survival_owner, intent, false)?;
        inventory_command(
            &mut survival,
            survival_owner,
            Intent::CreativePage {
                category: 0,
                page: 0,
            },
            false,
        )?;
        reports.push(serde_json::json!({"transport":if tcp{"TCP"}else{"in-process"},"empty_original_toolbar":true,"catalog_1596_values_and_wide_indices":true,"single_copy_whole_move_and_catalog_disposal":true,"forged_and_stale_slots_rejected":true,"normal_input_placement_and_observer":true,"infinite_placement_source":true,"toolbar_category_page_save":true,"category_change_resets_page":true,"survival_rejects_creative_requests":true}));
    }
    Ok(serde_json::json!(reports))
}
pub fn crafting() -> Result<serde_json::Value, String> {
    use sc_world::{
        crafting_table::Table,
        inventory::Inventory,
        locomotion::EYE,
    };
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let mut h = Harness::new()?;
        h.runtime
            .core
            .simulation
            .set_catalog(Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?);
        sc_validation::movement_parity::prepare_course(&mut h.runtime.core);
        for x in -4..=5 {
            for z in -5..=3 {
                h.runtime.core.edit(IVec3::new(x, 64, z), 3);
                for y in 65..=70 {
                    h.runtime.core.edit(IVec3::new(x, y, z), 0);
                }
            }
        }
        let owner = h.add(tcp, None)?;
        let other = h.add(!tcp, None)?;
        let id = h.peers[owner].id;
        let other_id = h.peers[other].id;
        for (who, x) in [(id, 0.5), (other_id, 2.5)] {
            let mut a = h.runtime.core.player(who).unwrap().saved();
            a.view.position = [x, 65. + EYE, 0.5];
            a.view.yaw = 0.;
            a.view.pitch = 0.;
            a.body = None;
            a.view.inventory = Inventory::default();
            a.view.personal_crafting = Table::default();
            h.runtime.core.put_player(a.view.id, a);
        }
        h.runtime
            .core
            .simulation
            .configure_player(id, |actor| {
                actor.view.inventory.add(9, 3);
            })
            .unwrap();
        let stage = container_intent(&h.runtime.core, id, None, 0, 26, false, false);
        inventory_command(&mut h, owner, stage.clone(), true)?;
        inventory_command(&mut h, owner, stage, false)?;
        require(
            h.runtime
                .core
                .player(id)
                .unwrap()
                .view
                .personal_crafting
                .slot(4)
                .count
                == 12,
            "Personal output must represent all three batches",
        )?;
        let before = h
            .runtime
            .core
            .player(id)
            .unwrap()
            .view
            .personal_crafting
            .clone();
        let request = container_intent(&h.runtime.core, id, None, 35, 0, true, false);
        inventory_command(&mut h, owner, request, true)?;
        require(
            *h.runtime.core.player(id).unwrap().view.personal_crafting == before,
            "Single result drag consumed a four-item batch",
        )?;
        h.runtime
            .core
            .simulation
            .configure_player(id, |actor| {
                actor.view.inventory.add_slot(0, 21, 37);
            })
            .unwrap();
        let request = container_intent(&h.runtime.core, id, None, 35, 0, false, false);
        inventory_command(&mut h, owner, request, true)?;
        require(
            *h.runtime.core.player(id).unwrap().view.personal_crafting == before
                && h.runtime
                    .core
                    .player(id)
                    .unwrap()
                    .view
                    .inventory
                    .slot(0)
                    .count
                    == 37,
            "Sub-batch capacity must consume no ingredients",
        )?;
        h.runtime
            .core
            .simulation
            .configure_player(id, |actor| {
                actor.view.inventory.remove_slot(0, 1);
            })
            .unwrap();
        let request = container_intent(&h.runtime.core, id, None, 35, 0, false, false);
        inventory_command(&mut h, owner, request, true)?;
        require(
            h.runtime
                .core
                .player(id)
                .unwrap()
                .view
                .personal_crafting
                .slot(0)
                .count
                == 2
                && h.runtime
                    .core
                    .player(id)
                    .unwrap()
                    .view
                    .inventory
                    .slot(0)
                    .count
                    == 40,
            "Partial result capacity did not craft one exact batch",
        )?;
        h.runtime.core.save()?;
        let config = h.runtime.core.launch_config();
        let restored = Core::open(
            config.clone(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        require(
            restored.player(id).unwrap().view.personal_crafting
                == h.runtime.core.player(id).unwrap().view.personal_crafting,
            "Personal material/output slots changed on reload",
        )?;
        for who in [id, other_id] {
            h.runtime
                .core
                .simulation
                .configure_player(who, |actor| {
                    actor.view.inventory = Inventory::default();
                })
                .unwrap();
        }
        h.runtime
            .core
            .simulation
            .configure_player(id, |actor| {
                actor.view.inventory.add_slot(0, 9, 1);
            })
            .unwrap();
        let cell = IVec3::new(0, 66, -3);
        let p = cell.to_array();
        h.runtime.core.edit(cell, 27);
        for (peer, yaw) in [(owner, 0.), (other, (2f32 / 3.).atan())] {
            let target = h.target(cell);
            inventory_command(
                &mut h,
                peer,
                Intent::Input(Input {
                    active: true,
                    use_item: true,
                    yaw,
                    target: Some(target),
                    ..Default::default()
                }),
                true,
            )?;
        }
        h.wait(|h| h.peers[owner].workbench.is_some() && h.peers[other].workbench.is_some())?;
        let identity = h.runtime.core.simulation.tables_snapshot()[&p].identity;
        let request = container_intent(&h.runtime.core, id, Some(p), 0, 26, false, false);
        inventory_command(&mut h, owner, request, true)?;
        h.wait(|h| {
            h.peers[other]
                .workbench
                .as_ref()
                .is_some_and(|v| v.table.slot(9).count == 4)
        })?;
        let first = container_intent(&h.runtime.core, id, Some(p), 35, 0, false, false);
        let second = container_intent(&h.runtime.core, other_id, Some(p), 35, 0, false, false);
        let first = h.peers[owner].send(first)?;
        let second = h.peers[other].send(second)?;
        h.wait(|h| {
            h.peers[owner].accepted(first).is_some() && h.peers[other].accepted(second).is_some()
        })?;
        require(
            u8::from(h.peers[owner].accepted(first) == Some(true))
                + u8::from(h.peers[other].accepted(second) == Some(true))
                == 1
                && h.runtime
                    .core
                    .players()
                    .map(|a| a.view.inventory.count(21))
                    .sum::<u32>()
                    == 4,
            "Shared output was duplicated or lost",
        )?;
        h.runtime
            .core
            .simulation
            .configure_player(id, |actor| {
                actor.view.inventory.add_slot(1, 9, 3);
            })
            .unwrap();
        let request = container_intent(&h.runtime.core, id, Some(p), 1, 26, false, false);
        inventory_command(&mut h, owner, request, true)?;
        h.runtime.core.save()?;
        let restored = Core::open(
            config,
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        require(
            restored.simulation.tables_snapshot()[&p]
                == h.runtime.core.simulation.tables_snapshot()[&p]
                && restored.simulation.tables_snapshot()[&p].slot(0).count == 3,
            "Shared materials, result or RNG changed on reload",
        )?;
        let stale = container_intent(&h.runtime.core, id, Some(p), 35, 2, false, false);
        h.runtime.core.destroy(cell, 0);
        require(
            !h.runtime.core.simulation.tables_snapshot().contains_key(&p)
                && h.runtime
                    .core
                    .simulation
                    .pickables()
                    .filter(|v| v.value == 9)
                    .map(|v| v.count)
                    .sum::<u32>()
                    == 3
                && h.runtime.core.simulation.pickables().all(|v| v.value != 21),
            "Removing a workbench lost materials or dropped the virtual result",
        )?;
        inventory_command(&mut h, owner, stale.clone(), false)?;
        h.wait(|h| h.peers[owner].workbench.is_none() && h.peers[other].workbench.is_none())?;
        h.runtime.core.edit(cell, 27);
        let target = h.target(cell);
        inventory_command(
            &mut h,
            owner,
            Intent::Input(Input {
                active: true,
                use_item: true,
                yaw: 0.,
                target: Some(target),
                ..Default::default()
            }),
            true,
        )?;
        h.wait(|h| h.runtime.core.player(id).unwrap().open_bench == Some(p))?;
        require(
            h.runtime.core.simulation.tables_snapshot()[&p].identity != identity,
            "Replacement workbench reused the destroyed identity",
        )?;
        inventory_command(&mut h, owner, stale, false)?;
        reports.push(serde_json::json!({"transport":if tcp{"TCP"}else{"in-process"},"personal_stacks_and_batch_rounding":true,"stale_material_request_rejected":true,"partial_capacity_exact_batch":true,"normal_input_opens_shared_workbench":true,"shared_snapshots":true,"two_peers_take_result_once":true,"personal_and_shared_save":true,"demolition_drops_materials_not_virtual_output":true,"removed_and_replaced_identity_rejected":true}));
    }
    Ok(serde_json::json!(reports))
}
pub fn furnaces() -> Result<serde_json::Value, String> {
    use sc_world::{
        inventory::Inventory,
        locomotion::EYE,
    };
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let mut h = Harness::new()?;
        h.runtime
            .core
            .simulation
            .set_catalog(Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?);
        sc_validation::movement_parity::prepare_course(&mut h.runtime.core);
        for x in -4..=5 {
            for z in -5..=3 {
                h.runtime.core.edit(IVec3::new(x, 64, z), 3);
                for y in 65..=70 {
                    h.runtime.core.edit(IVec3::new(x, y, z), 0);
                }
            }
        }
        let owner = h.add(tcp, None)?;
        let other = h.add(!tcp, None)?;
        let id = h.peers[owner].id;
        let other_id = h.peers[other].id;
        for (who, x) in [(id, 0.5), (other_id, 2.5)] {
            let mut a = h.runtime.core.player(who).unwrap().saved();
            a.view.position = [x, 65. + EYE, 0.5];
            a.body = None;
            a.view.inventory = Inventory::default();
            a.view.yaw = 0.;
            a.view.pitch = 0.;
            h.runtime.core.put_player(a.view.id, a);
        }
        let cell = IVec3::new(0, 66, -3);
        let p = cell.to_array();
        h.runtime.core.edit(cell, 64 | (3 << 14));
        let identity = h.runtime.core.simulation.furnaces_snapshot()[&p].identity;
        for (peer, yaw) in [(owner, 0.), (other, (2f32 / 3.).atan())] {
            let target = h.target(cell);
            inventory_command(
                &mut h,
                peer,
                Intent::Input(Input {
                    active: true,
                    use_item: true,
                    yaw,
                    target: Some(target),
                    ..Default::default()
                }),
                true,
            )?;
        }
        h.wait(|h| h.peers[owner].furnace.is_some() && h.peers[other].furnace.is_some())?;
        let mut fixture_player = h.runtime.core.player(id).unwrap().saved();
        let inv = &mut fixture_player.view.inventory;
        inv.add_slot(0, 249, 3);
        inv.add_slot(1, 22, 2);
        inv.add_slot(2, 3, 1);
        h.runtime
            .core
            .put_player(fixture_player.view.id, fixture_player);
        // Furnace fuel rejects stone; the unchanged source stack proves no partial move.
        let invalid = container_intent(&h.runtime.core, id, Some(p), 2, 37, false, false);
        inventory_command(&mut h, owner, invalid, false)?;
        let material = container_intent(&h.runtime.core, id, Some(p), 0, 26, false, false);
        inventory_command(&mut h, owner, material.clone(), true)?;
        inventory_command(&mut h, owner, material, false)?;
        let fuel = container_intent(&h.runtime.core, id, Some(p), 1, 37, false, false);
        inventory_command(&mut h, owner, fuel, true)?;
        let yaw_other = (2f32 / 3.).atan();
        for _ in 0..45 {
            let seq = h.peers[owner].send(Intent::Input(Input {
                active: true,
                yaw: 0.,
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[owner].accepted(seq).is_some())?;
            if h.runtime.core.simulation.furnaces_snapshot()[&p].progress > 0.2 {
                break;
            }
            for _ in 0..8 {
                h.pump()?;
            }
        }
        let furnace = &h.runtime.core.simulation.furnaces_snapshot()[&p];
        require(
            furnace.progress > 0. && furnace.heat == 2. && furnace.slot(2).count == 1,
            "Furnace failed to start once with one coal",
        )?;
        require(
            h.runtime.core.simulation.terrain().value(cell) == 65 | (3 << 14)
                && furnace.identity == identity,
            "Lit furnace lost orientation or container identity",
        )?;
        // Original reload retains fuel burn time and materials but discards partial progress.
        h.runtime.core.save()?;
        let config = h.runtime.core.launch_config();
        let restored = Core::open(
            config.clone(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        let saved = &restored.simulation.furnaces_snapshot()[&p];
        require(
            saved.progress == 0.
                && saved.fire == furnace.fire
                && saved.heat == furnace.heat
                && saved.slots == furnace.slots
                && saved.identity == identity,
            "Furnace save/reload differs from original reset semantics",
        )?;
        // Keep normal active inputs flowing while the UI is open; both see the same output.
        for _ in 0..250 {
            if h.runtime.core.simulation.furnaces_snapshot()[&p]
                .slot(3)
                .count
                > 0
            {
                break;
            }
            let seq = h.peers[owner].send(Intent::Input(Input {
                active: true,
                yaw: 0.,
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[owner].accepted(seq).is_some())?;
        }
        h.wait(|h| {
            h.peers[owner]
                .furnace
                .as_ref()
                .is_some_and(|v| v.furnace.slot(3).count == 1)
                && h.peers[other]
                    .furnace
                    .as_ref()
                    .is_some_and(|v| v.furnace.slot(3).count == 1)
        })?;
        let a = container_intent(&h.runtime.core, id, Some(p), 35, 0, false, false);
        let b = container_intent(&h.runtime.core, other_id, Some(p), 35, 0, false, false);
        let a = h.peers[owner].send(a)?;
        let b = h.peers[other].send(b)?;
        h.wait(|h| h.peers[owner].accepted(a).is_some() && h.peers[other].accepted(b).is_some())?;
        require(
            u8::from(h.peers[owner].accepted(a) == Some(true))
                + u8::from(h.peers[other].accepted(b) == Some(true))
                == 1
                && h.runtime
                    .core
                    .players()
                    .map(|a| a.view.inventory.count(40))
                    .sum::<u32>()
                    == 1,
            "Two peers duplicated or lost smelted output",
        )?;
        require(
            h.runtime.core.simulation.furnaces_snapshot()[&p]
                .slot(2)
                .count
                == 1,
            "Smelting consumed extra fuel",
        )?;
        // The ordinary result/remains slots accept storage; unlike a crafting table's output.
        let store = container_intent(&h.runtime.core, id, Some(p), 2, 36, false, false);
        inventory_command(&mut h, owner, store, true)?;
        let stale = container_intent(&h.runtime.core, id, Some(p), 26, 1, false, false);
        let material_before = h.runtime.core.simulation.furnaces_snapshot()[&p]
            .slot(0)
            .count;
        let fuel_before = h.runtime.core.simulation.furnaces_snapshot()[&p]
            .slot(2)
            .count;
        h.runtime.core.destroy(cell, 0);
        require(
            !h.runtime
                .core
                .simulation
                .furnaces_snapshot()
                .contains_key(&p)
                && [id, other_id]
                    .iter()
                    .all(|id| h.runtime.core.player(*id).unwrap().open_bench.is_none()),
            "Demolished furnace still open",
        )?;
        for (value, count) in [(249, material_before), (22, fuel_before), (3, 1)] {
            require(
                h.runtime
                    .core
                    .simulation
                    .pickables()
                    .filter(|v| v.value == value)
                    .map(|v| v.count)
                    .sum::<u32>()
                    == count,
                "Furnace demolition lost or duplicated stored items",
            )?;
        }
        inventory_command(&mut h, owner, stale.clone(), false)?;
        h.wait(|h| h.peers[owner].furnace.is_none() && h.peers[other].furnace.is_none())?;
        h.runtime.core.edit(cell, 64);
        require(
            h.runtime.core.simulation.furnaces_snapshot()[&p].identity != identity,
            "Replacement furnace reused stale identity",
        )?;
        for (peer, yaw) in [(owner, 0.), (other, yaw_other)] {
            let target = h.target(cell);
            inventory_command(
                &mut h,
                peer,
                Intent::Input(Input {
                    active: true,
                    use_item: true,
                    yaw,
                    target: Some(target),
                    ..Default::default()
                }),
                true,
            )?;
        }
        inventory_command(&mut h, owner, stale, false)?;
        // The source queries the nearest player's level, not the actor moving the slots.
        let iron = h
            .runtime
            .core
            .simulation
            .catalog_mut()
            .recipes
            .iter_mut()
            .find(|r| r.result == 40 && r.heat > 0.)
            .unwrap();
        iron.level = 5.;
        h.runtime
            .core
            .simulation
            .configure_player(id, |actor| {
                actor.view.level = 1.;
            })
            .unwrap();
        h.runtime
            .core
            .simulation
            .configure_player(other_id, |actor| {
                actor.view.level = 10.;
            })
            .unwrap();
        let mut fixture_player = h.runtime.core.player(id).unwrap().saved();
        let inv = &mut fixture_player.view.inventory;
        inv.add_slot(3, 249, 1);
        inv.add_slot(4, 22, 1);
        h.runtime
            .core
            .put_player(fixture_player.view.id, fixture_player);
        for (from, to) in [(3, 26), (4, 37)] {
            let request = container_intent(&h.runtime.core, id, Some(p), from, to, false, false);
            inventory_command(&mut h, owner, request, true)?;
        }
        for _ in 0..3 {
            h.pump()?;
        }
        require(
            h.runtime.core.simulation.furnaces_snapshot()[&p].heat == 0.
                && h.runtime.core.simulation.furnaces_snapshot()[&p]
                    .slot(2)
                    .count
                    == 1,
            "Distant high-level player incorrectly bypassed nearest player's gate",
        )?;
        let mut a = h.runtime.core.player(other_id).unwrap().saved();
        a.view.position = [0.5, 65. + EYE, -2.];
        a.body = None;
        h.runtime.core.put_player(a.view.id, a);
        for (from, to) in [(37, 4), (4, 37)] {
            let request = container_intent(&h.runtime.core, id, Some(p), from, to, false, false);
            inventory_command(&mut h, owner, request, true)?;
        }
        let active = h.peers[owner].send(Intent::Input(Input {
            active: true,
            yaw: 0.,
            ..Default::default()
        }))?;
        h.wait(|h| {
            h.peers[owner].accepted(active).is_some()
                && h.runtime.core.simulation.furnaces_snapshot()[&p].heat == 2.
        })?;
        require(
            h.runtime.core.simulation.furnaces_snapshot()[&p].progress > 0.,
            "Nearby high-level player's furnace gate was ignored",
        )?;
        // A valid context is insufficient when the player's current view points away.
        let look = h.peers[owner].send(Intent::Input(Input {
            active: true,
            yaw: std::f32::consts::PI,
            ..Default::default()
        }))?;
        h.wait(|h| h.peers[owner].accepted(look).is_some())?;
        let request = container_intent(&h.runtime.core, id, Some(p), 0, 26, false, false);
        inventory_command(&mut h, owner, request, false)?;
        reports.push(serde_json::json!({"transport":if tcp{"TCP"}else{"in-process"},"ordinary_input_opens_furnace":true,"shared_burn_and_output_snapshots":true,"one_coal_consumed":true,"lit_transition_preserves_identity_and_data":true,"stale_slots_and_invalid_fuel_rejected":true,"two_peers_take_output_once":true,"original_reload_resets_progress_keeps_burn":true,"remains_accept_storage":true,"nearest_player_level_on_recipe_mutation":true,"demolition_drops_real_slots":true,"removed_replaced_and_hidden_contexts_rejected":true}));
    }
    Ok(serde_json::json!(reports))
}
pub fn body_fire() -> Result<serde_json::Value, String> {
    use sc_world::{
        inventory::Inventory,
        locomotion::{Body, BodyId, EYE},
    };
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let mut h = Harness::new()?;
        h.runtime
            .core
            .simulation
            .set_catalog(Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?);
        let catalog = h.runtime.core.simulation.catalog().clone();
        for (&id, b) in &catalog.blocks {
            h.runtime.core.simulation.terrain_mut().collidable[id as usize] = b.collidable;
            h.runtime.core.simulation.terrain_mut().ray_flags[id as usize] = b.ray_flags;
        }
        sc_validation::movement_parity::prepare_course(&mut h.runtime.core);
        h.runtime.core.simulation.time_mut().elapsed = 0.;
        for x in -6..=12 {
            for z in -7..=7 {
                h.runtime.core.edit(IVec3::new(x, 64, z), 1);
                for y in 65..=72 {
                    h.runtime.core.edit(IVec3::new(x, y, z), 0);
                }
            }
        }
        let owner = h.add(tcp, None)?;
        let observer = h.add(!tcp, None)?;
        let id = h.peers[owner].id;
        let other = h.peers[observer].id;
        for (who, x) in [(id, 0.5), (other, -3.5)] {
            let mut a = h.runtime.core.player(who).unwrap().saved();
            a.view.position = [x, 65. + EYE, 0.5];
            a.body = Some(Body {
                position: [x, 65., 0.5],
                standing: Some(1),
                ..Default::default()
            });
            a.view.inventory = Inventory::default();
            h.runtime.core.put_player(a.view.id, a);
        }
        h.runtime.core.edit(IVec3::new(2, 64, 0), 9);
        h.runtime.core.edit(IVec3::new(2, 65, 0), 104);
        let seq = h.peers[observer].send(Intent::Input(Input::default()))?;
        h.wait(|h| h.peers[observer].accepted(seq) == Some(true))?;
        let mut walked = false;
        let mut contact_hurt_before_ignition = false;
        for _ in 0..240 {
            let x = h.runtime.core.player(id).unwrap().view.position[0];
            let seq = h.peers[owner].send(Intent::Input(Input {
                active: true,
                axes: [if x < 2.45 { 1. } else { 0. }, 0., 0.],
                yaw: 0.,
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[owner].accepted(seq) == Some(true))?;
            let s = h
                .runtime
                .core
                .simulation
                .body_fire(sc_world::locomotion::BodyId::Player(id))
                .unwrap();
            let health = h.runtime.core.player(id).unwrap().view.health;
            walked |= h.runtime.core.player(id).unwrap().view.position[0] > 2.;
            contact_hurt_before_ignition |= s.touches && s.duration == 0. && health < 1.;
            if s.duration > 0. {
                break;
            }
        }
        require(
            walked && contact_hurt_before_ignition,
            "Contact fire did not hurt before five-check ignition",
        )?;
        require(
            h.runtime
                .core
                .simulation
                .body_fire(sc_world::locomotion::BodyId::Player(id))
                .unwrap()
                .duration
                > 0.,
            "Sustained contact did not ignite player",
        )?;
        h.wait(|h| {
            h.peers[observer]
                .burning
                .iter()
                .any(|v| v.id == BodyId::Player(id) && v.duration > 0. && v.emitting)
        })?;
        h.runtime.core.save()?;
        let mut a = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        let mut b = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        require(
            serde_json::to_value(&a.simulation.saved_body_fire().states).unwrap()
                == serde_json::to_value(&h.runtime.core.simulation.saved_body_fire().states)
                    .unwrap(),
            "Saved body fire state lost",
        )?;
        a.simulation
            .restore_connections(h.runtime.core.simulation.connected())
            .unwrap();
        b.simulation
            .restore_connections(a.simulation.connected())
            .unwrap();
        for _ in 0..90 {
            for c in [&mut a, &mut b] {
                c.command(
                    id,
                    c.player(id).unwrap().view.acknowledged + 1,
                    c.tick(),
                    Intent::Input(Input {
                        active: true,
                        ..Default::default()
                    }),
                )?;
                c.step();
            }
            require(
                serde_json::to_value(&a.simulation.saved_body_fire().states).unwrap()
                    == serde_json::to_value(&b.simulation.saved_body_fire().states).unwrap()
                    && a.player(id).unwrap().view.health == b.player(id).unwrap().view.health,
                "Restored burning bodies diverged",
            )?;
        }
        for x in 5..=8 {
            for z in -1..=1 {
                for y in 65..=66 {
                    h.runtime.core.edit(IVec3::new(x, y, z), 18);
                }
            }
        }
        let mut wet = false;
        for _ in 0..150 {
            let seq = h.peers[owner].send(Intent::Input(Input {
                active: true,
                axes: [1., 0., 0.],
                yaw: 0.,
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[owner].accepted(seq) == Some(true))?;
            let body = h.runtime.core.player(id).unwrap().body.as_ref().unwrap();
            if body.immersion_factor > 0.5
                && body.immersion_fluid.is_some_and(sc_world::fluids::is_water)
                && h.runtime
                    .core
                    .simulation
                    .body_fire(sc_world::locomotion::BodyId::Player(id))
                    .unwrap()
                    .duration
                    == 0.
            {
                wet = true;
                break;
            }
        }
        require(wet, "Normal movement into water did not extinguish player")?;
        h.wait(|h|h.peers[observer].blasts.iter().any(|e|matches!(e,sc_world::blast::Effect::Sound{directory,..}if directory=="Audio/SizzleLong")))?;
        for _ in 0..40 {
            let seq = h.peers[owner].send(Intent::Input(Input {
                active: true,
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[owner].accepted(seq) == Some(true))?;
        }
        require(
            !h.runtime
                .core
                .simulation
                .body_fire(sc_world::locomotion::BodyId::Player(id))
                .unwrap()
                .touches,
            "Stale fire contact did not clear away from fuel",
        )?;
        // Ordinary body use, with no terrain target, follows the same authoritative raycast.
        {
            let mut a = h.runtime.core.player(id).unwrap().saved();
            a.view.position = [0.5, 65. + EYE, -2.5];
            a.body = Some(Body {
                position: [0.5, 65., -2.5],
                standing: Some(1),
                ..Default::default()
            });
            a.view.inventory.add_slot(0, 108, 2);
            h.runtime.core.put_player(a.view.id, a);
        }
        h.runtime.core.import_creature(sc_sim::authority::Creature {
            constant_spawn: false,
            udder: None,
            navigation: None,
            model_state: None,
            loot: None,
            life: None,
            view: CreatureView {
                pose: None,
                id: 900,
                model: "Cow".into(),
                position: [0.5, 65., -5.5],
                yaw: 0.,
                phase: 0.,
                speed: 0.,
                health: 1.,
            },
            body: None,
            home: [0.5, -5.5],
        });
        inventory_command(
            &mut h,
            owner,
            Intent::Input(Input {
                active: true,
                use_item: true,
                yaw: 0.,
                selected: 0,
                ..Default::default()
            }),
            true,
        )?;
        require(
            h.runtime.core.player(id).unwrap().view.inventory.count(108) == 1,
            "Body match not consumed once",
        )?;
        let cow = (900 << 1) | 1;
        require(
            h.runtime
                .core
                .simulation
                .body_fire(BodyId::Creature(cow >> 1))
                .is_some_and(|s| {
                    s.duration > 5.8 && s.duration <= 8. && s.attacker == Some(id << 1)
                }),
            "Body match duration or attacker differs",
        )?;
        h.wait(|h| {
            h.peers[observer]
                .burning
                .iter()
                .any(|v| v.id == BodyId::Creature(900) && v.emitting)
        })?;
        inventory_command(
            &mut h,
            owner,
            Intent::Input(Input {
                active: true,
                use_item: true,
                yaw: 0.,
                ..Default::default()
            }),
            true,
        )?;
        require(
            h.runtime.core.player(id).unwrap().view.inventory.count(108) == 0,
            "Repeated body use did not consume once",
        )?;
        h.runtime
            .core
            .simulation
            .configure_player(id, |actor| {
                actor.view.inventory.add_slot(0, 108, 1);
            })
            .unwrap();
        let wall = IVec3::new(0, 66, -4);
        h.runtime.core.edit(wall, 3);
        let target = h.target(wall);
        inventory_command(
            &mut h,
            owner,
            Intent::Input(Input {
                active: true,
                use_item: true,
                yaw: 0.,
                target: Some(target),
                ..Default::default()
            }),
            true,
        )?;
        require(
            h.runtime.core.player(id).unwrap().view.inventory.count(108) == 1,
            "Occluded cow was ignited through stone",
        )?;
        h.runtime.core.simulation.set_survival(false);
        h.runtime
            .core
            .simulation
            .configure_player(id, |actor| {
                actor.view.health = 1.;
            })
            .unwrap();
        h.runtime.core.ignite_body(BodyId::Player(id), None, 2.);
        for _ in 0..35 {
            let seq = h.peers[owner].send(Intent::Input(Input {
                active: true,
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[owner].accepted(seq) == Some(true))?;
        }
        require(
            h.runtime.core.player(id).unwrap().view.health == 1.,
            "Creative player took fire damage",
        )?;
        let forged = serde_json::from_value::<Intent>(
            serde_json::json!({"Input":{"active":true,"fire_duration":999}}),
        );
        require(forged.is_err(), "Client forged burning state")?;
        reports.push(serde_json::json!({"transport":if tcp{"TCP owner + local observer"}else{"local owner + TCP observer"},"normal_walk_contact_hurts_before_ignition":true,"five_check_ignition":true,"burning_snapshot_replicated":true,"normal_walk_water_extinguishes":true,"sizzle_event_replicated":true,"normal_match_body_duration_and_attacker":true,"one_match_per_use":true,"stone_occludes_match":true,"creative_invulnerable":true,"restored_deterministic_ticks":90,"forged_burning_rejected":true}));
    }
    Ok(serde_json::json!(reports))
}
pub fn fires() -> Result<serde_json::Value, String> {
    use sc_world::{
        inventory::Inventory,
        locomotion::{Body, EYE},
    };
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let mut h = Harness::new()?;
        h.runtime
            .core
            .simulation
            .set_catalog(Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?);
        let catalog = h.runtime.core.simulation.catalog().clone();
        for (&id, b) in &catalog.blocks {
            h.runtime.core.simulation.terrain_mut().collidable[id as usize] = b.collidable;
            h.runtime.core.simulation.terrain_mut().ray_flags[id as usize] = b.ray_flags;
        }
        sc_validation::movement_parity::prepare_course(&mut h.runtime.core);
        h.runtime.core.simulation.time_mut().elapsed = 0.;
        for x in -6..=10 {
            for z in -6..=6 {
                h.runtime.core.edit(IVec3::new(x, 64, z), 1);
                for y in 65..=72 {
                    h.runtime.core.edit(IVec3::new(x, y, z), 0);
                }
            }
        }
        let owner = h.add(tcp, None)?;
        let observer = h.add(!tcp, None)?;
        let id = h.peers[owner].id;
        let other = h.peers[observer].id;
        for (who, x) in [(id, 0.5), (other, 6.5)] {
            let mut a = h.runtime.core.player(who).unwrap().saved();
            a.view.position = [x, 65. + EYE, 0.5];
            a.body = Some(Body {
                position: [x, 65., 0.5],
                standing: Some(1),
                ..Default::default()
            });
            a.view.inventory = Inventory::default();
            h.runtime.core.put_player(a.view.id, a);
        }
        h.runtime
            .core
            .simulation
            .configure_player(id, |actor| {
                actor.view.inventory.add_slot(0, 108, 2);
            })
            .unwrap();
        let wood = IVec3::new(0, 66, -3);
        let table = wood + IVec3::X;
        h.runtime.core.edit(wood, 9);
        h.runtime.core.edit(table, 27);
        let mut slots = sc_world::crafting_table::Table::new(3, h.runtime.core.revision(), 42);
        sc_world::crafting_table::Container::add(
            &mut slots,
            0,
            249,
            3,
            h.runtime.core.simulation.catalog(),
            1.,
        );
        h.runtime
            .core
            .simulation
            .set_table(table.to_array(), slots)
            .unwrap_or_else(|error| h.runtime.core.simulation_error = Some(error));
        let ready = h.peers[observer].send(Intent::Input(Input::default()))?;
        h.wait(|h| h.peers[observer].accepted(ready) == Some(true))?;
        let target = h.target(wood);
        inventory_command(
            &mut h,
            owner,
            Intent::Input(Input {
                active: true,
                use_item: true,
                target: Some(target),
                yaw: 0.,
                ..Default::default()
            }),
            true,
        )?;
        require(
            h.runtime.core.player(id).unwrap().view.inventory.count(108) == 1,
            "Match was not consumed once",
        )?;
        require(
            h.runtime
                .core
                .simulation
                .terrain_fire()
                .state
                .as_ref()
                .is_some_and(|f| f.cells().count() >= 4),
            "Match did not create authoritative face fires",
        )?;
        let fire_point = wood - IVec3::Z;
        let initial = h.runtime.core.simulation.terrain().value(fire_point);
        require(
            initial & 1023 == 104 && initial >> 14 == 1,
            "Initial fire face data differs",
        )?;
        h.wait(|h| {
            h.peers[observer].chunks.get(&key(wood)).is_some_and(|c| {
                c.revision == h.runtime.core.simulation.chunk_revisions()[&key(wood)]
            })
        })?;
        let mut replica = Terrain::new(42, true);
        apply_chunk(&mut replica, h.peers[observer].chunks[&key(wood)].clone())?;
        require(
            replica.value(fire_point) == initial,
            "Observer missed initial fire mask",
        )?;
        h.runtime.core.save()?;
        let original = serde_json::to_value(
            h.runtime
                .core
                .simulation
                .terrain_fire()
                .state
                .as_ref()
                .unwrap(),
        )
        .unwrap();
        let mut a = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        let mut b = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        require(
            serde_json::to_value(a.simulation.terrain_fire().state.as_ref().unwrap()).unwrap()
                == original,
            "Fire timers/scan/RNG reset on authority reload",
        )?;
        a.simulation
            .restore_connections(h.runtime.core.simulation.connected())
            .unwrap();
        b.simulation
            .restore_connections(a.simulation.connected())
            .unwrap();
        for _ in 0..180 {
            for c in [&mut a, &mut b] {
                c.command(
                    id,
                    c.player(id).unwrap().view.acknowledged + 1,
                    c.tick(),
                    Intent::Input(Input {
                        active: true,
                        ..Default::default()
                    }),
                )?;
                c.step();
            }
            require(
                serde_json::to_value(a.simulation.terrain_fire().state.as_ref().unwrap()).unwrap()
                    == serde_json::to_value(b.simulation.terrain_fire().state.as_ref().unwrap())
                        .unwrap()
                    && a.simulation.terrain().storage().pending
                        == b.simulation.terrain().storage().pending,
                "Restored fire worlds diverged",
            )?;
        }
        let mut contents_dropped = false;
        let mut burnt_wood = false;
        let mut burnt_table = false;
        for _ in 0..2100 {
            let sequence = h.peers[owner].send(Intent::Input(Input {
                active: true,
                yaw: 0.,
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[owner].accepted(sequence) == Some(true))?;
            contents_dropped |= h
                .runtime
                .core
                .simulation
                .pickables()
                .any(|p| p.value == 249 && p.count == 3);
            burnt_wood |= h.runtime.core.simulation.terrain().get(wood) == 0;
            burnt_table |= h.runtime.core.simulation.terrain().get(table) == 0;
            if burnt_wood
                && burnt_table
                && contents_dropped
                && h.runtime
                    .core
                    .simulation
                    .terrain_fire()
                    .state
                    .as_ref()
                    .unwrap()
                    .cells()
                    .next()
                    .is_none()
            {
                break;
            }
        }
        require(
            burnt_wood && burnt_table,
            "Fire did not burn source and spread to adjacent workbench",
        )?;
        require(
            contents_dropped
                && !h
                    .runtime
                    .core
                    .simulation
                    .tables_snapshot()
                    .contains_key(&table.to_array()),
            "Burnt container did not drop real slots",
        )?;
        h.wait(|h| {
            h.peers[observer].chunks.get(&key(wood)).is_some_and(|c| {
                c.revision == h.runtime.core.simulation.chunk_revisions()[&key(wood)]
            })
        })?;
        apply_chunk(&mut replica, h.peers[observer].chunks[&key(wood)].clone())?;
        require(
            replica.value(wood) == 0 && replica.value(table) == 0,
            "Observer terrain differs after burn",
        )?;
        reports.push(serde_json::json!({"transport":if tcp{"TCP owner + local observer"}else{"local owner + TCP observer"},"ordinary_match_input":true,"one_match_consumed":true,"initial_face_mask_replicated":true,"fuel_burnt_and_adjacent_container_ignited":true,"real_container_contents_dropped":true,"final_terrain_replicated":true,"saved_timers_scan_queues_and_rng_preserved":true,"restored_deterministic_ticks":180}));
    }
    Ok(serde_json::json!(reports))
}
pub fn explosions() -> Result<serde_json::Value, String> {
    use sc_world::{
        inventory::Inventory,
        locomotion::{Body, EYE},
    };
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let mut h = Harness::new()?;
        h.runtime
            .core
            .simulation
            .set_catalog(Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?);
        let catalog = h.runtime.core.simulation.catalog().clone();
        for (&id, b) in &catalog.blocks {
            h.runtime.core.simulation.terrain_mut().collidable[id as usize] = b.collidable;
            h.runtime.core.simulation.terrain_mut().ray_flags[id as usize] = b.ray_flags;
        }
        sc_validation::movement_parity::prepare_course(&mut h.runtime.core);
        h.runtime.core.simulation.time_mut().elapsed = 0.;
        for x in -8..=12 {
            for z in -8..=8 {
                h.runtime.core.edit(IVec3::new(x, 64, z), 1);
                for y in 65..=73 {
                    h.runtime.core.edit(IVec3::new(x, y, z), 0);
                }
            }
        }
        let owner = h.add(tcp, None)?;
        let observer = h.add(!tcp, None)?;
        let id = h.peers[owner].id;
        let other = h.peers[observer].id;
        for (who, x) in [(id, 0.5), (other, 5.5)] {
            let mut a = h.runtime.core.player(who).unwrap().saved();
            a.view.position = [x, 65. + EYE, 0.5];
            a.body = Some(Body {
                position: [x, 65., 0.5],
                standing: Some(1),
                ..Default::default()
            });
            a.view.inventory = Inventory::default();
            h.runtime.core.put_player(a.view.id, a);
        }
        h.runtime.core.import_creature(sc_sim::authority::Creature {
            constant_spawn: false,
            udder: None,
            navigation: None,
            model_state: None,
            loot: None,
            life: None,
            view: CreatureView {
                pose: None,
                id: 900,
                model: "Cow".into(),
                position: [2.5, 65., -1.5],
                yaw: 0.,
                phase: 0.,
                speed: 0.,
                health: 1.,
            },
            body: None,
            home: [2.5, -1.5],
        });
        let ready = h.peers[observer].send(Intent::Input(Input::default()))?;
        h.wait(|h| h.peers[observer].accepted(ready) == Some(true))?;
        let furnace = IVec3::new(0, 66, -3);
        let table = furnace + IVec3::X;
        h.runtime.core.edit(furnace, 64);
        let target = h.target(furnace);
        inventory_command(
            &mut h,
            owner,
            Intent::Input(Input {
                active: true,
                use_item: true,
                yaw: 0.,
                target: Some(target),
                ..Default::default()
            }),
            true,
        )?;
        h.wait(|h| h.peers[owner].furnace.is_some())?;
        h.runtime.core.edit(table, 27);
        let mut storage = sc_world::crafting_table::Table::new(3, 777, 42);
        require(
            sc_world::crafting_table::Container::add(
                &mut storage,
                0,
                105,
                1,
                h.runtime.core.simulation.catalog(),
                1.,
            ),
            "Could not prepare nested explosive in workbench",
        )?;
        h.runtime
            .core
            .simulation
            .set_table(table.to_array(), storage)
            .unwrap_or_else(|error| h.runtime.core.simulation_error = Some(error));
        let mut fixture_player = h.runtime.core.player(id).unwrap().saved();
        let inv = &mut fixture_player.view.inventory;
        inv.add_slot(0, 249, 3);
        inv.add_slot(1, 105, 1);
        h.runtime
            .core
            .put_player(fixture_player.view.id, fixture_player);
        let materials = container_intent(
            &h.runtime.core,
            id,
            Some(furnace.to_array()),
            0,
            26,
            false,
            false,
        );
        inventory_command(&mut h, owner, materials, true)?;
        let fuel = container_intent(
            &h.runtime.core,
            id,
            Some(furnace.to_array()),
            1,
            37,
            false,
            false,
        );
        inventory_command(&mut h, owner, fuel, true)?;
        h.wait(|h| {
            h.runtime.core.simulation.terrain().get(furnace) == 0
                && !h
                    .runtime
                    .core
                    .simulation
                    .furnaces_snapshot()
                    .contains_key(&furnace.to_array())
        })?;
        require(
            !h.runtime
                .core
                .simulation
                .tables_snapshot()
                .contains_key(&table.to_array()),
            "Adjacent workbench survived destructive pressure",
        )?;
        h.wait(|h|h.peers[observer].blasts.iter().any(|e|matches!(e,sc_world::blast::Effect::Explosion{center,..}if *center==table.to_array())))?;
        require(
            h.runtime
                .core
                .creatures()
                .find(|c| c.view.id == 900)
                .unwrap()
                .view
                .health
                < 1.,
            "Server creature did not receive blast injury",
        )?;
        require(
            h.peers[owner].furnace.is_none()
                && h.runtime.core.player(id).unwrap().open_bench.is_none(),
            "Destroyed furnace context remained open",
        )?;
        require(
            h.runtime.core.player(id).unwrap().view.inventory.count(105) == 0,
            "Explosive fuel was not consumed exactly once",
        )?;
        require(h.peers[observer].blasts.iter().any(|e|matches!(e,sc_world::blast::Effect::Explosion{center,..}if *center==furnace.to_array())),"Observer missed furnace blast event")?;
        // A remote peer receives actual server projectile entities, never reconstructs physics.
        h.wait(|h| !h.peers[observer].projectiles.is_empty())?;
        let snapshots = h.peers[observer].projectiles.len();
        // A fatal blast now leaves a corpse. Continue this older multi-scenario test
        // through the ordinary authority-owned respawn flow, without healing the actor.
        if h.runtime.core.player(id).unwrap().view.health <= 0. {
            for _ in 0..90 {
                if h.runtime
                    .core
                    .player(id)
                    .unwrap()
                    .life
                    .as_ref()
                    .is_some_and(|s| s.view(h.runtime.core.tick()).respawn_ready)
                {
                    break;
                }
                inventory_command(
                    &mut h,
                    owner,
                    Intent::Input(Input {
                        active: true,
                        ..Default::default()
                    }),
                    true,
                )?;
            }
            inventory_command(&mut h, owner, Intent::Respawn, true)?;
        }
        // A second keg uses ordinary right-use with a real match, not a privileged explosion RPC.
        for peer in &mut h.peers {
            peer.blasts.clear();
        }
        h.runtime.core.edit(furnace, 105);
        {
            let mut a = h.runtime.core.player(id).unwrap().saved();
            a.view.position = [0.5, 65. + EYE, 0.5];
            a.body = Some(Body {
                position: [0.5, 65., 0.5],
                standing: Some(1),
                ..Default::default()
            });
            a.view.inventory.add_slot(2, 108, 2);
            h.runtime.core.put_player(a.view.id, a);
        }
        let target = h.target(furnace);
        inventory_command(
            &mut h,
            owner,
            Intent::Input(Input {
                active: true,
                use_item: true,
                selected: 2,
                yaw: 0.,
                target: Some(target),
                ..Default::default()
            }),
            true,
        )?;
        let first = h
            .runtime
            .core
            .simulation
            .fuses()
            .iter()
            .find(|f| f.cell == furnace.to_array())
            .ok_or("Normal match input did not light fuse")?
            .remaining;
        require(
            first > 5.9 && first <= 7.,
            "Original keg fuse duration out of range",
        )?;
        let target = h.target(furnace);
        inventory_command(
            &mut h,
            owner,
            Intent::Input(Input {
                active: true,
                use_item: true,
                selected: 2,
                yaw: 0.,
                target: Some(target),
                ..Default::default()
            }),
            true,
        )?;
        let remaining = h
            .runtime
            .core
            .simulation
            .fuses()
            .iter()
            .find(|f| f.cell == furnace.to_array())
            .ok_or("Repeated match removed fuse")?
            .remaining;
        require(
            remaining < first && h.runtime.core.player(id).unwrap().view.inventory.count(108) == 0,
            "Repeated match reset fuse or consumed wrong amount",
        )?;
        for _ in 0..240 {
            if h.runtime.core.simulation.terrain().get(furnace) == 0 {
                break;
            }
            let seq = h.peers[owner].send(Intent::Input(Input {
                active: true,
                selected: 2,
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[owner].accepted(seq) == Some(true))?;
        }
        require(
            h.runtime.core.simulation.terrain().get(furnace) == 0,
            "Lit fuse did not detonate on server",
        )?;
        h.wait(|h|h.peers[observer].blasts.iter().any(|e|matches!(e,sc_world::blast::Effect::Explosion{center,..}if *center==furnace.to_array())))?;
        h.runtime.core.queue_explosion(sc_world::explosions::Request {
            cell: [20, 67, 0],
            pressure: 1.,
            incendiary: false,
            silent: true,
        });
        h.runtime.core.save()?;
        let saved_entities = h.runtime.core.simulation.saved_projectiles();
        let mut a = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        let mut b = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        require(
            a.simulation.saved_projectiles() == saved_entities
                && a.simulation.projectiles().all(|p| {
                    p.angular == [0.; 3]
                        && p.rotation == [0.; 3]
                        && p.trail.is_none()
                        && !p.incendiary
                        && !p.water
                        && p.stop == 0
                }),
            "Original projectile Load fields or reset semantics differ",
        )?;
        a.simulation
            .restore_connections(h.runtime.core.simulation.connected())
            .unwrap();
        b.simulation
            .restore_connections(a.simulation.connected())
            .unwrap();
        for _ in 0..60 {
            for c in [&mut a, &mut b] {
                for player in [id, other] {
                    c.command(
                        player,
                        c.player(player).unwrap().view.acknowledged + 1,
                        c.tick(),
                        Intent::Input(Input {
                            active: true,
                            ..Default::default()
                        }),
                    )?;
                }
                c.step();
            }
            require(
                serde_json::to_value(a.snapshot(id)).unwrap()
                    == serde_json::to_value(b.snapshot(id)).unwrap()
                    && serde_json::to_value(a.simulation.saved_blast()).unwrap()
                        == serde_json::to_value(b.simulation.saved_blast()).unwrap(),
                "Two restored authoritative blast worlds diverged",
            )?;
        }
        let forged = serde_json::from_value::<Intent>(
            serde_json::json!({"Input":{"active":true,"explosion":{"pressure":2160}}}),
        );
        require(forged.is_err(), "Client can forge an explosion")?;
        reports.push(serde_json::json!({"transport":if tcp{"TCP"}else{"in-process"},"normal_container_input_ignites_explosive_fuel":true,"furnace_and_container_destroyed":true,"container_contents_affected_in_same_postprocess":true,"nested_explosive_causes_following_batch":true,"creature_damage_authoritative":true,"observer_receives_blast_and_projectiles":true,"projectile_snapshot_count":snapshots,"original_projectile_load_resets":true,"restored_deterministic_ticks":60,"forged_explosion_rejected":true}));
    }
    Ok(serde_json::json!(reports))
}
pub fn campfires() -> Result<serde_json::Value, String> {
    use sc_world::{
        inventory::Inventory,
        locomotion::{Body, EYE},
    };
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let mut h = Harness::new()?;
        h.runtime
            .core
            .simulation
            .set_catalog(Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?);
        let catalog = h.runtime.core.simulation.catalog().clone();
        for (&id, b) in &catalog.blocks {
            h.runtime.core.simulation.terrain_mut().collidable[id as usize] = b.collidable;
            h.runtime.core.simulation.terrain_mut().ray_flags[id as usize] = b.ray_flags;
        }
        sc_validation::campfire_parity::prepare_course(&mut h.runtime.core)?;
        let owner = h.add(tcp, None)?;
        let observer = h.add(!tcp, None)?;
        let id = h.peers[owner].id;
        let other = h.peers[observer].id;
        for (who, pos) in [(id, [0.5, 65., 4.5]), (other, [2.5, 65., 3.5])] {
            let mut a = h.runtime.core.player(who).unwrap().saved();
            a.view.position = [pos[0], pos[1] + EYE, pos[2]];
            a.body = Some(Body {
                position: pos,
                standing: Some(1),
                ..Default::default()
            });
            a.view.inventory = Inventory::default();
            h.runtime.core.put_player(a.view.id, a);
        }
        let p = IVec3::new(0, 65, 0);
        let ready = h.peers[observer].send(Intent::Input(Input::default()))?;
        h.wait(|h| h.peers[observer].accepted(ready) == Some(true))?;
        let input = |h: &Harness, who: u64, selected: u8| {
            let start = Vec3::from_array(h.runtime.core.player(who).unwrap().view.position);
            let d = Vec3::new(0.5, 65.15, 0.5) - start;
            Input {
                active: true,
                use_item: true,
                selected,
                yaw: (-d.x).atan2(-d.z),
                pitch: d.y.atan2((d.x * d.x + d.z * d.z).sqrt()),
                target: Some(h.target(p)),
                ..Default::default()
            }
        };
        for (slot, value, count) in [(0, 9, 8), (1, 85, 8), (2, 3, 8)] {
            h.runtime
                .core
                .simulation
                .configure_player(id, |actor| {
                    actor.view.inventory.add_slot(slot, value, count);
                })
                .unwrap();
        }
        for (slot, expected, count) in [(0, 7, 7), (1, 6, 7), (2, 6, 8)] {
            let use_input = input(&h, id, slot);
            inventory_command(&mut h, owner, Intent::Input(use_input), true)?;
            require(
                h.runtime.core.simulation.terrain().value(p) >> 14 == expected,
                &format!(
                    "Campfire input slot {slot}: expected {expected}, actual {}, pose {:?}, input {:?}",
                    h.runtime.core.simulation.terrain().value(p) >> 14,
                    h.runtime.core.player(id).unwrap().view.position,
                    h.runtime.core.player(id).unwrap().input
                ),
            )?;
            require(
                h.runtime
                    .core
                    .player(id)
                    .unwrap()
                    .view
                    .inventory
                    .slot(slot as usize)
                    .count
                    == count,
                "Campfire consumed wrong item count",
            )?;
        }
        h.wait(|h| {
            h.peers[observer]
                .chunks
                .get(&key(p))
                .is_some_and(|c| c.revision == h.runtime.core.simulation.chunk_revisions()[&key(p)])
        })?;

        let mut replica = Terrain::new(42, true);
        apply_chunk(&mut replica, h.peers[observer].chunks[&key(p)].clone())?;
        require(
            replica.value(p) == h.runtime.core.simulation.terrain().value(p),
            "Observer campfire data differs",
        )?;

        for level in [15, 0] {
            h.runtime.core.edit(p, 209 | (level << 14));
            let use_input = input(&h, id, 0);
            let before = h
                .runtime
                .core
                .player(id)
                .unwrap()
                .view
                .inventory
                .slot(0)
                .count;
            inventory_command(&mut h, owner, Intent::Input(use_input), true)?;
            require(
                h.runtime.core.simulation.terrain().value(p) >> 14 == level
                    && h.runtime
                        .core
                        .player(id)
                        .unwrap()
                        .view
                        .inventory
                        .slot(0)
                        .count
                        == before,
                "Full/ashes campfire consumed wood",
            )?;
        }
        h.runtime.core.edit(p, 209 | (3 << 14));
        for who in [id, other] {
            let mut a = h.runtime.core.player(who).unwrap().saved();
            a.view.inventory = Inventory::default();
            a.view.inventory.add_slot(0, 9, 1);
            h.runtime.core.put_player(a.view.id, a);
        }
        let a = input(&h, id, 0);
        let b = input(&h, other, 0);
        let sa = h.peers[owner].send(Intent::Input(a))?;
        let sb = h.peers[observer].send(Intent::Input(b))?;
        h.wait(|h| {
            h.peers[owner].accepted(sa).is_some() && h.peers[observer].accepted(sb).is_some()
        })?;
        require(
            h.runtime.core.simulation.terrain().value(p) >> 14 == 7
                && [id, other]
                    .iter()
                    .map(|id| h.runtime.core.player(*id).unwrap().view.inventory.count(9))
                    .sum::<u32>()
                    == 1,
            "Concurrent stale campfire use changed fuel twice",
        )?;

        // Pickables invoke the original callback in the collision phase, passing the whole stack.
        h.runtime.core.edit(p, 209 | (3 << 14));
        let now = h.runtime.core.simulation.time().elapsed;
        h.runtime.core.simulation.add_pickable(
            9,
            2,
            [0.5, 66., 0.5],
            Some([0., -4., 0.]),
            None,
            now,
        );
        h.wait(|h| h.runtime.core.simulation.terrain().value(p) >> 14 == 11)
            .map_err(|e| {
                format!(
                    "{e}: pickable fuel {}, items {:?}",
                    h.runtime.core.simulation.terrain().value(p) >> 14,
                    h.runtime.core.simulation.pickable_snapshot().items
                )
            })?;
        require(
            h.runtime
                .core
                .simulation
                .pickables()
                .any(|v| v.value == 9 && v.count == 2 && v.removed)
                || h.runtime
                    .core
                    .simulation
                    .pickables()
                    .all(|v| v.value != 9 || v.count != 2),
            "Fuel stack remained collectible",
        )?;

        // Source periodic decay is global, not a fresh 30-second timer for each placement.
        h.runtime.core.simulation.time_mut().elapsed = 29.99;
        let mut keep = h.runtime.core.player(id).unwrap().saved();
        keep.input = Input {
            active: true,
            ..Default::default()
        };
        keep.last_input = h.runtime.core.tick();
        h.runtime.core.put_player(keep.view.id, keep);
        h.runtime.core.simulation.campfire_mut().unwrap().index = 5;
        h.runtime.core.step();
        require(
            h.runtime.core.simulation.terrain().value(p) >> 14 == 10,
            "Dry campfire did not decay on sixth global five-second event",
        )?;
        h.runtime.core.save()?;
        let mut restored = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        require(
            serde_json::to_value(restored.simulation.campfire_state().as_ref().unwrap()).unwrap()
                == serde_json::to_value(
                    h.runtime.core.simulation.campfire_state().as_ref().unwrap(),
                )
                .unwrap(),
            "Campfire RNG/index changed across server save",
        )?;
        restored.update_campfires()?;
        require(
            restored.simulation.terrain().value(p) >> 14 == 10,
            "Campfire changed when loading saved chunks",
        )?;
        let projectiles = sc_world::projectiles::State::load_entities(
            42,
            vec![sc_world::projectiles::SavedProjectile {
                id: 1,
                value: 62,
                position: [0.5, 66., 0.5],
                velocity: [0., -5., 0.],
                creation_time: h.runtime.core.simulation.time().elapsed,
            }],
        );
        h.runtime
            .core
            .simulation
            .restore_projectiles(projectiles, 2, Default::default())?;
        h.wait(|h| h.runtime.core.simulation.terrain().value(p) >> 14 == 9)
            .map_err(|e| {
                format!(
                    "{e}: ice projectile fuel {}, items {:?}",
                    h.runtime.core.simulation.terrain().value(p) >> 14,
                    h.runtime.core.simulation.projectiles().collect::<Vec<_>>()
                )
            })?;

        // Chunk unload deliberately extinguishes live campfires, as in OnChunkDiscarding.
        h.runtime.core.discard_campfires(&Default::default());
        require(
            h.runtime.core.simulation.terrain().value(p) == 209,
            "Discard did not leave ashes",
        )?;
        h.runtime.core.edit(p, 209 | (3 << 14));
        h.runtime.core.edit(p - IVec3::Y, 0);
        h.runtime.core.campfires_modified();
        require(
            h.runtime.core.simulation.terrain().value(p) == 0,
            "Unsupported campfire did not break",
        )?;
        h.runtime.core.edit(p - IVec3::Y, 1);
        h.runtime.core.edit(p, 209 | (3 << 14));
        {
            let mut a = h.runtime.core.player(id).unwrap().saved();
            a.view.inventory = Inventory::default();
            a.view.inventory.add_slot(0, 105, 1);
            h.runtime.core.put_player(a.view.id, a);
        }

        let use_input = input(&h, id, 0);
        inventory_command(&mut h, owner, Intent::Input(use_input), true)?;
        require(
            h.runtime.core.player(id).unwrap().view.inventory.count(105) == 0,
            "Explosive fuel not consumed",
        )?;
        h.wait(|h| {
            h.peers[observer].blasts.iter().any(
                |e| matches!(e,sc_world::blast::Effect::Explosion{center,..} if *center==p.to_array()),
            )
        })?;
        require(
            serde_json::from_value::<Intent>(
                serde_json::json!({"Input":{"active":true,"campfire_size":15}}),
            )
            .is_err(),
            "Client can forge campfire size",
        )?;
        reports.push(serde_json::json!({"transport":if tcp{"TCP"}else{"in-process"},"normal_fuel_and_cooling_input":true,"full_and_ashes_do_not_consume_wood":true,"nonfuel_not_consumed":true,"observer_chunk_replication":true,"concurrent_observed_revision_consumed_once":true,"pickable_whole_stack_collision":true,"ice_projectile_cools":true,"normal_explosive_fuel":true,"dry_global_decay":true,"server_save_rng_index":true,"discard_leaves_ashes":true,"unsupported_breaks":true,"forged_size_rejected":true}));
    }
    Ok(serde_json::json!(reports))
}
pub fn world_fire_effects() -> Result<serde_json::Value, String> {
    use sc_world::locomotion::{Body, EYE};
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let mut h = Harness::new()?;
        h.runtime
            .core
            .simulation
            .set_catalog(Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?);
        let catalog = h.runtime.core.simulation.catalog().clone();
        for (&id, b) in &catalog.blocks {
            h.runtime.core.simulation.terrain_mut().collidable[id as usize] = b.collidable;
            h.runtime.core.simulation.terrain_mut().ray_flags[id as usize] = b.ray_flags;
        }
        sc_validation::fire_parity::prepare_course(&mut h.runtime.core)?;
        let owner = h.add(tcp, None)?;
        let observer = h.add(!tcp, None)?;
        let ids = [h.peers[owner].id, h.peers[observer].id];
        for (id, x) in [(ids[0], 0.5), (ids[1], 100.5)] {
            let mut a = h.runtime.core.player(id).unwrap().saved();
            a.view.position = [x, 65. + EYE, 4.5];
            a.body = Some(Body {
                position: [x, 65., 4.5],
                standing: Some(1),
                ..Default::default()
            });
            h.runtime.core.put_player(a.view.id, a);
        }
        for peer in [owner, observer] {
            let seq = h.peers[peer].send(Intent::Input(Input::default()))?;
            h.wait(|h| h.peers[peer].accepted(seq) == Some(true))?;
        }
        let points: Vec<_> = (0..20)
            .chain(100..120)
            .map(|x| IVec3::new(x, 65, 0))
            .collect();
        for &p in &points {
            h.runtime.core.edit(p, 9);
        }
        h.runtime
            .core
            .simulation
            .terrain_fire_mut()
            .state
            .as_mut()
            .unwrap()
            .burn = points.iter().map(|p| (p.to_array(), 0.)).collect();
        h.runtime.core.simulation.time_mut().elapsed = 4.99;
        {
            let tick = h.runtime.core.tick();
            let mut a = h.runtime.core.player(ids[0]).unwrap().saved();
            a.input = Input {
                active: true,
                ..Default::default()
            };
            a.last_input = tick;
            h.runtime.core.put_player(a.view.id, a);
        }
        h.runtime.core.step();
        require(
            points
                .iter()
                .all(|p| h.runtime.core.simulation.terrain().value(*p) == 0),
            "Authoritative burn-away did not remove wood",
        )?;
        h.wait(|h| {
            [owner, observer].iter().all(|&p| {
                h.peers[p]
                    .blasts
                    .iter()
                    .filter(|e| matches!(e, sc_world::blast::Effect::BurntDebris { .. }))
                    .count()
                    == 40
            })
        })?;
        for (peer, id) in [(owner, ids[0]), (observer, ids[1])] {
            let mut budget = sc_render::burnt_debris::Budget::default();
            let camera = Vec3::from_array(h.runtime.core.player(id).unwrap().view.position);
            let accepted = h.peers[peer]
                .blasts
                .iter()
                .filter(|e| {
                    if let sc_world::blast::Effect::BurntDebris { cell, batch } = e {
                        budget.accept(*batch, IVec3::from_array(*cell).as_vec3(), camera)
                    } else {
                        false
                    }
                })
                .count();
            require(
                accepted == 15,
                "One player's debris budget starved another player",
            )?;
            let sounds=h.peers[peer].blasts.iter().filter(|e|matches!(e,sc_world::blast::Effect::Sound{directory,..} if directory=="Audio/Sizzles")).count();
            require(
                sounds == 4,
                "One player's sizzle budget starved another player",
            )?;
        }
        h.runtime.core.save()?;
        let restored = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        require(
            serde_json::to_value(&restored.simulation.terrain_fire().audio_random).unwrap()
                == serde_json::to_value(&h.runtime.core.simulation.terrain_fire().audio_random)
                    .unwrap(),
            "Per-player fire audio RNG lost on server save",
        )?;
        require(
            serde_json::from_value::<Intent>(
                serde_json::json!({"Input":{"active":true,"BurntDebris":{"cell":[0,65,0]}}}),
            )
            .is_err(),
            "Client can forge burnt debris",
        )?;
        reports.push(serde_json::json!({"transport":if tcp{"TCP owner + local observer"}else{"local owner + TCP observer"},"authoritative_burned_cells":40,"burn_events_per_peer":40,"independent_particle_budget_per_peer":15,"independent_sizzles_per_peer":4,"per_player_fallback_audio_rng_saved":true,"forged_effect_rejected":true}));
    }
    Ok(serde_json::json!(reports))
}
pub fn thermal() -> Result<serde_json::Value, String> {
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let mut h = Harness::new()?;
        h.runtime
            .core
            .simulation
            .set_catalog(Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?);
        let catalog = h.runtime.core.simulation.catalog().clone();
        for (&id, b) in &catalog.blocks {
            h.runtime.core.simulation.terrain_mut().collidable[id as usize] = b.collidable;
            h.runtime.core.simulation.terrain_mut().ray_flags[id as usize] = b.ray_flags;
        }
        sc_validation::courses::prepare_thermometer_course(&mut h.runtime.core)?;
        let owner = h.add(tcp, None)?;
        let observer = h.add(!tcp, None)?;
        for peer in [owner, observer] {
            let seq = h.peers[peer].send(Intent::Input(Input::default()))?;
            h.wait(|h| h.peers[peer].accepted(seq) == Some(true))?;
        }
        h.wait(|h| {
            h.peers[owner].thermometers.len() == 2 && h.peers[observer].thermometers.len() == 2
        })
        .map_err(|e| {
            format!(
                "{e}: initial gauge snapshots {:?} / {:?}; server {:?}",
                h.peers[owner].thermometers,
                h.peers[observer].thermometers,
                h.runtime
                    .core
                    .meter_views(h.runtime.core.simulation.spawn_point())
            )
        })?;
        require(
            h.peers[owner].thermometers == h.peers[observer].thermometers,
            "Gauge readings differ between clients",
        )?;
        let saved_meters = h.runtime.core.simulation.saved_meters();
        let meters = saved_meters.as_ref().unwrap();
        let warm = meters.reading(IVec3::new(2, 65, 0));
        let cold = meters.reading(IVec3::new(-2, 65, 0));
        require(warm > cold, "Campfire did not warm the nearer gauge")?;
        let revision = h.runtime.core.revision();
        h.runtime.core.simulation.time_mut().elapsed += 4.;
        h.runtime.core.update_meters();
        require(
            h.runtime.core.revision() == revision,
            "Reading refresh changed logical terrain revision",
        )?;
        h.runtime.core.edit(IVec3::new(3, 65, 0), 209);
        for _ in 0..180 {
            h.runtime.core.simulation.time_mut().elapsed += f64::from(DT);
            h.runtime.core.update_meters();
        }
        let cooled = h
            .runtime
            .core
            .simulation
            .saved_meters()
            .as_ref()
            .unwrap()
            .reading(IVec3::new(2, 65, 0));
        require(cooled < warm, "Gauge did not cool after removing heat")?;
        h.runtime.core.save()?;
        let mut restored = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        let meter_json =
            |core: &Core| serde_json::to_value(core.simulation.saved_meters()).unwrap();
        require(
            meter_json(&restored) == meter_json(&h.runtime.core),
            "Gauge work list lost on save",
        )?;
        for _ in 0..180 {
            for c in [&mut h.runtime.core, &mut restored] {
                c.simulation.time_mut().elapsed += f64::from(DT);
                c.update_meters();
            }
            require(
                meter_json(&restored) == meter_json(&h.runtime.core),
                "Gauge schedule diverged after reload",
            )?;
        }
        h.runtime.core.edit(IVec3::new(2, 65, -1), 0);
        h.runtime.core.meters_modified();
        require(
            h.runtime
                .core
                .simulation
                .terrain()
                .value(IVec3::new(2, 65, 0))
                == 0,
            "Unsupported gauge survived",
        )?;
        require(
            h.runtime
                .core
                .simulation
                .pickables()
                .any(|p| p.value & 1023 == 120),
            "Unsupported gauge did not drop",
        )?;
        h.wait(|h| {
            h.peers[owner].thermometers.len() == 1 && h.peers[observer].thermometers.len() == 1
        })
        .map_err(|e| {
            format!(
                "{e}: removed gauge snapshots {:?} / {:?}; server {:?}",
                h.peers[owner].thermometers,
                h.peers[observer].thermometers,
                h.runtime
                    .core
                    .meter_views(h.runtime.core.simulation.spawn_point())
            )
        })?;
        require(serde_json::from_value::<Intent>(serde_json::json!({"Input":{"active":true,"thermometers":[{"cell":[2,65,0],"reading":100}]}})).is_err(),"Client can forge temperature")?;
        reports.push(serde_json::json!({"transport":if tcp{"TCP owner + local observer"}else{"local owner + TCP observer"},"cold":cold,"warm":warm,"cooled":cooled,"read_only_replication":true,"logical_terrain_revision_preserved":true,"saved_schedule_replay_ticks":180,"unsupported_gauge_dropped_and_replicated":true,"forged_reading_rejected":true}));
    }
    Ok(serde_json::json!(reports))
}
pub fn clothing() -> Result<serde_json::Value, String> {
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let mut h = Harness::new()?;
        h.runtime
            .core
            .simulation
            .set_catalog(Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?);
        let owner = h.add(tcp, None)?;
        let observer = h.add(!tcp, None)?;
        let id = h.peers[owner].id;
        sc_validation::clothing_parity::prepare_course(&mut h.runtime.core)?;
        let ready = h.peers[observer].send(Intent::Input(Input::default()))?;
        h.wait(|h| h.peers[observer].accepted(ready) == Some(true))?;
        let active = h.peers[owner].send(Intent::Input(Input {
            active: true,
            ..Default::default()
        }))?;
        h.wait(|h| h.peers[owner].accepted(active) == Some(true))?;
        let intent = |core: &Core, from: u8, to: u8, split| {
            let a = &core.player(id).unwrap();
            let slot = |i: u8| {
                if i < 26 {
                    a.view.inventory.slot(i as usize)
                } else {
                    a.clothing
                        .as_ref()
                        .unwrap()
                        .slot(i as usize - sc_world::clothing::FIRST)
                }
            };
            Intent::ClothingMove {
                from,
                to,
                source: slot(from),
                target: slot(to),
                single: false,
                split,
            }
        };
        let before = h.runtime.core.player(id).unwrap().view.clothes.clone();
        let equip = intent(&h.runtime.core, 0, 51, false);
        let seq = h.peers[owner].send(equip.clone())?;
        h.wait(|h| h.peers[owner].accepted(seq).is_some())?;
        require(
            h.peers[owner].accepted(seq) == Some(true),
            "Coat drag rejected",
        )?;
        let worn = h.runtime.core.player(id).unwrap().view.clothes.clone();
        require(
            worn.layers[1].len() == before.layers[1].len() + 1
                && worn.insulation > before.insulation,
            "Garment metadata did not select torso / add insulation",
        )?;
        require(
            worn.movement < before.movement,
            "Coat did not affect walking speed",
        )?;
        h.wait(|h| {
            h.peers[owner]
                .you
                .as_ref()
                .is_some_and(|v| v.clothes == worn)
                && h.peers[observer]
                    .others
                    .iter()
                    .any(|v| v.id == id && v.clothes_layers == worn.layers)
        })?;
        let seq = h.peers[owner].send(equip)?;
        h.wait(|h| h.peers[owner].accepted(seq).is_some())?;
        require(
            h.peers[owner].accepted(seq) == Some(false),
            "Stale clothing move duplicated a coat",
        )?;
        for (from, split) in [(1, false), (2, true)] {
            let op = intent(&h.runtime.core, from, 49, split);
            let seq = h.peers[owner].send(op)?;
            h.wait(|h| h.peers[owner].accepted(seq).is_some())?;
            require(
                h.peers[owner].accepted(seq) == Some(false),
                "Layering / split-click constraint bypassed",
            )?;
        }
        let body = h
            .runtime
            .core
            .player(id)
            .unwrap()
            .body
            .as_ref()
            .ok_or("No authoritative body")?;
        require(
            body.profile.density == worn.density
                && body.profile.walk == h.runtime.core.simulation.catalog().bodies["Player"].walk
                && h.runtime.core.player(id).unwrap().level_factors(2).speed == worn.movement,
            "Clothing density / separate authoritative speed factor diverged",
        )?;
        // Original empty-source drag swaps out the outer layer.
        let op = intent(&h.runtime.core, 16, 49, false);
        let seq = h.peers[owner].send(op)?;
        h.wait(|h| h.peers[owner].accepted(seq).is_some())?;
        require(
            h.peers[owner].accepted(seq) == Some(true),
            "Empty-slot undressing rejected",
        )?;
        require(
            h.runtime.core.player(id).unwrap().view.clothes.layers == before.layers
                && h.runtime
                    .core
                    .player(id)
                    .unwrap()
                    .view
                    .inventory
                    .slot(16)
                    .value
                    == 203 | (6 << 14),
            "Undressing did not conserve coat and layers",
        )?;
        let op = intent(&h.runtime.core, 4, 48, false);
        let seq = h.peers[owner].send(op)?;
        h.wait(|h| h.peers[owner].accepted(seq) == Some(true))?;
        require(
            h.runtime.core.player(id).unwrap().view.clothes.density > before.density,
            "Chain mail did not add density",
        )?;
        let op = intent(&h.runtime.core, 16, 48, false);
        let seq = h.peers[owner].send(op)?;
        h.wait(|h| h.peers[owner].accepted(seq) == Some(true))?;
        // Compare server armor entry point against the already source-verified kernel,
        // including serialized RNG and damage after multiple stochastic body-part hits.
        let mut expected = h.runtime.core.player(id).unwrap().clothing.clone().unwrap();
        let mut absorbed = 0;
        for _ in 0..32 {
            let (power, _) = expected.armor(5., false);
            let actual = h.runtime.core.armor_power(id, 5.);
            require(
                actual.to_bits() == power.to_bits(),
                "Server armor power differs from reference kernel",
            )?;
            absorbed += usize::from(actual < 5.);
        }
        require(absorbed > 0, "Armor scenario never absorbed damage")?;
        let state_json = |s: &sc_world::clothing::State| serde_json::to_value(s).unwrap();
        require(
            state_json(
                h.runtime
                    .core
                    .player(id)
                    .unwrap()
                    .clothing
                    .as_ref()
                    .unwrap(),
            ) == state_json(&expected),
            "Server armor state/RNG diverged",
        )?;
        h.runtime.core.save()?;
        let mut restored = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        require(
            state_json(restored.player(id).unwrap().clothing.as_ref().unwrap())
                == state_json(&expected),
            "Clothing save lost layers/density/RNG",
        )?;
        for _ in 0..32 {
            let a = restored.armor_power(id, 5.);
            let b = h.runtime.core.armor_power(id, 5.);
            require(
                a.to_bits() == b.to_bits()
                    && state_json(restored.player(id).unwrap().clothing.as_ref().unwrap())
                        == state_json(
                            h.runtime
                                .core
                                .player(id)
                                .unwrap()
                                .clothing
                                .as_ref()
                                .unwrap(),
                        ),
                "Armor continuation diverged after reload",
            )?;
        }
        require(
            serde_json::from_value::<Intent>(
                serde_json::json!({"Input":{"active":true,"clothes":{"layers":[[],[],[],[]]}}}),
            )
            .is_err(),
            "Client can forge clothing state",
        )?;
        reports.push(serde_json::json!({"owner":if tcp {"TCP"} else {"local"}, "observer":if tcp {"local"} else {"TCP"},"metadata_slot_selection":true,"owner_and_observer_layers_replicated":true,"stale_move_rejected":true,"layer_and_split_constraints":true,"body_density_and_walk_profile":true,"empty_source_drag_undresses":true,"armor_hits":64,"absorbed_hits_before_reload":absorbed,"saved_rng_and_density_continuation":true,"forged_clothing_rejected":true}));
    }
    Ok(serde_json::json!(reports))
}
pub fn vitals() -> Result<serde_json::Value, String> {
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let mut h = Harness::new()?;
        h.runtime
            .core
            .simulation
            .set_catalog(Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?);
        let catalog = h.runtime.core.simulation.catalog().clone();
        for (&id, b) in &catalog.blocks {
            h.runtime.core.simulation.terrain_mut().collidable[id as usize] = b.collidable;
            h.runtime.core.simulation.terrain_mut().friction[id as usize] = b.friction;
            h.runtime.core.simulation.terrain_mut().no_smooth_rise[id as usize] = b.no_smooth_rise;
            h.runtime.core.simulation.terrain_mut().ray_flags[id as usize] = b.ray_flags;
        }
        let owner = h.add(tcp, None)?;
        let observer = h.add(!tcp, None)?;
        let id = h.peers[owner].id;
        sc_validation::courses::prepare_vitals_course(&mut h.runtime.core)?;
        let observer_id = h.peers[observer].id;
        let side = h.runtime.core.simulation.spawn_point();
        h.runtime
            .core
            .simulation
            .configure_player(observer_id, |actor| {
                actor.view.position = [side[0], side[1], side[2] + 2.5];
            })
            .unwrap();
        let seq = h.peers[observer].send(Intent::Input(Input::default()))?;
        h.wait(|h| h.peers[observer].accepted(seq) == Some(true))?;
        // Enter the original deep-water course through ordinary movement inputs.
        for _ in 0..100 {
            let seq = h.peers[owner].send(Intent::Input(Input {
                active: true,
                axes: [1., 0., 0.],
                yaw: 0.,
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[owner].accepted(seq) == Some(true))?;
            if h.runtime.core.player(id).unwrap().view.position[0] > 0.5 {
                break;
            }
        }
        require(
            h.runtime.core.player(id).unwrap().view.position[0] > 0.5,
            &format!(
                "Did not walk into water course: {:?}",
                h.runtime.core.player(id).unwrap().body
            ),
        )?;
        for _ in 0..150 {
            let seq = h.peers[owner].send(Intent::Input(Input {
                active: true,
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[owner].accepted(seq) == Some(true))?;
        }
        let a = &h.runtime.core.player(id).unwrap();
        require(
            a.body
                .as_ref()
                .is_some_and(|b| b.immersion_factor > 0.2 && b.immersion_fluid == Some(18)),
            &format!(
                "Wading scenario did not immerse authoritative body: {:?}; wet {} temp {}",
                a.body, a.vitals.wetness, a.vitals.temperature
            ),
        )?;
        require(a.vitals.wetness > 0.8, "Water did not wet clothes")?;
        require(
            a.vitals.temperature < 12. && a.vitals.target < 12.,
            "Wet body did not cool in water",
        )?;
        require(
            a.vitals.insulation(a.view.clothes, 2) < a.view.clothes.insulation,
            "Wet clothing retained dry insulation",
        )?;
        let expected = a.view.vitals.clone();
        let seq = h.peers[owner].send(Intent::Input(Input::default()))?;
        h.wait(|h| h.peers[owner].accepted(seq) == Some(true))?;
        h.wait(|h| {
            h.peers[owner]
                .you
                .as_ref()
                .is_some_and(|v| v.vitals == expected)
                && h.peers[observer]
                    .others
                    .iter()
                    .any(|v| v.id == id)
        })?;
        require(
            h.peers[owner]
                .vital_notices
                .iter()
                .any(|s| s == "You are completely wet"),
            "Original delayed completely-wet notice was not delivered",
        )?;
        h.runtime.core.save()?;
        let mut restored = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        let state_json = |c: &Core| serde_json::to_value(c.player(id).unwrap().vitals).unwrap();
        require(
            state_json(&restored) == state_json(&h.runtime.core),
            "Body temperature/wetness save state diverged",
        )?;
        restored
            .simulation
            .restore_connections(h.runtime.core.simulation.connected())
            .unwrap();
        for _ in 0..90 {
            for c in [&mut restored, &mut h.runtime.core] {
                let tick = c.tick();
                let mut a = c.player(id).unwrap().saved();
                a.input = Input {
                    active: true,
                    ..Default::default()
                };
                a.last_input = tick;
                c.put_player(a.view.id, a);
                c.step();
            }
            require(
                state_json(&restored) == state_json(&h.runtime.core),
                "Physiology/notification schedule diverged after reload",
            )?;
        }
        // Runtime wetness, rather than a constant, must select the wet wear period.
        let c = &mut h.runtime.core;
        let mut a = c.player(id).unwrap().saved();
        a.clothing_motion = true;
        a.clothing.as_mut().unwrap().last_time = Some(749.5);
        let mut wet = a.clothing.clone().unwrap();
        let mut dry = wet.clone();
        wet.update(750., DT, a.view.level, false, true, true, a.vitals.wetness);
        dry.update(750., DT, a.view.level, false, true, true, 0.);
        c.put_player(a.view.id, a);
        require(
            wet.random.state() != dry.random.state(),
            "Wear scenario did not distinguish wet/dry intervals",
        )?;
        c.simulation.time_mut().elapsed = 750.;
        c.update_clothing();
        require(
            serde_json::to_value(c.player(id).unwrap().clothing.as_ref().unwrap()).unwrap()
                == serde_json::to_value(&wet).unwrap(),
            "Production clothing update ignored runtime wetness",
        )?;
        // Temperature injuries enter general health directly, never the armor roll.
        let mut a = c.player(id).unwrap().saved();
        a.view.health = 1.;
        a.vitals.temperature = 2.;
        let armor_random = a.clothing.as_ref().unwrap().random.state();
        c.put_player(a.view.id, a);
        c.simulation.time_mut().elapsed = 10.;
        c.update_vitals();
        require(
            c.player(id).unwrap().view.health == 0.95 && c.player(id).unwrap().vitals.ice > 0.,
            "Hypothermia damage / ice factor not integrated",
        )?;
        require(
            c.player(id)
                .unwrap()
                .clothing
                .as_ref()
                .unwrap()
                .random
                .state()
                == armor_random,
            "Temperature damage incorrectly consulted armor",
        )?;
        for x in 17..=23 {
            for y in 64..=69 {
                for z in -3..=3 {
                    c.edit(IVec3::new(x, y, z), 3);
                }
            }
        }
        for x in 18..=22 {
            for y in 65..=68 {
                for z in -2..=2 {
                    c.edit(IVec3::new(x, y, z), 0);
                }
            }
        }
        c.edit(IVec3::new(21, 65, 0), 92);
        let mut a = c.player(id).unwrap().saved();
        a.body = Some(sc_world::locomotion::Body::from_eye(Vec3::new(
            20.5,
            65. + sc_world::locomotion::EYE,
            0.5,
        )));
        a.view.position = [20.5, 65. + sc_world::locomotion::EYE, 0.5];
        a.view.health = 1.;
        a.clothing = Some(sc_world::clothing::State::new(id as u32));
        a.view.clothes = a.clothing.as_ref().unwrap().into();
        a.vitals = sc_world::vitals::State {
            temperature: 24.,
            ..Default::default()
        };
        c.put_player(a.view.id, a);
        c.simulation.time_mut().elapsed = 300.02;
        c.update_vitals();
        require(
            c.player(id).unwrap().view.health == 0.95 && c.player(id).unwrap().vitals.bar == 6,
            &format!(
                "Overheat damage / bar selection not integrated: {:?}, health {}",
                c.player(id).unwrap().view.vitals,
                c.player(id).unwrap().view.health
            ),
        )?;
        c.simulation.time_mut().elapsed = 304.02;
        c.update_vitals();
        require(
            c.player(id).unwrap().vitals.blackout > 0.
                && c.player(id).unwrap().vital_sounds.is_some(),
            "Overheat blackout/moan not integrated",
        )?;
        require(serde_json::from_value::<Intent>(serde_json::json!({"Input":{"active":true,"vitals":{"wetness":0,"temperature":12}}})).is_err(),"Client can forge body vitals")?;
        reports.push(serde_json::json!({"owner":if tcp{"TCP"}else{"local"},"observer":if tcp{"local"}else{"TCP"},"ordinary_input_enters_water":true,"wetness":expected.wetness,"temperature":expected.temperature,"target":expected.target,"wet_insulation_reduced":true,"wetness_and_temperature_readonly_replication":true,"delayed_notice_delivered":true,"saved_continuation_ticks":90,"runtime_wetness_selects_clothing_wear":true,"hypothermia_bypasses_armor":true,"overheat_damage_bar_blackout_and_moan":true,"forged_vitals_rejected":true}));
    }
    Ok(serde_json::json!(reports))
}
pub fn weather() -> Result<serde_json::Value, String> {
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let mut h = Harness::new()?;
        h.runtime
            .core
            .simulation
            .set_catalog(Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?);
        sc_validation::weather_ui::prepare_course(&mut h.runtime.core, 0.125, 1)?;
        let owner = h.add(tcp, None)?;
        let observer = h.add(!tcp, None)?;
        let id = h.peers[owner].id;
        let observer_id = h.peers[observer].id;
        h.runtime
            .core
            .simulation
            .configure_player(observer_id, |actor| {
                actor.view.position = [7.5, 65. + sc_world::locomotion::EYE, 6.5];
            })
            .unwrap();
        let ready = h.peers[observer].send(Intent::Input(Input::default()))?;
        h.wait(|h| h.peers[observer].accepted(ready) == Some(true))?;
        let until = h.runtime.core.simulation.time().elapsed + 6.3;
        while h.runtime.core.simulation.time().elapsed < until {
            h.peers[owner].send(Intent::Input(Input {
                active: true,
                ..Default::default()
            }))?;
            h.pump()?;
        }
        let stop = h.peers[owner].send(Intent::Input(Input::default()))?;
        h.wait(|h| h.peers[owner].accepted(stop) == Some(true))?;
        h.wait(|h| h.peers[owner].weather == h.peers[observer].weather)?;
        let wet = h.runtime.core.player(id).unwrap().vitals.wetness;
        let covered = h.runtime.core.player(observer_id).unwrap().vitals.wetness;
        require(
            wet > 0.2 && covered == 0.,
            "Rain exposure or roof shelter does not affect wetness",
        )?;
        require(
            h.peers[owner].weather == Some(h.runtime.core.simulation.time().weather_view()),
            "Weather snapshot differs from authority",
        )?;
        let paused = serde_json::to_value(&h.runtime.core.simulation.time().weather).unwrap();
        for _ in 0..20 {
            h.pump()?;
        }
        require(
            serde_json::to_value(&h.runtime.core.simulation.time().weather).unwrap() == paused,
            "Paused weather advanced",
        )?;
        let open = IVec3::new(-2, 65, 1);
        let roof = IVec3::new(7, 65, 4);
        require(
            h.runtime.core.simulation.terrain().value(open) >> 14 == 14
                && h.runtime.core.simulation.terrain().value(roof) >> 14 == 15,
            &format!(
                "Rain does not distinguish exposed/sheltered campfires: {} {}",
                h.runtime.core.simulation.terrain().value(open),
                h.runtime.core.simulation.terrain().value(roof)
            ),
        )?;
        h.wait(|h| {
            h.peers[observer]
                .others
                .iter()
                .any(|p| p.id == id)
        })?;
        for _ in 0..180 {
            if h.runtime.core.player(id).unwrap().view.position[0] > 6.1 {
                break;
            }
            h.peers[owner].send(Intent::Input(Input {
                active: true,
                axes: [1., 0., 0.],
                ..Default::default()
            }))?;
            h.pump()?;
        }
        require(
            h.runtime.core.player(id).unwrap().view.position[0] > 6.1,
            "Ordinary input could not enter shelter",
        )?;
        let roof_wet = h.runtime.core.player(id).unwrap().vitals.wetness;
        let until = h.runtime.core.simulation.time().elapsed + 2.;
        while h.runtime.core.simulation.time().elapsed < until {
            h.peers[owner].send(Intent::Input(Input {
                active: true,
                ..Default::default()
            }))?;
            h.pump()?;
        }
        require(
            h.runtime.core.player(id).unwrap().vitals.wetness < roof_wet,
            "Shelter did not stop wetting",
        )?;
        h.runtime.core.simulation.time_mut().calendar.year = 0.625;
        h.runtime.core.simulation.time_mut().calendar.reload();
        for _ in 0..180 {
            if h.runtime.core.player(id).unwrap().view.position[0] < 1. {
                break;
            }
            h.peers[owner].send(Intent::Input(Input {
                active: true,
                axes: [-1., 0., 0.],
                ..Default::default()
            }))?;
            h.pump()?;
        }
        require(
            h.runtime.core.player(id).unwrap().view.position[0] < 1.,
            "Ordinary input could not leave shelter",
        )?;
        let before_snow = h.runtime.core.player(id).unwrap().vitals.wetness;
        let until = h.runtime.core.simulation.time().elapsed + 2.;
        while h.runtime.core.simulation.time().elapsed < until {
            h.peers[owner].send(Intent::Input(Input {
                active: true,
                ..Default::default()
            }))?;
            h.pump()?;
        }
        require(
            sc_world::weather::column(h.runtime.core.simulation.terrain(), 0, 6).kind == 1
                && h.runtime.core.player(id).unwrap().vitals.wetness < before_snow,
            "Snow incorrectly wets the player",
        )?;
        h.runtime.core.save()?;
        let mut a = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        let mut b = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        require(
            a.simulation.time().weather.precipitation == 0.
                && a.simulation.time().weather.precipitation_end.is_none()
                && a.simulation.time().weather.random.state()
                    == h.runtime.core.simulation.time().weather.random.state(),
            "Original load fade reset / manual infinity / server RNG save differ",
        )?;
        a.simulation
            .restore_connections(h.runtime.core.simulation.connected())
            .unwrap();
        b.simulation
            .restore_connections(a.simulation.connected())
            .unwrap();
        for _ in 0..90 {
            for c in [&mut a, &mut b] {
                c.command(
                    id,
                    c.player(id).unwrap().view.acknowledged + 1,
                    c.tick(),
                    Intent::Input(Input {
                        active: true,
                        ..Default::default()
                    }),
                )?;
                c.step();
            }
            require(
                a.simulation.time().weather_view() == b.simulation.time().weather_view(),
                "Weather forks diverged after reload",
            )?;
        }
        let mut forged = serde_json::to_value(Input::default()).unwrap();
        forged["weather"] = serde_json::json!({"precipitation":0});
        require(
            serde_json::from_value::<Intent>(serde_json::json!({"Input":forged})).is_err(),
            "Client can forge weather",
        )?;
        reports.push(serde_json::json!({"owner":if tcp{"TCP"}else{"local"},"observer":if tcp{"local"}else{"TCP"},"rain_wetness":wet,"roof_wetness":covered,"weather_readonly_equal":true,"paused_weather":true,"rain_reduces_open_campfire":true,"roof_protects_campfire":true,"ordinary_walk_into_shelter_dries":true,"snow_does_not_wet":true,"original_load_resets_intensity":true,"manual_infinity_and_rng_saved":true,"restored_fork_ticks":90,"forged_weather_rejected":true}));
    }
    Ok(serde_json::json!({"protocol":VERSION,"cohorts":reports}))
}
pub fn calendar() -> Result<serde_json::Value, String> {
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let mut h = Harness::new()?;
        let owner = h.add(tcp, None)?;
        let observer = h.add(!tcp, None)?;
        let id = h.peers[owner].id;
        // Production clients send an initial Input even while paused. Until that
        // handshake the runtime deliberately withholds snapshots and chunks.
        let observer_ready = h.peers[observer].send(Intent::Input(Input::default()))?;
        h.wait(|h| h.peers[observer].accepted(observer_ready) == Some(true))?;
        let initial = h.runtime.core.simulation.time().calendar.year;
        while h.runtime.core.simulation.time().calendar.game_time < 5.05 {
            h.peers[owner].send(Intent::Input(Input {
                active: true,
                ..Default::default()
            }))?;
            h.pump()?;
        }
        let seq = h.peers[owner].send(Intent::Input(Input::default()))?;
        h.wait(|h| h.peers[owner].accepted(seq) == Some(true))?;
        require(
            h.runtime.core.simulation.time().calendar.year == initial + 10. / (24. * 1200.),
            "Year did not advance once at the original five-second phase",
        )?;
        h.wait(|h| h.peers[owner].environment == h.peers[observer].environment)
            .map_err(|e| {
                format!(
                    "{e}: owner {:?}, observer {:?}, active {:?}",
                    h.peers[owner].environment,
                    h.peers[observer].environment,
                    h.runtime
                        .core
                        .players()
                        .map(|p| p.input.active)
                        .collect::<Vec<_>>()
                )
            })?;
        require(
            h.peers[owner].environment.as_ref()
                == Some(
                    &h.runtime
                        .core
                        .simulation
                        .time()
                        .calendar
                        .view(h.runtime.core.simulation.time().elapsed),
                ),
            "Calendar snapshot differs from authority",
        )?;
        let paused = (
            h.runtime.core.simulation.time().elapsed,
            h.runtime.core.simulation.time().calendar.game_time,
            h.runtime.core.simulation.time().calendar.year,
        );
        for _ in 0..20 {
            h.pump()?;
        }
        require(
            paused
                == (
                    h.runtime.core.simulation.time().elapsed,
                    h.runtime.core.simulation.time().calendar.game_time,
                    h.runtime.core.simulation.time().calendar.year,
                ),
            "Paused simulation advances the calendar",
        )?;
        let gauge = IVec3::new(3, 65, 0);
        h.runtime.core.edit(gauge - IVec3::Z, 3);
        h.runtime.core.edit(gauge, 120);
        h.runtime.core.update_meters();
        let warm_reading = h
            .runtime
            .core
            .simulation
            .saved_meters()
            .as_ref()
            .unwrap()
            .reading(gauge);
        let before_revision = h.runtime.core.revision();
        let before_cells = h.runtime.core.chunk(key(gauge)).data;
        let mut replica = Terrain::new(42, true);
        for chunk in h.peers[observer].chunks.values() {
            apply_chunk(&mut replica, chunk.clone())?;
        }
        replica.dirty.clear();
        let point = IVec3::new(0, 65, 0);
        let warm_tint = replica.tint_at(point, 8, true);
        h.runtime.core.simulation.time_mut().calendar = sc_world::calendar::State {
            year: 0.625,
            changing: false,
            mode: 1,
            ..Default::default()
        };
        h.runtime.core.simulation.time_mut().calendar.reload();
        let winter = h
            .runtime
            .core
            .simulation
            .time()
            .calendar
            .view(h.runtime.core.simulation.time().elapsed);
        h.runtime
            .core
            .simulation
            .terrain_mut()
            .set_environment(winter.clone());
        h.wait(|h| h.peers[observer].environment.as_ref() == Some(&winter))
            .map_err(|e| {
                format!(
                    "{e}: winter expected {winter:?}, received {:?}, clock {}",
                    h.peers[observer].environment,
                    h.runtime.core.simulation.time().elapsed
                )
            })?;
        replica.set_environment(winter.clone());
        require(
            winter.season_temperature == -24
                && winter.sky == 1.
                && replica.tint_at(point, 8, true) != warm_tint
                && !replica.dirty.is_empty(),
            "Winter climate does not recolor client terrain",
        )?;
        let world = sc_world::thermal::TerrainWorld {
            world: h.runtime.core.simulation.terrain(),
            time: h.runtime.core.simulation.time().elapsed,
        };
        require(
            sc_world::thermal::World::season(&world) == -24.
                && sc_world::thermal::World::sky(&world) == 1.,
            "Meters ignore authoritative season/daylight",
        )?;
        let expected_reading = sc_world::thermal::calculate(&world, gauge, 0., 0.)
            .environment
            .round_ties_even() as i32;
        // Re-register a real gauge through the production Environment adapter.
        // This catches an adapter still using summer even if LiveWorld is correct.
        h.runtime.core.simulation.restore_meters(None)?;
        h.runtime.core.update_meters();
        let cold_reading = h
            .runtime
            .core
            .simulation
            .saved_meters()
            .as_ref()
            .unwrap()
            .reading(gauge);
        require(
            cold_reading == expected_reading && cold_reading < warm_reading,
            "Production gauge ignored the seasonal environment",
        )?;
        require(
            h.runtime.core.revision() == before_revision
                && h.runtime.core.chunk(key(gauge)).data == before_cells,
            "Season color changes mutate logical terrain",
        )?;
        // Original cached starts survive a live year change, then rebuild on Load.
        h.runtime.core.simulation.time_mut().calendar = sc_world::calendar::State {
            changing: false,
            ..Default::default()
        };
        h.runtime.core.simulation.time_mut().calendar.year = 0.625;
        h.runtime.core.simulation.time_mut().elapsed = 479.9;
        let cached = h
            .runtime
            .core
            .simulation
            .time()
            .calendar
            .view(h.runtime.core.simulation.time().elapsed);
        h.runtime.core.simulation.time_mut().calendar.game_time = 23.;
        h.runtime.core.save()?;
        let mut a = Core::open(h.runtime.core.launch_config(), catalog())?;
        let mut b = Core::open(h.runtime.core.launch_config(), catalog())?;
        let loaded = a
            .simulation
            .time()
            .calendar
            .view(a.simulation.time().elapsed);
        require(
            a.simulation.time().calendar.game_time == 0.
                && a.simulation.time().calendar.year == 0.625
                && loaded.starts != cached.starts
                && cached.sky - loaded.sky > 0.5,
            "Original load-cached day boundaries or session clock reset differ",
        )?;
        a.simulation
            .restore_connections(h.runtime.core.simulation.connected())
            .unwrap();
        b.simulation
            .restore_connections(a.simulation.connected())
            .unwrap();
        for _ in 0..90 {
            for c in [&mut a, &mut b] {
                c.command(
                    id,
                    c.player(id).unwrap().view.acknowledged + 1,
                    c.tick(),
                    Intent::Input(Input {
                        active: true,
                        ..Default::default()
                    }),
                )?;
                c.step();
            }
            require(
                a.simulation
                    .time()
                    .calendar
                    .view(a.simulation.time().elapsed)
                    == b.simulation
                        .time()
                        .calendar
                        .view(b.simulation.time().elapsed),
                "Restored calendar forks diverge",
            )?;
        }
        require(
            serde_json::from_value::<Intent>(
                serde_json::json!({"Input":{"active":true,"environment":{"year":0.5}}}),
            )
            .is_err(),
            "Client can forge calendar state",
        )?;
        reports.push(serde_json::json!({"owner":if tcp{"TCP"}else{"local"},"observer":if tcp{"local"}else{"TCP"},"original_five_second_phase":true,"paused_clock":true,"readonly_replication":true,"winter_temperature":winter.season_temperature,"terrain_color_invalidated_without_block_revision":true,"meters_use_calendar":true,"original_load_rebuilds_day_boundaries":true,"session_clock_resets_on_load":true,"restored_fork_ticks":90,"forged_calendar_rejected":true}));
    }
    Ok(serde_json::json!({"protocol":VERSION,"cohorts":reports}))
}
pub fn sky_clock() -> Result<serde_json::Value, String> {
    let mut h = Harness::new()?;
    let owner = h.add(false, None)?;
    for _ in 0..35 {
        h.peers[owner].send(Intent::Input(Input {
            active: true,
            ..Default::default()
        }))?;
        h.pump()?;
    }
    let stop = h.peers[owner].send(Intent::Input(Input::default()))?;
    h.wait(|h| h.peers[owner].accepted(stop) == Some(true))?;
    let clock = h.runtime.core.simulation.time().calendar.game_time;
    require(clock > 0., "Session clock did not advance")?;
    let late = h.add(true, None)?;
    require(
        h.peers[late].game_time == clock,
        "Late TCP Welcome uses a client clock",
    )?;
    let ready = h.peers[late].send(Intent::Input(Input::default()))?;
    h.wait(|h| {
        h.peers[late].accepted(ready) == Some(true)
            && h.peers[owner].game_time == clock
            && h.peers[late].game_time == clock
    })?;
    let before_tick = h.runtime.core.tick();
    for _ in 0..20 {
        h.pump()?;
    }
    require(
        h.runtime.core.tick() > before_tick
            && h.runtime.core.simulation.time().calendar.game_time == clock,
        "Paused sky clock follows transport tick",
    )?;
    for _ in 0..35 {
        h.peers[late].send(Intent::Input(Input {
            active: true,
            ..Default::default()
        }))?;
        h.pump()?;
    }
    let stop = h.peers[late].send(Intent::Input(Input::default()))?;
    h.wait(|h| h.peers[late].accepted(stop) == Some(true))?;
    h.wait(|h| {
        h.peers[owner].game_time == h.runtime.core.simulation.time().calendar.game_time
            && h.peers[late].game_time == h.runtime.core.simulation.time().calendar.game_time
    })?;
    require(
        h.runtime.core.simulation.time().calendar.game_time > clock,
        "Active late peer does not advance shared sky clock",
    )?;
    let mut forged =
        serde_json::to_value(Intent::Input(Input::default())).map_err(|e| e.to_string())?;
    require(
        serde_json::from_value::<Intent>(forged.clone()).is_ok(),
        "Clock forgery control Input is invalid",
    )?;
    forged["Input"]["game_time"] = serde_json::json!(0.);
    require(
        serde_json::from_value::<Intent>(forged).is_err(),
        "Client can forge sky clock",
    )?;
    h.runtime.core.save()?;
    let elapsed = h.runtime.core.simulation.time().elapsed;
    let loaded = Core::open(h.runtime.core.launch_config(), catalog())?;
    require(
        loaded.simulation.time().elapsed == elapsed
            && loaded.simulation.time().calendar.game_time == 0.,
        "Load does not preserve age/reset session clock",
    )?;
    let id = h.peers[owner].id;
    require(
        matches!(
            loaded.snapshot(id),
            ServerMessage::Snapshot { game_time: 0., .. }
        ),
        "Loaded snapshot sky clock is not zero",
    )?;
    Ok(
        serde_json::json!({"protocol":VERSION,"local_owner_and_late_tcp":true,"welcome_clock_matches_authority":true,"paused_transport_ticks_preserve_cloud_phase":true,"late_active_peer_advances_shared_clock":true,"both_snapshots_match_authority":true,"forged_clock_rejected":true,"load_preserves_age_and_resets_session_clock":true}),
    )
}
pub fn lightning() -> Result<serde_json::Value, String> {
    let mut reports = Vec::new();
    for tcp in [false, true] {
        for leaves in [true, false] {
            let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
            let mut c = core(dir.path(), true)?;
            c.simulation.set_catalog(
                Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
            );
            let seed = sc_sim::lightning_server::prepare_course(&mut c, 0., leaves)?;
            let target = IVec3::new(2, 65, 0);
            let mut tokens = Vec::new();
            for (i, p) in [
                [0.5, 65. + sc_world::locomotion::EYE, 0.5],
                [0.5, 65. + sc_world::locomotion::EYE, 2.5],
            ]
            .into_iter()
            .enumerate()
            {
                let (id, token) = c.join(format!("Lightning {i}"), None)?;
                c.simulation
                    .configure_player(id, |actor| {
                        actor.view.position = p;
                    })
                    .unwrap();
                c.disconnect(id);
                tokens.push(token);
            }
            // All controlled terrain/weather/spawns are prepared before transfer.
            // Runtime and both transport clients use only normal Input from here.
            let runtime = Runtime::new(
                c,
                Some("127.0.0.1:0".parse().unwrap()),
                Arc::new(AtomicBool::new(false)),
                None,
            )?;
            let mut h = Harness {
                runtime,
                peers: Vec::new(),
                _dir: dir,
            };
            let owner = h.add(tcp, Some(tokens[0].clone()))?;
            let observer = h.add(!tcp, Some(tokens[1].clone()))?;
            let ready = h.peers[observer].send(Intent::Input(Input::default()))?;
            h.wait(|h| h.peers[observer].accepted(ready) == Some(true))?;
            for _ in 0..100 {
                h.peers[owner].send(Intent::Input(Input {
                    active: true,
                    ..Default::default()
                }))?;
                h.pump()?;
                if !h.peers[owner].strikes.is_empty() && !h.peers[observer].strikes.is_empty() {
                    break;
                }
            }
            require(
                h.peers[owner].strikes.len() == 1
                    && h.peers[owner].strikes == h.peers[observer].strikes,
                "Automatic lightning not identical on local/TCP",
            )?;
            let view = h.peers[owner].strikes[0].clone();
            let fragments = |p: &Peer| {
                p.blasts
                    .iter()
                    .filter_map(|effect| match effect {
                        sc_world::blast::Effect::Debris(e) if e.spec.strength == 2.5 => {
                            Some(e.clone())
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            h.wait(|h| {
                !fragments(&h.peers[owner]).is_empty() && !fragments(&h.peers[observer]).is_empty()
            })?;
            let bursts = fragments(&h.peers[owner]);
            require(
                bursts.len() == 1 && bursts == fragments(&h.peers[observer]),
                "Lightning fragments not identical on local/TCP",
            )?;
            require(
                bursts[0].value == 15
                    && bursts[0].position == [2.5, 66.5, 0.5]
                    && sc_world::block_debris::Pool::new(
                        bursts[0].seed,
                        Vec3::from_array(bursts[0].position),
                        bursts[0].spec,
                        1.,
                    )
                    .particles
                    .len()
                        == 125,
                "Natural lightning did not emit source 125-particle glass burst",
            )?;
            require(
                view.position == target.as_vec3().to_array(),
                "Natural strike missed course peak",
            )?;
            let stop = h.peers[owner].send(Intent::Input(Input::default()))?;
            h.wait(|h| h.peers[owner].accepted(stop) == Some(true))?;
            h.wait(|h| {
                h.peers[owner].lightning == h.runtime.core.simulation.storm().shown
                    && h.peers[observer].lightning == h.runtime.core.simulation.storm().shown
            })?;
            let id = h.peers[owner].id;
            let other = h.peers[observer].id;
            require(
                h.runtime.core.player(id).unwrap().view.lightning_strikes == 1
                    && h.runtime.core.player(other).unwrap().view.lightning_strikes == 1,
                "Lightning stats not authoritative",
            )?;
            if leaves {
                require(
                    h.runtime
                        .core
                        .simulation
                        .body_fire(sc_world::locomotion::BodyId::Player(id))
                        .is_some_and(|s| s.duration > 0.)
                        && h.runtime
                            .core
                            .simulation
                            .body_fire(sc_world::locomotion::BodyId::Player(other))
                            .is_some_and(|s| s.duration > 0.),
                    "Leaf-suppressed strike did not leave both nearby bodies burning",
                )?;
            } else {
                require(h.peers[owner].blasts.iter().any(|effect| matches!(effect,sc_world::blast::Effect::Explosion {center,..} if *center==[2,66,0])), "Natural lightning did not execute server explosion")?;
            }
            require(
                h.runtime.core.simulation.terrain().value(target) == if leaves { 15 } else { 0 },
                "Natural leaves suppression/explosion not applied",
            )?;
            let paused = serde_json::to_value(h.runtime.core.simulation.storm()).unwrap();
            let flash = h.runtime.core.simulation.storm().shown.clone();
            let clock = h.runtime.core.simulation.time().calendar.game_time;
            for _ in 0..40 {
                h.pump()?;
            }
            require(
                h.runtime.core.simulation.storm().shown == flash
                    && h.runtime.core.simulation.time().calendar.game_time == clock
                    && serde_json::to_value(h.runtime.core.simulation.storm()).unwrap() == paused,
                "Paused lightning advanced",
            )?;
            let late = h.add(true, None)?;
            require(
                h.peers[late].lightning == flash && h.peers[late].strikes.is_empty(),
                "Late Welcome did not preserve flash or replayed thunder event",
            )?;
            let command = h.peers[late].send(Intent::Input(Input::default()))?;
            h.wait(|h| h.peers[late].accepted(command) == Some(true))?;
            h.runtime.core.save()?;
            let loaded = Core::open(
                h.runtime.core.launch_config(),
                Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
            )?;
            require(
                loaded.simulation.storm().random.state()
                    == h.runtime.core.simulation.storm().random.state()
                    && loaded.simulation.storm().next == h.runtime.core.simulation.storm().next
                    && loaded.simulation.storm().active.is_none()
                    && loaded.simulation.storm().shown.is_none()
                    && loaded.simulation.storm().last == 0.,
                "Lightning save RNG/ID or transient reload mismatch",
            )?;
            require(
                loaded.player(id).unwrap().view.lightning_strikes == 1
                    && loaded.simulation.terrain().chunks.len()
                        == h.runtime.core.simulation.terrain().chunks.len(),
                "Lightning stats/chunk residency not saved",
            )?;
            for _ in 0..50 {
                h.peers[owner].send(Intent::Input(Input {
                    active: true,
                    ..Default::default()
                }))?;
                h.pump()?;
            }
            let stop = h.peers[owner].send(Intent::Input(Input::default()))?;
            h.wait(|h| h.peers[owner].accepted(stop) == Some(true))?;
            h.wait(|h| {
                h.peers[owner].lightning == h.runtime.core.simulation.storm().shown
                    && h.peers[observer].lightning == h.runtime.core.simulation.storm().shown
                    && h.peers[late].lightning == h.runtime.core.simulation.storm().shown
            })?;
            require(
                h.runtime.core.simulation.storm().active.is_none(),
                "Server flash never decayed",
            )?;
            let mut forged = serde_json::to_value(Intent::Input(Input::default())).unwrap();
            forged["Input"]["lightning"] = serde_json::json!({"position":[2,65,0]});
            require(
                serde_json::from_value::<Intent>(forged).is_err()
                    && serde_json::from_str::<Intent>(r#"{"Lightning":{"position":[2,65,0]}}"#)
                        .is_err(),
                "Client can forge strike",
            )?;
            reports.push(serde_json::json!({"owner":if tcp{"TCP"}else{"local"},"observer":if tcp{"local"}else{"TCP"},"leaves":leaves,"seed":seed,"natural_strike_position":view.position,"both_events_identical":true,"leaf_case_both_players_burning":leaves,"explosion_case_server_effect_received":!leaves,"both_stats_saved":true,"leaves_suppress_explosion":leaves,"server_explosion_destroys_target":!leaves,"pause_freezes_flash":true,"late_welcome_flash_without_event_replay":true,"saved_rng_and_next_id":true,"reload_clears_transient_flash":true,"server_decay_replicated_to_three_peers":true,"forged_strike_rejected":true,"post_transfer_mutation":"normal Input only"}));
        }
    }
    Ok(serde_json::json!({"protocol":VERSION,"cases":reports}))
}
pub fn block_fragments() -> Result<serde_json::Value, String> {
    let mut reports = Vec::new();
    for tcp in [false, true] {
        for (value, observer_x, visible) in [
            (3, 2.5, true),
            (3, 15.9, true),
            (3, 16.1, false),
            (21 | (17 << 14), 2.5, true),
            (256 | (10 << 14), 2.5, true),
        ] {
            let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
            let mut c = core(dir.path(), false)?;
            c.simulation.set_catalog(
                Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
            );
            c.simulation
                .set_spawn_point([0.5, 65. + sc_world::locomotion::EYE, 4.5]);
            c.simulation.clear_creatures();
            let target = IVec3::new(0, 66, 1);
            c.edit(target, value);
            let mut tokens = Vec::new();
            for (i, p) in [
                [0.5, 65. + sc_world::locomotion::EYE, 4.5],
                [observer_x, 65. + sc_world::locomotion::EYE, 1.],
            ]
            .into_iter()
            .enumerate()
            {
                let (id, token) = c.join(format!("Fragment {i}"), None)?;
                c.simulation
                    .configure_player(id, |actor| {
                        actor.view.position = p;
                    })
                    .unwrap();
                c.disconnect(id);
                tokens.push(token);
            }
            let expected = sc_world::block_properties::world_debris(
                c.simulation.terrain(),
                value,
                target.as_vec3() + Vec3::splat(0.5),
                1.,
            )
            .unwrap();
            let runtime = Runtime::new(
                c,
                Some("127.0.0.1:0".parse().unwrap()),
                Arc::new(AtomicBool::new(false)),
                None,
            )?;
            let mut h = Harness {
                runtime,
                peers: Vec::new(),
                _dir: dir,
            };
            let owner = h.add(tcp, Some(tokens[0].clone()))?;
            let observer = h.add(!tcp, Some(tokens[1].clone()))?;
            let ready = h.peers[observer].send(Intent::Input(Input::default()))?;
            h.wait(|h| h.peers[observer].accepted(ready) == Some(true))?;
            let observed = h.target(target);
            let action = h.peers[owner].send(Intent::Input(Input {
                active: true,
                dig: true,
                yaw: 0.,
                pitch: 0.,
                target: Some(observed),
                ..Default::default()
            }))?;
            h.wait(|h| {
                h.peers[owner].accepted(action) == Some(true)
                    && h.runtime.core.simulation.terrain().value(target) == 0
            })?;
            let stop = h.peers[owner].send(Intent::Input(Input::default()))?;
            h.wait(|h| h.peers[owner].accepted(stop) == Some(true))?;
            let bursts = |peer: &Peer| {
                peer.blasts
                    .iter()
                    .filter_map(|e| {
                        if let sc_world::blast::Effect::Debris(e) = e {
                            Some(e.clone())
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>()
            };
            h.wait(|h| !bursts(&h.peers[owner]).is_empty())?;
            if visible {
                h.wait(|h| !bursts(&h.peers[observer]).is_empty())?;
            }
            for _ in 0..5 {
                h.pump()?;
            }
            let a = bursts(&h.peers[owner]);
            let b = bursts(&h.peers[observer]);
            require(
                a.len() == 1
                    && a[0].id == 1
                    && a[0].value == value
                    && a[0].position == [0.5, 66.5, 1.5]
                    && a[0].spec == expected,
                "Acting peer did not receive exact authoritative fragment event",
            )?;
            require(
                if visible { a == b } else { b.is_empty() },
                "Original integer-cell 16m fragment range not preserved",
            )?;
            let pool = sc_world::block_debris::Pool::new(
                a[0].seed,
                Vec3::from_array(a[0].position),
                a[0].spec,
                1.,
            );
            require(
                pool.particles.len() == 50,
                "Normal destruction fragment strength/count wrong",
            )?;
            h.runtime.core.save()?;
            let loaded = Core::open(
                h.runtime.core.launch_config(),
                Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
            )?;
            require(
                loaded.simulation.visual_sequence() == 2
                    && loaded.simulation.terrain().value(target) == 0,
                "Fragment sequence or terrain not saved",
            )?;
            require(
                serde_json::from_str::<Intent>(r#"{"Debris":{"value":3,"position":[0,66,1]}}"#)
                    .is_err(),
                "Client can forge fragment intent",
            )?;
            let mut forged = serde_json::to_value(Intent::Input(Input::default())).unwrap();
            forged["Input"]["debris"] = serde_json::json!({"strength":125});
            require(
                serde_json::from_value::<Intent>(forged).is_err(),
                "Client can forge fragment Input field",
            )?;
            reports.push(serde_json::json!({"owner":if tcp{"TCP"}else{"local"},"value":value,"observer_x":observer_x,"observer_receives":visible,"normal_dig_only":true,"owner_not_lost_while_actor_out_of_map":true,"server_resolved_spec":a[0].spec,"source_particle_count":50,"integer_cell_distance_gate":true,"next_sequence_saved":true,"forgery_rejected":true}));
        }
    }
    Ok(serde_json::json!({"protocol":VERSION,"cases":reports}))
}
pub fn mining_phase() -> Result<serde_json::Value, String> {
    let mut reports = Vec::new();
    let reference: serde_json::Value = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../tests/fixtures/miner24/reference.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    let frames = reference["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "glass-bare-30hz")
        .unwrap()["frames"]
        .as_array()
        .unwrap();
    for tcp in [false, true] {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let mut c = core(dir.path(), true)?;
        c.simulation
            .set_catalog(Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?);
        sc_ui_hud::block_debris_ui::prepare_course(&mut c)?;
        let target = IVec3::new(0, 66, 1);
        let mut tokens = Vec::new();
        for (i, x) in [0.5, 3.5].into_iter().enumerate() {
            let (id, token) = c.join(format!("Miner {i}"), None)?;
            c.simulation
                .configure_player(id, |actor| {
                    actor.view.position = [x, 65. + sc_world::locomotion::EYE, 4.5];
                })
                .unwrap();
            c.disconnect(id);
            tokens.push(token);
        }
        let runtime = Runtime::new(
            c,
            Some("127.0.0.1:0".parse().unwrap()),
            Arc::new(AtomicBool::new(false)),
            None,
        )?;
        let mut h = Harness {
            runtime,
            peers: Vec::new(),
            _dir: dir,
        };
        let owner = h.add(tcp, Some(tokens[0].clone()))?;
        let observer = h.add(!tcp, Some(tokens[1].clone()))?;
        let ready = h.peers[owner].send(Intent::Input(Input {
            yaw: 0.,
            ..Default::default()
        }))?;
        h.wait(|h| h.peers[owner].accepted(ready) == Some(true))?;
        let stop = h.peers[observer].send(Intent::Input(Input::default()))?;
        h.wait(|h| h.peers[observer].accepted(stop) == Some(true))?;
        h.wait(|h| h.peers[owner].chunks.contains_key(&key(target)))?;
        let chunk = &h.peers[owner].chunks[&key(target)];
        let observed = Target {
            cell: target.to_array(),
            value: 15,
            revision: chunk.revision,
        };
        let mut trace = Vec::new();
        let mut first = None;
        for _ in 0..130 {
            h.peers[owner].send(Intent::Input(Input {
                active: true,
                dig: true,
                yaw: 0.,
                pitch: 0.,
                target: Some(observed.clone()),
                ..Default::default()
            }))?;
            h.pump()?;
            let core = &h.runtime.core;
            let view = &core.player(h.peers[owner].id).unwrap().view;
            if core.simulation.time().calendar.game_time <= 0. {
                continue;
            }
            let start = *first.get_or_insert(core.simulation.time().calendar.game_time);
            let relative = ((core.simulation.time().calendar.game_time - start) / f64::from(DT))
                .round() as usize;
            let f = &frames[relative];
            let expected_phase = f["phase"].as_f64().unwrap() as f32;
            require(
                view.dig_time == f["dig_time"].as_f64().unwrap() as f32,
                "Authoritative dig time differs from reference value",
            )?;
            let expected_progress = f["progress"].as_f64().unwrap() as f32;
            require(
                view.poking == expected_phase,
                "Authoritative poke phase differs from reference frame",
            )?;
            require(
                view.mining.map_or(0., |(_, p)| p) == expected_progress,
                "Authoritative elapsed-time dig progress differs from original",
            )?;
            trace.push(serde_json::json!({"frame":relative+1,"phase":view.poking,"progress":view.mining.map_or(0.,|(_,p)|p)}));
            if core.simulation.terrain().value(target) == 0 {
                break;
            }
        }
        require(
            trace.len() == 95,
            "Original glass completion did not occur on frame 95",
        )?;
        let stop = h.peers[owner].send(Intent::Input(Input {
            yaw: 0.,
            ..Default::default()
        }))?;
        h.wait(|h| h.peers[owner].accepted(stop) == Some(true))?;
        let fragments = |p: &Peer| {
            p.blasts
                .iter()
                .filter_map(|e| match e {
                    sc_world::blast::Effect::Debris(e) => Some(e.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        h.wait(|h| {
            fragments(&h.peers[owner]).len() == 13 && fragments(&h.peers[observer]).len() == 13
        })?;
        let events = fragments(&h.peers[owner]);
        require(
            events == fragments(&h.peers[observer]),
            "Source hit events differ across local/TCP",
        )?;
        let taps: Vec<_> = events.iter().filter(|e| e.spec.strength == 0.35).collect();
        let finish = events.iter().filter(|e| e.spec.strength == 1.).count();
        require(
            taps.len() == 12 && finish == 1,
            "Original 12 partial hits plus final break missing",
        )?;
        let expected_times: Vec<_> = frames
            .iter()
            .filter(|f| !f["created_counts"].as_array().unwrap().is_empty())
            .map(|f| f["time"].as_f64().unwrap())
            .collect();
        require(
            taps.iter().zip(&expected_times).all(|(e, &time)| {
                (e.at - time).abs() < 1e-9 && e.position == [0.5, 65. + sc_world::locomotion::EYE, 2.1]
            }),
            "Partial hit time or HitPoint(0.1) differs from original",
        )?;
        require(
            events
                .iter()
                .map(|e| {
                    sc_world::block_debris::Pool::new(e.seed, Vec3::from_array(e.position), e.spec, 1.)
                        .particles
                        .len()
                })
                .collect::<Vec<_>>()
                == [vec![17; 12], vec![50]].concat(),
            "Source hit/break particle counts changed",
        )?;
        let flash = h
            .runtime
            .core
            .player(h.peers[owner].id)
            .unwrap()
            .view
            .poking;
        let clock = h.runtime.core.simulation.time().calendar.game_time;
        for _ in 0..30 {
            h.pump()?;
        }
        require(
            h.runtime.core.simulation.time().calendar.game_time == clock
                && h.runtime
                    .core
                    .player(h.peers[owner].id)
                    .unwrap()
                    .view
                    .poking
                    == flash,
            "Paused mining phase advanced",
        )?;
        h.peers[owner].saved = false;
        let save = h.peers[owner].send(Intent::Save)?;
        h.wait(|h| h.peers[owner].saved && h.peers[owner].accepted(save) == Some(true))?;
        let loaded = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        require(
            loaded.simulation.terrain().value(target) == 0
                && loaded.simulation.visual_sequence() == 14
                && loaded.player(h.peers[owner].id).unwrap().view.poking == 0.
                && loaded
                    .player(h.peers[owner].id)
                    .unwrap()
                    .view
                    .mining
                    .is_none(),
            "Miner reload did not retain destruction and clear transient phase",
        )?;
        let mut forged = serde_json::to_value(Intent::Input(Input::default())).unwrap();
        forged["Input"]["poking"] = serde_json::json!(1.);
        require(
            serde_json::from_value::<Intent>(forged).is_err(),
            "Client can forge miner phase",
        )?;
        reports.push(serde_json::json!({"owner":if tcp{"TCP"}else{"local"},"observer":if tcp{"local"}else{"TCP"},"source_frames_compared":trace.len(),"partial_hits":12,"partial_particles_each":17,"full_break_particles":50,"source_hit_times":expected_times,"events_identical":true,"pause_freezes_phase":true,"reload_clears_transient_phase":true,"saved_next_fragment":14,"forged_phase_rejected":true,"post_transfer_actions":"normal Input/Save only","trace":trace}));
    }
    Ok(serde_json::json!({"protocol":VERSION,"cases":reports}))
}

pub fn material_impacts() -> Result<serde_json::Value, String> {
    let mut reports = Vec::new();
    let original: serde_json::Value = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../tests/fixtures/miner24/reference.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    let glass = original["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "glass-bare-30hz")
        .unwrap();
    let times: Vec<_> = glass["frames"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["result"] == true || !f["created_counts"].as_array().unwrap().is_empty())
        .map(|f| f["time"].as_f64().unwrap())
        .collect();
    for tcp in [false, true] {
        for x in [3.5, 10.5, 400.5] {
            let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
            let mut c = core(dir.path(), true)?;
            c.simulation.set_catalog(
                Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
            );
            sc_ui_hud::block_debris_ui::prepare_course(&mut c)?;
            let listeners = [
                [0.5, 65. + sc_world::locomotion::EYE, 4.5],
                [x, 65. + sc_world::locomotion::EYE, 4.5],
            ];
            let mut tokens = Vec::new();
            for (i, p) in listeners.into_iter().enumerate() {
                let (id, token) = c.join(format!("Material audio {i}"), None)?;
                c.simulation
                    .configure_player(id, |actor| {
                        actor.view.position = p;
                    })
                    .unwrap();
                c.disconnect(id);
                tokens.push(token);
            }
            let runtime = Runtime::new(
                c,
                Some("127.0.0.1:0".parse().unwrap()),
                Arc::new(AtomicBool::new(false)),
                None,
            )?;
            let mut h = Harness {
                runtime,
                peers: Vec::new(),
                _dir: dir,
            };
            let owner = h.add(tcp, Some(tokens[0].clone()))?;
            let observer = h.add(!tcp, Some(tokens[1].clone()))?;
            for peer in [owner, observer] {
                let seq = h.peers[peer].send(Intent::Input(Input {
                    yaw: 0.,
                    ..Default::default()
                }))?;
                h.wait(|h| h.peers[peer].accepted(seq) == Some(true))?;
            }
            let target = IVec3::new(0, 66, 1);
            h.wait(|h| h.peers[owner].chunks.contains_key(&key(target)))?;
            let observed = Target {
                cell: target.to_array(),
                value: 15,
                revision: h.peers[owner].chunks[&key(target)].revision,
            };
            for _ in 0..120 {
                h.peers[owner].send(Intent::Input(Input {
                    active: true,
                    dig: true,
                    yaw: 0.,
                    pitch: 0.,
                    target: Some(observed.clone()),
                    ..Default::default()
                }))?;
                h.pump()?;
                if h.runtime.core.simulation.terrain().value(target) == 0 {
                    break;
                }
            }
            let stop = h.peers[owner].send(Intent::Input(Input {
                yaw: 0.,
                ..Default::default()
            }))?;
            h.wait(|h| {
                h.peers[owner].accepted(stop) == Some(true)
                    && h.peers[owner].material_sounds.len() == 13
                    && h.peers[observer].material_sounds.len() == 13
            })?;
            let mut expected = sc_world::material_audio::State::new(42 ^ 0x534d5049, 42 ^ 0x534d434c);
            for (i, &time) in times.iter().enumerate() {
                let common = expected
                    .impact(15, target.as_vec3(), if i < 12 { 1. } else { 2. }, time)
                    .unwrap();
                for (peer, p) in [(owner, listeners[0]), (observer, listeners[1])] {
                    let actual = &h.peers[peer].material_sounds[i];
                    let wanted = common.for_listeners(std::iter::once(Vec3::from_array(p)));
                    require(
                        *actual == wanted,
                        "Local/TCP sound is not source selection/volume/delay for authoritative listener",
                    )?;
                }
            }
            let a = h.peers[owner].material_sounds.clone();
            let b = h.peers[observer].material_sounds.clone();
            require(
                a.iter()
                    .zip(&b)
                    .all(|(a, b)| a.name == b.name && a.pitch == b.pitch && a.id == b.id),
                "Peers do not share server clip/pitch identity",
            )?;
            let d =
                sc_world::material_audio::distance(Vec3::from_array(listeners[1]), target.as_vec3());
            require(
                b[0].volume == 0.5 * sc_world::material_audio::attenuation(d, 5., 2.),
                "Observer attenuation is not original 3D formula",
            )?;
            if x > 100. {
                require(
                    b.iter().all(|s| s.volume <= 0.05),
                    "Far sounds should be below source audible gate",
                )?;
            }
            let before = h.runtime.core.simulation.material_audio().unwrap();
            require(
                before.next == 14
                    && before.pitch.state() == expected.pitch.state()
                    && before.clips.state() == expected.clips.state(),
                "Server sound RNG differs from source stream",
            )?;
            let pitch = before.pitch.state();
            let clips = before.clips.state();
            h.peers[owner].saved = false;
            let seq = h.peers[owner].send(Intent::Save)?;
            h.wait(|h| h.peers[owner].saved && h.peers[owner].accepted(seq) == Some(true))?;
            let loaded = Core::open(
                h.runtime.core.launch_config(),
                Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
            )?;
            let state = loaded.simulation.material_audio().unwrap();
            require(
                state.next == 14 && state.pitch.state() == pitch && state.clips.state() == clips,
                "Sound sequence or RNG not saved",
            )?;
            let mut forged = serde_json::to_value(Intent::Input(Input::default())).unwrap();
            forged["Input"]["material_sound"] =
                serde_json::json!({"volume":5,"name":"Audio/Impacts/Glass/ImpactGlass1"});
            require(
                serde_json::from_value::<Intent>(forged).is_err()
                    && serde_json::from_str::<Intent>(r#"{"MaterialSound":{"name":"x"}}"#).is_err(),
                "Client can forge material sound",
            )?;
            reports.push(serde_json::json!({"owner":if tcp{"TCP"}else{"local"},"observer_x":x,"normal_inputs_only":true,"sounds_each":13,"source_partial_volume":a[0].volume,"source_completion_volume":a[12].volume,"observer_first_volume":b[0].volume,"observer_distance":d,"shared_clip_and_pitch":true,"integer_cell_position":true,"original_hit_times_and_delay":true,"sound_rng_and_sequence_saved":true,"forgery_rejected":true,"post_transfer_actions":"normal Input/Save only"}));
        }
    }
    Ok(serde_json::json!({"protocol":VERSION,"cases":reports}))
}

pub fn footsteps() -> Result<serde_json::Value, String> {
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let mut c = Core::open(
            Config {
                natural_spawning: false,
                seed: 42,
                flat: true,
                survival: true,
                save: dir.path().join("world.server.json"),
                source: None,
            },
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        sc_ui_hud::footsteps_ui::prepare_course(&mut c)?;
        let mut tokens = Vec::new();
        for (i, x) in [0.5, 3.5].into_iter().enumerate() {
            let (id, token) = c.join(format!("Footsteps {i}"), None)?;
            c.simulation
                .configure_player(id, |actor| {
                    actor.view.position = [x, 65. + sc_world::locomotion::EYE, 8.5];
                })
                .unwrap();
            c.disconnect(id);
            tokens.push(token);
        }
        let runtime = Runtime::new(
            c,
            Some("127.0.0.1:0".parse().unwrap()),
            Arc::new(AtomicBool::new(false)),
            None,
        )?;
        let mut h = Harness {
            runtime,
            peers: Vec::new(),
            _dir: dir,
        };
        let owner = h
            .add(tcp, Some(tokens[0].clone()))
            .map_err(|e| format!("footstep owner join: {e}"))?;
        let observer = h
            .add(!tcp, Some(tokens[1].clone()))
            .map_err(|e| format!("footstep observer join: {e}"))?;
        for peer in [owner, observer] {
            let seq = h.peers[peer].send(Intent::Input(Input {
                yaw: 0.,
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[peer].accepted(seq) == Some(true))?;
        }
        let id = h.peers[owner].id;
        let other = h.peers[observer].id;
        let mut phase = sc_world::footsteps::Phase::default();
        let mut random = sc_world::material_audio::State::new(42 ^ 0x534d5049, 42 ^ 0x534d434c);
        let mut wanted = [Vec::new(), Vec::new()];
        let mut clock = h.runtime.core.simulation.time().calendar.game_time;
        let mut crossed = false;
        let mut coast = 0;
        let mut frames = 0;
        for _ in 0..800 {
            let active = !crossed || coast < 25;
            h.peers[owner].send(Intent::Input(Input {
                active,
                axes: if crossed { [0.; 3] } else { [0., 0., -1.] },
                yaw: 0.,
                ..Default::default()
            }))?;
            h.pump()?;
            let a = &h.runtime.core.player(id).unwrap();
            let now = h.runtime.core.simulation.time().calendar.game_time;
            if now > clock {
                clock = now;
                frames += 1;
                let b = a.body.as_ref().unwrap();
                if phase.advance(sc_world::footsteps::Motion {
                    velocity: Vec3::from_array(b.velocity),
                    standing_velocity: Vec3::from_array(b.standing_velocity),
                    ladder: false,
                    flying: a.view.flying,
                    slip: None,
                    speed: 0.48,
                    dt: DT,
                }) {
                    let position = Vec3::from_array(b.position);
                    let cell = h
                        .runtime
                        .core
                        .simulation
                        .terrain()
                        .value((position + Vec3::Y * 0.1).floor().as_ivec3());
                    let name = sc_world::footsteps::material(
                        cell,
                        b.standing,
                        b.immersion_depth,
                        b.immersion_fluid == Some(18),
                        None,
                    );
                    let (accepted, sounds) = random.footstep(sc_world::material_audio::Footstep {
                        material: name,
                        custom: None,
                        wetness: Some(a.vitals.wetness),
                        position,
                        loudness: 1.,
                        clock: now,
                    });
                    phase.completed(accepted);
                    for sound in sounds {
                        for (slot, player) in [(0, id), (1, other)] {
                            wanted[slot].push(sound.for_listeners(std::iter::once(
                                Vec3::from_array(
                                    h.runtime.core.player(player).unwrap().view.position,
                                ),
                            )));
                        }
                    }
                }
                require(
                    phase.phase == a.footsteps.phase && phase.movement == a.footsteps.movement,
                    "Authority step phase differs from original-backed phase replay",
                )?;
            }
            if a.view.position[2] < -26. {
                crossed = true;
            }
            if crossed {
                coast += 1;
            }
            if crossed && coast > 32 {
                break;
            }
        }
        require(crossed, "Footstep normal-input route did not finish")?;
        h.wait(|h| {
            h.peers[owner].material_sounds.len() == wanted[0].len()
                && h.peers[observer].material_sounds.len() == wanted[1].len()
        })
        .map_err(|e| {
            format!(
                "footstep stream wait {e}: actual {}/{} expected {}/{}",
                h.peers[owner].material_sounds.len(),
                h.peers[observer].material_sounds.len(),
                wanted[0].len(),
                wanted[1].len()
            )
        })?;
        for (slot, peer) in [(0, owner), (1, observer)] {
            require(
                h.peers[peer].material_sounds == wanted[slot],
                "Footstep local/TCP stream differs in material/pitch/position/volume/delay",
            )?;
        }
        for name in ["Wood", "Sand", "Stone", "Water", "Squishy"] {
            require(
                wanted[0]
                    .iter()
                    .any(|s| s.name.contains(&format!("/{name}/"))),
                &format!("Missing authority footstep {name}"),
            )?;
        }
        let before = h.runtime.core.simulation.material_audio().unwrap();
        require(
            before.next == random.next
                && before.pitch.state() == random.pitch.state()
                && before.clips.state() == random.clips.state(),
            "Footstep shared cosmetic stream diverged",
        )?;
        let frozen = (clock, phase.phase, random.next);
        for _ in 0..20 {
            h.pump()?;
        }
        require(
            frozen
                == (
                    h.runtime.core.simulation.time().calendar.game_time,
                    h.runtime.core.player(id).unwrap().footsteps.phase,
                    h.runtime.core.simulation.material_audio().unwrap().next,
                ),
            "Paused footsteps advanced",
        )?;
        h.peers[owner].saved = false;
        let save = h.peers[owner].send(Intent::Save)?;
        h.wait(|h| h.peers[owner].saved && h.peers[owner].accepted(save) == Some(true))
            .map_err(|e| format!("footstep save wait: {e}"))?;
        let loaded = Core::open(
            h.runtime.core.launch_config(),
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        let restored = loaded.simulation.material_audio().unwrap();
        require(
            restored.next == random.next
                && restored.pitch.state() == random.pitch.state()
                && restored.clips.state() == random.clips.state()
                && loaded.player(id).unwrap().footsteps.phase == 0.,
            "Reload failed to retain cosmetic RNG/reset transient gait",
        )?;
        let mut forged = serde_json::to_value(Intent::Input(Input::default())).unwrap();
        forged["Input"]["footstep_phase"] = serde_json::json!(5.);
        require(
            serde_json::from_value::<Intent>(forged).is_err(),
            "Client can forge gait phase",
        )?;
        reports.push(serde_json::json!({"owner":if tcp{"TCP"}else{"local"},"post_transfer_actions":"normal Input and acknowledged Save only","source_backed_frames":frames,"sounds_each":wanted[0].len(),"materials":["Wood","Sand","Stone","Water","Squishy"],"authoritative_body_position":true,"shared_clip_and_pitch":true,"per_listener_distance_and_delay":true,"pause_freezes_phase":true,"rng_saved":true,"reload_resets_transient_phase":true,"forged_phase_rejected":true,"next_sound":random.next}));
    }
    Ok(serde_json::json!({"protocol":VERSION,"cases":reports}))
}

pub fn metabolism() -> Result<serde_json::Value, String> {
    use sc_world::locomotion::{Body, EYE};
    let mut reports = Vec::new();
    for tcp in [false, true] {
        for scenario in ["fatigue", "water-low", "starvation"] {
            let water = scenario == "water-low";
            let starving = scenario == "starvation";
            let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
            let mut c = Core::open(
                Config {
                    natural_spawning: false,
                    seed: 42,
                    flat: true,
                    survival: true,
                    save: dir.path().join("metabolism.server.json"),
                    source: None,
                },
                Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
            )?;
            sc_ui_hud::level_ui::prepare_course(&mut c)?;
            if water {
                c.simulation.set_naked_spawn(true);
                for x in 0..=12 {
                    for z in 0..=12 {
                        for y in 65..=68 {
                            c.edit(IVec3::new(x, y, z), 18);
                        }
                    }
                }
            }
            let (id, token) = c.join("Metabolism owner".into(), None)?;
            if water {
                let mut a = c.player(id).unwrap().saved();
                a.view.position = [4.5, 66. + EYE, 4.5];
                a.body = Some(Body {
                    position: [4.5, 66., 4.5],
                    ..Default::default()
                });
                let mut m = sc_world::metabolism::State::new(a.view.food, 42, 0.8);
                m.stamina = 0.05;
                m.last_stamina = 0.05;
                a.metabolism = Some(m);
                c.put_player(a.view.id, a);
            }
            if starving {
                c.simulation
                    .configure_player(id, |actor| {
                        actor.view.food = 0.;
                    })
                    .unwrap();
            }
            c.disconnect(id);
            let (observer_id, observer_token) = c.join("Metabolism observer".into(), None)?;
            let mut a = c.player(observer_id).unwrap().saved();
            a.view.position = [-5.5, 65. + EYE, -5.5];
            a.body = Some(Body {
                position: [-5.5, 65., -5.5],
                standing: Some(3),
                ..Default::default()
            });
            c.put_player(a.view.id, a);
            c.disconnect(observer_id);
            // The isolated low-water source context above is initialized before Runtime.
            // Dry fatigue starts with the ordinary stamina 1 and uses only normal requests.
            let runtime = Runtime::new(
                c,
                Some("127.0.0.1:0".parse().unwrap()),
                Arc::new(AtomicBool::new(false)),
                None,
            )?;
            let mut h = Harness {
                runtime,
                peers: Vec::new(),
                _dir: dir,
            };
            let owner = h.add(tcp, Some(token))?;
            let observer = h.add(!tcp, Some(observer_token))?;
            for p in [owner, observer] {
                let s = h.peers[p].send(Intent::Input(Input::default()))?;
                h.wait(|h| h.peers[p].accepted(s) == Some(true))?;
            }
            let mut forced = 0;
            let mut heavy = false;
            let mut min_stamina = 1f32;
            let mut tired_rate = 0.;
            let mut recovered_rate = 0.;
            let mut mining_checks = 0;
            if water {
                for _ in 0..150 {
                    let seq = h.peers[owner].send(Intent::Input(Input {
                        active: true,
                        ..Default::default()
                    }))?;
                    h.wait(|h| {
                        h.peers[owner]
                            .you
                            .as_ref()
                            .is_some_and(|v| v.acknowledged >= seq)
                    })?;
                    let m = h
                        .runtime
                        .core
                        .player(id)
                        .unwrap()
                        .metabolism
                        .as_ref()
                        .unwrap();
                    forced += usize::from(m.last_jump > 0.);
                    heavy |= m.density_modifier == 0.6;
                    min_stamina = min_stamina.min(m.stamina);
                }
                require(
                    forced > 0 && heavy && min_stamina < 0.05,
                    "Low-water fatigue did not drive server-only jump/density mechanics",
                )?;
            } else if starving {
                while h.runtime.core.simulation.time().calendar.game_time < 50.2 {
                    let seq = h.peers[owner].send(Intent::Input(Input {
                        active: true,
                        ..Default::default()
                    }))?;
                    h.wait(|h| {
                        h.peers[owner]
                            .you
                            .as_ref()
                            .is_some_and(|v| v.acknowledged >= seq)
                    })?;
                    if h.runtime.core.simulation.time().calendar.game_time < 49.9 {
                        require(
                            h.peers[owner].you.as_ref().unwrap().health == 1.,
                            "Starvation injured before the source 50-second event",
                        )?;
                    }
                }
                let v = h.peers[owner].you.as_ref().unwrap();
                require(
                    v.health == 0.95
                        && v.food == 0.
                        && v.metabolism.as_ref().unwrap().food_flash == 1,
                    "Starvation did not produce one source periodic injury/food flash",
                )?;
                require(
                    h.peers[owner]
                        .vital_notices
                        .iter()
                        .any(|text| text == "You are starving, find food!"),
                    "Source starvation notice was not replicated",
                )?;
            } else {
                for frame in 0..420 {
                    let seq = h.peers[owner].send(Intent::Input(Input {
                        active: true,
                        jump: frame % 3 == 0,
                        ..Default::default()
                    }))?;
                    h.wait(|h| {
                        h.peers[owner]
                            .you
                            .as_ref()
                            .is_some_and(|v| v.acknowledged >= seq)
                    })?;
                    let m = h.peers[owner]
                        .you
                        .as_ref()
                        .unwrap()
                        .metabolism
                        .as_ref()
                        .unwrap();
                    min_stamina = min_stamina.min(m.stamina);
                    if m.stamina < 0.04 {
                        break;
                    }
                }
                require(
                    min_stamina < 0.04,
                    "Normal jump requests did not consume stamina",
                )?;
                for _ in 0..30 {
                    let seq = h.peers[owner].send(Intent::Input(Input {
                        active: true,
                        ..Default::default()
                    }))?;
                    h.wait(|h| {
                        h.peers[owner]
                            .you
                            .as_ref()
                            .is_some_and(|v| v.acknowledged >= seq)
                    })?;
                }
                require(
                    h.peers[owner]
                        .you
                        .as_ref()
                        .unwrap()
                        .metabolism
                        .as_ref()
                        .unwrap()
                        .breath
                        .playing,
                    "Tired player did not start panting",
                )?;
                let cell = IVec3::new(0, 66, -2);
                h.wait(|h| h.peers[owner].chunks.contains_key(&key(cell)))?;
                let mut replica = Terrain::new(42, true);
                apply_chunk(&mut replica, h.peers[owner].chunks[&key(cell)].clone())?;
                let observed = Target {
                    cell: cell.to_array(),
                    value: replica.value(cell),
                    revision: h.peers[owner].chunks[&key(cell)].revision,
                };
                require(
                    observed.value == 15,
                    "Fatigue mining target was not observed glass",
                )?;
                for _ in 0..6 {
                    let seq = h.peers[owner].send(Intent::Input(Input {
                        active: true,
                        dig: true,
                        target: Some(observed.clone()),
                        ..Default::default()
                    }))?;
                    h.wait(|h| {
                        h.peers[owner]
                            .you
                            .as_ref()
                            .is_some_and(|v| v.acknowledged >= seq)
                    })?;
                    let v = h.peers[owner].you.as_ref().unwrap();
                    let strength = v.metabolism.as_ref().unwrap().strength;
                    if let Some((_, progress)) = v.mining {
                        require(
                            strength < 0.9
                                && progress == (v.dig_time / (3. / strength)).clamp(0., 1.),
                            "Mining did not consume the current authoritative fatigue strength",
                        )?;
                        mining_checks += 1;
                    }
                }
                require(mining_checks > 0, "No replicated tired mining progress")?;
                let mut rates = Vec::new();
                for recovered in [false, true] {
                    if recovered {
                        for _ in 0..420 {
                            let seq = h.peers[owner].send(Intent::Input(Input {
                                active: true,
                                ..Default::default()
                            }))?;
                            h.wait(|h| {
                                h.peers[owner]
                                    .you
                                    .as_ref()
                                    .is_some_and(|v| v.acknowledged >= seq)
                            })?;
                            if h.peers[owner]
                                .you
                                .as_ref()
                                .unwrap()
                                .metabolism
                                .as_ref()
                                .unwrap()
                                .stamina
                                > 0.85
                            {
                                break;
                            }
                        }
                    }
                    let start = h.peers[owner].you.as_ref().unwrap().position[2];
                    let began = h.peers[owner].game_time;
                    for _ in 0..60 {
                        let seq = h.peers[owner].send(Intent::Input(Input {
                            active: true,
                            axes: [0., 0., 1.],
                            ..Default::default()
                        }))?;
                        h.wait(|h| {
                            h.peers[owner]
                                .you
                                .as_ref()
                                .is_some_and(|v| v.acknowledged >= seq)
                        })?;
                    }
                    rates.push(
                        (h.peers[owner].you.as_ref().unwrap().position[2] - start)
                            / (h.peers[owner].game_time - began) as f32,
                    );
                }
                tired_rate = rates[0];
                recovered_rate = rates[1];
                require(
                    recovered_rate > 1.2 * tired_rate,
                    "Recovery did not restore authoritative walking speed",
                )?;
                let m = h.peers[owner]
                    .you
                    .as_ref()
                    .unwrap()
                    .metabolism
                    .as_ref()
                    .unwrap();
                require(
                    m.stamina > 0.8 && !m.breath.playing,
                    "Rest did not recover stamina and stop panting",
                )?;
            }
            let pause = h.peers[owner].send(Intent::Input(Input::default()))?;
            h.wait(|h| h.peers[owner].accepted(pause) == Some(true))?;
            h.wait(|h| {
                h.peers[observer].others.iter().any(|v| {
                    v.id == id
                })
            })?;
            h.peers[owner].saved = false;
            let save = h.peers[owner].send(Intent::Save)?;
            h.wait(|h| h.peers[owner].saved && h.peers[owner].accepted(save) == Some(true))?;
            let saved = &h.runtime.core.player(id).unwrap();
            let old = saved.metabolism.as_ref().unwrap();
            let loaded = Core::open(
                h.runtime.core.launch_config(),
                Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
            )?;
            let new = loaded.player(id).unwrap().metabolism.as_ref().unwrap();
            require(
                new.stamina == old.stamina
                    && new.random.state() == old.random.state()
                    && new.satiation == old.satiation,
                "Physiology save lost stamina/satiation/random state",
            )?;
            require(
                new.last_walk == [0.; 2]
                    && new.last_jump == 0.
                    && new.density_modifier == 0.
                    && !new.breath.playing
                    && new.factors.is_none(),
                "Load retained original transient physiology state",
            )?;
            let serialized = serde_json::to_value(old).unwrap();
            require(
                serialized.as_object().unwrap().len() == 3
                    && !serialized.as_object().unwrap().contains_key("last_jump"),
                "Transient physiology leaked into save",
            )?;
            reports.push(serde_json::json!({"owner":if tcp{"TCP"}else{"local"},"low_water_source_context":water,"starvation_source_context":starving,"initial_state_before_runtime":true,"normal_input_and_save_only_after_transfer":true,"minimum_stamina":min_stamina,"forced_water_jump_orders":forced,"temporary_heavy_density_observed":heavy,"tired_walk_rate":tired_rate,"recovered_walk_rate":recovered_rate,"tired_mining_progress_checks":mining_checks,"observer_readonly_state_matches":true,"stamina_satiation_rng_saved":true,"load_clears_original_transients":true,"save_acknowledged":true}));
        }
    }
    let valid = serde_json::to_value(Input::default()).unwrap();
    require(
        serde_json::from_value::<Input>(valid.clone()).is_ok(),
        "Baseline input invalid",
    )?;
    for key in [
        "metabolism",
        "stamina",
        "speed_factor",
        "density",
        "auto_jump",
        "last_walk",
        "breath",
        "clock",
    ] {
        let mut forged = valid.clone();
        forged[key] = serde_json::json!(0);
        require(
            serde_json::from_value::<Input>(forged).is_err(),
            "Client supplied physiology state",
        )?;
    }
    Ok(
        serde_json::json!({"protocol":VERSION,"cases":reports,"forged_physiology_fields_rejected":true}),
    )
}
pub fn levels() -> Result<serde_json::Value, String> {
    use sc_world::locomotion::{Body, EYE};
    let source: serde_json::Value = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../tests/fixtures/level24/movement.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    let mut reports = Vec::new();
    for tcp in [false, true] {
        for preset in ["bare", "starter", "fur", "level21-starter"] {
            for scene in ["flat-jump", "one-metre"] {
                let trace = source["cases"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|c| c["name"] == format!("{preset}-{scene}"))
                    .unwrap();
                let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
                let mut c = Core::open(
                    Config {
                        natural_spawning: false,
                        seed: 42,
                        flat: true,
                        survival: false, // Source fixed-factor movement world is Creative.
                        save: dir.path().join("world.server.json"),
                        source: None,
                    },
                    Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
                )?;
                sc_ui_hud::level_ui::prepare_course(&mut c)?;
                let (id, token) = c.join("Level owner".into(), None)?;
                let mut a = c.player(id).unwrap().saved();
                a.view.level = trace["level"].as_f64().unwrap() as f32;
                let layers: [Vec<u32>; 4] =
                    serde_json::from_value(trace["layers"].clone()).unwrap();
                let mut clothes = sc_world::clothing::State::new(42);
                for (s, v) in layers.into_iter().enumerate() {
                    clothes.set(s, v);
                }
                a.view.clothes = (&clothes).into();
                a.clothing = Some(clothes);
                let z = if scene == "flat-jump" { 4.5 } else { 0.5 };
                a.view.position = [0.5, 65. + EYE, z];
                a.body = Some(Body {
                    position: [0.5, 65., z],
                    standing: Some(3),
                    ..Default::default()
                });
                c.put_player(a.view.id, a);
                c.disconnect(id);
                let (observer_id, observer_token) = c.join("Level observer".into(), None)?;
                let mut observer = c.player(observer_id).unwrap().saved();
                observer.view.position = [-5.5, 65. + EYE, -5.5];
                observer.body = Some(Body {
                    position: [-5.5, 65., -5.5],
                    standing: Some(3),
                    ..Default::default()
                });
                c.put_player(observer.view.id, observer);
                c.disconnect(observer_id);
                // All fixture poses, stats and garments above precede Runtime ownership.
                let runtime = Runtime::new(
                    c,
                    Some("127.0.0.1:0".parse().unwrap()),
                    Arc::new(AtomicBool::new(false)),
                    None,
                )?;
                let mut h = Harness {
                    runtime,
                    peers: Vec::new(),
                    _dir: dir,
                };
                let owner = h.add(tcp, Some(token))?;
                let observer = h.add(!tcp, Some(observer_token))?;
                for peer in [owner, observer] {
                    let seq = h.peers[peer].send(Intent::Input(Input::default()))?;
                    h.wait(|h| h.peers[peer].accepted(seq) == Some(true))?;
                }
                let peak = std::cell::Cell::new(65f32);
                let climbed = std::cell::Cell::new(false);
                let mut jumped = false;
                for frame in 0..95 {
                    let b = h.runtime.core.player(id).unwrap().body.as_ref().unwrap();
                    if b.position[1] > 65.1 {
                        jumped = true;
                    }
                    let seq = h.peers[owner].send(Intent::Input(Input {
                        active: true,
                        axes: if scene == "one-metre" {
                            [1., 0., 0.]
                        } else {
                            [0.; 3]
                        },
                        jump: frame >= 9 && !jumped,
                        ..Default::default()
                    }))?;
                    h.wait(|h| {
                        let b = h.runtime.core.player(id).unwrap().body.as_ref().unwrap();
                        peak.set(peak.get().max(b.position[1]));
                        climbed.set(
                            climbed.get()
                                || b.position[0] >= 2.
                                    && (b.position[1] - 66.).abs() < 0.00002
                                    && b.standing.is_some(),
                        );
                        h.peers[owner].accepted(seq) == Some(true)
                    })?;
                }
                let expected_peak = trace["frames"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|f| f["position"][1].as_f64().unwrap() as f32)
                    .fold(65., f32::max);
                require(
                    (peak.get() - expected_peak).abs() < 0.00003,
                    "Server jump peak differs from reference trajectory",
                )?;
                if scene == "one-metre" {
                    let expected = trace["frames"].as_array().unwrap().iter().any(|f| {
                        f["position"][0].as_f64().unwrap() >= 2.
                            && (f["position"][1].as_f64().unwrap() - 66.).abs() < 0.00002
                            && f["standing"].is_number()
                    });
                    require(
                        climbed.get() == expected,
                        "One-metre platform outcome differs from original",
                    )?;
                }
                let stop = h.peers[owner].send(Intent::Input(Input::default()))?;
                h.wait(|h| h.peers[owner].accepted(stop) == Some(true))?;
                h.wait(|h| {
                    h.peers[observer].others.iter().any(|v| {
                        v.id == id && v.position == h.runtime.core.player(id).unwrap().view.position
                    })
                })?;
                let seq = h.peers[owner].send(Intent::Save)?;
                h.wait(|h| h.peers[owner].accepted(seq) == Some(true) && h.peers[owner].saved)?;
                let loaded = Core::open(
                    h.runtime.core.launch_config(),
                    Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
                )?;
                require(
                    loaded.player(id).unwrap().view.level
                        == h.runtime.core.player(id).unwrap().view.level
                        && loaded.player(id).unwrap().view.clothes
                            == h.runtime.core.player(id).unwrap().view.clothes,
                    "Level/clothes save lost state",
                )?;
                reports.push(serde_json::json!({"transport":if tcp{"TCP owner + local observer"}else{"local owner + TCP observer"},"preset":preset,"scene":scene,"source_speed_factor":trace["factors"][2],"peak_feet_y":peak.get(),"source_peak_feet_y":expected_peak,"climbed_one_metre":climbed.get(),"initial_state_before_runtime":true,"input_only_after_transfer":true,"observer_matches":true,"acknowledged_save":true}));
            }
        }
    }
    let dig_source: serde_json::Value = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../tests/fixtures/level24/reference.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    let mut mining = Vec::new();
    for tcp in [false, true] {
        for lv in [1., 5., 10., 21.] {
            let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
            let mut c = Core::open(
                Config {
                    natural_spawning: false,
                    seed: 42,
                    flat: true,
                    survival: true,
                    save: dir.path().join("mining.server.json"),
                    source: None,
                },
                Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
            )?;
            sc_ui_hud::level_ui::prepare_course(&mut c)?;
            let (id, token) = c.join("Level miner".into(), None)?;
            c.simulation
                .configure_player(id, |actor| {
                    actor.view.level = lv;
                })
                .unwrap();
            c.disconnect(id);
            let runtime = Runtime::new(
                c,
                Some("127.0.0.1:0".parse().unwrap()),
                Arc::new(AtomicBool::new(false)),
                None,
            )?;
            let mut h = Harness {
                runtime,
                peers: Vec::new(),
                _dir: dir,
            };
            let owner = h.add(tcp, Some(token))?;
            let ready = h.peers[owner].send(Intent::Input(Input::default()))?;
            h.wait(|h| h.peers[owner].accepted(ready) == Some(true))?;
            let cell = IVec3::new(0, 66, -2);
            h.wait(|h| h.peers[owner].chunks.contains_key(&key(cell)))?;
            let mut replica = Terrain::new(42, true);
            apply_chunk(&mut replica, h.peers[owner].chunks[&key(cell)].clone())?;
            let observed = Target {
                cell: cell.to_array(),
                value: replica.value(cell),
                revision: h.peers[owner].chunks[&key(cell)].revision,
            };
            require(observed.value == 15, "Observed mining target is not glass")?;
            let duration = dig_source["dig"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r[0].as_f64() == Some(lv as f64) && r[1] == 15 && r[2] == 0)
                .unwrap()[3]
                .as_f64()
                .unwrap() as f32;
            let mut checks = 0;
            let mut last_progress = 0.;
            let mut broken = false;
            for _ in 0..160 {
                let seq = h.peers[owner].send(Intent::Input(Input {
                    active: true,
                    dig: true,
                    target: Some(observed.clone()),
                    ..Default::default()
                }))?;
                h.wait(|h| h.peers[owner].accepted(seq).is_some())?;
                let v = h.peers[owner].you.as_ref().unwrap();
                if let Some((_, progress)) = v.mining {
                    require(
                        progress == ((v.dig_time / duration).clamp(0., 1.)),
                        "Replicated dig progress did not use reference level-dependent duration",
                    )?;
                    checks += 1;
                    last_progress = progress;
                }
                if h.runtime.core.simulation.terrain().value(cell) == 0 {
                    broken = true;
                    break;
                }
            }
            require(
                checks > 30 && last_progress > 0.95 && broken,
                "Level-dependent mining did not progress to a normal completed break",
            )?;
            let stop = h.peers[owner].send(Intent::Input(Input::default()))?;
            h.wait(|h| h.peers[owner].accepted(stop) == Some(true))?;
            mining.push(serde_json::json!({"transport":if tcp{"TCP"}else{"local"},"level":lv,"source_dig_seconds":duration,"replica_progress_checks":checks,"completed_normal_break":broken,"client_observed_chunk_target":true,"initial_level_before_runtime":true}));
        }
    }
    let valid = serde_json::to_value(Input::default()).unwrap();
    require(
        serde_json::from_value::<Input>(valid.clone()).is_ok(),
        "Baseline Input invalid",
    )?;
    for key in ["speed_factor", "strength", "stamina", "level", "position"] {
        let mut forged = valid.clone();
        forged[key] = serde_json::json!(10);
        require(
            serde_json::from_value::<Input>(forged).is_err(),
            "Client can forge level/movement factor",
        )?;
    }
    Ok(
        serde_json::json!({"cases":reports,"mining":mining,"forged_factor_fields_rejected":true,"protocol_unchanged":VERSION}),
    )
}
pub fn ladders() -> Result<serde_json::Value, String> {
    let mut reports = Vec::new();
    let original: serde_json::Value = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../tests/fixtures/ladders24/body.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    for tcp in [false, true] {
        for material in [59, 213] {
            let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
            let mut c = Core::open(
                Config {
                    natural_spawning: false,
                    seed: 42,
                    flat: true,
                    survival: false, // Original full-body ladder fixture uses Creative mode.
                    save: dir.path().join("world.server.json"),
                    source: None,
                },
                Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
            )?;
            // Original numeric course uses SpeedFactor=1 and no garments.
            // This initial state is prepared before Runtime takes ownership.
            c.simulation.set_naked_spawn(true);
            sc_ui_hud::ladder_ui::prepare_course(&mut c)?;
            let x = if material == 59 { 0.5 } else { 3.5 };
            let mut tokens = Vec::new();
            for (i, p) in [
                [x, 65. + sc_world::locomotion::EYE, 1.1],
                [9.5, 65. + sc_world::locomotion::EYE, 1.1],
            ]
            .into_iter()
            .enumerate()
            {
                let (id, token) = c.join(format!("Ladder {i}"), None)?;
                let mut a = c.player(id).unwrap().saved();
                a.view.position = p;
                a.body = Some(sc_world::locomotion::Body {
                    position: [p[0], 65., p[2]],
                    standing: Some(3),
                    ..Default::default()
                });
                c.put_player(a.view.id, a);
                c.disconnect(id);
                tokens.push(token);
            }
            let runtime = Runtime::new(
                c,
                Some("127.0.0.1:0".parse().unwrap()),
                Arc::new(AtomicBool::new(false)),
                None,
            )?;
            let mut h = Harness {
                runtime,
                peers: Vec::new(),
                _dir: dir,
            };
            let owner = h.add(tcp, Some(tokens[0].clone()))?;
            let observer = h.add(!tcp, Some(tokens[1].clone()))?;
            for peer in [owner, observer] {
                let seq = h.peers[peer].send(Intent::Input(Input {
                    yaw: 0.,
                    ..Default::default()
                }))?;
                h.wait(|h| h.peers[peer].accepted(seq) == Some(true))?;
            }
            let trace = original["traces"]
                .as_array()
                .unwrap()
                .iter()
                .find(|t| t["id"] == material && t["name"].as_str().unwrap().ends_with("-up"))
                .unwrap();
            let mut checked = 0;
            let mut clock = 0.;
            for _ in 0..125 {
                h.peers[owner].send(Intent::Input(Input {
                    active: true,
                    axes: [0., 0., -1.],
                    yaw: 0.,
                    ..Default::default()
                }))?;
                h.pump()?;
                let now = h.runtime.core.simulation.time().calendar.game_time;
                if now == clock {
                    continue;
                }
                clock = now;
                let f = &trace["frames"][checked];
                let a = &h.runtime.core.player(h.peers[owner].id).unwrap();
                let b = a.body.as_ref().unwrap();
                for axis in 0..3 {
                    let offset = if axis == 0 { x - 0.5 } else { 0. };
                    require(
                        (b.position[axis] - offset - f["position"][axis].as_f64().unwrap() as f32)
                            .abs()
                            < 0.000003,
                        &format!(
                            "Ladder {} owner_tcp={} frame {} axis {} actual {:?} expected {} clock {} profile {:?}",
                            material,
                            tcp,
                            checked + 1,
                            axis,
                            b.position,
                            f["position"],
                            now,
                            b.profile
                        ),
                    )?;
                    require(
                        (b.velocity[axis] - f["velocity"][axis].as_f64().unwrap() as f32).abs()
                            < 0.000003,
                        "Production local/TCP ladder velocity differs from original",
                    )?;
                }
                require(
                    b.motion.ladder == f["ladder"].as_u64().map(|v| v as u32)
                        && b.motion.activation == f["activation"].as_f64().unwrap(),
                    "Authority ladder state/cooldown differs from original",
                )?;
                checked += 1;
                if checked == 120 {
                    break;
                }
            }
            require(checked == 120, "Ladder source replay missing frames")?;
            let seq = h.peers[owner].send(Intent::Input(Input {
                yaw: 0.,
                ..Default::default()
            }))?;
            h.wait(|h| h.peers[owner].accepted(seq) == Some(true))?;
            h.wait(|h| {
                h.peers[owner].material_sounds.len() == h.peers[observer].material_sounds.len()
            })?;
            let a = h.peers[owner].material_sounds.clone();
            let b = &h.peers[observer].material_sounds;
            require(
                !a.is_empty()
                    && a.iter()
                        .zip(b)
                        .all(|(a, b)| a.id == b.id && a.name == b.name && a.pitch == b.pitch),
                "Ladder material sound identity differs across peers",
            )?;
            require(
                a.iter().any(|s| {
                    s.name.contains(if material == 59 {
                        "/WoodenLadder/"
                    } else {
                        "/MetalLadder/"
                    })
                }),
                "Ladder material not selected by authority",
            )?;
            h.peers[owner].saved = false;
            let seq = h.peers[owner].send(Intent::Save)?;
            h.wait(|h| h.peers[owner].saved && h.peers[owner].accepted(seq) == Some(true))?;
            let loaded = Core::open(
                h.runtime.core.launch_config(),
                Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
            )?;
            require(
                loaded
                    .player(h.peers[owner].id)
                    .unwrap()
                    .body
                    .as_ref()
                    .unwrap()
                    .motion
                    .ladder
                    .is_none(),
                "Transient ladder value persisted",
            )?;
            let mut forged = serde_json::to_value(Intent::Input(Input::default())).unwrap();
            forged["Input"]["ladder"] = serde_json::json!(59);
            require(
                serde_json::from_value::<Intent>(forged).is_err(),
                "Client can set ladder attachment",
            )?;
            reports.push(serde_json::json!({"owner":if tcp{"TCP"}else{"local"},"ladder":material,"original_full_body_frames":checked,"shared_sound_identity":true,"normal_inputs_only":true,"reload_resets_transient_attachment":true,"forged_attachment_rejected":true}));
        }
    }
    for tcp in [false, true] {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let mut c = Core::open(
            Config {
                natural_spawning: false,
                seed: 42,
                flat: true,
                survival: true,
                save: dir.path().join("world.server.json"),
                source: None,
            },
            Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
        )?;
        sc_ui_hud::ladder_ui::prepare_course(&mut c)?;
        let (id, token) = c.join("Ladder builder".into(), None)?;
        let p = [7.5, 65. + sc_world::locomotion::EYE, 3.5];
        let mut a = c.player(id).unwrap().saved();
        a.view.position = p;
        a.view.inventory.add_slot(0, 59, 1);
        c.put_player(a.view.id, a);
        c.disconnect(id);
        let runtime = Runtime::new(
            c,
            Some("127.0.0.1:0".parse().unwrap()),
            Arc::new(AtomicBool::new(false)),
            None,
        )?;
        let mut h = Harness {
            runtime,
            peers: Vec::new(),
            _dir: dir,
        };
        let owner = h.add(tcp, Some(token))?;
        let seq = h.peers[owner].send(Intent::Input(Input {
            yaw: std::f32::consts::FRAC_PI_2,
            ..Default::default()
        }))?;
        h.wait(|h| h.peers[owner].accepted(seq) == Some(true))?;
        let wall = IVec3::new(6, 66, 3);
        let placed = IVec3::new(7, 66, 3);
        h.wait(|h| h.peers[owner].chunks.contains_key(&key(wall)))?;
        let observed = Target {
            cell: wall.to_array(),
            value: 2,
            revision: h.peers[owner].chunks[&key(wall)].revision,
        };
        h.peers[owner].send(Intent::Input(Input {
            active: true,
            yaw: std::f32::consts::FRAC_PI_2,
            use_item: true,
            target: Some(observed),
            ..Default::default()
        }))?;
        h.wait(|h| h.runtime.core.simulation.terrain().value(placed) == 59 | (1 << 14))?;
        for target in [placed, wall] {
            for _ in 0..180 {
                if h.runtime.core.simulation.terrain().value(target) == 0 {
                    break;
                }
                let observed = Target {
                    cell: target.to_array(),
                    value: if target == wall { 2 } else { 59 | (1 << 14) },
                    revision: h.peers[owner].chunks[&key(target)].revision,
                };
                h.peers[owner].send(Intent::Input(Input {
                    active: true,
                    yaw: std::f32::consts::FRAC_PI_2,
                    dig: true,
                    target: Some(observed),
                    ..Default::default()
                }))?;
                h.pump()?;
            }
            require(
                h.runtime.core.simulation.terrain().value(target) == 0,
                "Normal input failed to break placed ladder/support",
            )?;
        }
        require(
            h.runtime
                .core
                .simulation
                .terrain()
                .value(IVec3::new(6, 66, 4))
                == 0,
            "Unsupported ladder did not drop after neighbor changed",
        )?;
        let seq = h.peers[owner].send(Intent::Input(Input {
            yaw: 0.,
            ..Default::default()
        }))?;
        h.wait(|h| h.peers[owner].accepted(seq) == Some(true))?;
        h.peers[owner].saved = false;
        let seq = h.peers[owner].send(Intent::Save)?;
        h.wait(|h| h.peers[owner].saved && h.peers[owner].accepted(seq) == Some(true))?;
        reports.push(serde_json::json!({"owner":if tcp{"TCP"}else{"local"},"normal_inputs_only":true,"thin_shape_placement_next_to_player":true,"side_orientation":1,"placed_ladder_mined":true,"support_mined":true,"neighbor_ladder_destroyed":true,"save_acknowledged":true}));
    }
    Ok(serde_json::json!({"protocol":VERSION,"cases":reports}))
}

pub fn run() -> Result<(), String> {
    let mut report = serde_json::json!({"protocol":VERSION,"tick_hz":HZ,"concurrency_local_tcp":concurrency(false)?,"concurrency_tcp_tcp":concurrency(true)?,"validation":validation()?,"determinism":deterministic()?,"transport":malformed_transport()?,"framing_and_startup":framing_and_startup()?,"workbench_and_food":workbench_and_food()?,"server_app_lifecycle":lifecycle()?,"movement_course":movement()?,"shape_course":shapes()?,"stance_course":stance()?,"body_dynamics":body_dynamics()?,"fluids":fluids()?,"spreading":spreading()?,"buckets":buckets()?,"pickables":pickables()?,"drop_overrides":drop_overrides()?,"inventory":inventory()?,"crafting":crafting()?,"furnaces":furnaces()?,"explosions":explosions()?,"fires":fires()?,"body_fire":body_fire()?,"campfires":campfires()?,"world_fire_effects":world_fire_effects()?,"thermal":thermal()?,"clothing":clothing()?,"vitals":vitals()?,"calendar":calendar()?,"sky_clock":sky_clock()?,"weather":weather()?,"lightning":lightning()?,"block_fragments":block_fragments()?,"mining_phase":mining_phase()?,"material_impacts":material_impacts()?,"footsteps":footsteps()?,"ladders":ladders()?,"creative":creative()?});
    report["levels"] = levels()?;
    report["metabolism"] = metabolism()?;
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    Ok(())
}
pub fn chests() -> Result<serde_json::Value, String> {
    use sc_world::inventory::Inventory;
    let mut reports = Vec::new();
    for tcp_owner in [false, true] {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let mut c = core(dir.path(), true)?;
        let cell = IVec3::new(0, 66, -3);
        let p = cell.to_array();
        c.edit(cell, 45);
        let (id, token) = c.join("Owner".into(), None)?;
        c.simulation
            .configure_player(id, |actor| {
                actor.view.inventory = Inventory::default();
            })
            .unwrap();
        c.simulation
            .configure_player(id, |actor| {
                actor.view.inventory.add_slot(0, 9, 5);
            })
            .unwrap();
        c.disconnect(id);
        let (other_id, other_token) = c.join("Observer".into(), None)?;
        {
            let mut a = c.player(other_id).unwrap().saved();
            a.view.position = [2.5, 65. + sc_world::locomotion::EYE, 0.5];
            a.body = None;
            a.view.inventory = Inventory::default();
            c.put_player(a.view.id, a);
        }
        c.disconnect(other_id);
        let runtime = Runtime::new(
            c,
            Some("127.0.0.1:0".parse().unwrap()),
            Arc::new(AtomicBool::new(false)),
            None,
        )?;
        let mut h = Harness {
            runtime,
            peers: Vec::new(),
            _dir: dir,
        };
        let owner = h.add(tcp_owner, Some(token))?;
        let other = h.add(true, Some(other_token))?;
        for (peer, yaw) in [(owner, 0.), (other, (2f32 / 3.).atan())] {
            let target = h.target(cell);
            inventory_command(
                &mut h,
                peer,
                Intent::Input(Input {
                    target: Some(target),
                    use_item: true,
                    active: true,
                    yaw,
                    ..Default::default()
                }),
                true,
            )?;
        }
        h.wait(|h| h.peers[owner].chest.is_some() && h.peers[other].chest.is_some())?;
        let move_in = container_intent(&h.runtime.core, id, Some(p), 0, 26, false, false);
        inventory_command(&mut h, owner, move_in.clone(), true)?;
        inventory_command(&mut h, owner, move_in, false)?;
        h.wait(|h| h.peers[other].chest.as_ref().unwrap().chest.slot(0).count == 5)?;
        // Both peers observed the same shared stack. Only one request may consume it.
        let a = container_intent(&h.runtime.core, id, Some(p), 26, 0, false, false);
        let b = container_intent(&h.runtime.core, other_id, Some(p), 26, 0, false, false);
        let sa = h.peers[owner].send(a)?;
        let sb = h.peers[other].send(b)?;
        h.wait(|h| h.peers[owner].accepted(sa).is_some() && h.peers[other].accepted(sb).is_some())?;
        require(
            h.peers[owner].accepted(sa) != h.peers[other].accepted(sb),
            "Shared chest duplicated a stack",
        )?;
        let winner = if h.peers[owner].accepted(sa) == Some(true) {
            owner
        } else {
            other
        };
        let winner_id = h.peers[winner].id;
        let put_back = container_intent(&h.runtime.core, winner_id, Some(p), 0, 26, false, false);
        inventory_command(&mut h, winner, put_back, true)?;
        let split = container_intent(&h.runtime.core, winner_id, Some(p), 26, 27, true, true);
        inventory_command(&mut h, winner, split, true)?;
        require(
            h.runtime.core.simulation.chests_snapshot()[&p]
                .slot(0)
                .count
                == 4
                && h.runtime.core.simulation.chests_snapshot()[&p]
                    .slot(1)
                    .count
                    == 1,
            "Chest split failed",
        )?;
        let saved = h.runtime.core.simulation.chests_snapshot()[&p].saved();
        h.runtime.core.save()?;
        let config = h.runtime.core.launch_config();
        let bytes = std::fs::read(&config.save).map_err(|e| e.to_string())?;
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        require(
            value["version"] == sc_sim::authority::SAVE_VERSION,
            "Chest and fatigue save must reject older readers",
        )?;
        let mut reloaded = Core::open(config.clone(), catalog())?;
        require(
            reloaded.simulation.chests_snapshot()[&p] == saved,
            "Chest reload changed slots/RNG/identity",
        )?;
        let old_identity = reloaded.simulation.chests_snapshot()[&p].identity;
        reloaded.edit(cell, 0);
        let drops: u32 = reloaded
            .simulation
            .pickables()
            .filter(|s| s.value == 9)
            .map(|s| s.count)
            .sum();
        require(
            drops == 5,
            "Removing chest did not drop its five items exactly once",
        )?;
        reloaded.edit(cell, 45);
        require(
            reloaded.simulation.chests_snapshot()[&p].identity != old_identity
                && reloaded.simulation.chests_snapshot()[&p].slot(0).count == 0,
            "Replacement chest retained old identity/items",
        )?;
        let mut invalid = value.clone();
        invalid["chests"][0][1]["slots"][0]["count"] = serde_json::json!(99999);
        sc_core::save::write_atomic(&config.save, &invalid)?;
        require(
            Core::open(config.clone(), catalog()).is_err(),
            "Overfull saved chest accepted",
        )?;
        std::fs::write(&config.save, bytes).map_err(|e| e.to_string())?;
        // No-container old worlds retain schema 2 and load without any chest side effects.
        let empty = tempfile::tempdir().map_err(|e| e.to_string())?;
        let old = core(empty.path(), true)?;
        old.save()?;
        let v: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&old.storage.save).unwrap()).unwrap();
        require(
            v["version"] == sc_sim::authority::SAVE_VERSION && v.get("chests").is_none(),
            "Old empty world changed format",
        )?;
        reports.push(serde_json::json!({"owner":if tcp_owner{"TCP"}else{"local"},"observer":"TCP","initialization_before_runtime":true,"normal_input_opens_chest":true,"shared_stack_consumed_once":true,"stale_request_rejected":true,"split":true,"save_load_slots_rng_identity":true,"chest_save_version":sc_sim::authority::SAVE_VERSION,"empty_save_version":sc_sim::authority::SAVE_VERSION,"demolition_drops_once":true,"replacement_identity_changes":true,"invalid_saved_stack_rejected":true}));
    }
    let report = serde_json::json!({"cases":reports});
    std::fs::write(
        "validation/chest-authority-report.json",
        serde_json::to_string_pretty(&report).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    Ok(report)
}
pub fn world_drops() -> Result<serde_json::Value, String> {
    use sc_world::{
        inventory::{Inventory, Slot},
        protocol::WorldDropSource as Source,
    };
    let mut cases = Vec::new();
    for kind in [
        "bag", "creative", "personal", "clothing", "table", "furnace", "chest",
    ] {
        for tcp in [false, true] {
            let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
            let mut c = core(dir.path(), kind != "creative")?;
            c.simulation.clear_creatures();
            let cell = IVec3::new(0, 66, -3);
            let p = cell.to_array();
            if matches!(kind, "table" | "furnace" | "chest") {
                c.edit(
                    cell,
                    match kind {
                        "table" => 27,
                        "furnace" => 64,
                        _ => 45,
                    },
                );
                match kind {
                    "table" => {
                        if c.simulation.table(&p).is_none() {
                            c.simulation
                                .set_table(
                                    p,
                                    sc_world::crafting_table::Table::new(3, c.revision(), 42),
                                )
                                .unwrap_or_else(|error| c.simulation_error = Some(error));
                        }
                        let catalog = c.simulation.catalog().clone();
                        if let Some(mut t) = c.simulation.table_mut(&p) {
                            t.add(0, 9, 5, &catalog, 1.);
                        }
                    }
                    "furnace" => {
                        c.simulation.furnace_mut(&p).unwrap().slots[3] = Slot {
                            value: 40,
                            count: 7,
                        };
                    }
                    _ => {
                        c.simulation.chest_mut(&p).unwrap().add(0, 9, 5);
                    }
                }
            }
            let (id, token) = c.join("World drop owner".into(), None)?;
            {
                let mut a = c.player(id).unwrap().saved();
                a.view.inventory = if kind == "creative" {
                    Inventory::creative()
                } else {
                    Inventory::default()
                };
                a.view.inventory.add_slot(0, 9, 5);
                a.view
                    .personal_crafting
                    .add(0, 9, 5, c.simulation.catalog(), 1.);
                let mut state = sc_world::clothing::State::new(42);
                state.set(1, vec![203 | (37 << 14), 203 | (1 << 14)]);
                a.view.clothes = (&state).into();
                a.clothing = Some(state);
                c.put_player(a.view.id, a);
            }
            c.disconnect(id);
            let (observer_id, observer_token) = c.join("Observer".into(), None)?;
            {
                let mut a = c.player(observer_id).unwrap().saved();
                a.view.position = [2.5, 65. + sc_world::locomotion::EYE, 0.5];
                a.body = None;
                c.put_player(a.view.id, a);
            }
            c.disconnect(observer_id);
            let random =
                serde_json::to_value(c.simulation.pickable_snapshot()).unwrap()["random"].clone();
            let runtime = Runtime::new(
                c,
                Some("127.0.0.1:0".parse().unwrap()),
                Arc::new(AtomicBool::new(false)),
                None,
            )?;
            let mut h = Harness {
                runtime,
                peers: Vec::new(),
                _dir: dir,
            };
            let owner = h.add(tcp, Some(token.clone()))?;
            let observer = h.add(true, Some(observer_token))?;
            for peer in [owner, observer] {
                inventory_command(&mut h, peer, Intent::Input(Input::default()), true)?;
            }
            if matches!(kind, "table" | "furnace" | "chest") {
                for (peer, yaw) in [(owner, 0.), (observer, (2f32 / 3.).atan())] {
                    let target = h.target(cell);
                    inventory_command(
                        &mut h,
                        peer,
                        Intent::Input(Input {
                            active: true,
                            use_item: true,
                            target: Some(target),
                            yaw,
                            ..Default::default()
                        }),
                        true,
                    )?;
                }
                h.wait(|h| match kind {
                    "table" => {
                        h.peers[owner].workbench.is_some() && h.peers[observer].workbench.is_some()
                    }
                    "furnace" => {
                        h.peers[owner].furnace.is_some() && h.peers[observer].furnace.is_some()
                    }
                    _ => h.peers[owner].chest.is_some() && h.peers[observer].chest.is_some(),
                })?;
                for (peer, yaw) in [(owner, 0.), (observer, (2f32 / 3.).atan())] {
                    inventory_command(
                        &mut h,
                        peer,
                        Intent::Input(Input {
                            yaw,
                            ..Default::default()
                        }),
                        true,
                    )?;
                }
            }
            let (inventory, slot, expected) = match kind {
                "bag" => (
                    Source::Bag,
                    0,
                    h.peers[owner].you.as_ref().unwrap().inventory.slot(0),
                ),
                "creative" => (
                    Source::Creative,
                    0,
                    h.peers[owner].you.as_ref().unwrap().inventory.slot(0),
                ),
                "personal" => (
                    Source::PersonalCrafting,
                    4,
                    h.peers[owner]
                        .you
                        .as_ref()
                        .unwrap()
                        .personal_crafting
                        .slot(4),
                ),
                "clothing" => (
                    Source::Clothing,
                    1,
                    h.peers[owner].you.as_ref().unwrap().clothes.slot(1),
                ),
                "table" => {
                    let v = h.peers[owner].workbench.as_ref().unwrap();
                    (
                        Source::Container(v.target.clone()),
                        v.table.result_index() as u16,
                        v.table.slot(v.table.result_index()),
                    )
                }
                "furnace" => {
                    let v = h.peers[owner].furnace.as_ref().unwrap();
                    (Source::Container(v.target.clone()), 3, v.furnace.slot(3))
                }
                _ => {
                    let v = h.peers[owner].chest.as_ref().unwrap();
                    (Source::Container(v.target.clone()), 0, v.chest.slot(0))
                }
            };
            let make = |single, direction| Intent::WorldDrop {
                inventory: inventory.clone(),
                slot,
                expected,
                single,
                direction,
            };
            for direction in [[0., 0., 0.], [0., 0., -2.]] {
                inventory_command(&mut h, owner, make(false, direction), false)?;
            }
            let position = h.peers[owner].you.as_ref().unwrap().position;
            let batch = matches!(kind, "personal" | "table");
            inventory_command(&mut h, owner, make(true, [0., 0., -1.]), !batch)
                .map_err(|e| format!("{kind} single: {e}"))?;
            if batch {
                inventory_command(&mut h, owner, make(false, [0., 0., -1.]), true)?;
            }
            h.wait(|h| {
                h.peers[owner].pickables.len() == 1 && h.peers[observer].pickables.len() == 1
            })?;
            let drop = h.peers[owner].pickables[0].clone();
            require(
                drop.position == position
                    && drop.velocity == [0., 0., -12.]
                    && drop.value == expected.value
                    && drop.count == if batch { 20 } else { 1 },
                "Source world drop origin/speed/count",
            )?;
            if kind != "creative" {
                inventory_command(&mut h, owner, make(false, [0., 0., -1.]), false)?;
            }
            if let Source::Container(mut bench) = inventory.clone() {
                bench.identity += 1;
                inventory_command(
                    &mut h,
                    owner,
                    Intent::WorldDrop {
                        inventory: Source::Container(bench),
                        slot,
                        expected,
                        single: false,
                        direction: [0., 0., -1.],
                    },
                    false,
                )?;
                inventory_command(
                    &mut h,
                    owner,
                    Intent::WorldDrop {
                        inventory: inventory.clone(),
                        slot: 65535,
                        expected,
                        single: false,
                        direction: [0., 0., -1.],
                    },
                    false,
                )?;
            }
            let mut forged = serde_json::to_value(make(false, [0., 0., -1.])).unwrap();
            forged["WorldDrop"]["position"] = serde_json::json!([99, 99, 99]);
            require(
                serde_json::from_value::<Intent>(forged).is_err(),
                "Client can forge drop position",
            )?;
            if kind == "chest" {
                let expected = h.peers[owner].chest.as_ref().unwrap().chest.slot(0);
                let request = Intent::WorldDrop {
                    inventory: inventory.clone(),
                    slot,
                    expected,
                    single: false,
                    direction: [0., 0., -1.],
                };
                let left = h.peers[owner].send(request.clone())?;
                let right = h.peers[observer].send(request)?;
                h.wait(|h| {
                    h.peers[owner].accepted(left).is_some()
                        && h.peers[observer].accepted(right).is_some()
                })?;
                require(
                    h.peers[owner].accepted(left) != h.peers[observer].accepted(right),
                    "Shared world drop duplicated items",
                )?;
                h.wait(|h| {
                    h.peers[owner].pickables.len() == 2 && h.peers[observer].pickables.len() == 2
                })?;
                require(
                    h.peers[owner]
                        .pickables
                        .iter()
                        .map(|p| p.count)
                        .sum::<u32>()
                        == 5,
                    "Shared world drop lost items",
                )?;
            }
            let drops = h.peers[owner].pickables.clone();
            inventory_command(&mut h, owner, Intent::Save, true)?;
            h.wait(|h| h.peers[owner].saved)?;
            let saved = Core::open(h.runtime.core.launch_config(), catalog())?;
            require(
                saved.simulation.pickable_snapshot().items == drops
                    && serde_json::to_value(saved.simulation.pickable_snapshot()).unwrap()["random"]
                        == random
                    && *saved.player(id).unwrap().token == token,
                "World drop save/RNG/identity",
            )?;
            if batch {
                require(
                    saved
                        .player(id)
                        .unwrap()
                        .view
                        .personal_crafting
                        .slot(0)
                        .count
                        == if kind == "personal" { 0 } else { 5 },
                    "Crafting virtual output duplication",
                )?;
            }
            cases.push(serde_json::json!({"inventory":kind,"owner_transport":if tcp{"TCP"}else{"local"},"observer_transport":"TCP","normal_world_use_to_open_container":matches!(kind,"table"|"furnace"|"chest"),"source_batch_single_item_rejected":batch,"server_owned_eye_origin_and_speed_12":true,"source_count":if batch{20}else{1},"shared_identical_drop_race_once":kind=="chest","invalid_direction_and_stale_source_rejected":true,"container_identity_and_index_checked":true,"forged_position_rejected":true,"pickable_rng_and_credentials_persisted":true,"post_runtime_core_inventory_pose_injection":false}));
        }
    }
    let report = serde_json::json!({"cases":cases});
    std::fs::write(
        "validation/world-drop-authority-report.json",
        serde_json::to_string_pretty(&report).unwrap() + "\n",
    )
    .map_err(|e| e.to_string())?;
    Ok(report)
}
pub fn hotbars() -> Result<serde_json::Value, String> {
    use sc_world::{
        inventory::{Inventory, Slot},
        locomotion::{Body, EYE},
    };
    let mut cases = Vec::new();
    for creative in [false, true] {
        for tcp in [false, true] {
            let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
            let mut c = core(dir.path(), !creative)?;
            let (id, token) = c.join("Legacy toolbar".into(), None)?;
            let mut a = c.player(id).unwrap().saved();
            a.view.inventory = if creative {
                Inventory::creative()
            } else {
                Inventory::default()
            };
            for (i, value, count) in [(0, 9, 4), (7, 9, 5), (8, 3 | (1 << 14), 2), (9, 29, 1)] {
                a.view.inventory.add_slot(i, value, count);
            }
            a.view.selected = 9;
            a.view.yaw = 0.7;
            a.view.position = [0.5, 65. + EYE, 0.5];
            a.body = Some(Body {
                position: [0.5, 65., 0.5],
                ..Default::default()
            });
            c.put_player(a.view.id, a);
            c.simulation.time_mut().elapsed = 123.5;
            c.disconnect(id);
            c.save()?;
            let c = Core::open(c.launch_config(), catalog())?;
            require(
                c.player(id).unwrap().view.inventory.visible == 10,
                "Legacy reader must retain stored slots until authority adoption",
            )?;
            let runtime = Runtime::new(
                c,
                Some("127.0.0.1:0".parse().unwrap()),
                Arc::new(AtomicBool::new(false)),
                None,
            )?;
            let mut h = Harness {
                runtime,
                peers: Vec::new(),
                _dir: dir,
            };
            let owner = h.add(tcp, Some(token.clone()))?;
            let observer = h.add(true, None)?;
            require(
                h.peers[owner].you.as_ref().unwrap().inventory.visible
                    == if creative { 10 } else { 7 },
                "Welcome toolbar family",
            )?;
            for who in [owner, observer] {
                inventory_command(
                    &mut h,
                    who,
                    Intent::Input(Input {
                        yaw: 0.7,
                        selected: 6,
                        ..Default::default()
                    }),
                    true,
                )?;
            }
            if creative {
                inventory_command(&mut h, owner, Intent::HotbarSize { slots: 7 }, true)?;
            }
            h.wait(|h| {
                h.peers[owner].pickables.len() == 3 && h.peers[observer].pickables.len() == 3
            })?;
            let expected_counts = if creative { [1, 1, 1] } else { [5, 2, 1] };
            for (i, p) in h.peers[owner].pickables.iter().enumerate() {
                require(
                    p.value == [9, 3 | (1 << 14), 29][i]
                        && p.count == expected_counts[i]
                        && p.position == [0.5, 65.5, 0.5]
                        && p.velocity == sc_world::hotbar::forward(0.7)
                        && p.creation_time == 123.5,
                    "Source hidden-slot fixed drop data",
                )?;
            }
            require(
                h.peers[owner].you.as_ref().unwrap().selected == 6
                    && (7..10)
                        .all(|i| h.peers[owner].you.as_ref().unwrap().inventory.slot(i).count == 0),
                "Active slot clamp or hidden content clear",
            )?;
            let ids: Vec<_> = h.peers[owner].pickables.iter().map(|p| p.id).collect();
            for count in [7, 7, 10, 9, 7] {
                inventory_command(
                    &mut h,
                    owner,
                    Intent::HotbarSize { slots: count },
                    creative || count == 7,
                )?;
            }
            inventory_command(&mut h, owner, Intent::HotbarSize { slots: 0 }, false)?;
            inventory_command(&mut h, owner, Intent::HotbarSize { slots: 11 }, false)?;
            let source = h.peers[owner].you.as_ref().unwrap().inventory.slot(0);
            inventory_command(
                &mut h,
                owner,
                Intent::InventoryMove {
                    from: 0,
                    to: 9,
                    source,
                    target: Slot::default(),
                    single: false,
                    split: false,
                },
                false,
            )?;
            require(
                h.peers[owner]
                    .pickables
                    .iter()
                    .map(|p| p.id)
                    .collect::<Vec<_>>()
                    == ids,
                "Repeated layout duplicated hidden items",
            )?;
            inventory_command(&mut h, owner, Intent::Save, true)?;
            let saved = Core::open(h.runtime.core.launch_config(), catalog())?;
            require(
                saved.player(id).unwrap().view.inventory.visible == 7
                    && saved.simulation.pickable_count() == 3
                    && *saved.player(id).unwrap().token == token,
                "Migration save/identity readback",
            )?;
            cases.push(serde_json::json!({"creative":creative,"owner_transport":if tcp{"TCP"}else{"local"},"observer_transport":"TCP","actual_save_read_before_runtime":true,"post_runtime_simulation_injection":false,"visible":7,"active":6,"fixed_velocity_hidden_drops":expected_counts,"repeat_layout_no_duplicate":true,"hidden_target_rejected":true,"saved_inventory_and_credentials":true}));
        }
    }
    let r = serde_json::json!({"cases":cases});
    std::fs::write(
        "validation/hotbar-authority-report.json",
        serde_json::to_string_pretty(&r).unwrap() + "\n",
    )
    .map_err(|e| e.to_string())?;
    Ok(r)
}
pub fn modes() -> Result<serde_json::Value, String> {
    use sc_world::world_rules::{Mode, Rules};
    let mut reports = Vec::new();
    for mode in Mode::ALL.into_iter().chain([Mode::Adventure]) {
        for mechanics in [false, true] {
            let adventure_respawn = mode == Mode::Adventure && reports.len() >= 12;
            let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
            let mut c = core(dir.path(), mode != Mode::Creative)?;
            c.simulation.set_catalog(
                Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
            );
            let rules = Rules {
                mode,
                name: "Mode 42".into(),
                survival_mechanics: mechanics,
                adventure_respawn,
                friendly_fire: false,
                ..Default::default()
            };
            c.apply_initial_rules(rules.clone())?;
            let cell = IVec3::new(4, 65, -2);
            c.edit(cell, 45);
            c.simulation
                .chest_mut(&cell.to_array())
                .unwrap()
                .add(0, 9, 2);
            let (owner_id, owner_token) = c.join("Falling owner".into(), None)?;
            let expected_fish = if mode == Mode::Creative {
                sc_world::creative::COUNT
            } else {
                u32::from(mode <= Mode::Survival)
            };
            require(
                c.player(owner_id).unwrap().view.inventory.slot(1).count == expected_fish,
                "Mode initial cooked fish count",
            )?;
            {
                let mut a = c.player(owner_id).unwrap().saved();
                a.view.position = [0.5, 100. + sc_world::locomotion::EYE, 0.5];
                a.view.inventory.add_slot(0, 9, 5);
                c.put_player(a.view.id, a);
            }
            c.disconnect(owner_id);
            let (observer_id, observer_token) = c.join("Observer".into(), None)?;
            {
                let mut a = c.player(observer_id).unwrap().saved();
                a.view.position = [4.5, 65. + sc_world::locomotion::EYE, 1.5];
                a.view.inventory.add_slot(0, 9, 3);
                c.put_player(a.view.id, a);
            }
            c.disconnect(observer_id);
            let runtime = Runtime::new(
                c,
                Some("127.0.0.1:0".parse().unwrap()),
                Arc::new(AtomicBool::new(false)),
                None,
            )?;
            let baseline_path = runtime
                .core
                .storage
                .save
                .with_extension("adventure-restart.json");
            let baseline = std::fs::read(&baseline_path).ok();
            let mut h = Harness {
                runtime,
                peers: Vec::new(),
                _dir: dir,
            };
            let owner = h.add(mechanics, Some(owner_token.clone()))?;
            let observer = h.add(true, Some(observer_token.clone()))?;
            require(
                h.peers[owner].rules.as_ref() == Some(&rules)
                    && h.peers[observer].rules.as_ref() == Some(&rules),
                "Welcome rules differ between transports",
            )?;
            inventory_command(&mut h, owner, Intent::Respawn, false)?;
            let target = h.target(cell);
            inventory_command(
                &mut h,
                observer,
                Intent::Input(Input {
                    active: true,
                    yaw: 0.,
                    pitch: -0.28,
                    use_item: true,
                    target: Some(target),
                    ..Default::default()
                }),
                true,
            )?;
            h.wait(|h| h.peers[observer].chest.is_some())?;
            let transfer = container_intent(
                &h.runtime.core,
                observer_id,
                Some(cell.to_array()),
                0,
                26,
                mode == Mode::Creative,
                false,
            );
            inventory_command(&mut h, observer, transfer, true)?;
            require(
                h.runtime.core.simulation.chests_snapshot()[&cell.to_array()]
                    .slot(0)
                    .count
                    == if mode == Mode::Creative { 3 } else { 5 },
                "Normal chest deposit in mode",
            )?;
            let expected = h.peers[owner].you.as_ref().unwrap().inventory.slot(0);
            inventory_command(&mut h, owner, Intent::Drop { slot: 0, expected }, true)?;
            for _ in 0..165 {
                inventory_command(
                    &mut h,
                    owner,
                    Intent::Input(Input {
                        active: true,
                        ..Default::default()
                    }),
                    true,
                )?;
                if mode != Mode::Creative
                    && h.peers[owner]
                        .you
                        .as_ref()
                        .unwrap()
                        .life
                        .as_ref()
                        .is_some_and(|s| s.respawn_ready)
                {
                    break;
                }
            }
            let health = h.peers[owner].you.as_ref().unwrap().health;
            if mode == Mode::Creative {
                require(health == 1., "Creative player injured by real fall")?;
            } else {
                require(
                    health == 0.
                        && h.peers[owner]
                            .you
                            .as_ref()
                            .unwrap()
                            .life
                            .as_ref()
                            .unwrap()
                            .respawn_ready,
                    "Real fall did not produce ready dead player",
                )?;
                let restart = mode == Mode::Adventure && !adventure_respawn;
                inventory_command(&mut h, owner, Intent::Respawn, mode != Mode::Cruel)?;
                if restart {
                    h.wait(|h| {
                        h.peers[owner].resets == 1
                            && h.peers[observer].resets == 1
                            && h.peers[owner].you.as_ref().unwrap().health == 1.
                    })?;
                    require(
                        h.runtime.core.simulation.chests_snapshot()[&cell.to_array()]
                            .slot(0)
                            .count
                            == 2
                            && h.peers[observer]
                                .you
                                .as_ref()
                                .unwrap()
                                .inventory
                                .slot(0)
                                .count
                                == 3
                            && h.peers[owner].you.as_ref().unwrap().inventory.slot(0).count == 5,
                        "Adventure did not restore shared chest and both player inventories",
                    )?;
                    require(
                        std::fs::read(&baseline_path).map_err(|e| e.to_string())?
                            == baseline.clone().unwrap(),
                        "Restart replaced immutable adventure baseline",
                    )?;
                    require(
                        h.peers[observer].chest.is_none()
                            && h.peers[owner].token == owner_token
                            && h.peers[observer].token == observer_token,
                        "Reset retained container or lost credentials",
                    )?;
                } else if mode == Mode::Cruel {
                    require(
                        h.peers[owner].you.as_ref().unwrap().health == 0.,
                        "Cruel respawned",
                    )?;
                } else {
                    h.wait(|h| h.peers[owner].you.as_ref().unwrap().health == 1.)?;
                    require(
                        h.peers[owner].you.as_ref().unwrap().inventory.count(162) == 0,
                        "Respawn grants initial starter fish again",
                    )?;
                }
            }
            inventory_command(&mut h, observer, Intent::Save, true)?;
            let config = sc_sim::world_extensions::saved_config(&h.runtime.core.storage.save)?;
            let loaded = Core::open(
                config,
                Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?,
            )?;
            require(
                loaded.rules() == rules && *loaded.player(owner_id).unwrap().token == owner_token,
                "Saved rules/identity do not reload",
            )?;
            let saved: serde_json::Value = serde_json::from_slice(
                &std::fs::read(&loaded.storage.save).map_err(|e| e.to_string())?,
            )
            .unwrap();
            require(
                saved["version"] == sc_sim::authority::SAVE_VERSION,
                "World rules were written with an unexpected save version",
            )?;
            let mut forged = serde_json::to_value(Intent::Input(Input::default())).unwrap();
            forged["Input"]["mode"] = serde_json::json!("Creative");
            require(
                serde_json::from_value::<Intent>(forged).is_err(),
                "Client can forge game mode",
            )?;
            reports.push(serde_json::json!({"mode":mode,"mechanics":mechanics,"adventure_respawn":adventure_respawn,"owner_transport":if mechanics{"TCP"}else{"Local"},"observer_transport":"TCP","shared_rules":true,"normal_chest_transfer":true,"real_fall_health":health,"restart_count":h.peers[owner].resets,"rules_and_credentials_reload":true,"format":saved["version"],"client_mode_forgery_rejected":true,"post_runtime_simulation_injection":false}));
        }
    }
    let report =
        serde_json::json!({"cases":reports,"runtime_initialization_before_ownership":true});
    std::fs::write(
        "validation/modes-authority-report.json",
        serde_json::to_string_pretty(&report).unwrap() + "\n",
    )
    .map_err(|e| e.to_string())?;
    Ok(report)
}
#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "legacy aggregate requires original imported assets; individual authority tests run normally"]
    fn legacy_authority_acceptance() {
        super::run().unwrap();
    }
    fn write_report(
        path: impl AsRef<std::path::Path>,
        bytes: impl AsRef<[u8]>,
    ) -> Result<(), String> {
        sc_core::save::write_bytes_atomic(path.as_ref(), bytes.as_ref())
    }

    #[test]
    fn authority_feeding_disease_local_and_tcp() {
        super::feeding().unwrap();
    }
    #[test]
    fn authority_world_drop_all_stores_local_and_tcp() {
        super::world_drops().unwrap();
    }
    #[test]
    fn authority_hotbar_resize_drops_capacity_local_and_tcp() {
        super::hotbars().unwrap();
    }
    #[test]
    fn adventure_reset_restores_players_joined_after_snapshot_twice() {
        use super::*;
        use sc_world::world_rules::{Mode, Rules};
        let dir = tempfile::tempdir().unwrap();
        let mut c = core(dir.path(), true).unwrap();
        c.apply_initial_rules(Rules {
            mode: Mode::Adventure,
            adventure_respawn: false,
            ..Default::default()
        })
        .unwrap();
        for x in -5..=0 {
            for z in -3..=3 {
                c.edit(IVec3::new(x, 90, z), 3);
            }
        }
        c.simulation
            .set_spawn_point([-1.5, 91. + sc_world::locomotion::EYE, 0.5]);
        let runtime = Runtime::new(
            c,
            Some("127.0.0.1:0".parse().unwrap()),
            Arc::new(AtomicBool::new(false)),
            None,
        )
        .unwrap();
        let snapshot = std::fs::read(
            runtime
                .core
                .storage
                .save
                .with_extension("adventure-restart.json"),
        )
        .unwrap();
        let v: serde_json::Value = serde_json::from_slice(&snapshot).unwrap();
        assert_eq!(v["players"], serde_json::json!({}));
        let mut h = Harness {
            runtime,
            peers: Vec::new(),
            _dir: dir,
        };
        let owner = h.add(false, None).unwrap();
        let observer = h.add(true, None).unwrap();
        let tokens = [
            h.peers[owner].token.clone(),
            h.peers[observer].token.clone(),
        ];
        for round in 1..=2 {
            for _ in 0..230 {
                inventory_command(
                    &mut h,
                    owner,
                    Intent::Input(Input {
                        axes: [1., 0., 0.],
                        active: true,
                        ..Default::default()
                    }),
                    true,
                )
                .unwrap();
                if h.peers[owner]
                    .you
                    .as_ref()
                    .unwrap()
                    .life
                    .as_ref()
                    .is_some_and(|l| l.respawn_ready)
                {
                    break;
                }
            }
            assert_eq!(h.peers[owner].you.as_ref().unwrap().health, 0.);
            inventory_command(&mut h, owner, Intent::Respawn, true).unwrap();
            h.wait(|h| h.peers[owner].resets == round && h.peers[observer].resets == round)
                .unwrap();
            for (i, peer) in [owner, observer].into_iter().enumerate() {
                assert_eq!(h.peers[peer].you.as_ref().unwrap().health, 1.);
                assert_eq!(
                    *h.runtime.core.player(h.peers[peer].id).unwrap().token,
                    tokens[i]
                );
            }
            assert_eq!(
                snapshot,
                std::fs::read(
                    h.runtime
                        .core
                        .storage
                        .save
                        .with_extension("adventure-restart.json")
                )
                .unwrap()
            );
        }
    }
    #[test]
    fn authority_six_modes_rules_fall_respawn_and_shared_adventure_reset() {
        super::modes().unwrap();
    }
    #[test]
    fn authority_chest_collects_real_flying_items() {
        use super::*;
        let dir = tempfile::tempdir().unwrap();
        let mut c = core(dir.path(), true).unwrap();
        let cell = IVec3::new(0, 65, -3);
        c.edit(cell, 45);
        c.simulation
            .add_pickable(9, 3, [0.5, 65.6, -1.5], Some([0., 0., -5.]), None, 0.);
        let projectile = sc_world::projectiles::Projectile {
            id: 1,
            value: 21,
            position: [0.8, 65.6, -1.5],
            velocity: [0., 0., -5.],
            rotation: [0.; 3],
            angular: [0.; 3],
            water: false,
            last_noise: 0.,
            creation_time: 0.,
            removed: false,
            no_chunk: false,
            incendiary: false,
            stop: 0,
            trail: None,
            owner: None,
        };
        c.simulation
            .restore_projectiles(
                sc_world::projectiles::State {
                    random: sc_core::noise::Random::new(42 ^ 0x50524a),
                    items: vec![projectile],
                },
                2,
                Default::default(),
            )
            .unwrap();
        let runtime = Runtime::new(
            c,
            Some("127.0.0.1:0".parse().unwrap()),
            Arc::new(AtomicBool::new(false)),
            None,
        )
        .unwrap();
        let mut h = Harness {
            runtime,
            peers: Vec::new(),
            _dir: dir,
        };
        let owner = h.add(true, None).unwrap();
        let seq = h.peers[owner]
            .send(Intent::Input(Input {
                active: true,
                ..Default::default()
            }))
            .unwrap();
        h.wait(|h| h.peers[owner].accepted(seq) == Some(true))
            .unwrap();
        h.wait(|h| {
            h.runtime.core.simulation.chests_snapshot()[&cell.to_array()]
                .slots
                .iter()
                .map(|s| s.count)
                .sum::<u32>()
                == 4
        })
        .unwrap();
        h.wait(|h|h.peers[owner].blasts.iter().filter(|e|matches!(e,sc_world::blast::Effect::Sound{directory,..} if directory=="Audio/PickableCollected")).count()==2 && h.runtime.core.simulation.projectiles().next().is_none() && h.runtime.core.simulation.pickables().all(|s|s.value!=9 && s.value!=21)).unwrap();
        let c = &h.runtime.core;
        let chest = &c.simulation.chests_snapshot()[&cell.to_array()];
        assert!(chest.slots.iter().any(|s| s.value == 9 && s.count == 3));
        assert!(chest.slots.iter().any(|s| s.value == 21 && s.count == 1));
        assert!(
            c.simulation
                .pickables()
                .all(|s| s.value != 9 && s.value != 21)
        );
        assert!(c.simulation.projectiles().next().is_none());
        assert!(
            !c.simulation
                .blast_runtime()
                .unsupported
                .contains("ChestBlockBehavior")
        );
        let sounds=h.peers[owner].blasts.iter().filter(|e|matches!(e,sc_world::blast::Effect::Sound{directory,..} if directory=="Audio/PickableCollected")).count();
        assert_eq!(sounds, 2);
        let report = serde_json::json!({"TCP":true,"initial_flight_before_runtime":true,"post_runtime_simulation_injection":false,"only_normal_active_input":true,"pickable_count":3,"projectile_count":1,"stored_count":4,"collect_sounds":sounds,"no_extra_pickable_or_projectile":true});
        write_report(
            "validation/chest-flight-authority-report.json",
            serde_json::to_string_pretty(&report).unwrap(),
        )
        .unwrap();
    }
    #[test]
    fn authority_chest_shared_slots_concurrency_reload_and_demolition() {
        super::chests().unwrap();
    }
    #[test]
    fn authority_metabolism_normal_fatigue_recovery_and_water_local_tcp() {
        let r = super::metabolism().unwrap();
        write_report(
            "validation/metabolism-authority-report.json",
            serde_json::to_string_pretty(&r).unwrap(),
        )
        .unwrap();
    }
    #[test]
    fn authority_level_clothes_jump_original_peaks_and_one_metre() {
        let report = super::levels().unwrap();
        write_report(
            "validation/level-authority-report.json",
            serde_json::to_string_pretty(&report).unwrap(),
        )
        .unwrap();
    }
    #[test]
    #[ignore = "requires original imported metadata"]
    fn authority_ladders_original_bodies_local_tcp_placement_and_support() {
        let report = super::ladders().unwrap();
        write_report(
            "validation/ladders-authority-report.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
    }
    #[test]
    #[ignore = "requires original imported metadata"]
    fn authority_original_footsteps_local_tcp_water_wetness_pause_reload() {
        let report = super::footsteps().unwrap();
        write_report(
            "validation/footsteps-authority-report.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
    }
    #[test]
    #[ignore = "requires original imported metadata"]
    fn authority_source_material_audio_local_tcp_distances_and_save() {
        let report = super::material_impacts().unwrap();
        write_report(
            "validation/material-audio-authority-report.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
    }
    #[test]
    #[ignore = "requires original imported block metadata"]
    fn authority_original_miner_phase_hits_local_tcp_and_reload() {
        let r = super::mining_phase().unwrap();
        write_report(
            "validation/miner-authority-report.json",
            serde_json::to_vec_pretty(&r).unwrap(),
        )
        .unwrap();
    }
    #[test]
    #[ignore = "requires original imported block metadata"]
    fn authority_fragments_normal_dig_local_tcp_distance_and_save() {
        let r = super::block_fragments().unwrap();
        write_report(
            "validation/block-debris-authority-report.json",
            serde_json::to_vec_pretty(&r).unwrap(),
        )
        .unwrap();
    }
    #[test]
    #[ignore = "requires original imported block metadata"]
    fn authority_lightning_natural_strike_local_tcp_and_reload() {
        let r = super::lightning().unwrap();
        write_report(
            "validation/lightning-authority-report.json",
            serde_json::to_vec_pretty(&r).unwrap(),
        )
        .unwrap();
    }
    #[test]
    fn authority_sky_clock_late_tcp_pause_and_load() {
        let r = super::sky_clock().unwrap();
        write_report(
            "validation/sky-clock-authority-report.json",
            serde_json::to_vec_pretty(&r).unwrap(),
        )
        .unwrap();
    }
    #[test]
    #[ignore = "requires original imported block metadata"]
    fn authority_weather_rain_roof_snow_pause_and_reload() {
        let r = super::weather().unwrap();
        write_report(
            "validation/weather-authority-report.json",
            serde_json::to_vec_pretty(&r).unwrap(),
        )
        .unwrap();
    }
    #[test]
    fn authority_calendar_pause_climate_replication_and_reload() {
        let report = super::calendar().unwrap();
        write_report(
            "validation/calendar-authority-report.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
    }
    #[test]
    #[ignore = "requires original imported block metadata"]
    fn authority_thermometer_replication_support_and_schedule_save() {
        let r = super::thermal().unwrap();
        write_report(
            "validation/thermal-authority-report.json",
            serde_json::to_vec_pretty(&r).unwrap(),
        )
        .unwrap();
    }
    #[test]
    #[ignore = "requires original imported block metadata"]
    fn authority_world_fire_effects_and_independent_view_budgets() {
        let r = super::world_fire_effects().unwrap();
        write_report(
            "validation/worldfire-authority-report.json",
            serde_json::to_vec_pretty(&r).unwrap(),
        )
        .unwrap();
    }
    #[test]
    #[ignore = "requires original imported block metadata"]
    fn authority_campfire_inputs_pickables_decay_and_save() {
        let r = super::campfires().unwrap();
        write_report(
            "validation/campfire-authority-report.json",
            serde_json::to_vec_pretty(&r).unwrap(),
        )
        .unwrap();
    }
    #[test]
    #[ignore = "requires original imported block metadata"]
    fn authority_body_fire_contact_match_water_replication_and_save() {
        let r = super::body_fire().unwrap();
        write_report(
            "validation/onfire-authority-report.json",
            serde_json::to_vec_pretty(&r).unwrap(),
        )
        .unwrap();
    }
    #[test]
    #[ignore = "requires original imported block metadata"]
    fn authority_match_fire_spread_container_and_save() {
        let report = super::fires().unwrap();
        write_report(
            "validation/fire-authority-report.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
    }
    use super::*;
    #[test]
    #[ignore = "requires original imported metadata"]
    fn authority_explosion_furnace_container_damage_projectiles_and_reload() {
        let report = explosions().unwrap();
        write_report(
            "validation/blast-authority-report.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
    }
    #[test]
    #[ignore = "requires original imported block metadata"]
    fn authority_original_drop_overrides_replication_and_rng_reload() {
        let report = drop_overrides().unwrap();
        write_report(
            "validation/block-drops-authority-report.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
    }
    #[test]
    #[ignore = "requires original imported block metadata"]
    fn authority_furnace_shared_output_fuel_save_and_demolition() {
        let report = furnaces().unwrap();
        write_report(
            "validation/furnace-authority-report.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
    }
    #[test]
    fn authority_creative_catalog_transfer_placement_and_save() {
        let report = creative().unwrap();
        write_report(
            "validation/creative-authority-report.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
    }
    #[test]
    #[ignore = "requires original imported block metadata"]
    fn authority_crafting_containers_concurrency_save_and_demolition() {
        let report = crafting().unwrap();
        write_report(
            "validation/crafting-authority-report.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
    }
    #[test]
    fn authority_inventory_slots_stale_moves_drops_durability_and_reload() {
        let report = inventory().unwrap();
        write_report(
            "validation/inventory-authority-report.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
    }
    #[test]
    #[ignore = "requires original imported block metadata"]
    fn authority_pickables_mining_replication_pickup_and_save() {
        let report = pickables().unwrap();
        write_report(
            "validation/pickables-authority-report.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
    }
    #[test]
    #[ignore = "requires original imported block metadata"]
    fn authority_buckets_gather_pour_replication_concurrency_and_save() {
        let report = buckets().unwrap();
        write_report(
            "validation/buckets-authority-report.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
    }
    #[test]
    fn authority_tcp_and_local_concurrency_reconnect_and_save() {
        concurrency(false).unwrap();
        concurrency(true).unwrap();
    }
    #[test]
    fn authority_rejects_cheats_and_simulates_collision() {
        validation().unwrap();
    }
    #[test]
    fn authority_local_and_serialized_commands_are_identical() {
        deterministic().unwrap();
    }
    #[test]
    fn authority_jump_one_metre_on_local_and_tcp() {
        movement().unwrap();
    }
    #[test]
    fn authority_stairs_slab_merge_and_corner_state() {
        shapes().unwrap();
    }
    #[test]
    fn authority_crouch_tunnel_ledge_and_crushing() {
        stance().unwrap();
    }
    #[test]
    fn authority_dynamic_players_creatures_and_save_continuation() {
        body_dynamics().unwrap();
    }
    #[test]
    #[ignore = "requires original imported block metadata"]
    fn authority_fluids_buoyancy_dive_jump_and_save() {
        let report = fluids().unwrap();
        write_report(
            "validation/fluids-authority-report.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
    }
    #[test]
    #[ignore = "requires original imported block metadata"]
    fn authority_spread_placement_replication_and_pending_save() {
        let report = spreading().unwrap();
        write_report(
            "validation/spread-authority-report.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
    }
    #[test]
    fn authority_actual_server_app_saves_on_exit() {
        lifecycle().unwrap();
    }
    #[test]
    fn authority_frames_startup_and_world_lock() {
        framing_and_startup().unwrap();
    }
    #[test]
    fn authority_workbench_food_and_forged_target() {
        workbench_and_food().unwrap();
    }
    #[test]
    fn authority_malformed_peers_do_not_break_other_clients() {
        malformed_transport().unwrap();
    }
}
