//! Authoritative fixed-step game state. Used unchanged by local and TCP servers.
use crate::simulation::players::HUMAN_IDS;
use sc_world::{
    body_space::BodySpace,
    catalog::Catalog,
    craft::Inventory,
    electric_parameter::{Kind, Parameter},
    fluids::Fluids,
    locomotion::{Body, BodyId},
    pickables::Pickables,
    protocol::*,
    region_store::{self, Index},
    regions::SourceWorld,
    server_management::{Identity, JoinPolicy, MAX_ONLINE_PLAYERS_LIMIT, SaveSummary, WorldInfo},
    spread::Spread,
    terrain::{Terrain, key},
    weather::Effect as WeatherEffect,
};
use bevy::math::{IVec2, IVec3, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
};
#[path = "world_edit.rs"]
pub mod edit;
#[path = "tick_server.rs"]
mod tick_driver;
mod programs;

pub const SAVE_VERSION: u32 = 20;

enum ModSource<'a> {
    DiscoverAll,
    Selected(&'a BTreeSet<String>),
}

pub fn validate_save_version(version: u32) -> Result<(), String> {
    if version == SAVE_VERSION {
        return Ok(());
    }
    Err(format!(
        "Unsupported server save version {version}; this build requires {SAVE_VERSION}"
    ))
}

#[derive(Clone)]
pub struct Config {
    /// Private fixtures can explicitly isolate the natural population subsystem.
    pub natural_spawning: bool,
    pub seed: u32,
    pub flat: bool,
    pub survival: bool,
    pub save: PathBuf,
    pub source: Option<PathBuf>,
}

pub(crate) fn terrain_settings(
    mut continent: sc_world::geography::Continent,
    flat: bool,
) -> Result<sc_world::geography::Continent, String> {
    if continent.flat() != flat {
        if !flat || continent.terrain_level != sc_world::geography::SEA {
            return Err("Saved terrain mode mismatch".into());
        }
        // Untagged flat worlds generated a straight shore at the default sea level.
        continent.terrain += 2;
        continent.shore = 0.;
    }
    Ok(continent)
}

pub struct WorldStorage {
    pub save: PathBuf,
    pub source: Option<PathBuf>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Actor {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mount: Option<u64>,
    #[serde(default)]
    pub statistics: sc_world::player_statistics::Lifetime,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deaths: Vec<sc_world::player_statistics::Death>,
    #[serde(skip)]
    pub weapon: sc_world::weapon_aim::Session,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ranged: Option<sc_world::weapon_aim::Statistics>,
    #[serde(skip)]
    pub inspecting_stats: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sleep: Option<sc_world::sleep::State>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fatigue: Option<sc_world::sleep::Fatigue>,
    #[serde(default)]
    pub sleep_statistics: sc_world::sleep::Statistics,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub personal_spawn: Option<[f32; 3]>,
    #[serde(skip)]
    pub sleep_overlay: sc_world::sleep::Overlay,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inactive_inventory: Option<sc_world::inventory_modes::Inactive>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub combat: Option<sc_world::combat::Miner>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub life: Option<sc_world::health::State>,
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
    pub miner: sc_world::miner::State,
    #[serde(skip)]
    pub footsteps: sc_world::footsteps::Phase,
    #[serde(skip)]
    pub open_bench: Option<[i32; 3]>,
    #[serde(skip)]
    pub crossbow_drag: Option<usize>,
    #[serde(default)]
    pub clothing: Option<sc_world::clothing::State>,
    #[serde(default)]
    pub clothing_motion: bool,
    #[serde(default)]
    pub vitals: sc_world::vitals::State,
    #[serde(default)]
    pub vital_sounds: Option<(f64, sc_core::noise::Random)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metabolism: Option<sc_world::metabolism::State>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sickness: Option<sc_world::sickness::State>,
    #[serde(default)]
    pub food_statistics: sc_world::sickness::Statistics,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Creature {
    #[serde(default, skip_serializing_if = "sc_world::natural_population::is_false")]
    pub constant_spawn: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub udder: Option<sc_world::milking::State>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub navigation: Option<sc_world::creatures::navigation::State>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_state: Option<sc_world::creatures::model::State>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loot: Option<sc_world::loot::State>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub life: Option<sc_world::health::State>,
    pub view: CreatureView,
    pub home: [f32; 2],
    #[serde(default)]
    pub body: Option<Body>,
}
impl Actor {
    pub(crate) fn take_mount(view: &mut PlayerView) -> Option<u64> {
        view.can_mount = false;
        view.riding
            .take()
            .and_then(sc_world::riding::RidingView::seated)
    }

    pub fn sleep_view(&self, age: f64) -> Option<sc_world::sleep::View> {
        let fatigue = self.fatigue.as_ref()?;
        let state = self.sleep.as_ref();
        Some(sc_world::sleep::View {
            rest: fatigue.rest,
            sleeping: state.is_some_and(sc_world::sleep::State::sleeping),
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
    pub fn level_factors(&self, mode: u8) -> sc_world::level::Factors {
        self.metabolism
            .as_ref()
            .and_then(|s| s.factors)
            .unwrap_or_else(|| self.calculate_level_factors(mode))
    }
    pub fn calculate_level_factors(&self, mode: u8) -> sc_world::level::Factors {
        sc_world::level::calculate(sc_world::level::Inputs {
            level: self.view.level,
            stamina: self.metabolism.as_ref().map_or(1., |m| m.stamina),
            clothing: self
                .clothing
                .as_ref()
                .map_or(1., sc_world::clothing::State::movement_factor),
            mode,
            sick: self
                .sickness
                .as_ref()
                .is_some_and(sc_world::sickness::State::sick),
            puking: self.sickness.as_ref().is_some_and(|s| s.puke.is_some()),
            ..Default::default()
        })
    }
}
#[derive(Serialize, Deserialize)]
struct StoredCreature {
    #[serde(flatten)]
    creature: Creature,
    #[serde(skip_serializing_if = "Option::is_none")]
    stubborn_end_time: Option<f64>,
}

#[derive(Serialize, Deserialize)]
struct Stored {
    version: u32,
    moving_blocks: sc_world::moving_blocks::State,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    natural: Option<sc_world::natural_population::Saved>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    electric_memory: Option<sc_electric::electric_memory::Saved>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    programs: Vec<([i32; 3], Vec<u8>)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    item_programs: Vec<Vec<u8>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    world_settings: Option<sc_world::world_browser::Settings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    world_rules: Option<sc_world::world_rules::Rules>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    mods: Vec<sc_world::mods::SavedMod>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    combat: Option<sc_world::combat::Shared>,
    seed: u32,
    flat: bool,
    survival: bool,
    tick: u64,
    elapsed: f64,
    #[serde(default)]
    pending_rot_minutes: u64,
    revision: u64,
    spawn: [f32; 3],
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    magnets: BTreeSet<[i32; 3]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    cabinets: Vec<sc_world::protocol_core::Cabinet>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    signs: Vec<([i32; 3], sc_world::sign::SignData)>,
    players: BTreeMap<PlayerId, Actor>,
    #[serde(default)]
    villagers: BTreeMap<PlayerId, crate::simulation::villagers::Villager>,
    #[serde(default)]
    population: crate::simulation::villagers::Population,
    regions: Index,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    online: Option<Identity>,
    world_id: [u8; 16],
    creatures: Vec<StoredCreature>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    next_creature: Option<u64>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    local_owner: Option<PlayerId>,
    #[serde(default)]
    body_space: BodySpace,
    #[serde(default)]
    fluids: Fluids,
    #[serde(default)]
    spread: Spread,
    loaded_chunks: Vec<[i32; 2]>,
    #[serde(default)]
    tables: Vec<([i32; 3], sc_world::crafting_table::Table)>,
    #[serde(default)]
    furnaces: Vec<([i32; 3], sc_world::furnace::SavedFurnace)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    chests: Vec<([i32; 3], sc_world::chest::Chest)>,
    #[serde(default)]
    pending_explosions: Vec<sc_world::furnace::ExplosionRequest>,
    pickables: Pickables,
    blast: crate::blast::Saved,
    #[serde(default)]
    meters: Option<sc_world::meters::State>,
    calendar: sc_world::calendar::State,
    weather: sc_world::weather::State,
    lightning: sc_world::lightning::State,
}
pub struct Core {
    pub(crate) protocols: crate::protocol_core::State,
    pub simulation: crate::simulation::AuthorityWorld,
    pub simulation_error: Option<String>,
    pub storage: WorldStorage,
    pub local_owner: Option<PlayerId>,
    pub world_id: [u8; 16],
    pub online: Option<Identity>,
    pub active_mods: Vec<sc_world::mods::LoadedMod>,
    chat_limiters: BTreeMap<PlayerId, sc_world::chat::RateLimiter>,
    #[cfg(target_arch = "wasm32")]
    adventure_baseline: Option<Vec<u8>>,
}
fn token() -> Result<String, String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn player_counter(last: Option<PlayerId>, online: Option<&Identity>) -> PlayerId {
    let next = last.unwrap_or(0) + 1;
    online.map_or(next, |identity| identity.next_player.max(next))
}

fn ensure_identity(
    online: &mut Option<Identity>,
    world_id: [u8; 16],
    last: Option<PlayerId>,
) -> Result<&mut Identity, String> {
    let next = player_counter(last, online.as_ref());
    Ok(match online {
        Some(identity) => {
            identity.next_player = next;
            identity
        }
        slot @ None => slot.insert(Identity::with_id(world_id, next)?),
    })
}

fn check_character_name<'a>(
    name: &str,
    except: Option<PlayerId>,
    mut players: impl Iterator<Item = (PlayerId, &'a str)>,
) -> Result<(), String> {
    if !sc_world::server_management::valid_name(name) {
        return Err("ui-server-invalid-player".into());
    }
    let normalized = name.to_lowercase();
    if players.any(|(id, other)| Some(id) != except && other.to_lowercase() == normalized) {
        return Err("ui-server-name-taken".into());
    }
    Ok(())
}

impl Core {
    pub fn launch_config(&self) -> Config {
        Config {
            natural_spawning: self.simulation.natural_spawning(),
            seed: self.simulation.seed(),
            flat: self.simulation.flat(),
            survival: self.simulation.survival(),
            save: self.storage.save.clone(),
            source: self.storage.source.clone(),
        }
    }

    pub fn tick(&self) -> u64 {
        self.simulation.tick()
    }

    pub fn revision(&self) -> u64 {
        self.simulation.revision()
    }

    pub fn player(&self, id: PlayerId) -> Option<crate::simulation::players::Read<'_>> {
        self.simulation.player(id)
    }
    pub fn players(
        &self,
    ) -> impl DoubleEndedIterator<Item = crate::simulation::players::Read<'_>> {
        self.simulation.players()
    }
    pub fn player_entries(
        &self,
    ) -> impl DoubleEndedIterator<Item = (PlayerId, crate::simulation::players::Read<'_>)> {
        self.players().map(|p| (p.view.id, p))
    }
    pub fn put_player(&mut self, id: PlayerId, actor: Actor) {
        if id != actor.view.id {
            self.simulation_error = Some("Returned player identity mismatch".into());
            return;
        }
        if let Err(error) = self
            .simulation
            .return_player(actor, self.simulation.connected().contains(&id))
        {
            self.simulation_error = Some(error);
        }
    }
    pub fn configure_player(&mut self, id: PlayerId, edit: impl FnOnce(&mut Actor)) {
        if let Err(error) = self.simulation.configure_player(id, edit) {
            self.simulation_error = Some(error);
        }
    }

    pub fn creatures(
        &self,
    ) -> impl DoubleEndedIterator<Item = crate::simulation::residents::CreatureRead<'_>> {
        self.simulation.creatures()
    }
    pub fn configure_creature(&mut self, id: u64, edit: impl FnOnce(&mut Creature)) {
        if let Err(error) = self.simulation.configure_creature(id, edit) {
            self.simulation_error = Some(error);
        }
    }
    pub fn replace_creatures(&mut self, creatures: Vec<Creature>) {
        if let Err(error) = self.simulation.restore_creatures(creatures) {
            self.simulation_error = Some(error);
        }
    }
    pub fn import_creature(&mut self, creature: Creature) {
        if let Err(error) = self.simulation.add_creature(creature) {
            self.simulation_error = Some(error);
        }
    }

    pub fn open(config: Config, catalog: Catalog) -> Result<Self, String> {
        let saved = match fs::read(&config.save) {
            Ok(b) => Some(serde_json::from_slice::<Stored>(&b).map_err(|e| e.to_string())?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.to_string()),
        };
        Self::restore(config, catalog, saved, true)
    }
    pub fn new_world(
        config: Config,
        catalog: Catalog,
        rules: sc_world::world_rules::Rules,
    ) -> Result<Self, String> {
        let mut core = Self::build(config, catalog, None, true, rules.continent, ModSource::DiscoverAll)?;
        core.apply_initial_rules(rules)?;
        Ok(core)
    }
    pub fn new_world_with_mods(
        config: Config,
        catalog: Catalog,
        rules: sc_world::world_rules::Rules,
        selected_mods: &BTreeSet<String>,
    ) -> Result<Self, String> {
        let mut core = Self::build(
            config,
            catalog,
            None,
            true,
            rules.continent,
            ModSource::Selected(selected_mods),
        )?;
        core.apply_initial_rules(rules)?;
        Ok(core)
    }
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    pub fn open_browser_save(
        data: &str,
        baseline: Option<&str>,
        catalog: Catalog,
    ) -> Result<Self, String> {
        let saved: Stored = serde_json::from_str(data).map_err(|error| error.to_string())?;
        if saved.source.is_some() {
            return Err("此存档依赖原版地形文件，请用桌面版打开。".into());
        }
        let config = Config {
            natural_spawning: true,
            seed: saved.seed,
            flat: saved.flat,
            survival: saved.survival,
            save: PathBuf::new(),
            source: None,
        };
        let mut core = Self::restore(config, catalog, Some(saved), true)?;
        if core.mode() == sc_world::world_rules::Mode::Adventure {
            core.adventure_baseline = Some(match baseline {
                Some(data) => data.as_bytes().to_vec(),
                None => data.as_bytes().to_vec(),
            });
        }
        Ok(core)
    }
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    pub fn browser_snapshot(&mut self) -> Result<String, String> {
        let mut terrain = self.simulation.terrain().storage();
        let regions = terrain.stage()?;
        let snapshot = serde_json::to_string(&self.stored(regions.clone()))
            .map_err(|error| error.to_string())?;
        terrain.index = regions;
        terrain.pending.clear();
        drop(terrain);
        if self.adventure_baseline.is_none() && self.mode() == sc_world::world_rules::Mode::Adventure {
            self.adventure_baseline = Some(snapshot.as_bytes().to_vec());
        }
        Ok(snapshot)
    }
    fn restore(
        config: Config,
        catalog: Catalog,
        saved: Option<Stored>,
        preload_chunks: bool,
    ) -> Result<Self, String> {
        if let Some(save) = &saved {
            validate_save_version(save.version)?;
            if save
                .world_settings
                .as_ref()
                .is_some_and(|s| (s.terrain >= 2) != save.flat)
            {
                return Err("Saved terrain mode mismatch".into());
            }
        }
        let continent = saved
            .as_ref()
            .and_then(|save| save.world_rules.as_ref())
            .map_or_else(Default::default, |rules| rules.continent);
        Self::build(
            config,
            catalog,
            saved,
            preload_chunks,
            continent,
            ModSource::DiscoverAll,
        )
    }

    fn build(
        config: Config,
        mut catalog: Catalog,
        saved: Option<Stored>,
        preload_chunks: bool,
        continent: sc_world::geography::Continent,
        mod_source: ModSource<'_>,
    ) -> Result<Self, String> {
        let continent = terrain_settings(continent, config.flat)?;
        let active_mods: Vec<sc_world::mods::LoadedMod> = {
            #[cfg(not(target_arch = "wasm32"))]
            {
                match sc_world::mods::mods_dir_for_save(&config.save) {
                    Some(mods_dir) => match (saved.as_ref(), mod_source) {
                        (Some(save), _) => sc_world::mods::load_saved_mods(&mods_dir, &save.mods)?,
                        (None, ModSource::Selected(selected)) => {
                            sc_world::mods::load_selected_server_mods(&mods_dir, selected)?
                        }
                        (None, ModSource::DiscoverAll) => {
                            sc_world::mods::discover_server_mods(&mods_dir)?
                        }
                    },
                    None => match (saved.as_ref(), mod_source) {
                        (Some(save), _) if !save.mods.is_empty() => {
                            return Err("Saved world requires mods, but no save directory is available".into());
                        }
                        (None, ModSource::Selected(selected)) if !selected.is_empty() => {
                            return Err("Selected mods require a save directory".into());
                        }
                        _ => Vec::new(),
                    },
                }
            }
            #[cfg(target_arch = "wasm32")]
            {
                match (saved.as_ref(), mod_source) {
                    (Some(save), _) if !save.mods.is_empty() => {
                        return Err("Saved world requires mods unsupported on wasm32".into());
                    }
                    (None, ModSource::Selected(selected)) if !selected.is_empty() => {
                        return Err("Selected mods are unsupported on wasm32".into());
                    }
                    _ => Vec::new(),
                }
            }
        };
        if !active_mods.is_empty() {
            let mut defs: Vec<_> = catalog.creatures.extra().to_vec();
            for m in &active_mods {
                defs.extend(m.creatures.iter().cloned());
            }
            catalog.creatures = catalog.creatures.base().extend(&defs)?;
        }
        let terrain_program = sc_world::mods::resolve_terrain_program(
            &active_mods,
            config.flat,
            config.source.is_some(),
        )?;
        let mut world =
            Terrain::with_landform(config.seed, config.flat, continent, terrain_program);
        *world.storage_mut() = region_store::Store::open(
            &config.save,
            saved
                .as_ref()
                .map_or_else(Index::default, |save| save.regions.clone()),
        )?;
        if let Some(path) = &config.source {
            let backup = config.save.with_extension("adventure-restart-source");
            let path = if saved
                .as_ref()
                .and_then(|s| s.world_rules.as_ref())
                .is_some_and(|r| r.mode == sc_world::world_rules::Mode::Adventure)
                && backup.is_dir()
            {
                &backup
            } else {
                path
            };
            world.source = Some(SourceWorld::open(path).map_err(|e| e.to_string())?);
        }
        world.configure_blocks(&catalog);
        let mut simulation = crate::simulation::AuthorityWorld::with_catalog(catalog)?;
        simulation.install_mods(&active_mods)?;
        simulation.seed_weapon_randoms(config.seed);
        simulation.set_natural_spawning(config.natural_spawning);
        simulation.set_survival(config.survival);
        simulation.set_terrain(world);
        let mut core = Self {
            simulation,
            simulation_error: None,
            storage: WorldStorage {
                save: config.save,
                source: config.source,
            },
            local_owner: None,
            protocols: Default::default(),
            world_id: match saved.as_ref() {
                Some(s) => s.online.as_ref().map_or(s.world_id, |o| o.id),
                None => sc_world::server_management::random()?,
            },
            online: saved.as_ref().and_then(|saved| saved.online.clone()),
            active_mods,
            chat_limiters: BTreeMap::new(),
            #[cfg(target_arch = "wasm32")]
            adventure_baseline: None,
        };
        *core.simulation.storm_mut() =
            sc_world::lightning::State::new(core.simulation.seed() ^ 0x4c4954);
        core.simulation.time_mut().weather = sc_world::weather::State::new(core.simulation.seed());
        core.simulation
            .restore_pickables(Pickables::new(core.simulation.seed()))?;
        core.simulation
            .restore_blast_state(crate::blast::State::new(core.simulation.seed()))?;
        if saved.is_none()
            && let Some(rows) = core
                .simulation
                .terrain()
                .source
                .as_ref()
                .and_then(|s| s.electric_memory.clone())
        {
            core.simulation.circuit_mut().state.persistent =
                sc_electric::electric_memory::Store::restore(rows)?;
        }
        if let Some(saved) = saved {
            core.simulation.restore_moving(saved.moving_blocks)?;
            *core.simulation.population_state_mut() = saved
                .natural
                .map(sc_world::natural_population::State::load)
                .transpose()?;
            if let Some(rows) = saved.electric_memory {
                core.simulation.circuit_mut().state.persistent =
                    sc_electric::electric_memory::Store::restore(rows)?;
            }
            core.simulation.circuit_mut().restore_programs(saved.programs, saved.item_programs)?;
            if (saved.seed, saved.flat, saved.survival)
                != (
                    core.simulation.seed(),
                    core.simulation.flat(),
                    core.simulation.survival(),
                )
                || !saved.elapsed.is_finite()
                || !Vec3::from_array(saved.spawn).is_finite()
            {
                return Err("Server save settings/version mismatch".into());
            }
            if saved.world_rules.as_ref().is_some_and(|r| {
                !r.valid_saved()
                    || (r.mode != sc_world::world_rules::Mode::Creative) != core.simulation.survival()
            }) {
                return Err("Saved mode/inventory mismatch".into());
            }
            if saved
                .source
                .as_ref()
                .is_some_and(|p| core.storage.source.as_ref() != Some(p))
            {
                return Err("Original source world path mismatch".into());
            }
            core.simulation.set_world_rules(saved.world_rules)?;
            core.simulation.set_world_settings(saved.world_settings);
            if let Some(settings) = core.simulation.world_settings() {
                settings.validate_saved(&core.rules())?;
            }
            let mode = core.mode() as u8;
            *core.simulation.combat_state_mut() = saved.combat;
            core.simulation.set_spawn_point(saved.spawn);
            core.simulation.terrain_mut().magnets = saved.magnets;
            core.protocols.cabinets = saved.cabinets;
            for (cell, text) in saved.signs {
                if !text.valid() {
                    return Err("Invalid saved sign".into());
                }
                core.simulation.terrain_mut().signs.insert(cell, text);
            }
            core.simulation.set_tick(saved.tick);
            let mut time = core.simulation.time_mut();
            time.elapsed = saved.elapsed;
            time.rot_step = time.elapsed_minutes().saturating_sub(saved.pending_rot_minutes);
            time.calendar = saved.calendar;
            if !time.calendar.valid() {
                return Err("Invalid saved calendar".into());
            }
            time.calendar.reload();
            time.weather = saved.weather;
            if !time.weather.valid() {
                return Err("Invalid saved weather".into());
            }
            time.weather.reload();
            *core.simulation.storm_mut() = saved.lightning;
            if !core.simulation.storm().valid() {
                return Err("Invalid saved lightning".into());
            }
            core.simulation.set_revision(saved.revision);
            let mut players = saved.players;
            core.local_owner = saved
                .local_owner
                .filter(|id| HUMAN_IDS.contains(id) && players.contains_key(id));
            if let Some(next) = saved.next_creature
                && (next == 0
                    || next > u64::MAX / 2
                    || saved.creatures.iter().any(|c| c.creature.view.id >= next))
            {
                return Err("Invalid creature identity counter".into());
            }
            core.simulation.set_next_creature(saved.next_creature);
            core.simulation.restore_body_space(saved.body_space)?;
            *core.simulation.fluid_samples_mut() = saved.fluids;
            *core.simulation.spread_state_mut() = saved.spread;
            core.simulation
                .restore_blast_state(crate::blast::State::load(saved.blast)?)?;
            core.simulation.restore_pickables(saved.pickables)?;
            if !core.simulation.spread_state().valid() {
                return Err("Invalid saved liquid updates".into());
            }
            if !core.simulation.fluid_samples().valid() {
                return Err("Invalid saved fluid flow".into());
            }
            let mut creature_ids = BTreeSet::new();
            let mut creatures = Vec::with_capacity(saved.creatures.len());
            for StoredCreature {
                creature: mut a,
                stubborn_end_time,
            } in saved.creatures
            {
                if let Some(end) = stubborn_end_time {
                    if !end.is_finite() || end <= 0. {
                        return Err("Invalid stubborn end time".into());
                    }
                    let nav = a.navigation.as_mut().ok_or("Missing mount navigation")?;
                    nav.steed(core.simulation.seed() ^ a.view.id as u32)
                        .stubborn_end_time = end;
                }
                if let Some(n) = &a.navigation {
                    let defs = &core.simulation.catalog().creatures;
                    let p = defs.escape.get(&a.view.model);
                    if (n.fly_escape.is_some() && !p.is_some_and(|p| p.fly))
                        || (n.swim_escape.is_some() && !p.is_some_and(|p| p.swim))
                    {
                        return Err("Saved escape component/template mismatch".into());
                    }
                    let p = defs.roaming.get(&a.view.model);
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
                        core.simulation.time().elapsed,
                        a.life.as_ref().and_then(|life| life.despawn_time),
                    );
                    a.view.pose = Some(model.view.clone());
                    a.view.phase = 0.;
                }
                if a.udder.as_ref().is_some_and(|s| {
                    !s.last.is_finite()
                        || core
                            .simulation
                            .catalog()
                            .creatures
                            .milking
                            .get(&a.view.model)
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
                creatures.push(a);
            }
            core.simulation.restore_creatures(creatures)?;
            for (&id, actor) in &mut players {
                if actor
                    .inactive_inventory
                    .as_ref()
                    .is_some_and(|other| !other.valid(&actor.view.inventory))
                {
                    return Err("Invalid saved inactive inventory".into());
                }
                let clothing = actor
                    .clothing
                    .as_ref()
                    .ok_or("Saved player clothing is missing")?;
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
                actor.view.life = actor.life.as_ref().map(|s| s.view(core.tick()));
                if !actor.statistics.valid()
                    || actor.deaths.iter().any(|death| !death.day.is_finite() || death.cause.len() > 256)
                {
                    return Err("Invalid saved player statistics".into());
                }
                if !actor.vitals.valid() {
                    return Err("Invalid saved body temperature/wetness".into());
                }
                actor.view.vitals = (&actor.vitals).into();
                if actor.sickness.as_ref().is_some_and(|s| !s.valid()) {
                    return Err("Invalid saved sickness".into());
                }
                actor.view.sickness = actor.sickness.as_ref().map(sc_world::sickness::State::view);
                if actor.sleep.is_some() != actor.fatigue.is_some()
                    || actor
                        .sleep
                        .as_ref()
                        .is_some_and(|state| !state.valid(core.simulation.time().elapsed))
                    || actor.fatigue.as_ref().is_some_and(|state| !state.valid())
                    || !actor.sleep_statistics.slept.is_finite()
                    || actor.sleep_statistics.slept < 0.
                    || actor
                        .personal_spawn
                        .is_some_and(|p| !Vec3::from_array(p).is_finite())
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
                actor.view.sleep = actor.sleep_view(core.simulation.time().elapsed);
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
                if core.simulation.survival() && actor.view.inventory.creative {
                    return Err("Creative inventory in survival save".into());
                }
                let human = HUMAN_IDS.contains(&id);
                if human == saved.villagers.contains_key(&id) {
                    return Err("Invalid character identity".into());
                }
                if human {
                    actor.token = sc_world::server_management::normalize_token(&actor.token)
                        .ok_or("Invalid saved player")?;
                }
                if !Vec3::from_array(actor.view.position).is_finite()
                    || !actor.view.crouch.is_finite()
                    || !(0. ..=1.).contains(&actor.view.crouch)
                    || actor.view.selected >= 10
                    || !actor.view.inventory.valid()
                    || !actor.view.level.is_finite()
                    || actor.view.level < 1.
                {
                    return Err("Invalid saved player".into());
                }
                if human && !core.simulation.survival() {
                    actor.view.inventory.enable_creative();
                }
                if actor.body.as_ref().is_some_and(|b| !b.valid()) {
                    return Err("Invalid saved body".into());
                }
                if let (Some(state), Some(body)) = (actor.metabolism.as_ref(), actor.body.as_mut())
                {
                    body.profile.density = state.density;
                }
                if !actor.view.personal_crafting.valid() || actor.view.personal_crafting.size != 2 {
                    return Err("Invalid personal crafting slots".into());
                }
                actor.view.personal_crafting.refresh(
                    core.simulation.catalog(),
                    actor.view.personal_crafting.level,
                );
                actor.input = Input::default();
                actor.view.mining = None;
                actor.view.poking = 0.;
                actor.view.dig_time = 0.;
            }
            core.simulation.restore_players(players)?;
            core.simulation.world.insert_resource(saved.population);
            core.simulation.restore_villagers(saved.villagers)?;
            for (position, mut table) in saved.tables {
                if !table.valid()
                    || table.size != 3
                    || !(1..sc_core::WORLD_HEIGHT).contains(&position[1])
                    || core.simulation.table(&position).is_some()
                {
                    return Err("Invalid saved workbench".into());
                }
                core.simulation
                    .terrain_mut()
                    .ensure(key(IVec3::from_array(position)));
                if core.simulation.terrain().get(IVec3::from_array(position)) != 27 {
                    return Err("Workbench block missing".into());
                }
                table.refresh(core.simulation.catalog(), table.level);
                core.simulation.set_table(position, table)?;
            }
            for (position, chest) in saved.chests {
                let p = IVec3::from_array(position);
                if !chest.valid()
                    || !sc_core::is_valid_y(p.y)
                    || p.x.unsigned_abs() > 1_000_000
                    || p.z.unsigned_abs() > 1_000_000
                    || core.simulation.chest(&position).is_some()
                {
                    return Err("Invalid saved chest".into());
                }
                core.simulation.terrain_mut().ensure(key(p));
                if core.simulation.terrain().get(p) != chest.block() {
                    return Err("Chest block missing".into());
                }
                core.simulation.set_chest(position, chest)?;
            }
            for (position, saved_furnace) in saved.furnaces {
                let furnace = sc_world::furnace::Furnace::load(saved_furnace);
                if !furnace.valid()
                    || furnace.size != 2
                    || !sc_core::is_valid_y(position[1])
                    || position[0].unsigned_abs() > 1_000_000
                    || position[2].unsigned_abs() > 1_000_000
                    || core.simulation.furnace(&position).is_some()
                {
                    return Err("Invalid saved furnace".into());
                }
                core.simulation
                    .terrain_mut()
                    .ensure(key(IVec3::from_array(position)));
                if !matches!(
                    core.simulation.terrain().get(IVec3::from_array(position)),
                    64 | 65
                ) {
                    return Err("Furnace block missing".into());
                }
                core.simulation.set_furnace(position, furnace)?;
            }
            core.simulation
                .restore_deferred_blasts(saved.pending_explosions)?;
            if let Some(meters) = saved.meters {
                if !meters.valid() {
                    return Err("Invalid saved thermometer state".into());
                }
                core.simulation.restore_meters(Some(meters))?;
            }
            // Notifications read terrain before locomotion can request nearby chunks.
            // A saved in-progress propagation must see the same loaded boundaries.
            let time = core.simulation.time();
            // Dry weather alone doesn't need the previous session's terrain cache;
            // stream those chunks normally on demand.
            let restore_weather_chunks =
                time.weather.enabled && time.weather.precipitation_started(time.elapsed);
            if restore_weather_chunks
                || core.simulation.moving_active().next().is_some()
                || core.simulation.spread_state().has_work()
                || core.simulation.pickable_count() > 0
                || core.simulation.has_body_fire()
                || core.simulation.has_terrain_fire()
                || core.simulation.has_fuses()
                || core.simulation.has_projectiles()
                || core.simulation.has_explosions()
                || !core.simulation.deferred_blasts().is_empty()
                || core.simulation.has_meters()
            {
                let mut chunks = Vec::with_capacity(saved.loaded_chunks.len());
                for [x, z] in saved.loaded_chunks {
                    if x.unsigned_abs() > 62500 || z.unsigned_abs() > 62500 {
                        return Err("Invalid saved loaded chunk".into());
                    }
                    chunks.push(IVec2::new(x, z));
                }
                if preload_chunks {
                    core.simulation.terrain_mut().ensure_many(&chunks);
                } else {
                    let mut verified = BTreeSet::new();
                    for chunk in chunks {
                        if !core.simulation.terrain().chunks.contains_key(&chunk)
                            && verified.insert(chunk.to_array())
                        {
                            core.simulation
                                .terrain()
                                .storage()
                                .verify_chunk(chunk)
                                .map_err(|error| {
                                    format!("Cannot load terrain chunk {chunk}: {error}")
                                })?;
                        }
                    }
                }
            }
        } else {
            let extensions = sc_world::extensions::defaults();
            if !extensions.is_empty() && core.storage.source.is_none() {
                let mut rules = core.rules();
                rules.extensions = extensions;
                core.simulation.set_world_rules(Some(rules))?;
            }
            let spawn = core.simulation.terrain_mut().try_spawn()?.to_array();
            core.simulation.set_spawn_point(spawn);
            if let Some(source) = &core.storage.source {
                for (cell, chest) in sc_world::chest::import_world(source)? {
                    let p = IVec3::from_array(cell);
                    core.simulation.terrain_mut().ensure(key(p));
                    if core.simulation.terrain().get(p) != chest.block() {
                        return Err("Original chest block missing".into());
                    }
                    core.simulation.set_chest(cell, chest)?;
                }
            }
        }
        if let Some(error) = &core.simulation.terrain().storage_error {
            return Err(error.clone());
        }
        let environment = core
            .simulation
            .time()
            .calendar
            .view(core.simulation.time().elapsed);
        core.simulation.terrain_mut().set_environment(environment);
        core.simulation.terrain_mut().weather = core.simulation.time().weather_view();
        core.simulation.terrain_mut().moving =
            sc_world::moving_blocks::colliders_from(core.simulation.moving_active());
        Ok(core)
    }
    fn new_player_spawn(
        &self,
        id: PlayerId,
        name: String,
        female: bool,
        skin: String,
        token: String,
    ) -> crate::simulation::entities::PlayerSpawn {
        let skin = sc_world::player_profile::normalize_skin(&skin, female);
        let clothing = if !self.simulation.naked_spawn()
            && self.simulation.catalog().blocks.contains_key(&203)
        {
            sc_world::clothing::State::starter_for(skin, id as u32)
        } else {
            sc_world::clothing::State::new(id as u32)
        };
        let mut inventory = if self.simulation.survival() {
            Inventory::default()
        } else {
            Inventory::creative()
        };
        if self.simulation.world_rules().is_some()
            && self.mode() <= sc_world::world_rules::Mode::Survival
            && self.simulation.catalog().blocks.contains_key(&162)
        {
            inventory.add_slot(1, 162, 1);
        }
        crate::simulation::entities::PlayerSpawn {
            id,
            name,
            female,
            skin: skin.into(),
            token,
            position: self.simulation.spawn_point(),
            inventory,
            clothing,
        }
    }

    pub fn new_actor(&self, id: PlayerId, name: String) -> Result<Actor, String> {
        let spawn = self.new_player_spawn(id, name, false, String::new(), token()?);
        let (mut actor, _) = crate::simulation::entities::PlayerBundle::born(
            spawn,
            self.tick(),
            self.simulation.seed(),
        )
        .into_record()?;
        actor.body = None;
        Ok(actor)
    }
    pub fn join(
        &mut self,
        name: String,
        resume: Option<&str>,
    ) -> Result<(PlayerId, String), String> {
        self.join_with_profile(name, resume, false, false, String::new())
    }

    pub fn join_with_profile(
        &mut self,
        name: String,
        resume: Option<&str>,
        update_name: bool,
        female: bool,
        skin: String,
    ) -> Result<(PlayerId, String), String> {
        let max_players = self.simulation.world_rules().map_or(
            sc_world::server_management::DEFAULT_MAX_ONLINE_PLAYERS,
            |rules| rules.max_players,
        );
        if self.simulation.connected().len() >= usize::from(max_players)
            || (resume.is_none()
                && self.simulation.player_count() >= usize::from(MAX_ONLINE_PLAYERS_LIMIT))
        {
            return Err("Server is full".into());
        }
        let name = name.trim();
        if !sc_world::server_management::valid_name(name) {
            return Err("Invalid player name".into());
        }
        let id = if let Some(resume) = resume {
            self.resume_player(resume)
                .ok_or("Invalid resume credential")?
        } else {
            if self.online.is_some() {
                self.check_character_name(name, None)?;
            }
            let id = player_counter(self.simulation.player_ids().next_back(), self.online.as_ref());
            if !HUMAN_IDS.contains(&id) {
                return Err("Player identity exhausted".into());
            }
            let mut spawn =
                self.new_player_spawn(id, name.to_owned(), female, skin, token()?);
            spawn.position = self.simulation.free_spawn()?;
            self.simulation
                .spawn_new_player(spawn, self.simulation.seed())?;
            if self.protocols.range {
                self.equip_range_player(id)?;
            }
            if let Some(online) = &mut self.online {
                online.next_player = id + 1;
            }
            id
        };
        let rename = update_name
            && resume.is_some()
            && self.online.is_some()
            && self
                .player(id)
                .is_some_and(|player| player.view.name != name);
        if rename {
            self.check_character_name(name, Some(id))?;
        }
        if !self.simulation.set_player_connected(id, true)? {
            return Err("Player is already connected".into());
        }
        self.adopt_hotbar(id)?;
        self.control_connection(id, crate::simulation::controls::Connection::Joined)?;
        if rename {
            self.simulation.rename_player(id, name.into())?;
        }
        let token = self.player(id).ok_or("Unknown player")?.token.clone();
        self.simulation.request_save(true);
        Ok((id, token))
    }
    pub fn resume_player(&self, token: &str) -> Option<PlayerId> {
        let token = sc_world::server_management::normalize_token(token)?;
        self.player_entries()
            .find_map(|(id, actor)| (*actor.token == token).then_some(id))
    }

    fn spawn_command(
        &mut self,
        parts: &[&str],
        position: [f32; 3],
        yaw: f32,
    ) -> Result<String, String> {
        if !matches!(parts.len(), 1 | 4) {
            return Err("Usage: /spawn <template> [dx dy dz]".into());
        }
        let template = parts[0];
        if template != "villager" && !self
            .simulation
            .catalog()
            .creatures
            .bodies
            .contains_key(template)
        {
            return Err(format!("Unknown creature template '{template}'"));
        }
        let offset = if let [_, x, y, z] = parts {
            let parse = |s: &str, axis| {
                s.parse::<f32>().map_err(|_| format!("Invalid d{axis} offset"))
            };
            let delta = Vec3::new(parse(x, 'x')?, parse(y, 'y')?, parse(z, 'z')?);
            if !delta.is_finite() || delta.abs().max_element() > 128. {
                return Err("Spawn offset must be finite and within 128 blocks".into());
            }
            delta
        } else {
            sc_world::creatures::motion::Rotation::yaw(yaw).forward() * 3.0
        };
        let pos = Vec3::from_array(position) + offset;
        if !pos.is_finite() {
            return Err("Spawn position must be finite".into());
        }
        let cell = pos.floor().as_ivec3();
        self.simulation.terrain_mut().ensure(key(cell));
        if template == "villager" {
            let id = self.simulation.spawn_villager(pos)?;
            return Ok(format!("Spawned villager #{id}"));
        }
        let spawned_id = self.simulation.spawn_creature_from_template(
            self.simulation.seed(),
            template,
            pos,
            yaw,
            0.,
        )?;
        Ok(format!("Spawned {template} #{spawned_id}"))
    }

    pub fn send_chat(
        &mut self,
        id: PlayerId,
        target: Option<String>,
        raw_text: String,
    ) -> Result<(), String> {
        let now = self.tick() as f64 * f64::from(DT);
        if let Err(send_reject) = self.chat_limiters.entry(id).or_default().allow(now) {
            return Err(if send_reject {
                "chat:rate_limit"
            } else {
                "chat:rate_limit_silent"
            }
            .into());
        }
        let text = sc_world::chat::validate_text(&raw_text)?;
        let player = self.player(id).ok_or("Unknown player")?;
        let sender_name = player.view.name.clone();
        let skin =
            sc_world::player_profile::normalize_skin(player.view.skin, player.view.female)
                .to_owned();
        let mut words = text.split_whitespace();
        if target.is_none() && let Some(command @ ("/spawn" | "/kit")) = words.next() {
            if self.mode() != sc_world::world_rules::Mode::Creative {
                return Err("Action requires Creative mode".into());
            }
            let args: Vec<_> = words.collect();
            let event = match (command, args.as_slice()) {
                ("/kit", [name]) => ServerMessage::Notification(
                    self.give_kit(id, name)?,
                ),
                ("/kit", _) => return Err("Usage: /kit <name>".into()),
                _ => ServerMessage::Chat {
                    sender: id,
                    sender_name,
                    skin,
                    scope: ChatScope::Global,
                    text: self.spawn_command(&args, player.view.position, player.view.yaw)?,
                },
            };
            self.simulation.request_save(true);
            self.simulation.outbox_mut().push((id, event));
            return Ok(());
        }
        match target {
            None => {
                let event = ServerMessage::Chat {
                    sender: id,
                    sender_name,
                    skin,
                    scope: ChatScope::Global,
                    text,
                };
                let targets = self.simulation.connected().clone();
                self.simulation
                    .outbox_mut()
                    .extend(targets.into_iter().map(|peer| (peer, event.clone())));
            }
            Some(target_name) => {
                let target_name = target_name.trim();
                if !sc_world::server_management::valid_name(target_name) {
                    return Err("chat:invalid_target".into());
                }
                let normalized = target_name.to_lowercase();
                let mut matches = self
                    .simulation
                    .connected()
                    .iter()
                    .copied()
                    .filter_map(|peer| {
                        let player = self.player(peer)?;
                        (player.view.name.to_lowercase() == normalized)
                            .then(|| (peer, player.view.name.clone()))
                    });
                let Some((to, to_name)) = matches.next() else {
                    return Err("chat:player_not_found".into());
                };
                if matches.next().is_some() {
                    return Err("chat:ambiguous_target".into());
                }
                if to == id {
                    return Err("chat:self_whisper".into());
                }
                let event = ServerMessage::Chat {
                    sender: id,
                    sender_name,
                    skin,
                    scope: ChatScope::Whisper { to, to_name },
                    text,
                };
                let outbox = self.simulation.outbox_mut();
                outbox.push((id, event.clone()));
                outbox.push((to, event));
            }
        }
        Ok(())
    }

    pub fn save_summary(&self) -> Option<SaveSummary> {
        let file = fs::metadata(&self.storage.save).ok()?;
        if !file.is_file() {
            return None;
        }
        let saved = file.modified().ok()?;
        let regions = self.simulation.terrain().storage().index.bytes();
        Some(SaveSummary::new(file.len().saturating_add(regions), saved))
    }

    pub fn online_info(&self, managed: bool) -> WorldInfo {
        let mut rules = self.rules();
        rules.read_seasons(&self.simulation.time().calendar);
        rules.join_access = self.join_policy().access();
        let world_id = self.online.as_ref().map_or(self.world_id, |online| online.id);
        WorldInfo {
            id: world_id,
            rules,
            seed: self.simulation.seed_text(),
            save: self.save_summary(),
            players: self.simulation.connected().len(),
            character: None,
            managed,
            mods: self
                .active_mods
                .iter()
                .map(sc_world::mods::LoadedMod::summary)
                .collect(),
        }
    }

    pub fn character(&self, token: &str) -> Option<sc_world::server_management::CharacterSummary> {
        let id = self.resume_player(token)?;
        Some(
            self.player(id)?
                .summary(self.simulation.connected().contains(&id)),
        )
    }

    pub fn characters(&self) -> Vec<sc_world::server_management::CharacterSummary> {
        self.player_entries()
            .map(|(id, actor)| actor.summary(self.simulation.connected().contains(&id)))
            .collect()
    }

    fn check_character_name(&self, name: &str, except: Option<PlayerId>) -> Result<(), String> {
        check_character_name(
            name,
            except,
            self.player_entries()
                .map(|(id, actor)| (id, actor.view.name.as_str())),
        )
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn ensure_identity(&mut self) -> Result<&mut Identity, String> {
        ensure_identity(
            &mut self.online,
            self.world_id,
            self.simulation.player_ids().next_back(),
        )
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn apply_join_policy(
        &mut self,
        access: sc_world::server_management::JoinAccess,
        password: Option<&str>,
    ) -> Result<(), String> {
        let identity = self.ensure_identity()?;
        let updated = JoinPolicy::from_update(&identity.join_policy, access, password)?;
        let effective_access = updated.access();
        identity.join_policy = updated;
        let mut rules = self.rules();
        rules.join_access = effective_access;
        self.simulation.set_world_rules(Some(rules))?;
        if let Some(mut settings) = self.simulation.world_settings().cloned() {
            settings.join_access = effective_access;
            self.simulation.set_world_settings(Some(settings));
        }
        Ok(())
    }

    pub fn join_policy(&self) -> &JoinPolicy {
        if let Some(online) = &self.online {
            return &online.join_policy;
        }
        let rules = self.simulation.world_rules();
        if rules.is_none_or(|r| r.join_access.is_allowed()) {
            &JoinPolicy::Allowed
        } else {
            &JoinPolicy::NotAllowed
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn edit_character(
        &mut self,
        token: &str,
        name: String,
        female: bool,
        skin: String,
    ) -> Result<(), String> {
        let id = self
            .resume_player(token)
            .ok_or("Invalid resume credential")?;
        let name = name.trim();
        self.check_character_name(name, Some(id))?;
        let (prev_name, prev_female, prev_skin) = self.simulation.update_player_profile(
            id,
            name.into(),
            female,
            sc_world::player_profile::normalize_skin(&skin, female).into(),
        )?;
        if let Err(error) = self.save() {
            let _ = self
                .simulation
                .update_player_profile(id, prev_name, prev_female, prev_skin);
            return Err(error);
        }
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn delete_character(&mut self, token: &str) -> Result<PlayerId, String> {
        let id = self
            .resume_player(token)
            .ok_or("Invalid resume credential")?;
        self.delete_character_by_id(id)?;
        Ok(id)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn delete_character_by_id(&mut self, id: PlayerId) -> Result<(), String> {
        if !HUMAN_IDS.contains(&id) {
            return Err("Unknown player".into());
        }
        if self.simulation.connected().contains(&id) {
            return Err("ui-server-character-connected".into());
        }
        let actor = self.player(id).ok_or("Unknown player")?.saved();
        let owner = self.local_owner;
        self.local_owner = owner.filter(|&owner| owner != id);
        let cabinet = self.protocols.cabinets.iter().position(|c| c.owner == id);
        if let Some(i) = cabinet {
            self.protocols.cabinets[i].owner = 0;
        }
        self.simulation.remove_player(id);
        if let Err(error) = self.save() {
            if let Some(i) = cabinet {
                self.protocols.cabinets[i].owner = id;
            }
            self.local_owner = owner;
            self.simulation.restore_removed_player(actor)?;
            return Err(error);
        }
        self.chat_limiters.remove(&id);
        Ok(())
    }
    pub fn disconnect(&mut self, id: PlayerId) {
        self.protocols.loading.remove(&id);
        self.cancel_weapon(id);
        self.remove_creature_attacker(BodyId::Player(id));
        if let Err(error) = self.simulation.set_player_connected(id, false) {
            self.simulation_error.get_or_insert(error);
        }
        self.simulation.body_space_mut().remove(BodyId::Player(id));
        if let Err(error) =
            self.control_connection(id, crate::simulation::controls::Connection::Left)
        {
            self.simulation_error = Some(error);
        }
        self.simulation.request_save(true);
    }
    pub fn command(
        &mut self,
        id: PlayerId,
        sequence: u64,
        tick: u64,
        intent: Intent,
    ) -> Result<(), String> {
        let accepted = self.admit_command(id, sequence, tick, intent)?;
        if accepted.cancel_weapon {
            self.cancel_weapon(id);
        }
        let crate::simulation::controls::Action::Dispatch(intent) = accepted.action else {
            return Ok(());
        };
        if intent.is_creative_command() {
            if self.mode() != sc_world::world_rules::Mode::Creative {
                return Err("Action requires Creative mode".into());
            }
            if let Some(error) = &self.simulation_error {
                return Err(error.clone());
            }
        }
        if matches!(intent, Intent::Choke) {
            if self.simulation_error.is_none()
                && let Err(error) = self.simulation.choke_player(id)
            {
                self.simulation_error = Some(error);
            }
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
        if let Intent::Chat { target, text } = intent {
            return self.send_chat(id, target, text);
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
        if let Some(operation) = crate::inventory_server::operation(&intent) {
            return self.inventory_command(id, operation);
        }
        match intent {
            Intent::Input(_) => unreachable!("input is applied by ECS admission"),
            Intent::ProtocolCore(action) => return self.protocol_action(id, action),
            Intent::ContainerMove { .. } => unreachable!(),
            Intent::EditSign { target, expected, text } => {
                if !sc_world::electric_parameter::sign(target.value) || !text.valid() {
                    return Err("sign:invalid".into());
                }
                self.simulation.check_block_parameter(&crate::simulation::interactions::ParameterEdit {
                    player: id, target: &target, parameter: Parameter::Sign,
                })?;
                let terrain = self.simulation.terrain_mut();
                if terrain.signs.get(&target.cell).unwrap_or(&Default::default()) != expected.as_ref() {
                    return Err("sign:changed".into());
                }
                if text.is_empty() {
                    terrain.signs.remove(&target.cell);
                } else {
                    terrain.signs.insert(target.cell, *text);
                }
                self.simulation.request_save(true);
            }
            Intent::ReadProgram { target } => {
                let data = self.read_program(id, &target)?;
                self.simulation.outbox_mut().push((id, ServerMessage::Program { target, data }));
            }
            Intent::EditProgram { target, expected, data } => {
                return self.edit_program(id, target, expected, data);
            }
            Intent::EditDispenser { target, action } => {
                self.simulation
                    .validate_bench(id, &target, self.simulation.survival())?;
                let cell = IVec3::from_array(target.cell);
                let value = self.simulation.terrain().value(cell);
                let mut settings =
                    sc_world::chest::Dispenser::read(value).ok_or("dispenser:invalid")?;
                match action {
                    DispenserAction::Dispense => settings.shoot = false,
                    DispenserAction::Shoot => settings.shoot = true,
                    DispenserAction::ToggleDrops => {
                        settings.accepts_drops = !settings.accepts_drops
                    }
                }
                let next = settings.apply(value);
                if next != value {
                    self.edit(cell, next);
                    self.simulation.request_save(true);
                }
            }
            Intent::EditVoltage { target, level } => {
                return self.edit_parameter(id, target, Parameter::Scalar(Kind::Voltage, level));
            }
            Intent::EditDelay { target, delay } => {
                return self.edit_parameter(id, target, Parameter::Scalar(Kind::Delay, delay));
            }
            Intent::EditPiston { target, settings } => {
                return self.edit_parameter(id, target, Parameter::Piston(settings));
            }
            Intent::Equip { .. }
            | Intent::Drop { .. }
            | Intent::InventoryMove { .. }
            | Intent::DetachAttachment { .. }
            | Intent::CrossbowDraw { .. }
            | Intent::CreativePage { .. }
            | Intent::CreativeMove { .. }
            | Intent::ClothingMove { .. }
            | Intent::CloseCrafting => unreachable!("inventory handled by ECS transaction"),
            Intent::Save => self.simulation.request_save(true),
            Intent::CycleTime => return self.simulation.cycle_period(id),
            Intent::SummonLightning => return self.summon_lightning(id),
            Intent::TogglePrecipitation => {
                return self
                    .simulation
                    .toggle_weather(id, WeatherEffect::Precipitation);
            }
            Intent::ToggleFog => return self.simulation.toggle_weather(id, WeatherEffect::Fog),
            Intent::ExtensionCommand(action) => return self.simulation.trigger(&action, id),
            Intent::Respawn
            | Intent::Sleep
            | Intent::WakeUp
            | Intent::InspectStats
            | Intent::Choke
            | Intent::Chat { .. } => unreachable!(),
            Intent::HotbarSize { .. } | Intent::WorldDrop { .. } => unreachable!(),
        }
        Ok(())
    }
    fn edit_parameter(
        &mut self,
        id: PlayerId,
        target: EditTarget,
        parameter: Parameter,
    ) -> Result<(), String> {
        match target {
            EditTarget::Item { slot, expected } => self.inventory_command(
                id,
                crate::simulation::inventories::Operation::Parameter {
                    slot: usize::from(slot),
                    expected,
                    parameter,
                },
            ),
            EditTarget::Block(target) => self.simulation.edit_block_parameter(
                self.tick_rules(),
                self.loose_enabled(),
                crate::simulation::interactions::ParameterEdit {
                    player: id,
                    target: &target,
                    parameter,
                },
                &mut self.simulation_error,
            ),
        }
    }
    pub fn add_chest(
        &mut self,
        p: IVec3,
    ) -> Result<bevy::prelude::Mut<'_, sc_world::chest::Chest>, String> {
        self.simulation.ensure_chest(p, self.simulation.seed())
    }
    pub fn interact_player(&mut self, player: PlayerId) -> Result<bool, String> {
        self.simulation.run_world_interaction(
            self.tick_rules(),
            player,
            self.loose_enabled(),
            self.simulation.friendly_fire(),
        )
    }

    pub fn destroy(&mut self, p: IVec3, value: u32) {
        self.simulation.terrain_mut().ensure(key(p));
        if let Err(error) = self.simulation.destroy_terrain(p, value, 0) {
            self.simulation_error = Some(error);
            return;
        }
        for cell in self.flush_spread_writes() {
            self.update_shapes(cell);
        }
        self.process_block_updates();
    }
    pub fn edit(&mut self, p: IVec3, value: u32) {
        if self.simulation.stage_terrain_edit(p, value) {
            self.publish_direct_edit(p);
        }
    }
    pub fn publish_direct_edit(&mut self, p: IVec3) {
        let rules = self.tick_rules();
        let loose_enabled = self.loose_enabled();
        self.simulation
            .publish_direct_edit(rules, p, loose_enabled, &mut self.simulation_error);
    }
    pub fn update_shapes(&mut self, cell: IVec3) {
        let rules = self.tick_rules();
        let loose_enabled = self.loose_enabled();
        self.simulation.update_terrain_shapes(
            rules,
            cell,
            loose_enabled,
            &mut self.simulation_error,
        );
    }

    pub fn flush_spread_writes(&mut self) -> Vec<IVec3> {
        let rules = self.tick_rules();
        let loose_enabled = self.loose_enabled();
        self.simulation
            .flush_terrain_changes(rules, loose_enabled, &mut self.simulation_error)
    }

    pub fn chunk_delta(
        &self,
        k: IVec2,
        base_revision: u64,
        target_revision: u64,
    ) -> Option<Vec<(u32, u32)>> {
        self.simulation
            .chunk_delta(k, base_revision, target_revision)
    }
    pub fn local_chunk(&mut self, k: IVec2) -> (u64, sc_world::terrain::Chunk) {
        self.simulation.terrain_mut().ensure(k);
        let revision = self
            .simulation
            .chunk_revisions()
            .get(&k)
            .copied()
            .unwrap_or(0);
        let chunk = self.simulation.terrain().chunks[&k].clone();
        (revision, chunk)
    }
    pub fn pause_statistics(
        &self,
        id: PlayerId,
        request: u64,
        offset: usize,
    ) -> Option<ServerMessage> {
        let owner = self.player(id)?;
        let settings = self.simulation.world_settings();
        let calendar = &self.simulation.time().calendar;
        let terrain = self.simulation.terrain();
        let continent = terrain.continent();
        Some(
            owner.pause_statistics(request, offset, || sc_world::player_statistics::World {
                terrain: settings.map_or(if terrain.flat { 2 } else { 0 }, |settings| {
                    settings.terrain
                }),
                environment: settings.map_or(0, |settings| settings.environment),
                sea_level: continent.sea_level,
                temperature: continent.temperature,
                humidity: continent.humidity,
                biome: continent.biome,
                changing_seasons: calendar.changing,
                year_days: calendar.year_days,
            }),
        )
    }

    pub fn snapshot(&self, id: PlayerId) -> ServerMessage {
        let Some(owner) = self.player(id) else {
            return ServerMessage::Error("Unknown snapshot player".into());
        };
        let center = Vec3::from_array(owner.view.position);
        let near = |position: [f32; 3]| {
            center.distance_squared(Vec3::from_array(position)) <= 128f32.powi(2)
        };
        let tick = self.tick();
        let you = PlayerMotion::from(&owner.network_view(tick, false));
        ServerMessage::Snapshot {
            protocols: self.protocol_view(center),
            movement: owner
                .body
                .as_ref()
                .filter(|_| owner.simulated_frame > 0 && you.riding.is_none())
                .map(|body| MovementFrame {
                    body: body.clone(),
                    motion: body.motion.clone(),
                    frame: owner.simulated_frame,
                    input_frame: owner.consumed_input_frame,
                    speed: owner.level_factors(self.mode() as u8).speed,
                    allow_flight: !self.simulation.survival(),
                }),
            game_time: self.simulation.time().calendar.game_time,
            tick,
            elapsed: self.simulation.time().elapsed,
            revision: self.revision(),
            you,
            others: crate::simulation::players::active(&self.simulation.world)
                .filter(|&(other, _)| other != id)
                .filter_map(|(other, _)| {
                    let player = self.player(other)?;
                    if !near(player.view.position) {
                        return None;
                    }
                    Some(player.remote_view(tick))
                })
                .collect(),
        }
    }

    pub fn nearby_creatures(&self, center: Vec3) -> Vec<(f32, CreatureView)> {
        self.simulation
            .creatures()
            .filter_map(|a| {
                let dist_sq = center.distance_squared(Vec3::from_array(a.view.position));
                (dist_sq <= 128f32.powi(2)).then(|| (dist_sq, a.view.owned()))
            })
            .collect()
    }

    pub fn world_entities(&self, center: Vec3) -> ServerMessage {
        let limit = 128f32.powi(2);
        let fuses = self
            .simulation
            .fuses()
            .into_iter()
            .map(|f| f.cell)
            .filter(|&cell| {
                center.distance_squared(IVec3::from_array(cell).as_vec3() + Vec3::splat(0.5))
                    <= limit
            })
            .collect();
        let trails = self
            .simulation
            .projectiles()
            .filter_map(|p| {
                let trail = p.trail.as_ref().filter(|t| !t.stopped)?;
                (center.distance_squared(Vec3::from_array(trail.position)) <= limit).then_some(
                    sc_world::protocol::TrailView {
                        id: p.id,
                        position: trail.position,
                        size: trail.size,
                    },
                )
            })
            .collect();
        ServerMessage::WorldEntities {
            burning: self.burning_views(center),
            thermometers: self.meter_views(center.to_array()),
            fuses,
            trails,
        }
    }

    pub fn local_entities(&self, center: Vec3) -> ServerMessage {
        let near = |position: [f32; 3]| {
            center.distance_squared(Vec3::from_array(position)) <= 128f32.powi(2)
        };
        ServerMessage::LocalEntities {
            pickables: self
                .simulation
                .pickables()
                .filter(|p| near(p.position))
                .cloned()
                .collect(),
            projectiles: self
                .simulation
                .projectiles()
                .filter(|p| near(p.position))
                .cloned()
                .collect(),
        }
    }

    pub fn nearby_pickables(&self, center: Vec3) -> Vec<(f32, &sc_world::pickables::Pickable)> {
        let limit = sc_world::protocol::entity::PICKABLE_RADIUS.powi(2);
        self.simulation
            .pickables()
            .filter_map(|p| {
                let dist_sq = center.distance_squared(Vec3::from_array(p.position));
                (dist_sq <= limit).then_some((dist_sq, p))
            })
            .collect()
    }

    pub fn nearby_projectiles(&self, center: Vec3) -> Vec<&sc_world::projectiles::Projectile> {
        let limit = sc_world::protocol::entity::PROJECTILE_RADIUS.powi(2);
        self.simulation
            .projectiles()
            .filter(|p| {
                !p.no_chunk && center.distance_squared(Vec3::from_array(p.position)) <= limit
            })
            .collect()
    }

    pub fn player_inventory(&self, id: PlayerId) -> Option<ServerMessage> {
        let owner = self.player(id)?;
        let view = owner.network_view(self.tick(), true);
        Some(ServerMessage::PlayerInventory {
            inventory: view.inventory,
            personal_crafting: view.personal_crafting,
            clothes: view.clothes,
        })
    }

    pub fn compass_target(&self, owner: &crate::simulation::players::Read<'_>) -> [f32; 2] {
        self.simulation.terrain().compass_target(
            Vec3::from_array(owner.view.position),
            owner.personal_spawn.unwrap_or_else(|| self.simulation.spawn_point()),
        )
    }

    pub fn player_status(&self, id: PlayerId) -> Option<ServerMessage> {
        let owner = self.player(id)?;
        let view = owner.network_view(self.tick(), false);
        Some(ServerMessage::PlayerStatus {
            signs: self.simulation.terrain().nearby_signs(Vec3::from_array(view.position)),
            compass_target: self.compass_target(&owner),
            name: view.name,
            female: view.female,
            skin: view.skin,
            level: view.level,
            life: view.life,
            vitals: view.vitals,
            metabolism: view.metabolism,
            sickness: view.sickness,
            sleep: view.sleep,
            stats: self.stats_view(id),
            lightning_strikes: view.lightning_strikes,
        })
    }

    pub fn world_state(&self) -> ServerMessage {
        ServerMessage::WorldState {
            rules: self.rules(),
            weather: self.simulation.time().weather_view(),
            environment: self
                .simulation
                .time()
                .calendar
                .view(self.simulation.time().elapsed),
            lightning: self.simulation.storm().shown.clone(),
        }
    }

    pub fn container_state(&self, id: PlayerId) -> Option<ServerMessage> {
        let owner = self.player(id)?;
        Some(ServerMessage::ContainerState {
            workbench: owner.open_bench.and_then(|cell| {
                self.simulation.table(&cell).map(|table| BenchView {
                    target: BenchTarget {
                        cell,
                        identity: table.identity,
                    },
                    table: table.clone(),
                })
            }),
            furnace: owner.open_bench.and_then(|cell| {
                self.simulation.furnace(&cell).map(|furnace| FurnaceView {
                    target: BenchTarget {
                        cell,
                        identity: furnace.identity,
                    },
                    furnace: furnace.clone(),
                })
            }),
            chest: owner.open_bench.and_then(|cell| {
                self.simulation.chest(&cell).map(|chest| ChestView {
                    target: BenchTarget {
                        cell,
                        identity: chest.identity,
                    },
                    chest: chest.clone(),
                })
            }),
        })
    }
    fn stored(&self, regions: Index) -> Stored {
        let time = self.simulation.time();
        Stored {
            version: SAVE_VERSION,
            moving_blocks: self.simulation.saved_moving(),
            natural: self
                .simulation
                .population_state()
                .as_ref()
                .map(sc_world::natural_population::State::save),
            electric_memory: self.simulation.circuit().state.persistent.save(),
            programs: self.simulation.circuit().state.programs.iter()
                .map(|(&cell, data)| (cell, data.clone())).collect(),
            item_programs: self.simulation.circuit().item_programs.clone(),
            world_settings: self.simulation.world_settings().cloned(),
            world_rules: self.simulation.world_rules().cloned(),
            mods: self
                .active_mods
                .iter()
                .map(sc_world::mods::LoadedMod::saved_mod)
                .collect(),
            source: self.storage.source.clone(),
            online: self.online.clone(),
            world_id: self.world_id,
            combat: self.simulation.combat_state().clone(),
            weather: time.weather.clone(),
            lightning: self.simulation.storm().clone(),
            calendar: time.calendar.clone(),
            seed: self.simulation.seed(),
            flat: self.simulation.flat(),
            survival: self.simulation.survival(),
            tick: self.tick(),
            elapsed: time.elapsed,
            pending_rot_minutes: time.elapsed_minutes().saturating_sub(time.rot_step),
            revision: self.revision(),
            spawn: self.simulation.spawn_point(),
            magnets: self.simulation.terrain().magnets.clone(),
            cabinets: self.protocols.cabinets.clone(),
            signs: self.simulation.terrain().signs.iter()
                .map(|(&cell, text)| (cell, text.clone())).collect(),
            regions,
            next_creature: self.simulation.next_creature(),
            local_owner: self.local_owner,
            body_space: self.simulation.body_space().clone(),
            fluids: self.simulation.fluid_samples().clone(),
            spread: self.simulation.spread_state().clone(),
            pickables: self.simulation.pickable_snapshot(),
            blast: self.simulation.saved_blast(),
            meters: self.simulation.saved_meters(),
            chests: self
                .simulation
                .chests()
                .map(|(&p, c)| (p, c.saved()))
                .collect(),
            tables: self
                .simulation
                .tables()
                .map(|(&p, t)| (p, t.clone()))
                .collect(),
            furnaces: self
                .simulation
                .furnaces()
                .map(|(&p, f)| (p, f.save()))
                .collect(),
            pending_explosions: self.simulation.deferred_blasts().to_vec(),
            loaded_chunks: {
                let mut chunks: Vec<_> = self
                    .simulation
                    .terrain()
                    .chunks
                    .keys()
                    .map(IVec2::to_array)
                    .collect();
                chunks.sort_unstable();
                chunks
            },
            players: self.simulation.saved_players(),
            villagers: self.simulation.saved_villagers(),
            population: self.simulation.world.resource::<crate::simulation::villagers::Population>().clone(),
            creatures: self
                .creatures()
                .map(|resident| {
                    let mut creature = resident.saved();
                    creature.view.pose = None;
                    let stubborn_end_time = creature
                        .navigation
                        .as_ref()
                        .and_then(|n| n.steed.as_ref())
                        .map(|s| s.stubborn_end_time)
                        .filter(|&end| end > 0.);
                    StoredCreature {
                        creature,
                        stubborn_end_time,
                    }
                })
                .collect(),
        }
    }
    pub fn save(&self) -> Result<(), String> {
        if self.simulation.player_action_active() {
            return Err("Cannot save during an unfinished player action".into());
        }
        if let Some(error) =
            self.simulation_error
                .as_ref()
                .or(self.simulation.terrain().storage_error.as_ref())
        {
            return Err(format!("Simulation failed; save preserved: {error}"));
        }
        #[cfg(not(target_arch = "wasm32"))]
        return self.save_native(&self.storage.save, true);
        #[cfg(target_arch = "wasm32")]
        {
            #[cfg(feature = "web-preview")]
            sc_core::web_bridge::request_save();
            Ok(())
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn save_native(&self, path: &std::path::Path, commit: bool) -> Result<(), String> {
        let mut terrain = self.simulation.terrain().storage();
        terrain.bind(&self.storage.save)?;
        let regions = terrain.stage()?;
        if let Err(error) = sc_core::save::write_atomic(path, &self.stored(regions.clone())) {
            terrain.remove_unused(&regions, &terrain.index, &Index::default());
            return Err(error);
        }
        region_store::sync_directory(path.parent().ok_or("Missing save directory")?)?;
        if commit {
            let retired = std::mem::replace(&mut terrain.index, regions);
            terrain.pending.clear();
            self.prune_regions(&terrain, &retired);
        }
        Ok(())
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn prune_regions(&self, terrain: &region_store::Store, retired: &Index) {
        if !terrain.index.retires_file_from(retired) {
            return;
        }
        #[derive(Deserialize)]
        struct Baseline {
            regions: Index,
        }
        let path = self.storage.save.with_extension("adventure-restart.json");
        let baseline = match fs::File::open(path) {
            Ok(file) => serde_json::from_reader::<_, Baseline>(std::io::BufReader::new(file))
                .ok()
                .map(|b| b.regions),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(Index::default()),
            Err(_) => None,
        };
        if let Some(baseline) = baseline {
            terrain.remove_unused(retired, &terrain.index, &baseline);
        }
    }
    pub fn ensure_adventure_snapshot(&mut self) -> Result<(), String> {
        if self.mode() != sc_world::world_rules::Mode::Adventure {
            return Ok(());
        }
        let path = self.storage.save.with_extension("adventure-restart.json");
        if let Some(source) = &self.storage.source {
            let backup = self.storage.save.with_extension("adventure-restart-source");
            if !backup.exists() {
                if path.exists() {
                    return Err("Adventure snapshot source is missing".into());
                }
                sc_world::world_rules::freeze_source(source, &backup)?;
            }
            self.simulation.terrain_mut().source =
                Some(SourceWorld::open(&backup).map_err(|e| e.to_string())?);
        }
        if !path.exists() {
            // Runtime holds the exclusive world lock. Never replace the baseline on restart.
            #[cfg(not(target_arch = "wasm32"))]
            self.save_native(&path, false)?;
        }
        Ok(())
    }
    pub fn restart_adventure(&mut self) -> Result<(), String> {
        self.simulation.set_restart_requested(false);
        #[cfg(not(target_arch = "wasm32"))]
        let bytes = fs::read(self.storage.save.with_extension("adventure-restart.json"))
            .map_err(|e| format!("Adventure snapshot: {e}"))?;
        #[cfg(target_arch = "wasm32")]
        let bytes = self
            .adventure_baseline
            .as_deref()
            .ok_or("Adventure snapshot is missing")?;
        let mut saved: Stored =
            serde_json::from_slice(bytes.as_ref()).map_err(|e| e.to_string())?;
        if self.mode() != sc_world::world_rules::Mode::Adventure
            || saved
                .world_rules
                .as_ref()
                .is_none_or(|rules| rules.mode != sc_world::world_rules::Mode::Adventure)
        {
            return Err("Adventure snapshot rules mismatch".into());
        }
        if let Some(current_rules) = self.simulation.world_rules() {
            if let Some(saved_rules) = saved.world_rules.as_mut() {
                saved_rules.balance = current_rules.balance.clone();
                saved_rules.live_terrain = current_rules.live_terrain;
            }
            if let Some(saved_settings) = saved.world_settings.as_mut() {
                saved_settings.balance = current_rules.balance.clone();
                saved_settings.live_terrain = current_rules.live_terrain;
            }
        }
        saved.players.retain(|&id, actor| {
            if saved.villagers.contains_key(&id) { return true; }
            let Some(current) = self
                .player(id)
                .filter(|player| player.token == &actor.token)
            else {
                return false;
            };
            actor.view.female = current.view.female;
            current.view.skin.clone_into(&mut actor.view.skin);
            true
        });
        saved.online = self.online.clone();
        saved.world_id = self.world_id;
        let mut catalog = self.simulation.catalog().clone();
        if !self.active_mods.is_empty() {
            let mod_creatures: BTreeSet<&str> = self
                .active_mods
                .iter()
                .flat_map(|m| m.creatures.iter().map(|c| c.name.as_str()))
                .collect();
            let retained: Vec<_> = catalog
                .creatures
                .extra()
                .iter()
                .filter(|c| !mod_creatures.contains(c.name.as_str()))
                .cloned()
                .collect();
            catalog.creatures = catalog.creatures.base().extend(&retained)?;
        }
        let mut fresh = Self::restore(
            self.launch_config(),
            catalog,
            Some(saved),
            true,
        )?;
        fresh.local_owner = self.local_owner;
        fresh.chat_limiters = self.chat_limiters.clone();
        fresh.simulation.set_tick(self.tick());
        let revision = self
            .revision()
            .checked_add(1)
            .ok_or("World revision exhausted")?;
        fresh.simulation.set_revision(revision);
        // Transport identities and sequence acknowledgements outlive a world restoration.
        // Bodies, inventories, clocks, edits, containers and RNGs come from the snapshot.
        for (id, previous) in self.player_entries() {
            if fresh.player(id).is_none() {
                let mut spawn = fresh.new_player_spawn(
                    id,
                    previous.view.name.clone(),
                    previous.view.female,
                    previous.view.skin.to_string(),
                    previous.token.clone(),
                );
                spawn.position = fresh.simulation.free_spawn()?;
                fresh
                    .simulation
                    .spawn_new_player(spawn, fresh.simulation.seed())?;
            }
            fresh.simulation.restore_transport_identity(
                id,
                previous.view.name,
                previous.token,
                previous.view.acknowledged,
            )?;
            if self.simulation.connected().contains(&id) {
                fresh.simulation.set_player_connected(id, true)?;
            }
        }
        // Hotbar adoption mutably borrows the authority; retain this ID snapshot.
        let connected: Vec<_> = fresh.simulation.connected().iter().copied().collect();
        for id in connected {
            fresh.adopt_hotbar(id)?;
        }
        fresh.simulation.reidentify_stores(revision);
        fresh.simulation.reindex_chunk_revisions();
        fresh.save()?;
        #[cfg(not(target_arch = "wasm32"))]
        fresh.prune_regions(
            &fresh.simulation.terrain().storage(),
            &self.simulation.terrain().storage().index,
        );
        #[cfg(target_arch = "wasm32")]
        {
            fresh.adventure_baseline = self.adventure_baseline.take();
        }
        *self = fresh;
        Ok(())
    }

    pub fn body(&self, id: BodyId) -> Option<&Body> {
        match id {
            BodyId::Player(id) => self.player(id)?.body.as_ref(),
            BodyId::Creature(id) => self.creatures().find(|a| a.view.id == id)?.body.as_ref(),
        }
    }
}

#[cfg(test)]
#[path = "eggs_authority_tests.rs"]
mod eggs_tests;



#[cfg(test)]
#[path = "interaction_authority_tests.rs"]
mod interaction_tests;

#[cfg(test)]
#[path = "chat_tests.rs"]
mod chat_tests;
