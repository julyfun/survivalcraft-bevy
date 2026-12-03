//! Authority-side world storage service. No UI, device events or localization.
//! A lease is acquired before reading and moves unchanged into the ServerApp.
use crate::{
    authority::{Config, Core},
    catalog::Catalog,
    server::WorldLock,
    world_browser::Settings,
};
use serde::Deserialize;
use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

pub const MAX_WORLDS: usize = 30;
pub use crate::authority::edit::Draft;
#[derive(Clone)]
pub struct Library {
    pub root: PathBuf,
}
#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub mode: crate::world_rules::Mode,
    pub saved: SystemTime,
    pub bytes: u64,
    pub players: usize,
    pub error: Option<String>,
}
#[derive(Deserialize)]
struct Header {
    version: u32,
    survival: bool,
    #[serde(default)]
    world_rules: Option<crate::world_rules::Rules>,
    #[serde(default)]
    world_settings: Option<Settings>,
    players: serde_json::Map<String, serde_json::Value>,
}
impl Library {
    /// Read-only: visiting an empty library must not create a save directory.
    pub fn list(&self) -> Result<Vec<Entry>, String> {
        let mut paths = Vec::new();
        let children = match fs::read_dir(&self.root) {
            Ok(v) => v,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.to_string()),
        };
        for child in children {
            let child = child.map_err(|e| e.to_string())?;
            if child.file_type().map_err(|e| e.to_string())?.is_file()
                && child
                    .file_name()
                    .to_string_lossy()
                    .ends_with(".server.json")
            {
                paths.push(child.path());
            }
        }
        let worlds = self.root.join("Worlds");
        match fs::read_dir(&worlds) {
            Ok(children) => {
                for child in children {
                    let child = child.map_err(|e| e.to_string())?;
                    if child.file_type().map_err(|e| e.to_string())?.is_dir() {
                        let path = child.path().join("world.server.json");
                        if path.is_file() {
                            paths.push(path);
                        }
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
        let mut entries = Vec::new();
        for path in paths {
            let metadata = fs::metadata(&path).map_err(|e| e.to_string())?;
            let mut entry = Entry {
                name: path
                    .file_name()
                    .ok_or("World path has no file name")?
                    .to_string_lossy()
                    .into_owned(),
                path: path.clone(),
                mode: crate::world_rules::Mode::Survival,
                saved: metadata.modified().map_err(|e| e.to_string())?,
                bytes: metadata.len(),
                players: 0,
                error: None,
            };
            let header = (|| -> Result<Header, String> {
                let header: Header =
                    serde_json::from_slice(&fs::read(&path).map_err(|e| e.to_string())?)
                        .map_err(|e| e.to_string())?;
                if !(2..=15).contains(&header.version) {
                    return Err("Unsupported save version".into());
                }
                if (header.version == 5 && header.world_settings.is_none())
                    || (header.version < 5 && header.world_settings.is_some())
                {
                    return Err("World settings/version mismatch".into());
                }
                if let Some(settings) = &header.world_settings {
                    settings.validate_supported()?;
                    if header.version < 5 || Some(settings.rules()?) != header.world_rules {
                        return Err("World settings/rules mismatch".into());
                    }
                }
                Ok(header)
            })();
            match header {
                Ok(header) => {
                    let rules = header
                        .world_rules
                        .unwrap_or_else(|| crate::world_rules::Rules::legacy(header.survival));
                    if !rules.name.is_empty() {
                        entry.name = rules.name;
                    }
                    entry.mode = rules.mode;
                    entry.players = header.players.len();
                }
                Err(error) => entry.error = Some(error),
            }
            entries.push(entry);
        }
        entries.sort_by(|a, b| b.saved.cmp(&a.saved).then_with(|| a.path.cmp(&b.path)));
        Ok(entries)
    }
    pub fn create(
        &self,
        mut settings: Settings,
        catalog: Catalog,
        elapsed_millis: u64,
    ) -> Result<(Core, WorldLock), String> {
        settings.setup_players();
        settings.validate_supported()?;
        if !crate::world_browser::NEW_MODES.contains(&settings.mode) {
            return Err("Mode unavailable for a new world".into());
        }
        // Serialize directory allocation across launchers as well as world writes.
        let _library_lock = WorldLock::acquire(&self.root.join("world-library"))?;
        if self.list()?.len() >= MAX_WORLDS {
            return Err("World limit reached".into());
        }
        let worlds = self.root.join("Worlds");
        fs::create_dir_all(&worlds).map_err(|e| e.to_string())?;
        let mut allocated = None;
        for index in 0..1000 {
            let directory = worlds.join(if index == 0 {
                "World".into()
            } else {
                format!("World{index}")
            });
            match fs::create_dir(&directory) {
                Ok(()) => {
                    allocated = Some(directory);
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        let save = allocated
            .ok_or("No available world directory")?
            .join("world.server.json");
        let lease = WorldLock::acquire(&save)?;
        let mut core = Core::open(
            Config {
                natural_spawning: true,
                seed: settings.generator_seed(elapsed_millis),
                flat: false,
                survival: settings.mode != 0,
                save,
                legacy: None,
                source: None,
            },
            catalog,
        )?;
        core.apply_initial_rules(settings.rules()?)?;
        core.world_settings = Some(settings);
        core.save()?;
        Ok((core, lease))
    }
    pub fn load(&self, path: &Path, catalog: Catalog) -> Result<(Core, WorldLock), String> {
        let expected = self.resolve(path)?;
        let lease = WorldLock::acquire(&expected)?;
        crate::authority::edit::recover(&expected, &lease, &catalog)?;
        let config = crate::world_rules::saved_config(&expected)?;
        Ok((Core::open(config, catalog)?, lease))
    }
    pub fn properties(&self, path: &Path, catalog: &Catalog) -> Result<Draft, String> {
        let expected = self.resolve(path)?;
        let lease = WorldLock::acquire(&expected)?;
        crate::authority::edit::read(&expected, &lease, catalog)
    }
    pub fn apply_properties(
        &self,
        draft: &Draft,
        rules: crate::world_rules::Rules,
        catalog: &Catalog,
    ) -> Result<(), String> {
        let expected = self.resolve(draft.path())?;
        let lease = WorldLock::acquire(&expected)?;
        crate::authority::edit::apply(draft, rules, &lease, catalog)
    }
    pub fn delete(&self, entry: &Entry) -> Result<(), String> {
        self.resolve(&entry.path)?;
        crate::world_delete::delete(&self.root, entry)
    }
    fn resolve(&self, path: &Path) -> Result<PathBuf, String> {
        // Only paths actually listed by this library are eligible. Never fall back
        // to creating a replacement world if a selected save disappears.
        let expected = path.canonicalize().map_err(|e| e.to_string())?;
        let root = self.root.canonicalize().map_err(|e| e.to_string())?;
        if !expected.starts_with(root) {
            return Err("World is outside this library".into());
        }
        let listed = self
            .list()?
            .into_iter()
            .any(|entry| entry.path.canonicalize().ok().as_ref() == Some(&expected));
        if !listed {
            return Err("World is not in this library".into());
        }
        Ok(expected)
    }
}
