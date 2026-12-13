//! Offline authority administration. The draft is an optimistic, private file
//! revision; both writes and interrupted-operation recovery require its lease.
use super::Stored;
#[cfg(not(target_arch = "wasm32"))]
use super::{Config, Core};
use sc_world::{
    catalog::Catalog,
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
    pub player: Option<(String, bool, String)>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlayerEdit {
    Rename(sc_world::protocol::PlayerId, String),
    Update {
        name: String,
        female: bool,
        skin: String,
    },
    Delete,
}
impl Draft {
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
    world_rules: Option<Rules>,
    world_settings: Option<sc_world::world_browser::Settings>,
    players: std::collections::BTreeMap<sc_world::protocol::PlayerId, PlayerHeader>,
}
#[derive(Deserialize)]
struct PlayerHeader {
    view: PlayerViewHeader,
}
#[derive(Deserialize)]
struct PlayerViewHeader {
    name: String,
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
        settings.validate_supported()?;
        if settings.rules()? != rules {
            return Err("Saved world settings/rules mismatch".into());
        }
    }
    let seed = world_settings.map_or_else(
        || seed.to_string(),
        |settings| String::from_utf16_lossy(&settings.seed.0),
    );
    Ok((rules, seed))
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
    let (rules, seed) = validate_metadata(
        header.version,
        &header.regions,
        header.source.as_deref(),
        header.seed,
        header.survival,
        header.world_rules.as_ref(),
        header.world_settings.as_ref(),
    )?;
    let player = header.players.into_values().next().map(|actor| {
        let skin =
            sc_core::player_profile::normalize_skin(&actor.view.skin, actor.view.female).into();
        (actor.view.name, actor.view.female, skin)
    });
    Ok(Draft {
        path: path.into(),
        before,
        rules,
        seed,
        player,
    })
}
pub fn apply(
    draft: &Draft,
    rules: Rules,
    player: Option<PlayerEdit>,
    join_password: Option<&str>,
    lease: &WorldLock,
    catalog: &Catalog,
) -> Result<(), String> {
    recover(&draft.path, lease, catalog)?;
    let before = fs::read_to_string(&draft.path).map_err(|e| e.to_string())?;
    if let Some(transaction) = prepare(draft, rules, player, join_password, before, catalog)? {
        let journal = draft.path.with_extension("world-edit.json");
        sc_core::save::write_atomic(&journal, &transaction)?;
        commit_transaction(&draft.path, lease, &journal, &transaction, || Ok(()))?;
    }
    Ok(())
}
pub fn prepare(
    draft: &Draft,
    mut rules: Rules,
    player: Option<PlayerEdit>,
    join_password: Option<&str>,
    before: String,
    catalog: &Catalog,
) -> Result<Option<Transaction>, String> {
    if before != draft.before {
        return Err("World changed since these properties were opened".into());
    }
    let mut saved = parse(&before)?;
    let (original, _) = validate(&draft.path, parse(&before)?, catalog)?;
    if !sc_world::world_rules::valid_name(&rules.name)
        || rules.original_serialization_version != original.original_serialization_version
    {
        return Err("Invalid world properties".into());
    }
    if original.mode == Mode::Cruel && rules.mode != Mode::Cruel {
        return Err("Cruel mode cannot be changed".into());
    }
    let join_password = join_password.filter(|p| !p.is_empty());
    if rules == original && player.is_none() && join_password.is_none() {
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
        let original_settings = settings.clone();
        settings.name = rules.name.as_str().into();
        settings.mode = rules.mode as u8;
        settings.respawn = rules.adventure_respawn;
        settings.mechanics = rules.survival_mechanics;
        settings.friendly_fire = rules.friendly_fire;
        settings.join_access = rules.join_access;
        if reset {
            settings.reset_non_creative(Some(&original_settings));
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    if rules.join_access != original.join_access || join_password.is_some() {
        let next = saved
            .players
            .keys()
            .next_back()
            .copied()
            .unwrap_or(0)
            .saturating_add(1);
        let online = match &mut saved.online {
            Some(online) => online,
            None => saved
                .online
                .insert(sc_world::server_management::Identity::create(None, next)?),
        };
        online.join_policy = sc_world::server_management::JoinPolicy::from_update(
            &online.join_policy,
            rules.join_access,
            join_password,
        )?;
    }
    match player {
        Some(PlayerEdit::Rename(id, name)) => {
            saved
                .players
                .get_mut(&id)
                .ok_or("Unknown player")?
                .view
                .name = name;
        }
        Some(PlayerEdit::Update { name, female, skin }) => {
            let actor = saved.players.values_mut().next().ok_or("Unknown player")?;
            actor.view.name = name;
            actor.view.female = female;
            actor.view.skin = sc_core::player_profile::normalize_skin(&skin, female).to_string();
        }
        Some(PlayerEdit::Delete) => {
            saved.players.clear();
        }
        None => {}
    }
    saved.world_rules = Some(rules);
    let after = serde_json::to_string(&saved).map_err(|e| e.to_string())?;
    validate(&draft.path, parse(&after)?, catalog)?;
    Ok(Some(Transaction {
        version: 1,
        before,
        after,
        snapshot,
    }))
}
