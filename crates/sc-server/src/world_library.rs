//! Authority-side world storage service. No UI, device events or localization.
//! A lease is acquired before reading and moves unchanged into the ServerApp.
use sc_sim::authority::{Config, Core, edit::{self, Edit, PlayerEdit}};
use sc_world::{
    catalog::Catalog,
    server_management::{JoinAccess, SaveSummary},
    world_browser::Settings,
    world_rules::{Mode, Rules},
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
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, Deserialize)]
pub enum EntryError {
    UnsupportedVersion(u32),
    Unreadable(String),
}

fn fallback_name(path: &Path) -> String {
    if path.ends_with("world.server.json")
        && let Some(dir) = path.parent()
        && dir.parent().is_some_and(|root| root.ends_with("Worlds"))
        && let Some(name) = dir.file_name()
    {
        return name.to_string_lossy().into_owned();
    }
    let file = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
    file.strip_suffix(".server.json").unwrap_or(&file).to_owned()
}

#[derive(Clone, Debug)]
#[cfg_attr(
    all(target_arch = "wasm32", feature = "web-preview"),
    derive(serde::Serialize, serde::Deserialize)
)]
pub struct Entry {
    #[cfg_attr(all(target_arch = "wasm32", feature = "web-preview"), serde(skip))]
    pub world_id: [u8; 16],
    pub path: PathBuf,
    pub name: String,
    pub mode: Mode,
    pub join_access: JoinAccess,
    #[cfg_attr(
        all(target_arch = "wasm32", feature = "web-preview"),
        serde(default = "sc_world::server_management::default_max_players")
    )]
    pub max_players: u16,
    pub saved: SystemTime,
    pub bytes: u64,
    pub has_owner: bool,
    pub error: Option<EntryError>,
}
impl Entry {
    pub fn from_save(path: PathBuf, saved: SystemTime, bytes: u64, data: &[u8]) -> Self {
        let mut entry = Self {
            world_id: [0; 16],
            name: String::new(),
            path,
            mode: Mode::Survival,
            join_access: JoinAccess::NotAllowed,
            max_players: sc_world::server_management::DEFAULT_MAX_ONLINE_PLAYERS,
            saved,
            bytes,
            has_owner: false,
            error: None,
        };
        match serde_json::from_slice::<Header>(data) {
            Ok(header) => {
                entry.world_id = header.world_id;
                entry.error = header.validate().err();
                let rules = header.world_rules.unwrap_or_else(|| Rules::legacy(header.survival));
                entry.name = rules.name;
                entry.mode = rules.mode;
                if entry.error.is_none() {
                    entry.join_access = rules.join_access;
                    entry.max_players = rules.max_players;
                    entry.has_owner = header
                        .local_owner
                        .is_some_and(|id| header.players.contains_key(&id));
                    entry.bytes = entry.bytes.saturating_add(header.regions.bytes());
                }
            }
            Err(error) => entry.error = Some(EntryError::Unreadable(error.to_string())),
        }
        if entry.name.trim().is_empty() {
            entry.name = fallback_name(&entry.path);
        }
        entry
    }
    pub fn summary(&self) -> SaveSummary {
        SaveSummary::new(self.bytes, self.saved)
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
    #[serde(default)]
    world_id: [u8; 16],
    version: u32,
    #[serde(default)]
    regions: sc_world::region_store::Index,
    survival: bool,
    #[serde(default)]
    world_rules: Option<Rules>,
    #[serde(default)]
    world_settings: Option<Settings>,
    local_owner: Option<sc_world::protocol::PlayerId>,
    players: std::collections::BTreeMap<sc_world::protocol::PlayerId, serde::de::IgnoredAny>,
}
impl Header {
    fn validate(&self) -> Result<(), EntryError> {
        sc_sim::authority::validate_save_version(self.version)
            .map_err(|_| EntryError::UnsupportedVersion(self.version))?;
        self.regions.validate().map_err(EntryError::Unreadable)?;
        if let Some(settings) = &self.world_settings {
            let rules = self
                .world_rules
                .as_ref()
                .ok_or_else(|| EntryError::Unreadable("Missing world rules".into()))?;
            settings
                .validate_saved(rules)
                .map_err(EntryError::Unreadable)?;
        }
        Ok(())
    }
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
                entry.error = Some(EntryError::Unreadable(error.to_string()));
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
        selected_mods: &std::collections::BTreeSet<String>,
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
        let directory = allocated.ok_or("No available world directory")?;
        let save = directory.join("world.server.json");
        let result = (|| -> Result<(Core, WorldLock), String> {
            let lease = WorldLock::acquire(&save)?;
            let join_access = settings.join_access;
            let mut core =
                initialize_with_mods(Config { save, ..config }, settings, selected_mods, catalog)?;
            #[cfg(not(target_arch = "wasm32"))]
            core.apply_join_policy(join_access, join_password)?;
            #[cfg(target_arch = "wasm32")]
            let _ = (join_access, join_password);
            core.save()?;
            Ok((core, lease))
        })();
        if result.is_err()
            && let Err(cleanup_err) = fs::remove_dir_all(&directory)
        {
            bevy::log::warn!(
                "Failed to remove incomplete world directory '{}': {cleanup_err}",
                directory.file_name().unwrap_or_default().to_string_lossy()
            );
        }
        result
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
        rules: Rules,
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
    let rules = settings.validate_supported()?;
    settings.setup_players();
    sc_world::extensions::require_installed(&rules.extensions)?;
    if !sc_world::world_browser::NEW_MODES.contains(&settings.mode) {
        return Err("Mode unavailable for a new world".into());
    }
    let config = Config {
        natural_spawning: true,
        seed: settings.generator_seed(elapsed_millis),
        flat: rules.continent.flat(),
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
    let mut core = Core::new_world(config, catalog, settings.validate_supported()?)?;
    core.simulation.set_world_settings(Some(settings));
    Ok(core)
}

pub fn initialize_with_mods(
    config: Config,
    settings: Settings,
    selected_mods: &std::collections::BTreeSet<String>,
    catalog: Catalog,
) -> Result<Core, String> {
    let mut core = Core::new_world_with_mods(
        config,
        catalog,
        settings.validate_supported()?,
        selected_mods,
    )?;
    core.simulation.set_world_settings(Some(settings));
    Ok(core)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_sim::authority::SAVE_VERSION;

    #[test]
    fn list_keeps_names_and_distinguishes_unsupported_saves_without_rewriting() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library {
            root: dir.path().into(),
        };
        let header = |version, name| {
            serde_json::json!({
                "version": version, "world_rules": {"name": name},
                "survival": true, "players": {}
            })
            .to_string()
        };
        let old = SAVE_VERSION - 1;
        let saves = [
            ("Worlds/One/world.server.json", header(old, "Forest")),
            ("Worlds/Two/world.server.json", header(SAVE_VERSION, "")),
            ("Worlds/Three/world.server.json", "{".into()),
            ("my.world.server.json", "{".into()),
            ("world.server.json", header(SAVE_VERSION, "")),
        ];
        for (path, data) in &saves {
            let path = dir.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, data).unwrap();
        }
        let entries = library.list().unwrap();
        assert_eq!(entries.len(), saves.len());
        let entry = |name| entries.iter().find(|e| e.name == name).unwrap();
        assert_eq!(
            entry("Forest").error,
            Some(EntryError::UnsupportedVersion(old))
        );
        assert_eq!(entry("Forest").join_access, JoinAccess::NotAllowed);
        assert!(entry("Two").error.is_none());
        assert_eq!(entry("Two").join_access, JoinAccess::Allowed);
        assert!(entry("world").error.is_none());
        for name in ["Three", "my.world"] {
            assert!(matches!(entry(name).error, Some(EntryError::Unreadable(_))));
        }
        for (path, data) in saves {
            assert_eq!(fs::read_to_string(dir.path().join(path)).unwrap(), data);
        }
    }

    #[test]
    fn failed_create_cleans_up_allocated_world_directory() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library {
            root: dir.path().into(),
        };
        let catalog = Catalog::load(Path::new("assets")).unwrap();
        let missing: std::collections::BTreeSet<String> =
            ["missing_mod".to_owned()].into_iter().collect();
        let settings = Settings {
            name: "Broken".into(),
            ..Default::default()
        };
        assert!(
            library
                .create(settings.clone(), None, &missing, catalog.clone(), 1)
                .is_err()
        );
        let worlds_dir = dir.path().join("Worlds");
        let leftover: Vec<_> = fs::read_dir(&worlds_dir)
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(leftover.is_empty(), "expected no orphan world dir, found {leftover:?}");

        let (core, lease) = library
            .create(settings.clone(), None, &Default::default(), catalog.clone(), 2)
            .unwrap();
        let existing_save = worlds_dir.join("World/world.server.json");
        assert_eq!(core.storage.save, existing_save);
        let sentinel = worlds_dir.join("World/sentinel.txt");
        fs::write(&sentinel, b"keep").unwrap();
        drop(core);
        drop(lease);

        // Failing World1 allocation must clean up only World1 and leave World intact.
        assert!(
            library
                .create(settings, None, &missing, catalog, 3)
                .is_err()
        );
        assert!(existing_save.is_file());
        assert_eq!(fs::read(&sentinel).unwrap(), b"keep");
        assert!(!worlds_dir.join("World1").exists());
    }
}
