//! Authoritative fixed-step game state. Used unchanged by local and TCP servers.
use crate::{
    body_space::BodySpace,
    catalog::Catalog,
    craft::Inventory,
    fluids::Fluids,
    locomotion::{Body, BodyId, Control, EYE, HEIGHT, Neighbor, WIDTH},
    pickables::Pickables,
    protocol::*,
    regions::SourceWorld,
    spread::Spread,
    terrain::{Terrain, key, solid},
};
use bevy::math::{IVec2, IVec3, Quat, Vec2, Vec3, Vec3Swizzles};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::PathBuf,
};
#[path = "world_edit.rs"]
pub mod edit;

#[derive(Clone)]
pub struct Config {
    /// Private fixtures can explicitly isolate the natural population subsystem.
    pub natural_spawning: bool,
    pub seed: u32,
    pub flat: bool,
    pub survival: bool,
    pub save: PathBuf,
    pub legacy: Option<PathBuf>,
    pub source: Option<PathBuf>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Actor {
    #[serde(skip)]
    pub weapon: crate::weapon_server::Session,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ranged: Option<crate::weapon_aim::Statistics>,
    #[serde(skip)]
    pub(crate) inspecting_stats: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sleep: Option<crate::sleep::State>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fatigue: Option<crate::sleep::Fatigue>,
    #[serde(default)]
    pub sleep_statistics: crate::sleep::Statistics,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub personal_spawn: Option<[f32; 3]>,
    #[serde(skip)]
    pub sleep_overlay: crate::sleep::Overlay,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inactive_inventory: Option<crate::inventory_modes::Inactive>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub combat: Option<crate::combat::Miner>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub life: Option<crate::health::State>,
    pub view: PlayerView,
    pub token: String,
    #[serde(default)]
    pub body: Option<Body>,
    #[serde(default)]
    pub grounded: bool,
    #[serde(skip)]
    pub input: Input,
    #[serde(skip)]
    pub last_input: u64,
    #[serde(skip)]
    pub(crate) miner: crate::miner::State,
    #[serde(default)]
    step_distance: f32, // Retained legacy save field; original phase below replaces it.
    #[serde(skip)]
    pub(crate) footsteps: crate::footsteps::Phase,
    #[serde(skip)]
    pub open_bench: Option<[i32; 3]>,
    #[serde(skip)]
    pub crossbow_drag: Option<usize>,
    #[serde(default)]
    pub clothing: Option<crate::clothing::State>,
    #[serde(default)]
    pub clothing_motion: bool,
    #[serde(default)]
    pub vitals: crate::vitals::State,
    #[serde(default)]
    pub vital_sounds: Option<(f64, crate::noise::Random)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metabolism: Option<crate::metabolism::State>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sickness: Option<crate::sickness::State>,
    #[serde(default)]
    pub food_statistics: crate::sickness::Statistics,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Creature {
    #[serde(default, skip_serializing_if = "crate::natural_population::is_false")]
    pub constant_spawn: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub udder: Option<crate::milking::State>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub navigation: Option<crate::creature_navigation::State>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_state: Option<crate::creature_model::State>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loot: Option<crate::loot::State>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub life: Option<crate::health::State>,
    pub view: CreatureView,
    pub home: [f32; 2],
    #[serde(default)]
    pub body: Option<Body>,
}
impl Actor {
    pub(crate) fn sleep_blocked(&self) -> bool {
        self.sleep
            .as_ref()
            .is_some_and(|s| s.sleeping() || s.factor > 0.)
    }
    pub(crate) fn sleep_view(&self, age: f64) -> Option<crate::sleep::View> {
        let fatigue = self.fatigue.as_ref()?;
        let state = self.sleep.as_ref();
        Some(crate::sleep::View {
            rest: fatigue.rest,
            sleeping: state.is_some_and(|s| s.sleeping()),
            factor: state.map_or(0., |s| s.factor),
            blackout: self
                .sleep_overlay
                .blackout
                .max(state.map_or(0., |s| s.factor)),
            floating: self.sleep_overlay.floating,
            floating_factor: self.sleep_overlay.floating_factor,
            message: self.sleep_overlay.message,
            message_factor: self.sleep_overlay.message_factor,
            manual_wake: state
                .is_some_and(|s| s.manual && s.start.is_some_and(|t| (age - t) as f32 > 10.)),
            statistics: self.sleep_statistics.clone(),
        })
    }
    pub fn network_view(&self, tick: u64) -> PlayerView {
        let mut view = self.view.clone();
        view.aim = self.weapon.view.clone();
        view.ranged = self.ranged.clone();
        view.sickness = self.sickness.as_ref().map(|s| s.view());
        view.life = self.life.as_ref().map(|state| {
            let mut life = state.view(tick);
            let body = self
                .body
                .clone()
                .unwrap_or_else(|| Body::from_eye(Vec3::from_array(view.position)));
            let (min, max) = body.bounds();
            life.center = ((min + max) / 2.).to_array();
            life
        });
        view
    }

    pub(crate) fn level_factors(&self, mode: u8) -> crate::level::Factors {
        self.metabolism
            .as_ref()
            .and_then(|s| s.factors)
            .unwrap_or_else(|| self.calculate_level_factors(mode))
    }
    pub(crate) fn calculate_level_factors(&self, mode: u8) -> crate::level::Factors {
        crate::level::calculate(crate::level::Inputs {
            level: self.view.level,
            stamina: self.metabolism.as_ref().map_or(1., |m| m.stamina),
            clothing: self.clothing.as_ref().map_or(1., |c| c.movement_factor()),
            mode,
            sick: self.sickness.as_ref().is_some_and(|s| s.sick()),
            puking: self.sickness.as_ref().is_some_and(|s| s.puke.is_some()),
            ..Default::default()
        })
    }
}
#[derive(Serialize, Deserialize)]
struct Stored {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    moving_blocks: Option<crate::moving_blocks::State>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    natural: Option<crate::natural_population::Saved>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    electric_memory: Option<crate::electric_memory::Saved>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    world_settings: Option<crate::world_browser::Settings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    world_rules: Option<crate::world_rules::Rules>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    combat: Option<crate::combat::Shared>,
    version: u32,
    #[serde(default)]
    physics_version: u32,
    seed: u32,
    flat: bool,
    survival: bool,
    tick: u64,
    elapsed: f64,
    revision: u64,
    spawn: [f32; 3],
    players: BTreeMap<PlayerId, Actor>,
    edits: Vec<([i32; 3], u32)>,
    creatures: Vec<Creature>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    next_creature: Option<u64>,
    #[serde(default)]
    local_owner: Option<PlayerId>,
    #[serde(default)]
    body_space: BodySpace,
    #[serde(default)]
    fluids: Fluids,
    #[serde(default)]
    spread: Spread,
    #[serde(default)]
    loaded_chunks: Option<Vec<[i32; 2]>>,
    #[serde(default)]
    tables: Vec<([i32; 3], crate::crafting_table::Table)>,
    #[serde(default)]
    furnaces: Vec<([i32; 3], crate::furnace::SavedFurnace)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    chests: Vec<([i32; 3], crate::chest::Chest)>,
    #[serde(default)]
    pending_explosions: Vec<crate::furnace::ExplosionRequest>,
    #[serde(default)]
    pickables: Option<Pickables>,
    #[serde(default)]
    blast: Option<crate::blast::Saved>,
    #[serde(default)]
    meters: Option<crate::meters::State>,
    #[serde(default)]
    calendar: Option<crate::calendar::State>,
    #[serde(default)]
    weather: Option<crate::weather::State>,
    #[serde(default)]
    lightning: Option<crate::lightning::State>,
}
pub struct Core {
    pub moving: crate::moving_blocks::State,
    /// Trusted host session policy; never enabled by a client intent or save.
    pub(crate) debug: Option<crate::debug_tools::Authority>,
    pub natural: Option<crate::natural_population::State>,
    pub lighting: crate::lighting::State,
    pub(crate) electricity: crate::electric_server::Runtime,
    pub(crate) weapon_randoms: [crate::noise::Random; 3],
    pub(crate) sim_dt: f32,
    pub(crate) clock: crate::sleep::TimePolicy,
    pub world_settings: Option<crate::world_browser::Settings>,
    pub(crate) restart_requested: bool,
    pub world_rules: Option<crate::world_rules::Rules>,
    pub(crate) paths: crate::pathfinding::Scheduler,
    pub combat: Option<crate::combat::Shared>,
    pub lightning: crate::lightning::State,
    pub weather: crate::weather::State,
    pub calendar: crate::calendar::State,
    pub blast: crate::blast::State,
    pub config: Config,
    pub world: Terrain,
    pub catalog: Catalog,
    pub players: BTreeMap<PlayerId, Actor>,
    pub connected: BTreeSet<PlayerId>,
    pub tick: u64,
    pub elapsed: f64,
    pub revision: u64,
    pub spawn: [f32; 3],
    pub chunk_revisions: HashMap<IVec2, u64>,
    pub creatures: Vec<Creature>,
    pub(crate) next_creature: Option<u64>,
    pub events: Vec<(PlayerId, ServerMessage)>,
    pub save_requested: bool,
    pub local_owner: Option<PlayerId>,
    pub body_space: BodySpace,
    pub body_contacts: Vec<(BodyId, BodyId)>,
    pub fluids: Fluids,
    pub spread: Spread,
    pub(crate) block_updates: crate::block_updates::Pending,
    pub pickables: Pickables,
    pub tables: BTreeMap<[i32; 3], crate::crafting_table::Table>,
    pub chests: BTreeMap<[i32; 3], crate::chest::Chest>,
    pub furnaces: BTreeMap<[i32; 3], crate::furnace::Furnace>,
    pub pending_explosions: Vec<crate::furnace::ExplosionRequest>,
    pub(crate) furnace_chunks: BTreeSet<[i32; 2]>,
    pub meters: Option<crate::meters::State>,
    pub(crate) meter_chunks: BTreeSet<[i32; 2]>,
    pub(crate) naked_spawn: bool,
}
fn token() -> Result<String, String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
impl Core {
    pub fn open(config: Config, catalog: Catalog) -> Result<Self, String> {
        let saved = match fs::read(&config.save) {
            Ok(b) => Some(serde_json::from_slice::<Stored>(&b).map_err(|e| e.to_string())?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.to_string()),
        };
        Self::restore(config, catalog, saved)
    }
    fn restore(config: Config, catalog: Catalog, saved: Option<Stored>) -> Result<Self, String> {
        let mut world = Terrain::new(config.seed, config.flat);
        if let Some(path) = &config.source {
            let backup = config.save.with_extension("adventure-restart-source");
            let path = if saved
                .as_ref()
                .and_then(|s| s.world_rules.as_ref())
                .is_some_and(|r| r.mode == crate::world_rules::Mode::Adventure)
                && backup.is_dir()
            {
                &backup
            } else {
                path
            };
            world.source = Some(SourceWorld::open(path).map_err(|e| e.to_string())?);
        }
        for (&id, b) in &catalog.blocks {
            world.tiles[id as usize] = b.tile;
            world.collidable[id as usize] = b.collidable;
            world.friction[id as usize] = b.friction;
            world.no_smooth_rise[id as usize] = b.no_smooth_rise;
            world.ray_flags[id as usize] = b.ray_flags;
        }
        let pickables = Pickables::new(config.seed);
        let blast = crate::blast::State::new(config.seed);
        let mut core = Self {
            moving: Default::default(),
            natural: None,
            lighting: Default::default(),
            electricity: Default::default(),
            weapon_randoms: std::array::from_fn(|i| {
                crate::noise::Random::new(config.seed ^ (0x57455000 + i as u32))
            }),
            sim_dt: DT,
            clock: crate::sleep::TimePolicy::new(),
            debug: None,
            world_settings: None,
            restart_requested: false,
            world_rules: None,
            paths: Default::default(),
            combat: None,
            lightning: crate::lightning::State::new(config.seed ^ 0x4c4954),
            calendar: crate::calendar::State::default(),
            weather: crate::weather::State::new(config.seed),
            blast,
            config,
            world,
            catalog,
            players: BTreeMap::new(),
            connected: BTreeSet::new(),
            tick: 0,
            elapsed: 0.,
            revision: 0,
            spawn: [0.; 3],
            chunk_revisions: HashMap::new(),
            creatures: Vec::new(),
            next_creature: None,
            events: Vec::new(),
            save_requested: false,
            local_owner: None,
            body_space: BodySpace::default(),
            body_contacts: Vec::new(),
            fluids: Fluids::default(),
            block_updates: Default::default(),
            spread: Spread::default(),
            pickables,
            tables: BTreeMap::new(),
            furnaces: BTreeMap::new(),
            chests: BTreeMap::new(),
            pending_explosions: Vec::new(),
            furnace_chunks: BTreeSet::new(),
            meters: Some(crate::meters::State::default()),
            meter_chunks: BTreeSet::new(),
            naked_spawn: false,
        };
        if let Some(rows) = core
            .world
            .source
            .as_ref()
            .and_then(|s| s.electric_memory.clone())
        {
            core.electricity.state.persistent = crate::electric_memory::Store::restore(rows)?;
        }
        if let Some(saved) = saved {
            if (saved.version == 8 && saved.electric_memory.is_none())
                || (saved.version < 8 && saved.electric_memory.is_some())
            {
                return Err("Saved electric memory/version mismatch".into());
            }
            let natural_data =
                saved.natural.is_some() || saved.creatures.iter().any(|c| c.constant_spawn);
            let roaming_data = saved.creatures.iter().any(|c| {
                c.navigation
                    .as_ref()
                    .is_some_and(|n| n.fly.is_some() || n.swim.is_some())
            });
            let escape_data = saved
                .creatures
                .iter()
                .any(|c| c.navigation.as_ref().is_some_and(|n| n.escaping()));
            if (saved.version == 13 && !escape_data) || (saved.version < 13 && escape_data) {
                return Err("Saved escape behavior/version mismatch".into());
            }
            let ice_data = saved
                .creatures
                .iter()
                .any(|c| c.body.as_ref().is_some_and(|b| b.ice_counter != 0))
                || saved
                    .players
                    .values()
                    .any(|a| a.body.as_ref().is_some_and(|b| b.ice_counter != 0));
            if saved.version < 15 && (saved.version == 14) != ice_data {
                return Err("Saved ice body/version mismatch".into());
            }
            if (saved.version == 12 && !roaming_data) || (saved.version < 12 && roaming_data) {
                return Err("Saved roaming behavior/version mismatch".into());
            }
            if (saved.version == 11 && !natural_data)
                || (saved.version < 11 && natural_data)
                || (saved.version >= 11 && saved.next_creature.is_none())
            {
                return Err("Saved natural population/version mismatch".into());
            }
            if (saved.version == 15) != saved.moving_blocks.is_some() {
                return Err("Saved moving blocks/version mismatch".into());
            }
            if let Some(moving) = saved.moving_blocks {
                if !moving.valid() {
                    return Err("Invalid saved moving blocks".into());
                }
                core.moving = moving;
            }
            core.natural = saved
                .natural
                .map(crate::natural_population::State::load)
                .transpose()?;
            let imported_memory = saved.electric_memory.is_none();
            if let Some(rows) = saved.electric_memory {
                core.electricity.state.persistent = crate::electric_memory::Store::restore(rows)?;
            }
            if !(2..=15).contains(&saved.version)
                || saved.physics_version > 1
                || (saved.seed, saved.flat, saved.survival)
                    != (core.config.seed, core.config.flat, core.config.survival)
                || !saved.elapsed.is_finite()
                || !Vec3::from_array(saved.spawn).is_finite()
            {
                return Err("Server save settings/version mismatch".into());
            }
            if saved.world_rules.as_ref().is_some_and(|r| {
                !r.valid() || (r.mode != crate::world_rules::Mode::Creative) != core.config.survival
            }) {
                return Err("Saved mode/inventory mismatch".into());
            }
            if saved
                .source
                .as_ref()
                .is_some_and(|p| core.config.source.as_ref() != Some(p))
            {
                return Err("Original source world path mismatch".into());
            }
            core.world_rules = saved.world_rules;
            if (saved.version == 5 && saved.world_settings.is_none())
                || (saved.version < 5 && saved.world_settings.is_some())
            {
                return Err("Saved world settings/version mismatch".into());
            }
            core.world_settings = saved.world_settings;
            if let Some(settings) = &core.world_settings {
                settings.validate_supported()?;
                if saved.version < 5 || settings.rules()? != core.rules() {
                    return Err("Saved world settings/rules mismatch".into());
                }
            }
            let mode = core.mode() as u8;
            core.spawn = saved.spawn;
            core.combat = saved.combat;
            if saved.physics_version == 0 {
                core.spawn[1] += EYE - 1.62;
            }
            core.tick = saved.tick;
            core.elapsed = saved.elapsed;
            core.calendar = saved.calendar.unwrap_or_default();
            if !core.calendar.valid() {
                return Err("Invalid saved calendar".into());
            }
            core.calendar.reload();
            core.weather = saved
                .weather
                .unwrap_or_else(|| crate::weather::State::new(core.config.seed));
            if !core.weather.valid() {
                return Err("Invalid saved weather".into());
            }
            core.weather.reload();
            core.lightning = saved
                .lightning
                .unwrap_or_else(|| crate::lightning::State::new(core.config.seed ^ 0x4c4954));
            if !core.lightning.valid() {
                return Err("Invalid saved lightning".into());
            }
            core.revision = saved.revision;
            core.players = saved.players;
            core.local_owner = saved.local_owner;
            let udder = saved.creatures.iter().any(|a| a.udder.is_some());
            if (saved.version < 9 && udder) || (saved.version == 9 && !udder) {
                return Err("Saved udder/version mismatch".into());
            }
            let dynamic = saved.next_creature.is_some()
                || saved.blast.as_ref().is_some_and(|s| s.dynamic_entities());
            if (saved.version == 10 && !dynamic) || (saved.version < 10 && dynamic) {
                return Err("Saved dynamic entity/version mismatch".into());
            }
            if let Some(next) = saved.next_creature
                && (next == 0
                    || next > u64::MAX / 2
                    || saved.creatures.iter().any(|c| c.view.id >= next))
            {
                return Err("Invalid creature identity counter".into());
            }
            core.next_creature = saved.next_creature;
            core.creatures = saved.creatures;
            core.body_space = saved.body_space;
            core.fluids = saved.fluids;
            core.spread = saved.spread;
            if let Some(blast) = saved.blast {
                core.blast = crate::blast::State::load(blast)?;
            }
            core.pickables = saved
                .pickables
                .unwrap_or_else(|| Pickables::new(core.config.seed));
            if !core.pickables.valid() {
                return Err("Invalid saved pickables".into());
            }
            if !core.spread.valid() {
                return Err("Invalid saved liquid updates".into());
            }
            if !core.fluids.valid() {
                return Err("Invalid saved fluid flow".into());
            }
            if !core.body_space.valid() {
                return Err("Invalid saved body areas".into());
            }
            let mut creature_ids = BTreeSet::new();
            for a in &mut core.creatures {
                if let Some(n) = &a.navigation {
                    let p = crate::creature_escape::data()
                        .profiles
                        .get(crate::chase_server::template(&a.view.model));
                    if (n.fly_escape.is_some() && !p.is_some_and(|p| p.fly))
                        || (n.swim_escape.is_some() && !p.is_some_and(|p| p.swim))
                    {
                        return Err("Saved escape component/template mismatch".into());
                    }
                    let p = crate::creature_roaming::profiles()
                        .get(crate::chase_server::template(&a.view.model));
                    if (n.fly.is_some() && !p.is_some_and(|p| p.fly))
                        || (n.swim.is_some() && !p.is_some_and(|p| p.swim))
                    {
                        return Err("Saved roaming component/template mismatch".into());
                    }
                }
                if let Some(model) = &mut a.model_state {
                    if !model.spawn_time.is_finite() {
                        return Err("Invalid saved model spawn time".into());
                    }
                    model.refresh_opacity(
                        core.elapsed,
                        a.life.as_ref().and_then(|life| life.despawn_time),
                    );
                    a.view.pose = Some(model.view.clone());
                    a.view.phase = 0.;
                }
                if a.udder.as_ref().is_some_and(|s| {
                    !s.last.is_finite()
                        || crate::milking::profile(&a.view.model)
                            .and_then(|p| p.udder.as_ref())
                            .is_none()
                }) || a.navigation.as_ref().is_some_and(|s| !s.valid())
                    || a.life.as_ref().is_some_and(|s| !s.valid())
                    || !a.view.health.is_finite()
                    || !(0. ..=1.).contains(&a.view.health)
                    || !creature_ids.insert(a.view.id)
                    || !Vec3::from_array(a.view.position).is_finite()
                    || !Vec2::from_array(a.home).is_finite()
                    || a.body.as_ref().is_some_and(|b| !b.valid())
                {
                    return Err("Invalid saved creature body".into());
                }
            }
            for actor in core.players.values_mut() {
                if actor
                    .inactive_inventory
                    .as_ref()
                    .is_some_and(|other| saved.version < 6 || !other.valid(&actor.view.inventory))
                {
                    return Err("Invalid saved inactive inventory".into());
                }
                if actor.clothing.is_none() {
                    let mut state = crate::clothing::State::new(actor.view.id as u32);
                    if let Some(random) = core.blast.clothing_random.get(&actor.view.id) {
                        state.random = random.clone();
                    }
                    actor.clothing = Some(state);
                }
                let clothing = actor.clothing.as_ref().unwrap();
                if !clothing.valid() {
                    return Err("Invalid saved clothing".into());
                }
                actor.view.clothes = clothing.into();
                if actor.life.as_ref().is_some_and(|s| !s.valid())
                    || !actor.view.health.is_finite()
                    || !(0. ..=1.).contains(&actor.view.health)
                    || !actor.view.air.is_finite()
                    || !(0. ..=1.).contains(&actor.view.air)
                {
                    return Err("Invalid saved health".into());
                }
                actor.view.life = actor.life.as_ref().map(|s| s.view(core.tick));
                if !actor.vitals.valid() {
                    return Err("Invalid saved body temperature/wetness".into());
                }
                actor.view.vitals = (&actor.vitals).into();
                if actor.sickness.as_ref().is_some_and(|s| !s.valid()) {
                    return Err("Invalid saved sickness".into());
                }
                actor.view.sickness = actor.sickness.as_ref().map(|s| s.view());
                if actor.sleep.is_some() != actor.fatigue.is_some()
                    || actor
                        .sleep
                        .as_ref()
                        .is_some_and(|state| !state.valid(core.elapsed))
                    || actor.fatigue.as_ref().is_some_and(|state| !state.valid())
                    || !actor.sleep_statistics.slept.is_finite()
                    || actor.sleep_statistics.slept < 0.
                    || actor
                        .personal_spawn
                        .is_some_and(|p| !Vec3::from_array(p).is_finite())
                    || (saved.version < 7
                        && (actor.sleep.is_some()
                            || actor.fatigue.is_some()
                            || actor.personal_spawn.is_some()
                            || actor.sleep_statistics.went != 0
                            || actor.sleep_statistics.slept != 0.))
                {
                    return Err("Invalid saved sleep state".into());
                }
                if let Some(state) = actor.sleep.as_mut() {
                    state.restore();
                }
                if let Some(state) = actor.fatigue.as_mut() {
                    state.restore();
                }
                actor.sleep_overlay = Default::default();
                actor.view.sleep = actor.sleep_view(core.elapsed);
                if let Some(state) = actor.metabolism.as_mut() {
                    if !state.valid()
                        || !actor.view.food.is_finite()
                        || !(0. ..=1.).contains(&actor.view.food)
                    {
                        return Err("Invalid saved metabolism".into());
                    }
                    state.restore(actor.view.food, clothing.density);
                    actor.clothing_motion = false;
                }
                let factors = actor.calculate_level_factors(mode);
                actor.view.metabolism = actor.metabolism.as_ref().map(|s| s.view(factors));
                if core.config.survival && actor.view.inventory.creative {
                    return Err("Creative inventory in survival save".into());
                }
                if !Vec3::from_array(actor.view.position).is_finite()
                    || !actor.view.crouch.is_finite()
                    || !(0. ..=1.).contains(&actor.view.crouch)
                    || actor.view.selected >= 10
                    || !actor.view.inventory.valid()
                    || actor.token.len() != 64
                    || !actor.view.level.is_finite()
                    || actor.view.level < 1.
                {
                    return Err("Invalid saved player".into());
                }
                if !core.config.survival {
                    actor.view.inventory.enable_creative();
                }
                if saved.physics_version == 0 {
                    actor.view.position[1] += EYE - 1.62;
                    actor.body = None;
                }
                if actor.body.as_ref().is_some_and(|b| !b.valid()) {
                    return Err("Invalid saved body".into());
                }
                if let (Some(state), Some(body)) = (actor.metabolism.as_ref(), actor.body.as_mut())
                {
                    body.profile.density = state.density;
                }
                for extra in std::mem::take(&mut actor.view.inventory.overflow) {
                    let position = Vec3::from_array(actor.view.position) - Vec3::Y * (EYE - 0.5);
                    core.pickables.add(
                        extra.value,
                        extra.count,
                        position.to_array(),
                        None,
                        None,
                        core.elapsed,
                    );
                }
                if !actor.view.personal_crafting.valid() || actor.view.personal_crafting.size != 2 {
                    return Err("Invalid personal crafting slots".into());
                }
                actor
                    .view
                    .personal_crafting
                    .refresh(&core.catalog, actor.view.personal_crafting.level);
                actor.input = Input::default();
                actor.view.mining = None;
                actor.view.poking = 0.;
                actor.view.dig_time = 0.;
            }
            for (p, v) in saved.edits {
                let p = IVec3::from_array(p);
                if !(0..256).contains(&p.y)
                    || p.x.abs() > 1_000_000
                    || p.z.abs() > 1_000_000
                    || v & 0x3c00 != 0
                {
                    return Err("Invalid saved edit".into());
                }
                if imported_memory {
                    core.electricity.state.persistent.remove(p.to_array());
                }
                core.world.edits.entry(key(p)).or_default().insert(p, v);
                core.chunk_revisions.insert(key(p), core.revision);
            }
            for (position, mut table) in saved.tables {
                if !table.valid()
                    || table.size != 3
                    || !(1..255).contains(&position[1])
                    || core.tables.contains_key(&position)
                {
                    return Err("Invalid saved workbench".into());
                }
                core.world.ensure(key(IVec3::from_array(position)));
                if core.world.get(IVec3::from_array(position)) != 27 {
                    return Err("Workbench block missing".into());
                }
                table.refresh(&core.catalog, table.level);
                core.tables.insert(position, table);
            }
            for (position, chest) in saved.chests {
                let p = IVec3::from_array(position);
                if !chest.valid()
                    || !(0..256).contains(&p.y)
                    || p.x.unsigned_abs() > 1_000_000
                    || p.z.unsigned_abs() > 1_000_000
                    || core.chests.contains_key(&position)
                {
                    return Err("Invalid saved chest".into());
                }
                core.world.ensure(key(p));
                if core.world.get(p) != 45 {
                    return Err("Chest block missing".into());
                }
                core.chests.insert(position, chest);
            }
            for (position, saved_furnace) in saved.furnaces {
                let furnace = crate::furnace::Furnace::load(saved_furnace);
                if !furnace.valid()
                    || furnace.size != 2
                    || !(0..256).contains(&position[1])
                    || position[0].unsigned_abs() > 1_000_000
                    || position[2].unsigned_abs() > 1_000_000
                    || core.furnaces.contains_key(&position)
                {
                    return Err("Invalid saved furnace".into());
                }
                core.world.ensure(key(IVec3::from_array(position)));
                if !matches!(core.world.get(IVec3::from_array(position)), 64 | 65) {
                    return Err("Furnace block missing".into());
                }
                core.furnaces.insert(position, furnace);
            }
            for request in saved.pending_explosions {
                if !(0..256).contains(&request.cell[1])
                    || request.cell[0].unsigned_abs() > 1_000_000
                    || request.cell[2].unsigned_abs() > 1_000_000
                    || !request.pressure.is_finite()
                    || request.pressure <= 0.
                {
                    return Err("Invalid saved explosion request".into());
                }
                core.pending_explosions.push(request);
            }
            if let Some(meters) = saved.meters {
                if !meters.valid() {
                    return Err("Invalid saved thermometer state".into());
                }
                core.meters = Some(meters);
            }
            // Notifications read terrain before locomotion can request nearby chunks.
            // A saved in-progress propagation must see the same loaded boundaries.
            if (core.weather.enabled
                || core.spread.has_work()
                || !core.pickables.items.is_empty()
                || core.blast.has_work()
                || core
                    .meters
                    .as_ref()
                    .is_some_and(crate::meters::State::has_work))
                && let Some(chunks) = saved.loaded_chunks
            {
                for [x, z] in chunks {
                    if x.abs() > 62500 || z.abs() > 62500 {
                        return Err("Invalid saved loaded chunk".into());
                    }
                    core.world.ensure(IVec2::new(x, z));
                }
            }
        } else {
            core.spawn = core.world.spawn().to_array();
            core.migrate_legacy()?;
            if let Some(source) = &core.config.source {
                for (cell, chest) in crate::chest::import_world(source)? {
                    let p = IVec3::from_array(cell);
                    core.world.ensure(key(p));
                    if core.world.get(p) != 45 {
                        return Err("Original chest block missing".into());
                    }
                    core.chests.insert(cell, chest);
                }
            }
        }
        core.world.set_environment(core.calendar.view(core.elapsed));
        core.world.weather = core.weather.view();
        core.world.moving = crate::moving_blocks::colliders(&core.moving.sets);
        Ok(core)
    }
    pub(crate) fn new_actor(&self, id: PlayerId, name: String) -> Result<Actor, String> {
        let clothing = if !self.naked_spawn && self.catalog.blocks.contains_key(&203) {
            crate::clothing::State::starter(id as u32)
        } else {
            crate::clothing::State::new(id as u32)
        };
        let mut inventory = if self.config.survival {
            Inventory::default()
        } else {
            Inventory::creative()
        };
        if self.world_rules.is_some()
            && self.mode() <= crate::world_rules::Mode::Survival
            && self.catalog.blocks.contains_key(&162)
        {
            inventory.add_slot(1, 162, 1);
        }
        Ok(Actor {
            weapon: Default::default(),
            ranged: None,
            inspecting_stats: false,
            sleep: None,
            fatigue: None,
            sleep_statistics: Default::default(),
            personal_spawn: None,
            sleep_overlay: Default::default(),
            inactive_inventory: None,
            combat: None,
            life: None,
            view: PlayerView {
                aim: None,
                ranged: None,
                id,
                name,
                position: self.spawn,
                yaw: -1.8,
                pitch: -0.12,
                flying: false,
                crouch: 0.,
                health: 1.,
                food: 0.9,
                level: 1.,
                air: 1.,
                selected: 0,
                inventory,
                personal_crafting: crate::crafting_table::Table::new(
                    2,
                    id,
                    self.config.seed ^ id as u32,
                ),
                mining: None,
                poking: 0.,
                dig_time: 0.,
                clothes: (&clothing).into(),
                vitals: Default::default(),
                metabolism: None,
                sickness: None,
                sleep: None,
                life: None,
                acknowledged: 0,
                lightning_strikes: 0,
            },
            token: token()?,
            body: None,
            grounded: false,
            input: Input::default(),
            last_input: self.tick,
            miner: Default::default(),
            step_distance: 0.,
            footsteps: Default::default(),
            open_bench: None,
            crossbow_drag: None,
            clothing: Some(clothing),
            clothing_motion: false,
            vitals: Default::default(),
            vital_sounds: None,
            metabolism: None,
            sickness: None,
            food_statistics: Default::default(),
        })
    }
    fn migrate_legacy(&mut self) -> Result<(), String> {
        let Some(path) = &self.config.legacy else {
            return Ok(());
        };
        let bytes = match fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.to_string()),
        };
        let s: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if s["version"] != 1 {
            return Err("Unsupported legacy save".into());
        }
        let mut actor = self.new_actor(1, "Player".into())?;
        actor.view.position =
            serde_json::from_value(s["position"].clone()).map_err(|e| e.to_string())?;
        if !Vec3::from_array(actor.view.position).is_finite() {
            return Err("Invalid legacy position".into());
        }
        actor.view.position[1] += EYE - 1.62;
        actor.view.yaw = s["yaw"].as_f64().unwrap_or(-1.8) as f32;
        actor.view.pitch = s["pitch"].as_f64().unwrap_or(-0.12) as f32;
        actor.view.selected = s["selected"].as_u64().unwrap_or(0).min(8) as u8;
        actor.view.inventory = serde_json::from_value(s["inventory"].clone()).unwrap_or_default();
        if !self.config.survival {
            actor.view.inventory.enable_creative();
        }
        actor.view.health = s["health"].as_f64().unwrap_or(1.) as f32;
        actor.view.food = s["food"].as_f64().unwrap_or(0.9) as f32;
        self.elapsed = s["elapsed"].as_f64().unwrap_or(0.);
        for extra in std::mem::take(&mut actor.view.inventory.overflow) {
            let position = Vec3::from_array(actor.view.position) - Vec3::Y * (EYE - 0.5);
            self.pickables.add(
                extra.value,
                extra.count,
                position.to_array(),
                None,
                None,
                self.elapsed,
            );
        }
        self.players.insert(1, actor);
        self.local_owner = Some(1);
        let edits: Vec<([i32; 3], u32)> =
            serde_json::from_value(s["edits"].clone()).map_err(|e| e.to_string())?;
        for (p, v) in edits {
            self.edit(IVec3::from_array(p), v);
        }
        // The original v1 file remains untouched; v2 has a separate filename.
        Ok(())
    }
    pub(crate) fn free_spawn(&mut self) -> [f32; 3] {
        let origin = Vec3::from_array(self.spawn);
        for (dx, dz) in [
            (0, 0),
            (2, 0),
            (-2, 0),
            (0, 2),
            (0, -2),
            (2, 2),
            (-2, -2),
            (4, 0),
            (0, 4),
            (4, 4),
            (-4, 0),
            (0, -4),
            (-4, -4),
            (6, 0),
            (0, 6),
            (6, 6),
        ] {
            let x = origin.x + dx as f32;
            let z = origin.z + dz as f32;
            if self.connected.iter().any(|id| {
                let p = Vec3::from_array(self.players[id].view.position);
                (p.x - x).abs() < 0.9 && (p.z - z).abs() < 0.9
            }) {
                continue;
            }
            let foot = (origin.y - EYE).floor() as i32;
            self.world
                .ensure(key(Vec3::new(x, 0., z).floor().as_ivec3()));
            for y in ((foot - 4).max(1)..=(foot + 4).min(252)).rev() {
                let p = IVec3::new(x.floor() as i32, y, z.floor() as i32);
                let id = self.world.get(p);
                if id != 0 && id != 18 && self.world.collidable[id as usize] {
                    let eye = Vec3::new(x, y as f32 + 1. + EYE + 0.01, z);
                    if !blocked(eye, &self.world) {
                        return eye.to_array();
                    }
                }
            }
        }
        self.spawn
    }
    pub fn join(
        &mut self,
        name: String,
        resume: Option<&str>,
    ) -> Result<(PlayerId, String), String> {
        if self.connected.len() >= 16 || (resume.is_none() && self.players.len() >= 1024) {
            return Err("Server is full".into());
        }
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 32 || name.chars().any(char::is_control) {
            return Err("Invalid player name".into());
        }
        let id = if let Some(resume) = resume {
            self.players
                .iter()
                .find_map(|(&id, a)| (a.token == resume).then_some(id))
                .ok_or("Invalid resume credential")?
        } else {
            let id = self.players.keys().next_back().copied().unwrap_or(0) + 1;
            let mut actor = self.new_actor(id, name.to_owned())?;
            actor.view.position = self.free_spawn();
            self.players.insert(id, actor);
            id
        };
        if !self.connected.insert(id) {
            return Err("Player is already connected".into());
        }
        self.adopt_hotbar(id)?;
        let a = self.players.get_mut(&id).unwrap();
        a.input = Input::default();
        a.last_input = self.tick;
        self.save_requested = true;
        Ok((id, a.token.clone()))
    }
    pub fn disconnect(&mut self, id: PlayerId) {
        self.cancel_weapon(id);
        self.remove_creature_attacker(BodyId::Player(id));
        self.connected.remove(&id);
        self.body_space.remove(BodyId::Player(id));
        if let Some(a) = self.players.get_mut(&id) {
            a.crossbow_drag = None;
            a.input = Input::default();
            a.inspecting_stats = false;
            a.view.mining = None;
        }
        self.save_requested = true;
    }
    pub fn command(
        &mut self,
        id: PlayerId,
        sequence: u64,
        tick: u64,
        intent: Intent,
    ) -> Result<(), String> {
        if !self.connected.contains(&id) {
            return Err("Disconnected player".into());
        }
        let a = self.players.get_mut(&id).ok_or("Unknown player")?;
        if sequence != a.view.acknowledged + 1 {
            return Err("Duplicate or out-of-order sequence".into());
        }
        a.view.acknowledged = sequence;
        if tick > self.tick + 120 || tick.saturating_add(120) < self.tick {
            return Err("Stale or future tick".into());
        }
        if a.view.health <= 0.
            && !matches!(
                intent,
                Intent::Input(_) | Intent::Save | Intent::Respawn | Intent::CloseCrafting
            )
        {
            return Err("Player is dead".into());
        }
        if a.sleep_blocked()
            && !matches!(
                intent,
                Intent::Input(_)
                    | Intent::Save
                    | Intent::WakeUp
                    | Intent::Respawn
                    | Intent::CloseCrafting
                    | Intent::HotbarSize { .. }
            )
        {
            return Err("Player input is locked during sleep".into());
        }
        let cancel_input = matches!(&intent, Intent::Input(i) if i.cancel_aim || !i.active);
        if let Intent::Debug(action) = intent {
            return self.debug_command(id, action);
        }
        if !matches!(intent, Intent::Input(_) | Intent::Save) {
            self.cancel_weapon(id);
        }
        let a = self.players.get_mut(&id).unwrap();
        if matches!(intent, Intent::CycleTime) {
            if self.mode() != crate::world_rules::Mode::Creative {
                return Err("Time changes require Creative mode".into());
            }
            let period = self.calendar.next_period(self.elapsed);
            self.save_requested = true;
            self.events.push((id, ServerMessage::TimeNotice(period)));
            return Ok(());
        }
        if matches!(intent, Intent::InspectStats) {
            let actor = self.players.get_mut(&id).unwrap();
            actor.inspecting_stats = true;
            actor.crossbow_drag = None;
            actor.open_bench = None;
            return Ok(());
        }
        if matches!(intent, Intent::Choke) {
            self.injure_body(BodyId::Player(id), 0.1, true, "Choked");
            self.save_requested = true;
            return Ok(());
        }
        if matches!(intent, Intent::Sleep) {
            return self.request_sleep(id);
        }
        if matches!(intent, Intent::WakeUp) {
            return self.request_wake(id);
        }
        if matches!(intent, Intent::Respawn) {
            return self.respawn(id);
        }
        if let Intent::WorldDrop {
            inventory,
            slot,
            expected,
            single,
            direction,
        } = intent
        {
            return self.world_drop(id, inventory, slot, expected, single, direction);
        }
        if let Intent::HotbarSize { slots } = intent {
            return self.set_hotbar_visible(id, slots);
        }
        if let Intent::EditDelay { target, delay } = intent {
            return self.edit_parameter(id, target, delay, crate::electric_parameter::Kind::Delay);
        }
        if let Intent::EditVoltage { target, level } = intent {
            return self.edit_parameter(
                id,
                target,
                level,
                crate::electric_parameter::Kind::Voltage,
            );
        }
        if let Intent::ContainerMove {
            bench,
            from,
            to,
            source,
            target,
            single,
            split,
        } = intent
        {
            return self.container_move(id, bench, from, to, source, target, single, split);
        }
        if let Intent::ClothingMove {
            from,
            to,
            source,
            target,
            single,
            split,
        } = intent
        {
            return self.clothing_move(id, from, to, source, target, single, split);
        }
        match intent {
            Intent::CrossbowDraw {
                slot,
                expected,
                action,
            } => {
                let slot = usize::from(slot);
                let inv = &mut a.view.inventory;
                if a.open_bench.is_some()
                    || slot >= crate::inventory::SLOTS
                    || expected.count == 0
                    || inv.slot(slot) != expected
                    || (!inv.creative && expected.count != 1)
                {
                    return Err("Crossbow inventory slot changed".into());
                }
                use crate::weapon_editor::CrossbowAction;
                if !matches!(action, CrossbowAction::Begin) && a.crossbow_drag != Some(slot) {
                    return Err("Crossbow pull has not begun".into());
                }
                let value = crate::weapon_editor::transition(expected.value, action)?;
                a.crossbow_drag = match action {
                    CrossbowAction::Release => None,
                    _ => Some(slot),
                };
                inv.remove_slot(slot, 1);
                if !inv.add_slot(slot, value, 1) {
                    return Err("Cannot update crossbow".into());
                }
                self.save_requested = true;
            }
            Intent::ClothingMove { .. } => unreachable!(),
            Intent::CreativePage { category, page } => {
                if self.config.survival || a.open_bench.is_some() {
                    return Err("Creative inventory is unavailable".into());
                }
                let category =
                    (category as usize).min(crate::creative::catalog().categories.len() - 1);
                let page = if category != a.view.inventory.category {
                    0
                } else {
                    (page as usize).min(crate::creative::pages(category).saturating_sub(1))
                };
                a.view.inventory.category = category;
                a.view.inventory.page = page;
                self.save_requested = true;
            }
            Intent::CreativeMove {
                from,
                to,
                source,
                target,
                single,
                split,
            } => {
                let inv = &mut a.view.inventory;
                if self.config.survival || !inv.creative || a.open_bench.is_some() {
                    return Err("Creative inventory is unavailable".into());
                }
                let (from, to) = (from as usize, to as usize);
                if from == to
                    || from >= inv.slots_count()
                    || to >= inv.slots_count()
                    || source.count == 0
                    || inv.slot(from) != source
                    || inv.slot(to) != target
                {
                    return Err("Creative inventory slots changed".into());
                }
                let moved = if split {
                    inv.move_items(from, to, if single { 1 } else { u32::MAX })
                } else {
                    inv.drag(from, to, single)
                };
                if !moved {
                    return Err("Cannot move creative item".into());
                }
                self.save_requested = true;
            }
            Intent::Input(mut input) => {
                if input.axes.iter().any(|v| !v.is_finite() || v.abs() > 1.)
                    || !input.yaw.is_finite()
                    || !input.pitch.is_finite()
                    || input.selected >= 10
                {
                    return Err("Invalid input".into());
                }
                if input.toggle_flight && self.config.survival {
                    return Err("Flight is not allowed in survival".into());
                }
                if a.view.health <= 0. || a.sleep_blocked() {
                    input = Input {
                        active: input.active,
                        yaw: a.view.yaw,
                        pitch: a.view.pitch,
                        selected: a.view.selected,
                        ..Default::default()
                    };
                }
                input.yaw = input.yaw.rem_euclid(std::f32::consts::TAU);
                input.selected =
                    crate::hotbar::selected(i32::from(input.selected), a.view.inventory.visible)
                        as u8;
                input.pitch = input.pitch.clamp(-1.553, 1.553);
                if !input.dig
                    && let Some(combat) = a.combat.as_mut()
                {
                    combat.dig_blocked = false;
                }
                if input.axes != [0.; 3]
                    || input.jump
                    || input.dig
                    || input.use_item
                    || input.toggle_flight
                    || input.toggle_crouch
                {
                    a.crossbow_drag = None;
                }
                // Keep rising edges if multiple inputs arrive before the same simulation tick.
                input.aim_started |= a.input.aim_started;
                input.cancel_aim |= a.input.cancel_aim;
                input.jump |= a.input.jump;
                input.use_item |= a.input.use_item;
                input.toggle_flight |= a.input.toggle_flight;
                input.toggle_crouch |= a.input.toggle_crouch;
                a.input = input;
                a.last_input = self.tick;
            }
            Intent::Equip { slot, item } => {
                if slot >= a.view.inventory.visible
                    || !a.view.inventory.counts().contains_key(&item)
                {
                    return Err("Item is not owned".into());
                }
                if !a.view.inventory.equip(slot as usize, item) {
                    return Err("Cannot equip item".into());
                }
            }
            Intent::InventoryMove {
                from,
                to,
                source,
                target,
                single,
                split,
            } => {
                let from = from as usize;
                let to = to as usize;
                if from >= crate::inventory::SLOTS
                    || to >= crate::inventory::SLOTS
                    || from == to
                    || a.view.inventory.slot(from) != source
                    || a.view.inventory.slot(to) != target
                {
                    return Err("Inventory changed; refresh slots".into());
                }
                let moved = if split {
                    a.view.inventory.move_items(from, to, 1)
                } else {
                    a.view.inventory.drag(from, to, single)
                };
                if !moved {
                    return Err("Cannot move inventory items".into());
                }
                self.save_requested = true;
            }
            Intent::Drop { slot, expected } => {
                let slot = slot as usize;
                if slot >= crate::inventory::HOT_SLOTS
                    || slot != a.input.selected as usize
                    || expected.count == 0
                    || a.view.inventory.slot(slot) != expected
                {
                    return Err("Active inventory slot changed".into());
                }
                let (feet, height) = a.body.as_ref().map_or(
                    (Vec3::from_array(a.view.position) - Vec3::Y * EYE, HEIGHT),
                    |b| (Vec3::from_array(b.position), b.height()),
                );
                let forward = Quat::from_rotation_y(a.view.yaw) * Vec3::NEG_Z;
                let position = feet + Vec3::Y * (height * 0.66) + forward * 0.25;
                let velocity =
                    Quat::from_euler(bevy::math::EulerRot::YXZ, a.view.yaw, a.view.pitch, 0.)
                        * Vec3::NEG_Z
                        * 8.;
                let count = a.view.inventory.remove_slot(slot, expected.count);
                self.pickables.add(
                    expected.value,
                    count,
                    position.to_array(),
                    Some(velocity.to_array()),
                    None,
                    self.elapsed,
                );
                self.save_requested = true;
            }
            Intent::ContainerMove { .. } => unreachable!(),
            Intent::EditVoltage { .. } | Intent::EditDelay { .. } => unreachable!(),
            Intent::CloseCrafting => {
                a.crossbow_drag = None;
                a.open_bench = None;
                a.inspecting_stats = false;
            }
            Intent::Save => self.save_requested = true,
            Intent::Debug(_) => unreachable!("debug handled before inventory dispatch"),
            Intent::CycleTime => unreachable!("time change handled before inventory dispatch"),
            Intent::Respawn
            | Intent::Sleep
            | Intent::WakeUp
            | Intent::InspectStats
            | Intent::Choke => unreachable!(),
            Intent::HotbarSize { .. } | Intent::WorldDrop { .. } => unreachable!(),
        }
        if cancel_input {
            self.cancel_weapon(id);
        }
        Ok(())
    }
    fn edit_parameter(
        &mut self,
        id: PlayerId,
        target: VoltageTarget,
        level: u8,
        kind: crate::electric_parameter::Kind,
    ) -> Result<(), String> {
        if level > kind.maximum() {
            return Err(kind.invalid().into());
        }
        match target {
            VoltageTarget::Item { slot, expected } => {
                let actor = self.players.get_mut(&id).ok_or("Unknown player")?;
                let index = usize::from(slot);
                let inventory = &mut actor.view.inventory;
                if index >= crate::inventory::SLOTS
                    || inventory.slot(index) != expected
                    || expected.count == 0
                {
                    return Err(kind.changed().into());
                }
                let next = kind
                    .edited_slot(expected, level, inventory.creative)
                    .ok_or(kind.invalid())?;
                if next != expected {
                    inventory.remove_slot(index, expected.count);
                    assert!(inventory.add_slot(index, next.value, 1));
                    self.save_requested = true;
                }
            }
            VoltageTarget::Block(target) => {
                let actor = self.players.get(&id).ok_or("Unknown player")?;
                let eye = Vec3::from_array(actor.view.position);
                let direction = Quat::from_euler(
                    bevy::math::EulerRot::YXZ,
                    actor.view.yaw,
                    actor.view.pitch,
                    0.,
                ) * Vec3::NEG_Z;
                let hit = self.world_cast(eye, direction, crate::raycast::Mode::Digging, 15.);
                let (hit, body) =
                    crate::raycast::select(hit, self.nearest_body(id, eye, direction, 15.));
                let hit = hit
                    .filter(|hit| hit.distance < 3.)
                    .filter(|_| !body)
                    .ok_or(kind.reach())?;
                if hit.cell.to_array() != target.cell
                    || self.world.value(hit.cell) != target.value
                    || self
                        .chunk_revisions
                        .get(&key(hit.cell))
                        .copied()
                        .unwrap_or(0)
                        != target.revision
                {
                    return Err(kind.changed().into());
                }
                if crate::electric_parameter::Kind::for_value(target.value) != Some(kind) {
                    return Err(kind.invalid().into());
                }
                let next = kind.apply(target.value, level).ok_or(kind.invalid())?;
                if next != target.value {
                    self.edit(hit.cell, next);
                    if kind == crate::electric_parameter::Kind::Delay {
                        self.electricity
                            .state
                            .queue_cell(crate::electricity::CellFace::new(
                                hit.cell.to_array(),
                                crate::electricity::mounted_face(target.value),
                            ));
                    }
                    self.save_requested = true;
                }
            }
        }
        Ok(())
    }
    pub(crate) fn validate_bench(&self, id: PlayerId, bench: &BenchTarget) -> Result<f32, String> {
        let actor = self.players.get(&id).ok_or("Unknown player")?;
        let p = IVec3::from_array(bench.cell);

        let eye = Vec3::from_array(actor.view.position);
        let forward = Quat::from_euler(
            bevy::math::EulerRot::YXZ,
            actor.view.yaw,
            actor.view.pitch,
            0.,
        ) * Vec3::NEG_Z;
        let visible = crate::raycast::cast(
            &self.world,
            eye,
            forward,
            crate::raycast::Mode::Interaction,
            crate::raycast::reach(self.config.survival),
        )
        .is_some_and(|hit| hit.cell == p);
        if !visible
            || actor.open_bench != Some(bench.cell)
            || Vec3::from_array(actor.view.position).distance(p.as_vec3() + Vec3::splat(0.5)) > 6.
            || !(self.world.get(p) == 27
                && self
                    .tables
                    .get(&bench.cell)
                    .is_some_and(|t| t.identity == bench.identity)
                || matches!(self.world.get(p), 64 | 65)
                    && self
                        .furnaces
                        .get(&bench.cell)
                        .is_some_and(|t| t.identity == bench.identity)
                || self.world.get(p) == 45
                    && self
                        .chests
                        .get(&bench.cell)
                        .is_some_and(|c| c.identity == bench.identity))
        {
            return Err("Container closed, removed or out of reach".into());
        }
        Ok(self.interacting_level(bench.cell))
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors the observed-slot intent envelope"
    )]
    fn container_move(
        &mut self,
        id: PlayerId,
        bench: Option<BenchTarget>,
        from: u8,
        to: u8,
        source: crate::inventory::Slot,
        target: crate::inventory::Slot,
        single: bool,
        split: bool,
    ) -> Result<(), String> {
        let level = if let Some(ref bench) = bench {
            self.validate_bench(id, bench)?
        } else {
            self.players.get(&id).ok_or("Unknown player")?.view.level
        };
        let a = self.players.get_mut(&id).unwrap();
        let table: &mut dyn crate::crafting_table::Container = if let Some(ref bench) = bench {
            if let Some(chest) = self.chests.get_mut(&bench.cell) {
                chest
            } else if let Some(furnace) = self.furnaces.get_mut(&bench.cell) {
                furnace
            } else {
                self.tables.get_mut(&bench.cell).unwrap()
            }
        } else {
            &mut a.view.personal_crafting
        };
        let mut stores = crate::crafting_table::Stores {
            bag: &mut a.view.inventory,
            table,
            catalog: &self.catalog,
            level,
        };
        if from == to
            || !stores.valid(from as usize)
            || !stores.valid(to as usize)
            || stores.slot(from as usize) != source
            || stores.slot(to as usize) != target
        {
            return Err("Container slots changed; refresh the container".into());
        }
        if !stores.transfer(from as usize, to as usize, single, split) {
            return Err("Cannot move container items".into());
        }
        if bench.is_none() {
            a.open_bench = None;
            a.crossbow_drag = None;
        }
        self.save_requested = true;
        Ok(())
    }
    fn interacting_level(&self, cell: [i32; 3]) -> f32 {
        let point = IVec3::from_array(cell).as_vec3();
        self.connected
            .iter()
            .filter_map(|id| self.players.get(id))
            .min_by(|a, b| {
                let feet = |a: &Actor| {
                    a.body
                        .as_ref()
                        .map_or(Vec3::from_array(a.view.position) - Vec3::Y * EYE, |b| {
                            Vec3::from_array(b.position)
                        })
                };
                feet(a)
                    .distance_squared(point)
                    .total_cmp(&feet(b).distance_squared(point))
            })
            .map_or(1., |a| a.view.level)
    }
    fn discover_furnaces(&mut self) {
        let keys: Vec<_> = self
            .world
            .chunks
            .keys()
            .copied()
            .filter(|k| !self.furnace_chunks.contains(&k.to_array()))
            .collect();
        for k in keys {
            for p in self.world.furnace_cells(k) {
                self.add_furnace(p);
            }
            self.furnace_chunks.insert(k.to_array());
        }
    }
    pub(crate) fn add_chest(&mut self, p: IVec3) -> &mut crate::chest::Chest {
        self.chests.entry(p.to_array()).or_insert_with(|| {
            crate::chest::Chest::new(
                self.revision,
                self.config.seed ^ (p.x as u32).wrapping_mul(397) ^ p.z as u32,
            )
        })
    }
    fn add_furnace(&mut self, p: IVec3) {
        self.furnaces.entry(p.to_array()).or_insert_with(|| {
            crate::furnace::Furnace::new(
                2,
                self.revision,
                self.config.seed ^ (p.x as u32).wrapping_mul(397) ^ p.z as u32,
            )
        });
    }
    fn update_furnaces(&mut self) {
        let cells: Vec<_> = self.furnaces.keys().copied().collect();
        for cell in cells {
            let level = self.interacting_level(cell);
            let furnace = self.furnaces.get_mut(&cell).unwrap();
            let before = furnace.slots.clone();
            let previous_heat = furnace.heat;
            let explosion = furnace.tick(&self.catalog, level, self.sim_dt);
            if before != furnace.slots || previous_heat != furnace.heat {
                self.save_requested = true;
            }
            if let Some(fuel) = explosion {
                self.pending_explosions
                    .push(crate::furnace::ExplosionRequest {
                        cell,
                        pressure: fuel.pressure,
                        incendiary: fuel.incendiary,
                    });
            }
            let p = IVec3::from_array(cell);
            let value = (self.world.value(p) & !1023) | if furnace.heat > 0. { 65 } else { 64 };
            // Both contents share one entity, including during these terrain notifications.
            if self.world.chunks.contains_key(&key(p)) {
                self.spread.change(&mut self.world, p, value);
            }
        }
    }
    pub fn step(&mut self) {
        self.process_block_updates();
        self.tick += 1;
        let expired: Vec<_> = self
            .connected
            .iter()
            .copied()
            .filter(|id| {
                self.players[id].weapon.binding.is_some()
                    && self.tick.saturating_sub(self.players[id].last_input) > 15
            })
            .collect();
        for id in expired {
            self.cancel_weapon(id);
        }
        self.update_vital_notices();
        self.lightning.synchronize_view();
        self.finish_pending_player_deaths();
        let active = self.connected.iter().any(|id| {
            self.players[id].input.active && self.tick - self.players[id].last_input <= 15
        });
        if !active {
            self.update_lighting();
            return;
        }
        let mut update = 0;
        while update < self.sleep_update_budget() {
            let players: Vec<_> = self
                .connected
                .iter()
                .map(|id| {
                    let actor = &self.players[id];
                    (
                        actor.view.health,
                        actor.sleep.as_ref().map_or(0., |s| s.factor),
                        false,
                    )
                })
                .collect();
            self.clock.time = self.calendar.game_time;
            self.clock.next(DT, &players);
            self.sim_dt = self.clock.delta;
            self.simulate();
            self.process_block_updates();
            update += 1;
        }
        self.lightning
            .finish_frame(self.calendar.game_time, self.sim_dt);
        self.discard_distant_chunks();
        self.update_lighting();
    }
    fn simulate(&mut self) {
        self.dispatch_animal_food_events();
        self.body_contacts.clear();
        self.elapsed += f64::from(self.sim_dt);
        self.calendar.advance(self.sim_dt);
        let environment = self.calendar.view(self.elapsed);
        self.weather
            .update_precipitation(self.elapsed, self.sim_dt, environment.season);
        self.update_lightning();
        self.weather
            .update_fog(self.elapsed, self.sim_dt, environment.season);
        self.world.weather = self.weather.view();
        self.world.set_environment(environment);
        for &id in &self.connected {
            let center = key(Vec3::from_array(self.players[&id].view.position)
                .floor()
                .as_ivec3());
            for dx in -1..=1 {
                for dz in -1..=1 {
                    self.world.ensure(center + IVec2::new(dx, dz));
                }
            }
        }
        self.discover_furnaces();
        self.update_furnaces();
        self.update_blasts();
        self.update_fire();
        self.update_campfires();
        self.update_on_fire();
        self.update_sickness();
        self.update_health();
        self.spread
            .update(&mut self.world, &self.catalog, self.elapsed, self.sim_dt);
        let modified = self.flush_spread_writes();
        for p in modified {
            self.update_shapes(p);
        }
        self.update_meters();
        self.update_moving_blocks();
        self.update_electricity();
        self.update_metabolism();
        self.update_fatigue();
        self.update_vitals();
        self.update_sleep();
        self.update_clothing();
        self.dispatch_animal_food_events();
        let mut campfire = self
            .blast
            .campfire
            .take()
            .expect("campfire initialized before pickables");
        let mut campfire_requests = Vec::new();
        let mut campfire_effects = Vec::new();
        let mut chest_sounds = Vec::new();
        let mut button_hits = Vec::new();
        {
            let mut collectors: Vec<_> = self
                .players
                .iter_mut()
                .filter(|(id, _)| self.connected.contains(id))
                .map(|(&id, a)| {
                    let position = a.body.as_ref().map_or_else(
                        || Vec3::from_array(a.view.position) - Vec3::Y * EYE,
                        |b| Vec3::from_array(b.position),
                    );
                    let velocity = a
                        .body
                        .as_ref()
                        .map_or(Vec3::ZERO, |b| Vec3::from_array(b.velocity));
                    crate::pickables::Collector {
                        id,
                        position,
                        velocity,
                        alive: a.view.health > 0.,
                        inventory: &mut a.view.inventory,
                        level: &mut a.view.level,
                    }
                })
                .collect();
            self.pickables.update_with(
                &mut self.world,
                &mut self.fluids,
                &mut collectors,
                self.elapsed,
                self.sim_dt,
                |world, hit, item| {
                    if world.get(hit.cell) == 142 && !item.removed {
                        button_hits.push(hit.cell);
                    }
                    if world.get(hit.cell) == 45 && !item.removed {
                        let c = self.chests.entry(hit.cell.to_array()).or_insert_with(|| {
                            crate::chest::Chest::new(
                                self.revision,
                                self.config.seed
                                    ^ (hit.cell.x as u32).wrapping_mul(397)
                                    ^ hit.cell.z as u32,
                            )
                        });
                        let left = c.acquire(item.value, item.count);
                        if left < item.count {
                            chest_sounds.push(item.position);
                            self.save_requested = true;
                        }
                        if left == 0 {
                            item.removed = true;
                        } else {
                            item.count = left;
                        }
                    }

                    if world.get(hit.cell) == 209 && !item.removed {
                        item.removed = campfire.fuel(
                            &mut crate::campfire::PickableWorld {
                                terrain: world,
                                spread: &mut self.spread,
                                catalog: &self.catalog,
                                requests: &mut campfire_requests,
                                effects: &mut campfire_effects,
                            },
                            hit.cell,
                            item.value,
                            item.count as i32,
                        );
                    }
                },
            );
        }
        self.blast.campfire = Some(campfire);
        for cell in button_hits {
            self.electric_projectile_hit(cell);
        }
        for position in chest_sounds {
            self.emit_blast(crate::blast::Effect::Sound {
                directory: "Audio/PickableCollected".into(),
                pitch: 0.,
                position,
                minimum: 3.,
            });
        }

        for request in campfire_requests {
            self.queue_explosion(request);
        }
        for effect in campfire_effects {
            self.emit_blast(effect);
        }
        for p in self.flush_spread_writes() {
            self.update_shapes(p);
        }
        for effect in std::mem::take(&mut self.pickables.effects) {
            if let Some(id) = effect.player {
                self.events
                    .push((id, ServerMessage::Effect(effect.kind.into())));
            } else {
                for &id in &self.connected {
                    if Vec3::from_array(self.players[&id].view.position)
                        .distance_squared(Vec3::from_array(effect.position))
                        < 36.
                    {
                        self.events
                            .push((id, ServerMessage::Effect(effect.kind.into())));
                    }
                }
            }
        }
        let ids: Vec<_> = self.connected.iter().copied().collect();
        let mut controls = BTreeMap::new();
        // Default-order brains run before every Locomotion (1) and Body (2).
        // Prepare identity/geometry without advancing any locomotion first.
        for &id in &ids {
            let a = self.players.get_mut(&id).unwrap();
            a.body
                .get_or_insert_with(|| Body::from_eye(Vec3::from_array(a.view.position)));
        }
        self.dispatch_animal_food_events();
        self.update_natural_population();
        self.prepare_creature_bodies();
        self.update_creature_brains();
        // Original phase order: all locomotion (1), then all body integration (2).
        for &id in &ids {
            let mut a = self.players.remove(&id).unwrap();
            if self.tick - a.last_input > 15 || !a.input.active || a.sleep_blocked() {
                a.input = Input {
                    active: a.input.active,
                    yaw: a.view.yaw,
                    pitch: a.view.pitch,
                    selected: a.view.selected,
                    ..Default::default()
                };
                a.view.mining = None;
            }
            controls.insert(id, self.prepare_actor(&mut a));
            self.players.insert(id, a);
        }
        let creature_controls = self.prepare_creatures();
        let alive: BTreeSet<_> = ids
            .iter()
            .map(|id| BodyId::Player(*id))
            .chain(self.creatures.iter().map(|a| BodyId::Creature(a.view.id)))
            .collect();
        self.body_space.retain(|id| alive.contains(&id));
        for id in alive {
            if let Some(body) = self.body(id) {
                let position = Vec3::from_array(body.position);
                self.body_space.update(id, position);
            }
        }
        // Stable player IDs, then creature IDs, replace the original hash-code tie order.
        for &id in &ids {
            let mut a = self.players.remove(&id).unwrap();
            self.move_actor(&mut a, &controls[&id]);
            self.players.insert(id, a);
        }
        self.move_creatures(&creature_controls);
        self.update_creature_contacts();
        // Original CreatureModels (10) follows every Body (2), including collision
        // responses that later bodies apply to earlier players.
        for &id in &ids {
            let mut a = self.players.remove(&id).unwrap();
            self.footstep_sound(&mut a);
            self.players.insert(id, a);
        }
        self.update_quadrupeds();
        self.update_fish_models();
        self.update_bird_models();
        self.update_unanimated_spawn_fades();
        for id in ids {
            let mut a = self.players.remove(&id).unwrap();
            // Stable server phase order replaces original Default-order ties.
            a.miner
                .update(self.sim_dt, self.tick, !self.config.survival, 0.2);
            let aimable = a
                .view
                .inventory
                .item(a.view.selected as usize)
                .is_some_and(crate::weapon_aim::supported);
            let priority_use = aimable
                && a.input.use_item
                && a.input.active
                && !a.input.cancel_aim
                && !a.sleep_blocked()
                && a.view.health > 0.
                && self.calendar.game_time - a.weapon.last_action > 0.33000001311302185;
            let used = if priority_use {
                let dig = a.input.dig;
                a.input.dig = false;
                let used = self.interact(&mut a);
                a.input.dig = dig;
                used
            } else {
                false
            };
            let aiming = if used {
                self.cancel_actor_weapon(&mut a);
                false
            } else {
                self.update_weapon(&mut a)
            };
            if !aiming
                && !priority_use
                && a.input.active
                && !a.sleep_blocked()
                && !(aimable && a.input.cancel_aim)
            {
                self.interact(&mut a);
            }
            a.view.poking = a.miner.phase;
            a.view.dig_time = a.miner.visible_time(self.calendar.game_time);
            a.view.mining = a.miner.cell.map(|p| (p, a.miner.visible_progress()));
            a.input.aim_started = false;
            a.input.cancel_aim = false;
            a.input.jump = false;
            a.input.use_item = false;
            a.input.toggle_flight = false;
            a.input.toggle_crouch = false;
            if !self.config.survival {
                a.input.dig = false;
            }
            self.players.insert(id, a);
        }
        self.queue_pending_blasts();
        self.blast_modified();
        self.fire_modified();
        self.campfires_modified();
        self.meters_modified();
        self.dispatch_animal_food_events();
    }
    fn discard_distant_chunks(&mut self) {
        // Keep only terrain near connected players; immutable generation can be rerun.
        if self.tick.is_multiple_of(300) {
            let centers: Vec<_> = self
                .connected
                .iter()
                .map(|id| {
                    key(Vec3::from_array(self.players[id].view.position)
                        .floor()
                        .as_ivec3())
                })
                .collect();
            let retained = self
                .world
                .chunks
                .keys()
                .filter(|k| {
                    centers
                        .iter()
                        .any(|c| (**k - *c).abs().max_element() <= VIEW_RADIUS + 1)
                })
                .map(|k| k.to_array())
                .collect();
            self.discard_campfires(&retained);
            self.discard_meters(&retained);
            self.discard_electricity(&retained);
            self.world
                .chunks
                .retain(|k, _| retained.contains(&k.to_array()));
            self.sync_fire_chunks();
        }
    }
    fn held(&self, a: &Actor) -> Option<u32> {
        a.view.inventory.item(a.view.selected as usize)
    }
    fn prepare_actor(&mut self, a: &mut Actor) -> Control {
        if self.config.survival {
            a.view.flying = false;
        }
        let pos = Vec3::from_array(a.view.position);
        let input = &a.input;
        a.view.yaw = input.yaw;
        a.view.pitch = if let Some(order) = a.sickness.as_ref().and_then(|s| s.look_order) {
            (a.view.pitch + self.sim_dt * crate::body_profile::look_speed("Player") * order)
                .clamp(-1.553, 1.553)
        } else {
            input.pitch
        };
        a.view.selected = input.selected;
        if input.toggle_flight && !self.config.survival {
            a.view.flying = !a.view.flying;
        }
        let center = key(pos.floor().as_ivec3());
        for dx in -1..=1 {
            for dz in -1..=1 {
                self.world.ensure(center + IVec2::new(dx, dz));
            }
        }
        let mut body = a.body.take().unwrap_or_else(|| Body::from_eye(pos));
        body.profile = self
            .catalog
            .bodies
            .get("Player")
            .copied()
            .unwrap_or_default();
        let clothing = a.clothing.as_ref().expect("clothing initialized");
        body.profile.density = if let Some(state) = a.metabolism.as_mut() {
            state.sync_clothing(clothing.density);
            state.density
        } else {
            clothing.density
        };
        if input.toggle_flight && a.view.flying {
            body.target_crouch = 0.;
        }
        let control = Control {
            water_rotation: [0.; 2],
            speed_factor: a.level_factors(self.mode() as u8).speed,
            axes: input.axes,
            yaw: input.yaw,
            pitch: a.view.pitch,
            jump: input.jump || a.metabolism.as_ref().is_some_and(|s| s.auto_jump),
            flying: a.view.flying,
            horizontal_flight: true,
            toggle_crouch: input.toggle_crouch && !input.toggle_flight,
            walk_order: true,
            fluid_phase: (a.view.id % 1000) as f64,
            game_time: self.calendar.game_time,
        };
        if a.view.health > 0. {
            body.drive(&self.world, &control, self.sim_dt);
        } else {
            body.motion.gravity = true;
            body.motion.ground_drag = true;
            body.motion.water_drag = true;
        }
        if let Some(state) = a.metabolism.as_mut() {
            let axes = Vec3::from_array(input.axes).clamp_length_max(1.);
            let crouch = if body.crouch > 0. { 0.66 } else { 1. };
            state.last_walk = [axes.x * crouch, -axes.z * crouch];
            state.last_jump = if control.jump { 1. } else { 0. };
            state.auto_jump = false;
            if let Some(factors) = state.factors {
                a.view.metabolism = Some(state.view(factors));
            }
        }
        let footfalls = std::mem::take(&mut body.motion.footfalls);
        a.clothing_motion = input.axes[0] != 0. || input.axes[2] != 0. || control.jump;
        a.body = Some(body);
        for footfall in footfalls {
            self.play_body_footfall(a, footfall.ladder, footfall.loudness);
        }
        control
    }
    fn move_actor(&mut self, a: &mut Actor, control: &Control) {
        let input = &a.input;
        let mut body = a.body.take().expect("prepared player body");
        let initial = Vec3::from_array(body.position);
        let id = BodyId::Player(a.view.id);
        let mut neighbors = self.neighbors(id, initial);
        let result = body.integrate(
            &self.world,
            control,
            self.sim_dt,
            &mut neighbors,
            &mut self.fluids,
            self.elapsed,
        );
        self.apply_neighbors(neighbors);
        self.apply_body_result(id, &result);
        let pos = body.eye_with_yaw(input.yaw);
        a.view.crouch = body.crouch;
        if body.target_crouch > 0. {
            a.view.flying = false;
        }
        if result.crushed_sound {
            self.events
                .push((a.view.id, ServerMessage::Effect("crushed".into())));
        }
        a.grounded = body.standing.is_some();
        a.body = Some(body);
        a.view.position = pos.to_array();
        self.body_space
            .update(id, Vec3::from_array(a.body.as_ref().unwrap().position));
    }
    fn interact(&mut self, a: &mut Actor) -> bool {
        // The original player controller gates hit/dig/interact after a completed
        // dig or shot. A fresh network actor has no recorded action yet.
        if a.weapon.last_action > 0.
            && self.calendar.game_time - a.weapon.last_action <= 0.33000001311302185
        {
            a.miner.cell = None;
            a.view.mining = None;
            return false;
        }
        if !a.input.dig
            && let Some(combat) = a.combat.as_mut()
        {
            combat.dig_blocked = false;
        }
        if a.view.health <= 0. {
            a.view.mining = None;
            return false;
        }
        if !a.input.dig && !a.input.use_item {
            a.view.mining = None;
            return false;
        }
        let held = self.held(a);
        let eye = Vec3::from_array(a.view.position);
        let dir =
            Quat::from_euler(bevy::math::EulerRot::YXZ, a.view.yaw, a.view.pitch, 0.) * Vec3::NEG_Z;
        let reach = crate::raycast::reach(self.config.survival);
        let nearest = self.nearest_body(a.view.id, eye, dir, reach);
        if a.input.dig {
            let (_, actor_hit) = crate::raycast::select(
                self.world_cast(eye, dir, crate::raycast::Mode::Interaction, reach),
                nearest,
            );
            if actor_hit
                && let Some((target, distance)) = self.nearest_body_hit(a.view.id, eye, dir, reach)
            {
                a.combat
                    .get_or_insert_with(|| {
                        crate::combat::Miner::new(self.config.seed ^ a.view.id as u32 ^ 0x4d454c45)
                    })
                    .dig_blocked = true;
                a.miner.cell = None;
                let normalized = crate::navigation::normalize(dir);
                let segment = crate::navigation::normalize((eye + normalized * 15.) - eye);
                let point = eye + distance * segment;
                if crate::material_audio::distance(point, eye) <= 2. {
                    self.player_melee(a, target, point, dir);
                }
                return false;
            }
            if a.combat.as_ref().is_some_and(|c| c.dig_blocked) {
                a.miner.cell = None;
                return false;
            }
        }
        if !a.input.dig
            && a.input.use_item
            && held.is_some_and(|v| matches!(v & 1023, 110 | 245 | 251 | 252))
        {
            return false;
        }
        if !a.input.dig
            && a.input.use_item
            && let Some(item) = held
            && matches!(item & 1023, 90 | 91 | 93)
        {
            let (gather, body_gather) = crate::raycast::select(
                self.world_cast(eye, dir, crate::raycast::Mode::Gathering, reach),
                nearest,
            );
            let (interaction, body_interaction) = crate::raycast::select(
                self.world_cast(eye, dir, crate::raycast::Mode::Interaction, reach),
                nearest,
            );
            if item & 1023 == 90 && body_gather {
                if let Some((id, _)) = self.nearest_body_hit(a.view.id, eye, dir, reach) {
                    self.milk_body(a, id, item);
                }
                return false;
            }
            let observed = if item & 1023 == 90 {
                gather
                    .as_ref()
                    .filter(|h| crate::raycast::source(self.world.value(h.cell)).is_some())
            } else {
                interaction.as_ref()
            };
            if observed.is_some_and(|h| !self.observed_target(a, h)) {
                return false;
            }
            let result = crate::bucket::apply(
                &mut self.world,
                &self.catalog,
                &mut self.spread,
                &mut a.view.inventory,
                crate::bucket::Request {
                    slot: a.view.selected as usize,
                    item,
                    gather: gather.as_ref(),
                    interaction: interaction.as_ref(),
                    body_gather,
                    body_interaction,
                },
            );
            for p in self.flush_spread_writes() {
                self.update_shapes(p);
            }
            if result.changed && item & 1023 != 90 {
                self.events
                    .push((a.view.id, ServerMessage::Effect("place".into())));
            }
            if result.handled {
                return true;
            }
        }
        let mode = if a.input.dig || held.is_some_and(|v| v & 1023 == 108) {
            crate::raycast::Mode::Digging
        } else {
            crate::raycast::Mode::Interaction
        };
        let (hit, body_hit) =
            crate::raycast::select(self.world_cast(eye, dir, mode, reach), nearest);
        if body_hit
            && a.input.use_item
            && !a.input.dig
            && held.is_some_and(|v| v & 1023 == 108)
            && let Some((id, _)) = self.nearest_body_hit(a.view.id, eye, dir, reach)
            && let Some(pitch) = self.match_body(id, a.view.id)
        {
            self.finish_match(a, Some(pitch));
            return true;
        }
        let Some(hit) = hit else {
            a.view.mining = None;
            return false;
        };
        let (block, adjacent) = (hit.cell, hit.adjacent);
        let id = self.world.get(block);
        // Validate the client's observed target as well as recasting on the server.
        // A concurrent edit invalidates the old action instead of retargeting behind it.
        if !self.observed_target(a, &hit) {
            a.view.mining = None;
            return false;
        }
        if a.input.dig {
            let value = self.world.value(block);
            let Some(target) = self.catalog.blocks.get(&id) else {
                return false;
            };
            let tool = (held.unwrap_or(0) & 1023) as u16;
            let power = self
                .catalog
                .blocks
                .get(&tool)
                .and_then(|b| b.power.get(target.dig))
                .copied()
                .unwrap_or(0.);
            let duration = crate::miner::dig_time(
                target.resilience,
                power,
                a.level_factors(self.mode() as u8).strength,
                !self.config.survival,
                self.mode() == crate::world_rules::Mode::Adventure,
            );
            let sufficient = crate::miner::level_sufficient(
                tool,
                a.view.level,
                !self.config.survival,
                self.mechanics(),
            );
            match a.miner.dig(
                block.to_array(),
                self.calendar.game_time,
                self.tick,
                duration,
                sufficient,
                !self.config.survival,
            ) {
                crate::miner::Action::None => return false,
                crate::miner::Action::Tap => {
                    self.impact_sound(a, value, block.as_vec3(), 1.);
                    let normal = (hit.adjacent - hit.cell).as_vec3();
                    let point = hit.point + normal * 0.1;
                    self.emit_debris(value, point, 0.35, point, 16.);
                    return false;
                }
                crate::miner::Action::Break => {}
            }
            a.weapon.last_action = self.calendar.game_time;
            a.view.mining = None;
            let tool_level = self
                .catalog
                .blocks
                .get(&((held.unwrap_or(0) & 1023) as u16))
                .map_or(0, |b| b.tool_level);
            let next = if id == 133 {
                crate::electricity::dig_wire(value, hit.box_index)
            } else {
                0
            };
            self.spread
                .destroy_with_tool(&mut self.world, &self.catalog, block, next, tool_level);
            for p in self.flush_spread_writes() {
                self.update_shapes(p);
            }
            if self.config.survival {
                crate::item_damage::active(&mut a.view.inventory, a.view.selected as usize, 1);
            }
            self.impact_sound(a, value, block.as_vec3(), 2.);
        } else {
            if id == 209 {
                let previous = self.world.value(block);
                if let Some(item) = held
                    && self.campfire_fuel(block, item, 1)
                {
                    a.view.inventory.remove_slot(a.view.selected as usize, 1);
                    let value = self.world.value(block);
                    if value != previous {
                        self.events.push((
                            a.view.id,
                            ServerMessage::BlastEffect(crate::blast::campfire_sound(
                                block,
                                value > previous,
                            )),
                        ));
                    }
                    return true;
                }
                return false;
            }
            if held.is_some_and(|v| v & 1023 == 108) && self.light_match(block) {
                self.finish_match(a, None);
                return true;
            }
            if self.electric_interact(a, block) {
                return true;
            }
            if id == 45 {
                self.add_chest(block);
                a.open_bench = Some(block.to_array());
                self.events
                    .push((a.view.id, ServerMessage::OpenChest(block.to_array())));
                return true;
            }
            if matches!(id, 64 | 65) {
                self.add_furnace(block);
                a.open_bench = Some(block.to_array());
                self.events
                    .push((a.view.id, ServerMessage::OpenFurnace(block.to_array())));
                return true;
            }
            if id == 27 {
                let cell = block.to_array();
                self.tables.entry(cell).or_insert_with(|| {
                    crate::crafting_table::Table::new(
                        3,
                        self.revision,
                        self.config.seed ^ (block.x as u32).wrapping_mul(397) ^ block.z as u32,
                    )
                });
                a.open_bench = Some(cell);
                self.events
                    .push((a.view.id, ServerMessage::OpenBench(block.to_array())));
                return true;
            }
            let Some(item) = held else { return false };
            if self.placing_requires_support()
                && !a.body.as_ref().is_some_and(|b| {
                    b.standing.is_some()
                        || b.standing_body.is_some()
                        || b.immersion_factor > 0.01
                        || b.motion.ladder.is_some()
                })
            {
                return false;
            }
            let (placed, merge) = if let Some(value) =
                crate::logic_gates::placement(item, hit.face, dir.to_array())
                    .or_else(|| {
                        (crate::delay_gates::supported(item)
                            || crate::stateful_electric::supported(item)
                            || crate::signal_converter::supported(item))
                        .then(|| {
                            crate::logic_gates::mounted_placement(item, hit.face, dir.to_array())
                        })
                    })
                    .or_else(|| crate::wire_through::placement(item, dir.to_array()))
                    .or_else(|| {
                        crate::electricity::placement(item, self.world.value(adjacent), hit.face)
                    }) {
                (value, false)
            } else {
                crate::shapes::placement(
                    item,
                    self.world.value(block),
                    hit.face,
                    hit.point.y - block.y as f32,
                    dir,
                )
            };
            if placed & 1023 == 0 {
                return false;
            }
            let destination = if merge { block } else { adjacent };
            let overlaps_placed = |actor: &Actor| {
                if !self.world.collidable[(placed & 1023) as usize] {
                    return false;
                }
                let (min, max) = actor_bounds(actor, 0.2);
                crate::shapes::intersects(placed, destination, min, max)
            };
            if !(1..255).contains(&destination.y)
                || overlaps_placed(a)
                || self
                    .connected
                    .iter()
                    .filter_map(|id| self.players.get(id))
                    .any(overlaps_placed)
            {
                return false;
            }
            if !self
                .catalog
                .blocks
                .get(&((item & 1023) as u16))
                .is_some_and(|b| b.placeable)
            {
                return false;
            }
            if self.config.survival
                && a.view.inventory.remove_slot(a.view.selected as usize, 1) != 1
            {
                return false;
            }
            self.destroy(destination, placed);
            self.events
                .push((a.view.id, ServerMessage::Effect("place".into())));
        }
        true
    }
    fn observed_target(&self, a: &Actor, hit: &crate::terrain::RayHit) -> bool {
        a.input.target.as_ref().is_some_and(|t| {
            t.cell == hit.cell.to_array()
                && t.value == self.world.value(hit.cell)
                && t.revision
                    == self
                        .chunk_revisions
                        .get(&key(hit.cell))
                        .copied()
                        .unwrap_or(0)
        })
    }
    fn world_cast(
        &self,
        eye: Vec3,
        dir: Vec3,
        mode: crate::raycast::Mode,
        reach: f32,
    ) -> Option<crate::terrain::RayHit> {
        crate::raycast::cast(&self.world, eye, dir, mode, reach)
    }
    fn finish_match(&mut self, a: &mut Actor, pitch: Option<f32>) {
        a.view.inventory.remove_slot(a.view.selected as usize, 1);
        let pitch = pitch.unwrap_or_else(|| -0.1 + 0.2 * self.blast.match_random.unit());
        let sound = crate::blast::Effect::Sound {
            directory: "Audio/Match".into(),
            pitch,
            position: a.view.position,
            minimum: 1.,
        };
        self.emit_blast(sound.clone());
        self.events
            .push((a.view.id, ServerMessage::BlastEffect(sound)));
    }
    fn nearest_body(&self, own: PlayerId, eye: Vec3, dir: Vec3, reach: f32) -> Option<f32> {
        self.nearest_body_hit(own, eye, dir, reach).map(|(_, d)| d)
    }
    fn nearest_body_hit(
        &self,
        own: PlayerId,
        eye: Vec3,
        dir: Vec3,
        reach: f32,
    ) -> Option<(BodyId, f32)> {
        self.connected
            .iter()
            .filter(|&&id| id != own)
            .filter_map(|id| {
                self.players[id]
                    .body
                    .as_ref()
                    .map(|b| (BodyId::Player(*id), b))
            })
            .chain(
                self.creatures
                    .iter()
                    .filter_map(|c| c.body.as_ref().map(|b| (BodyId::Creature(c.view.id), b))),
            )
            .filter_map(|(id, b)| {
                let (min, max) = b.bounds();
                crate::raycast::body_distance(eye, dir, min, max, reach).map(|d| (id, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
    pub fn destroy(&mut self, p: IVec3, value: u32) {
        self.world.ensure(key(p));
        self.spread
            .destroy(&mut self.world, &self.catalog, p, value);
        for cell in self.flush_spread_writes() {
            self.update_shapes(cell);
        }
        self.process_block_updates();
    }
    pub fn edit(&mut self, p: IVec3, value: u32) {
        if !(0..256).contains(&p.y) || self.world.value(p) == value {
            return;
        }
        self.write_edit(p, value);
        self.update_shapes(p);
        self.process_block_updates();
    }
    pub(crate) fn update_shapes(&mut self, p: IVec3) {
        use std::collections::VecDeque;
        const NEIGHBORS: [IVec3; 6] = [
            IVec3::Z,
            IVec3::X,
            IVec3::NEG_Z,
            IVec3::NEG_X,
            IVec3::Y,
            IVec3::NEG_Y,
        ];
        let mut pending: VecDeque<_> = std::iter::once((p, false))
            .chain(NEIGHBORS.map(|d| (p + d, true)))
            .collect();
        while let Some((cell, neighbor_changed)) = pending.pop_front() {
            let value = self.world.value(cell);
            if let Some(direction) = crate::shapes::stair_direction(value) {
                let next = crate::shapes::corner(
                    value,
                    self.world.value(cell + direction),
                    self.world.value(cell - direction),
                );
                if next != value {
                    self.write_edit(cell, next);
                    pending.extend(NEIGHBORS.map(|d| (cell + d, true)));
                }
            } else if neighbor_changed && self.electric_support_changed(cell, value) {
                for changed in self.flush_spread_writes() {
                    pending.extend(NEIGHBORS.map(|d| (changed + d, true)));
                }
            } else if neighbor_changed && let Some(face) = crate::torch::support_face(value) {
                let support = self.world.value(cell - NEIGHBORS[face]);
                if !self.world.collidable[(support & 1023) as usize] {
                    self.spread.destroy(&mut self.world, &self.catalog, cell, 0);
                    for changed in self.flush_spread_writes() {
                        pending.extend(NEIGHBORS.map(|d| (changed + d, true)));
                    }
                }
            } else if let Some(no_drop) =
                crate::block_updates::unsupported(&self.world, cell, value)
            {
                if no_drop {
                    self.spread.destroy_no_drop(&mut self.world, cell);
                } else {
                    self.spread.destroy(&mut self.world, &self.catalog, cell, 0);
                }
                for changed in self.flush_spread_writes() {
                    pending.extend(NEIGHBORS.map(|d| (changed + d, true)));
                }
            } else if neighbor_changed && crate::locomotion_state::is_ladder(value) {
                let face = (value >> 14 & 3) as usize;
                let support = self.world.value(cell - NEIGHBORS[face]);
                if crate::ladders::face_transparent(support, face).unwrap_or(true) {
                    self.spread.destroy(&mut self.world, &self.catalog, cell, 0);
                    for changed in self.flush_spread_writes() {
                        pending.extend(NEIGHBORS.map(|d| (changed + d, true)));
                    }
                }
            }
        }
    }
    fn write_edit(&mut self, p: IVec3, value: u32) {
        self.world.ensure(key(p));
        self.spread.change(&mut self.world, p, value);
        self.flush_spread_writes();
    }
    pub(crate) fn flush_spread_writes(&mut self) -> Vec<IVec3> {
        for request in std::mem::take(&mut self.spread.debris) {
            self.emit_debris(
                request.value,
                Vec3::from_array(request.position),
                request.strength,
                Vec3::from_array(request.position).floor(),
                16.,
            );
        }

        for drop in std::mem::take(&mut self.spread.drops) {
            self.pickables.add(
                drop.value,
                drop.count,
                drop.position,
                None,
                None,
                self.elapsed,
            );
        }
        let writes = self.spread.take_writes();
        self.block_updates
            .magma
            .extend(self.spread.take_added_magma());
        let mut cells = Vec::with_capacity(writes.len());
        for p in writes {
            self.block_updates.changed(p);
            let p = IVec3::from_array(p);
            self.notify_loose(p);
            if self.electricity.detached
                || crate::electricity::supported(self.world.value(p))
                || self.electricity.state.observes(p.to_array())
                || self
                    .electricity
                    .state
                    .persistent
                    .get(p.to_array())
                    .is_some()
            {
                self.electricity.state.modified(p.to_array());
            }
            self.fire_changed(p);
            self.campfire_changed(p);
            self.meters_changed(p);
            if !self.blast.modified.contains(&p.to_array()) {
                self.blast.modified.push(p.to_array());
            }
            let props = crate::explosions::properties(self.world.value(p));
            if !props.keg && !props.detonator {
                self.blast.fuses.retain(|f| f.cell != p.to_array());
            }
            if self.world.get(p) != 104 {
                self.blast.fires.retain(|(q, _)| *q != p.to_array());
            }
            if self.world.get(p) != 45
                && let Some(mut chest) = self.chests.remove(&p.to_array())
            {
                for (s, v) in chest.drop_all() {
                    self.pickables.add(
                        s.value,
                        s.count,
                        (p.as_vec3() + Vec3::splat(0.5)).to_array(),
                        Some(v),
                        None,
                        self.elapsed,
                    );
                }
                for actor in self.players.values_mut() {
                    if actor.open_bench == Some(p.to_array()) {
                        actor.open_bench = None;
                        actor.crossbow_drag = None;
                    }
                }
                self.save_requested = true;
            }
            if self.world.get(p) != 27
                && let Some(mut table) = self.tables.remove(&p.to_array())
            {
                for (s, v) in table.drop_all(&self.catalog) {
                    self.pickables.add(
                        s.value,
                        s.count,
                        (p.as_vec3() + Vec3::splat(0.5)).to_array(),
                        Some(v),
                        None,
                        self.elapsed,
                    );
                }
                for actor in self.players.values_mut() {
                    if actor.open_bench == Some(p.to_array()) {
                        actor.open_bench = None;
                        actor.crossbow_drag = None;
                    }
                }
                self.save_requested = true;
            }
            if !matches!(self.world.get(p), 64 | 65)
                && let Some(mut furnace) = self.furnaces.remove(&p.to_array())
            {
                for (s, v) in furnace.drop_all() {
                    self.pickables.add(
                        s.value,
                        s.count,
                        (p.as_vec3() + Vec3::splat(0.5)).to_array(),
                        Some(v),
                        None,
                        self.elapsed,
                    );
                }
                for actor in self.players.values_mut() {
                    if actor.open_bench == Some(p.to_array()) {
                        actor.open_bench = None;
                        actor.crossbow_drag = None;
                    }
                }
                self.save_requested = true;
            }
            self.revision += 1;
            self.chunk_revisions.insert(key(p), self.revision);
            if self.world.get(p) == 45 {
                self.add_chest(p);
            }
            if matches!(self.world.get(p), 64 | 65) {
                self.add_furnace(p);
            }
            cells.push(p);
        }
        cells
    }
    pub fn chunk(&mut self, k: IVec2) -> ChunkData {
        self.world.ensure(k);
        let c = &self.world.chunks[&k];
        let mut runs: Vec<(u32, u32)> = Vec::new();
        for z in 0..16 {
            for x in 0..16 {
                for y in 0..256 {
                    let value = u32::from(c.id(x, y, z)) | (c.data(x, y, z) << 14);
                    if let Some((length, last)) = runs.last_mut().filter(|(_, v)| *v == value) {
                        let _ = last;
                        *length += 1;
                    } else {
                        runs.push((1, value));
                    }
                }
            }
        }
        ChunkData {
            key: k.to_array(),
            revision: self.chunk_revisions.get(&k).copied().unwrap_or(0),
            runs,
            climate: c.climate.to_vec(),
        }
    }
    pub fn snapshot(&self, id: PlayerId) -> ServerMessage {
        let center = Vec3::from_array(self.players[&id].view.position);
        ServerMessage::Snapshot {
            debug_access: self.debug.is_some() && self.local_owner == Some(id),
            movement: self.players[&id]
                .body
                .as_ref()
                .filter(|_| self.players[&id].input.prediction_frame > 0)
                .map(|body| {
                    let actor = &self.players[&id];
                    crate::movement_prediction::Seed {
                        body: body.clone(),
                        motion: body.motion.clone(),
                        frame: actor.input.prediction_frame,
                        speed: actor.level_factors(self.mode() as u8).speed,
                        flying: actor.view.flying,
                        allow_flight: !self.config.survival,
                        phase: (id % 1000) as f64,
                        game_time: self.calendar.game_time,
                        elapsed: self.elapsed,
                    }
                }),
            stats: self.stats_view(id),
            rules: self.rules(),
            lightning: self.lightning.shown.clone(),
            game_time: self.calendar.game_time,
            weather: self.weather.view(),
            environment: self.calendar.view(self.elapsed),
            tick: self.tick,
            elapsed: self.elapsed,
            revision: self.revision,
            you: self.players[&id].network_view(self.tick),
            others: self
                .connected
                .iter()
                .filter(|&&other| other != id)
                .filter_map(|other| {
                    let mut v = self.players[other].network_view(self.tick);
                    if center.distance_squared(Vec3::from_array(v.position)) > 128f32.powi(2) {
                        return None;
                    }
                    v.inventory = Inventory::default();
                    v.personal_crafting = Default::default();
                    Some(v)
                })
                .collect(),
            workbench: self.players[&id].open_bench.and_then(|cell| {
                self.tables.get(&cell).map(|table| BenchView {
                    target: BenchTarget {
                        cell,
                        identity: table.identity,
                    },
                    table: table.clone(),
                })
            }),
            furnace: self.players[&id].open_bench.and_then(|cell| {
                self.furnaces.get(&cell).map(|furnace| FurnaceView {
                    target: BenchTarget {
                        cell,
                        identity: furnace.identity,
                    },
                    furnace: furnace.clone(),
                })
            }),
            chest: self.players[&id].open_bench.and_then(|cell| {
                self.chests.get(&cell).map(|chest| ChestView {
                    target: BenchTarget {
                        cell,
                        identity: chest.identity,
                    },
                    chest: chest.clone(),
                })
            }),
            creatures: self.creatures.iter().map(|a| a.view.clone()).collect(),
            burning: self.burning_views(center),
            thermometers: self.meter_views(center.to_array()),
            pickables: self
                .pickables
                .items
                .iter()
                .filter(|p| center.distance_squared(Vec3::from_array(p.position)) <= 128f32.powi(2))
                .cloned()
                .collect(),
            projectiles: self
                .blast
                .projectiles
                .items
                .iter()
                .filter(|p| center.distance_squared(Vec3::from_array(p.position)) <= 128f32.powi(2))
                .cloned()
                .collect(),
        }
    }
    fn stored(&self) -> Stored {
        let mut edits: Vec<_> = self
            .world
            .edits
            .values()
            .flat_map(|c| c.iter().map(|(p, v)| (p.to_array(), *v)))
            .collect();
        edits.sort_unstable();
        Stored {
            moving_blocks: self.moving.populated().then(|| self.moving.clone()),
            natural: self
                .natural
                .as_ref()
                .map(crate::natural_population::State::save),
            electric_memory: self.electricity.state.persistent.save(),
            world_settings: self.world_settings.clone(),
            world_rules: self.world_rules.clone(),
            source: self.config.source.clone(),
            combat: self.combat.clone(),
            weather: Some(self.weather.clone()),
            lightning: Some(self.lightning.clone()),
            calendar: Some(self.calendar.clone()),
            version: if self.moving.populated() {
                15
            } else if self
                .creatures
                .iter()
                .any(|c| c.body.as_ref().is_some_and(|b| b.ice_counter != 0))
                || self
                    .players
                    .values()
                    .any(|a| a.body.as_ref().is_some_and(|b| b.ice_counter != 0))
            {
                14
            } else if self
                .creatures
                .iter()
                .any(|c| c.navigation.as_ref().is_some_and(|n| n.escaping()))
            {
                13
            } else if self.creatures.iter().any(|c| {
                c.navigation
                    .as_ref()
                    .is_some_and(|n| n.fly.is_some() || n.swim.is_some())
            }) {
                12
            } else if self.natural.is_some() || self.creatures.iter().any(|c| c.constant_spawn) {
                11
            } else if self.next_creature.is_some()
                || self.blast.egg_random.is_some()
                || self.blast.throw_random.is_some()
            {
                10
            } else if self.creatures.iter().any(|a| a.udder.is_some()) {
                9
            } else if self.electricity.state.persistent.active() {
                8
            } else if self.players.values().any(|a| {
                a.sleep.is_some()
                    || a.fatigue.is_some()
                    || a.personal_spawn.is_some()
                    || a.sleep_statistics.went != 0
                    || a.sleep_statistics.slept != 0.
            }) {
                7
            } else if self
                .players
                .values()
                .any(|actor| actor.inactive_inventory.is_some())
            {
                6
            } else if self.world_settings.is_some() {
                5
            } else if self.world_rules.is_some() || self.config.source.is_some() {
                4
            } else if self.chests.is_empty() {
                2
            } else {
                3
            },
            physics_version: 1,
            seed: self.config.seed,
            flat: self.config.flat,
            survival: self.config.survival,
            tick: self.tick,
            elapsed: self.elapsed,
            revision: self.revision,
            spawn: self.spawn,
            players: self.players.clone(),
            edits,
            // Bone poses are wire projections rebuilt on load, not persistent state.
            // Excluding them also keeps future rig tags out of older save formats.
            creatures: self
                .creatures
                .iter()
                .cloned()
                .map(|mut creature| {
                    creature.view.pose = None;
                    creature
                })
                .collect(),
            next_creature: self.next_creature.or_else(|| {
                (self.moving.populated()
                    || self
                        .creatures
                        .iter()
                        .any(|c| c.body.as_ref().is_some_and(|b| b.ice_counter != 0))
                    || self
                        .players
                        .values()
                        .any(|a| a.body.as_ref().is_some_and(|b| b.ice_counter != 0))
                    || self.natural.is_some()
                    || self.creatures.iter().any(|c| {
                        c.constant_spawn
                            || c.navigation.as_ref().is_some_and(|n| n.escaping())
                            || c.navigation
                                .as_ref()
                                .is_some_and(|n| n.fly.is_some() || n.swim.is_some())
                    }))
                .then(|| {
                    self.creatures
                        .iter()
                        .map(|c| c.view.id)
                        .max()
                        .unwrap_or(0)
                        .saturating_add(1)
                })
            }),
            local_owner: self.local_owner,
            body_space: self.body_space.clone(),
            fluids: self.fluids.clone(),
            spread: self.spread.clone(),
            pickables: Some(self.pickables.clone()),
            blast: Some(self.blast.save()),
            meters: self.meters.clone(),
            chests: self.chests.iter().map(|(&p, c)| (p, c.saved())).collect(),
            tables: self.tables.iter().map(|(&p, t)| (p, t.clone())).collect(),
            furnaces: self.furnaces.iter().map(|(&p, f)| (p, f.save())).collect(),
            pending_explosions: self.pending_explosions.clone(),
            loaded_chunks: Some({
                let mut chunks: Vec<_> = self.world.chunks.keys().map(|k| k.to_array()).collect();
                chunks.sort_unstable();
                chunks
            }),
        }
    }
    pub fn save(&self) -> Result<(), String> {
        crate::save::write_atomic(&self.config.save, &self.stored())
    }
    pub(crate) fn ensure_adventure_snapshot(&mut self) -> Result<(), String> {
        if self.mode() != crate::world_rules::Mode::Adventure {
            return Ok(());
        }
        let path = self.config.save.with_extension("adventure-restart.json");
        if let Some(source) = &self.config.source {
            let backup = self.config.save.with_extension("adventure-restart-source");
            if !backup.exists() {
                if path.exists() {
                    return Err("Adventure snapshot source is missing".into());
                }
                crate::world_rules::freeze_source(source, &backup)?;
            }
            self.world.source = Some(SourceWorld::open(&backup).map_err(|e| e.to_string())?);
        }
        if !path.exists() {
            // Runtime holds the exclusive world lock. Never replace the baseline on restart.
            crate::save::write_atomic(&path, &self.stored())?;
        }
        Ok(())
    }
    pub(crate) fn restart_adventure(&mut self) -> Result<(), String> {
        self.restart_requested = false;
        let path = self.config.save.with_extension("adventure-restart.json");
        let bytes = fs::read(&path).map_err(|e| format!("Adventure snapshot: {e}"))?;
        let saved: Stored = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if self.mode() != crate::world_rules::Mode::Adventure
            || saved
                .world_rules
                .as_ref()
                .is_none_or(|rules| rules.mode != crate::world_rules::Mode::Adventure)
        {
            return Err("Adventure snapshot rules mismatch".into());
        }
        let mut fresh = Self::restore(self.config.clone(), self.catalog.clone(), Some(saved))?;
        fresh.local_owner = self.local_owner;
        fresh.debug = self.debug.clone();
        fresh.tick = self.tick;
        fresh.revision = self
            .revision
            .checked_add(1)
            .ok_or("World revision exhausted")?;
        // Transport identities and sequence acknowledgements outlive a world restoration.
        // Bodies, inventories, clocks, edits, containers and RNGs come from the snapshot.
        for (&id, previous) in &self.players {
            if !fresh.players.contains_key(&id) {
                let mut actor = fresh.new_actor(id, previous.view.name.clone())?;
                actor.view.position = fresh.free_spawn();
                fresh.players.insert(id, actor);
            }
            let actor = fresh.players.get_mut(&id).unwrap();
            actor.token = previous.token.clone();
            actor.view.acknowledged = previous.view.acknowledged;
            actor.input = Input::default();
            actor.last_input = fresh.tick;
            actor.open_bench = None;
            actor.crossbow_drag = None;
            if self.connected.contains(&id) {
                fresh.connected.insert(id);
            }
        }
        for id in fresh.connected.iter().copied().collect::<Vec<_>>() {
            fresh.adopt_hotbar(id)?;
        }
        for table in fresh.tables.values_mut() {
            table.identity = fresh.revision;
        }
        for furnace in fresh.furnaces.values_mut() {
            furnace.identity = fresh.revision;
        }
        for chest in fresh.chests.values_mut() {
            chest.identity = fresh.revision;
        }
        fresh.chunk_revisions = fresh
            .world
            .chunks
            .keys()
            .map(|&k| (k, fresh.revision))
            .collect();
        fresh.save()?;
        *self = fresh;
        Ok(())
    }

    pub(crate) fn prepare_creature_bodies(&mut self) {
        self.creatures.sort_by_key(|a| a.view.id);
        // All bodies exist before Pilot queries. Locomotion changes velocities,
        // not positions; real Body integration still follows for every entity.
        for a in &mut self.creatures {
            let name = crate::chase_server::template(&a.view.model);
            if name != a.view.model {
                a.view.model = name.to_owned();
                self.save_requested = true;
            }
            let mut body = a.body.take().unwrap_or_else(|| Body {
                position: a.view.position,
                ..Default::default()
            });
            body.profile = self
                .catalog
                .bodies
                .get(&a.view.model)
                .copied()
                .unwrap_or(body.profile);
            let center = key(Vec3::from_array(body.position).floor().as_ivec3());
            for x in -1..=1 {
                for z in -1..=1 {
                    self.world.ensure(center + IVec2::new(x, z));
                }
            }
            self.body_space
                .update(BodyId::Creature(a.view.id), Vec3::from_array(body.position));
            a.body = Some(body);
        }
        for &id in &self.connected {
            if let Some(b) = self.players[&id].body.as_ref() {
                self.body_space
                    .update(BodyId::Player(id), Vec3::from_array(b.position));
            }
        }
    }
    fn prepare_creatures(&mut self) -> Vec<Control> {
        use crate::navigation::{BodyInfo, Context, JumpContext, Orders};
        let bodies: Vec<_> = self
            .body_space
            .all_ids()
            .into_iter()
            .filter_map(|id| {
                if let BodyId::Player(player) = id
                    && !self.connected.contains(&player)
                {
                    return None;
                }
                self.body(id).map(|b| BodyInfo {
                    id,
                    position: Vec3::from_array(b.position),
                    width: b.profile.size[0],
                })
            })
            .collect();
        let mut controls = Vec::new();
        let mut sounds = Vec::new();
        for a in &mut self.creatures {
            let body = a.body.as_mut().unwrap();
            let position = Vec3::from_array(body.position);
            let control = Control {
                yaw: a.view.yaw,
                walk_order: false,
                water_rotation: crate::creature_roaming::profiles()
                    .get(&a.view.model)
                    .map_or([0.; 2], |p| [p.water_turn, p.water_sway]),
                fluid_phase: (a.view.id % 1000) as f64,
                game_time: self.calendar.game_time,
                ..Default::default()
            };
            if let Some(profile) = crate::navigation::data().profiles.get(&a.view.model) {
                let seed = self.config.seed ^ a.view.id as u32;
                let state = a.navigation.get_or_insert_with(|| {
                    crate::creature_navigation::State::new(
                        seed ^ 0x50494c54,
                        seed ^ 0x4c4f434f,
                        a.view.yaw,
                    )
                });
                state.initialize(profile);
                body.profile.walk = state.motion.speeds[0];
                let context = Context {
                    time: self.calendar.game_time,
                    me: BodyInfo {
                        id: BodyId::Creature(a.view.id),
                        position,
                        width: body.profile.size[0],
                    },
                    forward: state.motion.rotation.forward(),
                    collision: Vec3::from_array(body.motion.collision),
                    standing: body.standing.is_some(),
                    immersion: body.immersion_factor,
                    walk: state.motion.speeds[0],
                    fly: state.motion.speeds[1],
                    swim: state.motion.speeds[2],
                    air_walk: profile.in_air_walk_factor,
                    bodies: &bodies,
                };
                let mut orders = state.pilot.update(
                    &mut state.pilot_random,
                    &context,
                    &self.world,
                    &mut body.motion.smooth_rise,
                    &Orders::default(),
                );
                orders.jump = orders.jump.max(state.collision_jump);
                state.collision_jump = 0.;
                orders.jump = state.auto.update(
                    &self.world,
                    &JumpContext {
                        time: self.calendar.game_time,
                        position,
                        right: state.motion.rotation.right(),
                        forward: state.motion.rotation.forward(),
                        collision: Vec3::from_array(body.motion.collision),
                        last_walk: state.motion.last_walk,
                        crouch: body.crouch,
                        enabled: profile.auto_jump,
                        strength: profile.jump_strength,
                        jump: orders.jump,
                    },
                );
                state.motion.update(
                    body,
                    &self.world,
                    &crate::creature_motion::Drive {
                        profile,
                        orders: &orders,
                        dt: self.sim_dt,
                        health: a.view.health,
                        embedded: body.embedded_in_ice(),
                    },
                );
                state.rotation = state.motion.rotation;
                a.view.yaw = state.rotation.angle();
            } else if a.view.health > 0. {
                body.drive(&self.world, &control, self.sim_dt);
            } else {
                body.motion.gravity = true;
                body.motion.ground_drag = true;
                body.motion.water_drag = true;
            }
            for footfall in std::mem::take(&mut body.motion.footfalls) {
                sounds.push((a.view.id, footfall.loudness));
            }
            controls.push(control);
        }
        for (id, loudness) in sounds {
            self.creature_footfall(id, loudness);
        }
        controls
    }
    fn move_creatures(&mut self, controls: &[Control]) {
        for (i, control) in controls.iter().enumerate() {
            let id = BodyId::Creature(self.creatures[i].view.id);
            let mut body = self.creatures[i]
                .body
                .take()
                .expect("prepared creature body");
            let initial = Vec3::from_array(body.position);
            let mut neighbors = self.neighbors(id, initial);
            let result = body.integrate(
                &self.world,
                control,
                self.sim_dt,
                &mut neighbors,
                &mut self.fluids,
                self.elapsed,
            );
            self.apply_neighbors(neighbors);
            self.apply_body_result(id, &result);
            let speed = (Vec3::from_array(body.position) - initial).xz().length() / self.sim_dt;
            let a = &mut self.creatures[i];
            if let Some(state) = a.navigation.as_mut() {
                state.rotation = state.rotation.water(
                    result.water_angles,
                    [
                        result.water_rotation && control.water_rotation[0] > 0.,
                        result.water_rotation && control.water_rotation[1] > 0.,
                    ],
                );
                state.motion.rotation = state.rotation;
                a.view.yaw = state.rotation.angle();
            }
            a.view.position = body.position;
            a.view.speed = speed;
            a.body = Some(body);
        }
    }
    pub(crate) fn body(&self, id: BodyId) -> Option<&Body> {
        match id {
            BodyId::Player(id) => self.players.get(&id)?.body.as_ref(),
            BodyId::Creature(id) => self
                .creatures
                .iter()
                .find(|a| a.view.id == id)?
                .body
                .as_ref(),
        }
    }
    fn neighbors(&self, id: BodyId, position: Vec3) -> Vec<Neighbor> {
        self.body_space
            .nearby(position)
            .into_iter()
            .filter(|other| *other != id)
            .filter_map(|other| self.body(other).map(|b| b.neighbor(other)))
            .collect()
    }
    fn apply_neighbors(&mut self, neighbors: Vec<Neighbor>) {
        for n in neighbors {
            let body = match n.id {
                BodyId::Player(id) => self.players.get_mut(&id).and_then(|a| a.body.as_mut()),
                BodyId::Creature(id) => self
                    .creatures
                    .iter_mut()
                    .find(|a| a.view.id == id)
                    .and_then(|a| a.body.as_mut()),
            };
            if let Some(body) = body {
                body.velocity = n.velocity.to_array();
            }
        }
    }
    fn apply_body_result(&mut self, id: BodyId, result: &crate::locomotion::Outcome) {
        for &other in &result.contacts {
            for actor in [id, other] {
                if let BodyId::Creature(creature) = actor
                    && let Some(state) = self
                        .creatures
                        .iter_mut()
                        .find(|a| a.view.id == creature)
                        .and_then(|a| a.navigation.as_mut())
                {
                    state.auto.collided = true;
                }
            }
        }
        self.body_contacts
            .extend(result.contacts.iter().map(|other| (id, *other)));
        for &position in &result.positions {
            self.body_space.update(id, Vec3::from_array(position));
        }
    }
}
fn actor_bounds(actor: &Actor, inset: f32) -> (Vec3, Vec3) {
    let feet = actor.body.as_ref().map_or_else(
        || Vec3::from_array(actor.view.position) - Vec3::Y * EYE,
        |b| Vec3::from_array(b.position),
    );
    let height = actor.body.as_ref().map_or(HEIGHT, Body::height);
    (
        feet - Vec3::new(WIDTH / 2., 0., WIDTH / 2.) + Vec3::splat(inset),
        feet + Vec3::new(WIDTH / 2., height, WIDTH / 2.) - Vec3::splat(inset),
    )
}
fn blocked(eye: Vec3, world: &Terrain) -> bool {
    let lo = (eye - Vec3::new(WIDTH / 2., EYE, WIDTH / 2.))
        .floor()
        .as_ivec3();
    let hi = (eye + Vec3::new(WIDTH / 2., HEIGHT - EYE, WIDTH / 2.))
        .floor()
        .as_ivec3();
    for x in lo.x..=hi.x {
        for y in lo.y..=hi.y {
            for z in lo.z..=hi.z {
                let p = IVec3::new(x, y, z);
                let id = world.get(p);
                if solid(id)
                    && world.collidable[id as usize]
                    && crate::shapes::intersects(
                        world.value(p),
                        p,
                        eye - Vec3::new(WIDTH / 2., EYE, WIDTH / 2.),
                        eye + Vec3::new(WIDTH / 2., HEIGHT - EYE, WIDTH / 2.),
                    )
                {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(test)]
#[path = "milking_authority_tests.rs"]
mod milking_tests;

#[cfg(test)]
#[path = "eggs_authority_tests.rs"]
mod eggs_tests;

#[cfg(test)]
#[path = "roaming_schema_tests.rs"]
mod roaming_schema_tests;

#[cfg(test)]
#[path = "escape_schema_tests.rs"]
mod escape_schema_tests;
