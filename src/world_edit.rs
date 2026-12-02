//! Offline authority administration. The draft is an optimistic, private file
//! revision; both writes and interrupted-operation recovery require its lease.
use super::{Config, Core, Stored};
use crate::{
    catalog::Catalog,
    server::WorldLock,
    world_rules::{Mode, Rules},
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};
#[derive(Clone)]
pub struct Draft {
    path: PathBuf,
    before: String,
    pub rules: Rules,
    pub seed: String,
}
impl Draft {
    pub(crate) fn path(&self) -> &Path {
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
struct Transaction {
    version: u8,
    before: String,
    after: String,
    snapshot: Snapshot,
}
fn parse(bytes: &str) -> Result<Stored, String> {
    serde_json::from_str(bytes).map_err(|e| e.to_string())
}
fn validate(path: &Path, saved: Stored, catalog: &Catalog) -> Result<Core, String> {
    Core::restore(
        Config {
            natural_spawning: true,
            seed: saved.seed,
            flat: saved.flat,
            survival: saved.survival,
            source: saved.source.clone(),
            save: path.into(),
            legacy: None,
        },
        catalog.clone(),
        Some(saved),
    )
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
    let current = fs::read_to_string(path).map_err(|e| e.to_string())?;
    if current != transaction.before && current != transaction.after {
        return Err("World changed outside its pending edit transaction".into());
    }
    let after = parse(&transaction.after)?;
    if !(2..=15).contains(&after.version) {
        return Err("Unsupported edited save version".into());
    }
    // Imported terrain snapshot-directory replacement needs a separate storage
    // transaction; keep that boundary closed rather than use an old baseline.
    if transaction.snapshot != Snapshot::Keep
        && path.with_extension("adventure-restart-source").exists()
    {
        return Err("Imported world snapshots cannot be changed yet".into());
    }
    validate(path, after, catalog)?;
    let snapshot = path.with_extension("adventure-restart.json");
    if transaction.snapshot == Snapshot::ReplaceAfter {
        crate::save::write_bytes_atomic(&snapshot, transaction.after.as_bytes())?;
    }
    if current != transaction.after {
        crate::save::write_bytes_atomic(path, transaction.after.as_bytes())?;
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
pub fn read(path: &Path, lease: &WorldLock, catalog: &Catalog) -> Result<Draft, String> {
    recover(path, lease, catalog)?;
    let before = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let core = validate(path, parse(&before)?, catalog)?;
    Ok(Draft {
        path: path.into(),
        before,
        rules: core.rules(),
        seed: core.world_settings.as_ref().map_or_else(
            || core.config.seed.to_string(),
            |settings| String::from_utf16_lossy(&settings.seed.0),
        ),
    })
}
pub fn apply(
    draft: &Draft,
    mut rules: Rules,
    lease: &WorldLock,
    catalog: &Catalog,
) -> Result<(), String> {
    recover(&draft.path, lease, catalog)?;
    let before = fs::read_to_string(&draft.path).map_err(|e| e.to_string())?;
    if before != draft.before {
        return Err("World changed since these properties were opened".into());
    }
    let mut saved = parse(&before)?;
    let core = validate(&draft.path, parse(&before)?, catalog)?;
    let original = core.rules();
    if !crate::world_rules::valid_name(&rules.name)
        || rules.original_serialization_version != original.original_serialization_version
    {
        return Err("Invalid world properties".into());
    }
    if original.mode == Mode::Cruel && rules.mode != Mode::Cruel {
        return Err("Cruel mode cannot be changed".into());
    }
    if rules == original {
        return Ok(());
    }
    if saved
        .players
        .values()
        .any(|actor| !actor.view.inventory.overflow.is_empty())
    {
        return Err("Open and save this legacy world before changing its properties".into());
    }
    let reset = !matches!(rules.mode, Mode::Creative | Mode::Adventure);
    if reset {
        if saved.flat {
            return Err("Changing the mode of a flat world is not available yet".into());
        }
        rules.adventure_respawn = true;
        rules.survival_mechanics = true;
        if let Some(calendar) = &mut saved.calendar {
            calendar.mode = 0;
        }
        if let Some(weather) = &mut saved.weather {
            weather.enabled = true;
        }
        if let Some(lightning) = &mut saved.lightning {
            lightning.living = true;
        }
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
            // Legacy creative saves were normalized this way by Core::restore.
            if !saved.survival && !actor.view.inventory.creative {
                actor.view.inventory.enable_creative();
            }
            crate::inventory_modes::select(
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
        if reset {
            settings.reset_non_creative(Some(&original_settings));
        }
    }
    saved.world_rules = Some(rules);
    // Administration preserves newer subsystem state verbatim. Never downgrade
    // its format merely because inventories/settings also need an older feature.
    saved.version = saved
        .version
        .max(if saved.creatures.iter().any(|a| a.udder.is_some()) {
            9
        } else if saved.electric_memory.is_some() {
            8
        } else if saved.players.values().any(|a| {
            a.sleep.is_some()
                || a.fatigue.is_some()
                || a.personal_spawn.is_some()
                || a.sleep_statistics.went != 0
                || a.sleep_statistics.slept != 0.
        }) {
            7
        } else if saved
            .players
            .values()
            .any(|actor| actor.inactive_inventory.is_some())
        {
            6
        } else if saved.world_settings.is_some() {
            5
        } else {
            saved.version.max(4)
        });
    let after = serde_json::to_string(&saved).map_err(|e| e.to_string())?;
    validate(&draft.path, parse(&after)?, catalog)?;
    let journal = draft.path.with_extension("world-edit.json");
    crate::save::write_atomic(
        &journal,
        &Transaction {
            version: 1,
            before,
            after,
            snapshot,
        },
    )?;
    recover(&draft.path, lease, catalog)
}
