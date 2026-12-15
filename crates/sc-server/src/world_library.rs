//! Authority-side world storage service. No UI, device events or localization.
//! A lease is acquired before reading and moves unchanged into the ServerApp.
use sc_sim::authority::{Config, Core, edit::{self, Edit, PlayerEdit}};
use sc_world::{
    catalog::Catalog,
    world_browser::Settings,
};
use crate::server::WorldLock;
use serde::Deserialize;
use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

pub const MAX_WORLDS: usize = 30;
pub use sc_sim::authority::edit::Draft;
#[derive(Clone)]
pub struct Library {
    pub root: PathBuf,
}
#[derive(Clone, Debug)]
#[cfg_attr(
    all(target_arch = "wasm32", feature = "web-preview"),
    derive(serde::Serialize, serde::Deserialize)
)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub mode: sc_world::world_rules::Mode,
    pub saved: SystemTime,
    pub bytes: u64,
    pub has_owner: bool,
    pub error: Option<String>,
}
impl Entry {
    pub fn from_save(path: PathBuf, saved: SystemTime, bytes: u64, data: &[u8]) -> Self {
        let mut entry = Self {
            name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            path,
            mode: sc_world::world_rules::Mode::Survival,
            saved,
            bytes,
            has_owner: false,
            error: None,
        };
        let header = (|| -> Result<Header, String> {
            let header: Header = serde_json::from_slice(data).map_err(|e| e.to_string())?;
            sc_sim::authority::validate_save_version(header.version)?;
            header.regions.validate()?;
            if let Some(settings) = &header.world_settings {
                settings.validate_saved(header.world_rules.as_ref().ok_or("Missing world rules")?)?;
            }
            Ok(header)
        })();
        match header {
            Ok(header) => {
                let rules = header
                    .world_rules
                    .unwrap_or_else(|| sc_world::world_rules::Rules::legacy(header.survival));
                if !rules.name.is_empty() {
                    entry.name = rules.name;
                }
                entry.mode = rules.mode;
                entry.has_owner = header
                    .local_owner
                    .is_some_and(|id| header.players.contains_key(&id));
                entry.bytes = entry.bytes.saturating_add(header.regions.bytes());
            }
            Err(error) => entry.error = Some(error),
        }
        entry
    }
    pub fn sort(entries: &mut [Self]) {
        entries.sort_by(|a, b| b.saved.cmp(&a.saved).then_with(|| a.path.cmp(&b.path)));
    }
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    pub fn browser(path: &str, modified: f64, bytes: f64, data: &str) -> Self {
        Self::from_save(
            path.into(),
            SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(modified.max(0.) as u64),
            bytes as u64,
            data.as_bytes(),
        )
    }
}
#[derive(Deserialize)]
struct Header {
    version: u32,
    #[serde(default)]
    regions: sc_world::region_store::Index,
    survival: bool,
    #[serde(default)]
    world_rules: Option<sc_world::world_rules::Rules>,
    #[serde(default)]
    world_settings: Option<Settings>,
    local_owner: Option<sc_world::protocol::PlayerId>,
    players: std::collections::BTreeMap<sc_world::protocol::PlayerId, serde::de::IgnoredAny>,
}
impl Library {
    fn save_paths(&self) -> Result<Vec<PathBuf>, String> {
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
        Ok(paths)
    }
    /// Read-only: visiting an empty library must not create a save directory.
    pub fn list(&self) -> Result<Vec<Entry>, String> {
        let mut entries = Vec::new();
        for path in self.save_paths()? {
            let metadata = fs::metadata(&path).map_err(|e| e.to_string())?;
            let saved = metadata.modified().map_err(|e| e.to_string())?;
            let size = metadata.len();
            let data = fs::read(&path);
            let mut entry =
                Entry::from_save(path, saved, size, data.as_deref().unwrap_or_default());
            if let Err(error) = data {
                entry.error = Some(error.to_string());
            }
            entries.push(entry);
        }
        Entry::sort(&mut entries);
        Ok(entries)
    }
    pub fn create(
        &self,
        settings: Settings,
        join_password: Option<&str>,
        catalog: Catalog,
        elapsed_millis: u64,
    ) -> Result<(Core, WorldLock), String> {
        let (settings, config) = new_config(settings, elapsed_millis)?;
        // Serialize directory allocation across launchers as well as world writes.
        let _library_lock = WorldLock::acquire(&self.root.join("world-library"))?;
        if self.save_paths()?.len() >= MAX_WORLDS {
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
        let join_access = settings.join_access;
        let mut core = initialize(Config { save, ..config }, settings, catalog)?;
        #[cfg(not(target_arch = "wasm32"))]
        core.apply_join_policy(join_access, join_password)?;
        #[cfg(target_arch = "wasm32")]
        let _ = (join_access, join_password);
        core.save()?;
        Ok((core, lease))
    }
    pub fn load(&self, path: &Path, catalog: Catalog) -> Result<(Core, WorldLock), String> {
        let expected = self.resolve(path)?;
        let lease = WorldLock::acquire(&expected)?;
        sc_sim::authority::edit::recover(&expected, &lease, &catalog)?;
        let config = sc_sim::world_extensions::saved_config(&expected)?;
        Ok((Core::open(config, catalog)?, lease))
    }
    pub fn properties(&self, path: &Path, catalog: &Catalog) -> Result<Draft, String> {
        let expected = self.resolve(path)?;
        let lease = WorldLock::acquire(&expected)?;
        edit::read(&expected, &lease, catalog)
    }
    pub fn apply_properties(
        &self,
        draft: &Draft,
        rules: sc_world::world_rules::Rules,
        join_password: Option<&str>,
        catalog: &Catalog,
    ) -> Result<(), String> {
        let expected = self.resolve(draft.path())?;
        let lease = WorldLock::acquire(&expected)?;
        edit::apply(draft, Edit::World(rules), join_password, &lease, catalog)
    }
    pub fn apply_player(
        &self,
        draft: &Draft,
        edit: PlayerEdit,
        catalog: &Catalog,
    ) -> Result<Draft, String> {
        let expected = self.resolve(draft.path())?;
        let lease = WorldLock::acquire(&expected)?;
        edit::apply(draft, Edit::Player(edit), None, &lease, catalog)?;
        edit::read(&expected, &lease, catalog)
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
            .save_paths()?
            .into_iter()
            .any(|path| path.canonicalize().is_ok_and(|p| p == expected));
        if !listed {
            return Err("World is not in this library".into());
        }
        Ok(expected)
    }
}

pub fn new_config(
    mut settings: Settings,
    elapsed_millis: u64,
) -> Result<(Settings, Config), String> {
    settings.setup_players();
    let rules = settings.validate_supported()?;
    sc_world::extensions::require_installed(&rules.extensions)?;
    if !sc_world::world_browser::NEW_MODES.contains(&settings.mode) {
        return Err("Mode unavailable for a new world".into());
    }
    let config = Config {
        natural_spawning: true,
        seed: settings.generator_seed(elapsed_millis),
        flat: false,
        survival: settings.mode != 0,
        save: PathBuf::new(),
        source: None,
    };
    Ok((settings, config))
}

pub fn initialize(
    config: Config,
    settings: Settings,
    catalog: Catalog,
) -> Result<Core, String> {
    let mut core = Core::new_world(config, catalog)?;
    core.apply_initial_rules(settings.rules()?)?;
    core.simulation.set_world_settings(Some(settings));
    Ok(core)
}
