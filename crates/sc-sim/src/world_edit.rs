//! Offline authority administration. The draft is an optimistic, private file
//! revision; both writes and interrupted-operation recovery require its lease.
use super::Stored;
#[cfg(not(target_arch = "wasm32"))]
use super::{Config, Core};
use sc_world::{
    catalog::Catalog,
    protocol::PlayerId,
    server_management::{CharacterSummary, Identity},
    world_rules::{Mode, Rules},
};
use sc_core::save::WorldLock;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};
#[derive(Clone)]
#[cfg_attr(
    all(target_arch = "wasm32", feature = "web-preview"),
    derive(Serialize, Deserialize)
)]
pub struct Draft {
    path: PathBuf,
    before: String,
    pub rules: Rules,
    pub seed: String,
    #[cfg_attr(
        all(target_arch = "wasm32", feature = "web-preview"),
        serde(default)
    )]
    pub mods: Vec<sc_world::mods::SavedMod>,
    pub local_owner: Option<PlayerId>,
    pub characters: Vec<CharacterSummary>,
    pub character_tokens: std::collections::BTreeMap<PlayerId, String>,
}
#[derive(Serialize, Deserialize)]
pub enum Edit {
    World(Rules),
    Player(PlayerEdit),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayerEdit {
    Update {
        id: PlayerId,
        name: String,
        female: bool,
        skin: String,
    },
    Delete(PlayerId),
}
impl Draft {
    pub fn owner(&self) -> Option<&CharacterSummary> {
        let id = self.local_owner?;
        self.characters.iter().find(|actor| actor.id == id)
    }

    pub fn token(&self, id: PlayerId) -> Option<&str> {
        self.character_tokens.get(&id).map(String::as_str)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
enum Snapshot {
    Keep,
    ReplaceAfter,
    Delete,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transaction {
    version: u8,
    before: String,
    after: String,
    snapshot: Snapshot,
}
#[derive(Deserialize)]
struct DraftHeader {
    version: u32,
    regions: sc_world::region_store::Index,
    source: Option<PathBuf>,
    seed: u32,
    survival: bool,
    calendar: sc_world::calendar::State,
    world_rules: Option<Rules>,
    world_settings: Option<sc_world::world_browser::Settings>,
    #[serde(default)]
    mods: Vec<sc_world::mods::SavedMod>,
    local_owner: Option<PlayerId>,
    players: std::collections::BTreeMap<PlayerId, PlayerHeader>,
}
#[derive(Deserialize)]
struct PlayerHeader {
    view: PlayerViewHeader,
    statistics: StatisticsHeader,
    token: String,
}
#[derive(Deserialize)]
struct StatisticsHeader {
    respawns: u64,
}
#[derive(Deserialize)]
struct PlayerViewHeader {
    name: String,
    level: f32,
    #[serde(default)]
    female: bool,
    #[serde(default)]
    skin: String,
}
fn parse(bytes: &str) -> Result<Stored, String> {
    serde_json::from_str(bytes).map_err(|e| e.to_string())
}
fn validate_metadata(
    version: u32,
    regions: &sc_world::region_store::Index,
    source: Option<&Path>,
    seed: u32,
    survival: bool,
    world_rules: Option<&Rules>,
    world_settings: Option<&sc_world::world_browser::Settings>,
) -> Result<(Rules, String), String> {
    super::validate_save_version(version)?;
    regions.validate()?;
    #[cfg(target_arch = "wasm32")]
    if source.is_some() {
        return Err("此存档依赖原版地形文件，请用桌面版打开。".into());
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = source;
    if world_rules.is_some_and(|r| !r.valid() || (r.mode != Mode::Creative) != survival) {
        return Err("Saved mode/inventory mismatch".into());
    }
    let rules = world_rules
        .cloned()
        .unwrap_or_else(|| Rules::legacy(survival));
    if let Some(settings) = world_settings {
        settings.validate_saved(&rules)?;
    }
    Ok((rules, crate::simulation::seed_text(world_settings, seed)))
}
#[cfg(not(target_arch = "wasm32"))]
fn validate(path: &Path, saved: Stored, catalog: &Catalog) -> Result<(Rules, String), String> {
    let core = Core::restore(
        Config {
            natural_spawning: true,
            seed: saved.seed,
            flat: saved.flat,
            survival: saved.survival,
            source: saved.source.clone(),
            save: path.into(),
        },
        catalog.clone(),
        Some(saved),
        false,
    )?;
    Ok((core.rules(), core.simulation.seed_text()))
}

#[cfg(target_arch = "wasm32")]
fn validate(_: &Path, saved: Stored, _: &Catalog) -> Result<(Rules, String), String> {
    validate_metadata(
        saved.version,
        &saved.regions,
        saved.source.as_deref(),
        saved.seed,
        saved.survival,
        saved.world_rules.as_ref(),
        saved.world_settings.as_ref(),
    )
}
fn commit_transaction(
    path: &Path,
    lease: &WorldLock,
    journal: &Path,
    transaction: &Transaction,
    verify_after: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    lease.verify(path)?;
    let current = fs::read_to_string(path).map_err(|e| e.to_string())?;
    if current != transaction.before && current != transaction.after {
        return Err("World changed outside its pending edit transaction".into());
    }
    // Imported terrain snapshot-directory replacement needs a separate storage
    // transaction; keep that boundary closed rather than use an old baseline.
    if transaction.snapshot != Snapshot::Keep
        && path.with_extension("adventure-restart-source").exists()
    {
        return Err("Imported world snapshots cannot be changed yet".into());
    }
    verify_after()?;
    let snapshot = path.with_extension("adventure-restart.json");
    if transaction.snapshot == Snapshot::ReplaceAfter {
        sc_core::save::write_bytes_atomic(&snapshot, transaction.after.as_bytes())?;
    }
    if current != transaction.after {
        sc_core::save::write_bytes_atomic(path, transaction.after.as_bytes())?;
    }
    if transaction.snapshot == Snapshot::Delete {
        match fs::remove_file(&snapshot) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    fs::remove_file(journal).map_err(|e| e.to_string())
}
pub fn recover(path: &Path, lease: &WorldLock, catalog: &Catalog) -> Result<(), String> {
    lease.verify(path)?;
    let journal = path.with_extension("world-edit.json");
    let bytes = match fs::read(&journal) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.to_string()),
    };
    let transaction: Transaction = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if transaction.version != 1 {
        return Err("Unsupported world edit transaction".into());
    }
    commit_transaction(path, lease, &journal, &transaction, || {
        validate(path, parse(&transaction.after)?, catalog).map(|_| ())
    })
}
pub fn read(path: &Path, lease: &WorldLock, catalog: &Catalog) -> Result<Draft, String> {
    recover(path, lease, catalog)?;
    let before = fs::read_to_string(path).map_err(|e| e.to_string())?;
    draft(path, before, catalog)
}
pub fn draft(path: &Path, before: String, _: &Catalog) -> Result<Draft, String> {
    let header: DraftHeader = serde_json::from_str(&before).map_err(|e| e.to_string())?;
    let (mut rules, seed) = validate_metadata(
        header.version,
        &header.regions,
        header.source.as_deref(),
        header.seed,
        header.survival,
        header.world_rules.as_ref(),
        header.world_settings.as_ref(),
    )?;
    rules.read_seasons(&header.calendar);
    let mut character_tokens = std::collections::BTreeMap::new();
    let characters = header
        .players
        .into_iter()
        .map(|(id, actor)| {
            character_tokens.insert(id, actor.token);
            let view = actor.view;
            CharacterSummary {
                id,
                name: view.name,
                female: view.female,
                skin: sc_core::player_profile::normalize_skin(&view.skin, view.female).into(),
                level: view.level,
                respawns: actor.statistics.respawns,
                online: false,
            }
        })
        .collect();
    Ok(Draft {
        path: path.into(),
        before,
        rules,
        seed,
        mods: header.mods,
        local_owner: header.local_owner,
        characters,
        character_tokens,
    })
}
pub fn apply(
    draft: &Draft,
    edit: Edit,
    join_password: Option<&str>,
    lease: &WorldLock,
    catalog: &Catalog,
) -> Result<(), String> {
    recover(&draft.path, lease, catalog)?;
    let before = fs::read_to_string(&draft.path).map_err(|e| e.to_string())?;
    if let Some(transaction) = prepare(draft, edit, join_password, before, catalog)? {
        let journal = draft.path.with_extension("world-edit.json");
        sc_core::save::write_atomic(&journal, &transaction)?;
        commit_transaction(&draft.path, lease, &journal, &transaction, || Ok(()))?;
    }
    Ok(())
}
fn identity(saved: &mut Stored) -> Result<&mut Identity, String> {
    let next = saved
        .players
        .keys()
        .next_back()
        .copied()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or("Player identity exhausted")?;
    Ok(match &mut saved.online {
        Some(online) => {
            online.next_player = online.next_player.max(next);
            online
        }
        slot @ None => slot.insert(Identity::with_id(saved.world_id, next)?),
    })
}

fn edit_player(saved: &mut Stored, edit: PlayerEdit) -> Result<(), String> {
    match edit {
        PlayerEdit::Update {
            id,
            name,
            female,
            skin,
        } => {
            let name = name.trim();
            super::check_character_name(
                name,
                Some(id),
                saved
                    .players
                    .iter()
                    .map(|(&id, actor)| (id, actor.view.name.as_str())),
            )?;
            let actor = saved.players.get_mut(&id).ok_or("Unknown player")?;
            name.clone_into(&mut actor.view.name);
            actor.view.female = female;
            actor.view.skin = sc_core::player_profile::normalize_skin(&skin, female).into();
        }
        PlayerEdit::Delete(id) => {
            identity(saved)?;
            saved.players.remove(&id).ok_or("Unknown player")?;
            saved.local_owner = saved.local_owner.filter(|&owner| owner != id);
        }
    }
    Ok(())
}

pub fn prepare(
    draft: &Draft,
    edit: Edit,
    join_password: Option<&str>,
    before: String,
    catalog: &Catalog,
) -> Result<Option<Transaction>, String> {
    if before != draft.before {
        return Err("World changed since these properties were opened".into());
    }
    let mut saved = parse(&before)?;
    let snapshot = match edit {
        Edit::Player(edit) => {
            edit_player(&mut saved, edit)?;
            Snapshot::Keep
        }
        Edit::World(rules) => {
            let Some(snapshot) = edit_rules(draft, &mut saved, rules, join_password, catalog)?
            else {
                return Ok(None);
            };
            snapshot
        }
    };
    let after = serde_json::to_string(&saved).map_err(|e| e.to_string())?;
    validate(&draft.path, parse(&after)?, catalog)?;
    Ok(Some(Transaction {
        version: 1,
        before,
        after,
        snapshot,
    }))
}

fn edit_rules(
    draft: &Draft,
    saved: &mut Stored,
    mut rules: Rules,
    join_password: Option<&str>,
    catalog: &Catalog,
) -> Result<Option<Snapshot>, String> {
    let (mut original, _) = validate(&draft.path, parse(&draft.before)?, catalog)?;
    rules.check_continent(original.continent)?;
    original.read_seasons(&saved.calendar);
    if rules.year != original.year
        || rules.year_days != original.year_days
        || rules.changing_seasons != original.changing_seasons
    {
        if original.mode != Mode::Creative || rules.mode != Mode::Creative {
            return Err("Season changes require a creative world".into());
        }
        if !rules.valid_seasons()
            || (rules.year != original.year && rules.year > sc_world::calendar::MAX_YEAR)
        {
            return Err("Invalid season settings".into());
        }
        saved.calendar.apply_seasons(&rules);
    }
    if !rules.valid_terrain()
        || !sc_world::world_rules::valid_name(&rules.name)
        || !sc_world::server_management::valid_max_players(rules.max_players)
        || rules.original_serialization_version != original.original_serialization_version
    {
        return Err("Invalid world properties".into());
    }
    sc_world::extensions::validate_edit(&original.extensions, &rules.extensions)?;
    if original.mode == Mode::Cruel && rules.mode != Mode::Cruel {
        return Err("Cruel mode cannot be changed".into());
    }
    let join_password = join_password.filter(|p| !p.is_empty());
    if rules == original && join_password.is_none() {
        return Ok(None);
    }
    let reset = !matches!(rules.mode, Mode::Creative | Mode::Adventure);
    if reset {
        if saved.flat {
            return Err("Changing the mode of a flat world is not available yet".into());
        }
        rules.adventure_respawn = true;
        rules.survival_mechanics = true;
        saved.calendar.mode = 0;
        saved.weather.enabled = true;
        saved.lightning.living = true;
    }
    let snapshot = if original.mode == rules.mode {
        Snapshot::Keep
    } else if rules.mode == Mode::Adventure {
        Snapshot::ReplaceAfter
    } else {
        Snapshot::Delete
    };
    if snapshot != Snapshot::Keep
        && (saved.source.is_some() && snapshot == Snapshot::ReplaceAfter
            || draft
                .path
                .with_extension("adventure-restart-source")
                .exists())
    {
        return Err("Imported world snapshots cannot be changed yet".into());
    }
    let creative = rules.mode == Mode::Creative;
    if saved.survival == creative {
        for actor in saved.players.values_mut() {
            sc_world::inventory_modes::select(
                &mut actor.view.inventory,
                &mut actor.view.selected,
                &mut actor.inactive_inventory,
                creative,
            )?;
        }
    }
    saved.survival = !creative;
    if let Some(settings) = &mut saved.world_settings {
        *settings = sc_world::world_browser::Settings::from_rules(&rules, std::mem::take(&mut settings.seed));
    }
    #[cfg(not(target_arch = "wasm32"))]
    if rules.join_access != original.join_access || join_password.is_some() {
        let online = identity(saved)?;
        online.join_policy = sc_world::server_management::JoinPolicy::from_update(
            &online.join_policy,
            rules.join_access,
            join_password,
        )?;
    }
    saved.world_rules = Some(rules);
    Ok(Some(snapshot))
}
