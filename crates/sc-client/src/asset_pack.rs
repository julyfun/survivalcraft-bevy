//! Optional runtime overrides for presentation assets and namespaced mod assets.
#[cfg(not(target_arch = "wasm32"))]
use bevy::asset::{
    AssetApp,
    io::{
        AssetReader, AssetReaderError, AssetSourceBuilder, AssetSourceId, PathStream, Reader,
        VecReader, file::FileAssetReader,
    },
};
#[cfg(not(target_arch = "wasm32"))]
use bevy::prelude::App;
use bevy::prelude::Resource;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component, Path, PathBuf},
    sync::{Arc, RwLock},
};

fn is_media_override(relative: &Path) -> bool {
    if !relative
        .components()
        .all(|component| matches!(component, Component::Normal(_)))
    {
        return false;
    }
    let ext = relative.extension().and_then(|e| e.to_str());
    if ext == Some("png") {
        return true;
    }
    relative.components().count() >= 2
        && (relative.starts_with("Audio") || relative.starts_with("Music"))
        && matches!(ext, Some("wav" | "ogg"))
}

fn resolve_under_root(root: &Path, relative: &Path) -> Option<PathBuf> {
    if relative.as_os_str().is_empty() {
        return None;
    }
    let mut current = root.to_path_buf();
    let mut components = relative.components().peekable();
    while let Some(component) = components.next() {
        let Component::Normal(segment) = component else {
            return None;
        };
        current.push(segment);
        let meta = fs::symlink_metadata(&current).ok()?;
        if meta.file_type().is_symlink() {
            return None;
        }
        if components.peek().is_some() {
            if !meta.is_dir() {
                return None;
            }
        } else if !meta.is_file() {
            return None;
        }
    }
    Some(current)
}

fn collect_override_paths(root: &Path, dir: &Path, out: &mut BTreeSet<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_override_paths(root, &path, out);
        } else if meta.is_file()
            && let Ok(relative) = path.strip_prefix(root)
            && is_media_override(relative)
            && let Some(parts) = relative
                .components()
                .map(|c| c.as_os_str().to_str())
                .collect::<Option<Vec<_>>>()
        {
            out.insert(format!("imported/{}", parts.join("/")));
        }
    }
}

#[derive(Default)]
struct PackRootsState {
    roots: Vec<PathBuf>,
    known_paths: BTreeSet<String>,
    revision: u64,
}

#[derive(Clone, Default, Resource)]
pub struct AssetPackRoots(Arc<RwLock<PackRootsState>>);

impl AssetPackRoots {
    fn resolve_first(&self, relative: &Path) -> Option<PathBuf> {
        let roots = self
            .0
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .roots
            .clone();
        for root in roots {
            if let Some(candidate) = resolve_under_root(&root, relative) {
                return Some(candidate);
            }
        }
        None
    }

    pub fn resolve(&self, path: &Path) -> Option<PathBuf> {
        let relative = path.strip_prefix("imported").ok()?;
        if !is_media_override(relative) {
            return None;
        }
        self.resolve_first(relative)
    }

    /// Replaces the ordered override roots and returns every `imported/...` path
    /// present in either the previous active set or new roots so Bevy can reload them.
    pub fn set_roots(&self, next: Vec<PathBuf>) -> Option<Vec<String>> {
        let mut next_paths = BTreeSet::new();
        for root in &next {
            collect_override_paths(root, root, &mut next_paths);
        }
        let mut guard = self
            .0
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.roots == next {
            return None;
        }
        let mut reload = std::mem::replace(&mut guard.known_paths, next_paths.clone());
        reload.extend(next_paths);
        guard.roots = next;
        guard.revision = guard.revision.wrapping_add(1);
        Some(reload.into_iter().collect())
    }

    pub fn revision(&self) -> u64 {
        self.0
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .revision
    }

    /// Resolve the highest-priority active `shaders/water.wesl` override without enabling arbitrary file reads.
    pub fn resolve_water_shader(&self) -> Option<PathBuf> {
        self.resolve_first(Path::new("shaders/water.wesl"))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuiltInPack {
    pub id: String,
    pub name: String,
    pub assets_root: PathBuf,
}

#[derive(Resource, Default)]
pub struct ResourcePacks {
    pub cli_override: Option<PathBuf>,
    pub builtin: Vec<BuiltInPack>,
    pub local_client_mods: Vec<(String, PathBuf)>,
    pub active: AssetPackRoots,
}

impl ResourcePacks {
    pub fn discover(
        assets: &Path,
        cli_pack: Option<PathBuf>,
        save_root: &Path,
        options: &crate::options::Options,
    ) -> Result<Self, std::io::Error> {
        let cli_override = match cli_pack {
            Some(pack) => {
                let pack = pack.canonicalize()?;
                if !pack.is_dir() {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "The asset pack must be a directory",
                    ));
                }
                let nested = pack.join("assets");
                Some(if nested.is_dir() { nested } else { pack })
            }
            None => None,
        };
        let mut builtin = Vec::new();
        match sc_world::mods::inspect_local_mods(&assets.join("packs")) {
            Ok(inventory) => {
                for broken in inventory.broken {
                    bevy::log::warn!(
                        "Skipping invalid built-in pack '{}': {}",
                        broken.dir_name,
                        broken.error
                    );
                }
                for info in inventory.installed {
                    if info.manifest.kind == sc_world::mods::ModKind::ClientOnly {
                        builtin.push(BuiltInPack {
                            name: info.manifest.display_name().to_owned(),
                            id: info.manifest.id,
                            assets_root: info.root.join("assets"),
                        });
                    }
                }
            }
            Err(error) => {
                bevy::log::warn!("Cannot scan built-in resource packs: {error}");
            }
        }
        let mut packs = Self {
            cli_override,
            builtin,
            local_client_mods: Vec::new(),
            active: AssetPackRoots::default(),
        };
        match sc_world::mods::inspect_local_mods(&save_root.join("mods")) {
            Ok(inventory) => packs.set_local_client_mods_from_inventory(&inventory),
            Err(error) => bevy::log::warn!("Cannot scan local client mods: {error}"),
        }
        packs.sync(options);
        Ok(packs)
    }

    pub fn cycle_builtin(&self, current: &str) -> String {
        if self.builtin.is_empty() {
            return String::new();
        }
        match self.builtin.iter().position(|pack| pack.id == current) {
            Some(index) if index + 1 < self.builtin.len() => self.builtin[index + 1].id.clone(),
            Some(_) => String::new(),
            None => self.builtin[0].id.clone(),
        }
    }

    pub fn selected_label<'a>(&'a self, current: &str, vanilla_label: &'a str) -> &'a str {
        if current.is_empty() {
            return vanilla_label;
        }
        self.builtin
            .iter()
            .find(|pack| pack.id == current)
            .map_or(vanilla_label, |pack| pack.name.as_str())
    }

    pub fn set_local_client_mods_from_inventory(&mut self, inv: &sc_world::mods::LocalModInventory) {
        self.local_client_mods = inv
            .installed
            .iter()
            .filter(|info| info.manifest.kind == sc_world::mods::ModKind::ClientOnly)
            .map(|info| (info.manifest.id.clone(), info.root.join("assets")))
            .collect();
    }

    pub fn sync(&self, options: &crate::options::Options) -> Option<Vec<String>> {
        let mut roots = Vec::new();
        if let Some(cli) = &self.cli_override {
            roots.push(cli.clone());
        }
        for (id, dir) in &self.local_client_mods {
            if !options.disabled_client_mods.contains(id) && dir.is_dir() {
                roots.push(dir.clone());
            }
        }
        if !options.resource_pack.is_empty()
            && let Some(pack) = self
                .builtin
                .iter()
                .find(|pack| pack.id == options.resource_pack)
            && pack.assets_root.is_dir()
        {
            roots.push(pack.assets_root.clone());
        }
        self.active.set_roots(roots)
    }
}

#[derive(Clone, Default, Resource)]
pub struct ModAssetRoots(Arc<RwLock<BTreeMap<String, PathBuf>>>);

impl ModAssetRoots {
    pub fn set_roots(&self, roots: impl IntoIterator<Item = (String, PathBuf)>) {
        let mut guard = self
            .0
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.clear();
        guard.extend(roots);
    }

    pub fn clear(&self) {
        self.0
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }

    pub(crate) fn resolve(&self, path: &Path) -> Option<PathBuf> {
        let relative = path.strip_prefix("mods").ok()?;
        let mut parts = relative.components();
        let Component::Normal(ns_os) = parts.next()? else {
            return None;
        };
        let ns = ns_os.to_str()?;
        if !sc_world::mods::valid_mod_id(ns) {
            return None;
        }
        let rest: PathBuf = parts.collect();
        if rest.as_os_str().is_empty()
            || !rest.components().all(|c| matches!(c, Component::Normal(_)))
            || !rest
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| ext == "glb" || ext == "png")
        {
            return None;
        }
        let root = self
            .0
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(ns)?
            .clone();
        resolve_under_root(&root, &rest)
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct ReaderStack {
    base: FileAssetReader,
    packs: AssetPackRoots,
    mods: ModAssetRoots,
}

#[cfg(not(target_arch = "wasm32"))]
impl AssetReader for ReaderStack {
    async fn read<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        if let Some(mod_file) = self.mods.resolve(path) {
            let bytes = fs::read(&mod_file).map_err(|e| AssetReaderError::Io(Arc::new(e)))?;
            return Ok(Box::new(VecReader::new(bytes)) as Box<dyn Reader>);
        }
        if let Some(pack_file) = self.packs.resolve(path) {
            let bytes = fs::read(&pack_file).map_err(|e| AssetReaderError::Io(Arc::new(e)))?;
            return Ok(Box::new(VecReader::new(bytes)) as Box<dyn Reader>);
        }
        self.base
            .read(path)
            .await
            .map(|r| Box::new(r) as Box<dyn Reader>)
    }

    async fn read_meta<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        self.base.read_meta(path).await
    }

    async fn read_directory(&self, path: &Path) -> Result<Box<PathStream>, AssetReaderError> {
        self.base.read_directory(path).await
    }

    async fn is_directory(&self, path: &Path) -> Result<bool, AssetReaderError> {
        self.base.is_directory(path).await
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn install_with_mods(
    app: &mut App,
    base: PathBuf,
    packs: AssetPackRoots,
    mods: ModAssetRoots,
) -> Result<(), std::io::Error> {
    app.register_asset_source(
        AssetSourceId::Default,
        AssetSourceBuilder::new(move || {
            Box::new(ReaderStack {
                base: FileAssetReader::new(&base),
                packs: packs.clone(),
                mods: mods.clone(),
            })
        }),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, rel: &str, bytes: &[u8]) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    #[test]
    fn pack_overrides_media_and_leaves_game_data_on_the_base() {
        let cli = tempfile::tempdir().unwrap();
        let mod_dir = tempfile::tempdir().unwrap();
        let builtin = tempfile::tempdir().unwrap();
        for file in ["terrain.png", "Database.xml", "Audio/click.wav"] {
            write(builtin.path(), file, b"builtin");
        }
        write(mod_dir.path(), "terrain.png", b"mod");
        write(cli.path(), "Audio/click.wav", b"cli");

        let roots = AssetPackRoots::default();
        let changed = roots
            .set_roots(vec![
                cli.path().to_path_buf(),
                mod_dir.path().to_path_buf(),
                builtin.path().to_path_buf(),
            ])
            .unwrap();
        assert_eq!(
            changed,
            vec!["imported/Audio/click.wav", "imported/terrain.png"]
        );
        assert_eq!(
            roots.resolve(Path::new("imported/terrain.png")),
            Some(mod_dir.path().join("terrain.png"))
        );
        assert_eq!(
            roots.resolve(Path::new("imported/Audio/click.wav")),
            Some(cli.path().join("Audio/click.wav"))
        );
        assert!(roots.resolve(Path::new("imported/Database.xml")).is_none());
        assert!(roots.resolve(Path::new("imported/missing.png")).is_none());
        assert!(roots.resolve(Path::new("imported/../terrain.png")).is_none());
        write(cli.path(), "Audio/notes.txt", b"no");
        write(cli.path(), "Music", b"no");
        assert!(roots.resolve(Path::new("imported/Audio/notes.txt")).is_none());
        assert!(roots.resolve(Path::new("imported/Music")).is_none());

        #[cfg(unix)]
        {
            let outside = tempfile::tempdir().unwrap();
            write(outside.path(), "escape.png", b"bad");
            std::os::unix::fs::symlink(outside.path(), cli.path().join("Textures")).unwrap();
            assert!(roots.resolve(Path::new("imported/Textures/escape.png")).is_none());
        }

        // Switching back clears overrides and reports previously overridden files even if a dir vanished.
        assert!(
            roots
                .set_roots(vec![
                    cli.path().to_path_buf(),
                    mod_dir.path().to_path_buf(),
                    builtin.path().to_path_buf(),
                ])
                .is_none()
        );
        let cleared = roots.set_roots(Vec::new()).unwrap();
        assert_eq!(
            cleared,
            vec!["imported/Audio/click.wav", "imported/terrain.png"]
        );
        assert!(roots.resolve(Path::new("imported/terrain.png")).is_none());
    }

    #[test]
    fn resource_packs_layer_priority_and_cycle_builtin_packs() {
        let assets = tempfile::tempdir().unwrap();
        let saves = tempfile::tempdir().unwrap();
        let cli = tempfile::tempdir().unwrap();

        let pack_a = assets.path().join("packs/alpha");
        write(
            &pack_a,
            "mod.toml",
            b"id = \"alpha\"\nname = \"Alpha\"\nversion = \"1.0.0\"\nkind = \"client_only\"\nmin_api = 2\n",
        );
        write(&pack_a, "assets/Textures/Blocks.png", b"alpha");

        let pack_b = assets.path().join("packs/beta");
        write(
            &pack_b,
            "mod.toml",
            b"id = \"beta\"\nversion = \"1.0.0\"\nkind = \"client_only\"\nmin_api = 2\n",
        );
        write(&pack_b, "assets/Textures/Blocks.png", b"beta");

        let local_mod = saves.path().join("mods/local_tex");
        write(
            &local_mod,
            "mod.toml",
            b"id = \"local_tex\"\nversion = \"1.0.0\"\nkind = \"client_only\"\nmin_api = 2\n",
        );
        write(&local_mod, "assets/Textures/Blocks.png", b"local");
        write(cli.path(), "Textures/Blocks.png", b"cli");

        let mut options = crate::options::Options::default();
        let packs = ResourcePacks::discover(assets.path(), None, saves.path(), &options).unwrap();
        assert_eq!(packs.selected_label("", "Vanilla"), "Vanilla");
        assert_eq!(packs.cycle_builtin(""), "alpha");
        assert_eq!(packs.cycle_builtin("alpha"), "beta");
        assert_eq!(packs.cycle_builtin("beta"), "");
        assert_eq!(packs.cycle_builtin("missing"), "alpha");
        assert_eq!(packs.selected_label("alpha", "Vanilla"), "Alpha");
        assert_eq!(packs.selected_label("beta", "Vanilla"), "beta");
        assert_eq!(packs.selected_label("missing", "Vanilla"), "Vanilla");

        // Local client_only mod wins over built-in; disabling it falls back to built-in.
        assert_eq!(
            packs.active.resolve(Path::new("imported/Textures/Blocks.png")),
            Some(local_mod.join("assets/Textures/Blocks.png"))
        );
        options.resource_pack = "alpha".into();
        options.disabled_client_mods.insert("local_tex".into());
        assert_eq!(
            packs.sync(&options),
            Some(vec!["imported/Textures/Blocks.png".to_owned()])
        );
        assert_eq!(
            packs.active.resolve(Path::new("imported/Textures/Blocks.png")),
            Some(pack_a.join("assets/Textures/Blocks.png"))
        );

        // CLI override wins over everything.
        let cli_packs = ResourcePacks::discover(
            assets.path(),
            Some(cli.path().to_path_buf()),
            saves.path(),
            &options,
        )
        .unwrap();
        assert_eq!(
            cli_packs
                .active
                .resolve(Path::new("imported/Textures/Blocks.png")),
            Some(cli.path().canonicalize().unwrap().join("Textures/Blocks.png"))
        );
    }

    #[test]
    fn mod_asset_roots_resolve_glb_and_png_and_reject_traversal_or_other_types() {
        let dir = tempfile::tempdir().unwrap();
        for file in [
            "Models/Fox.glb",
            "Textures/Creatures/Fox.png",
            "server.wasm",
        ] {
            write(dir.path(), file, b"ok");
        }
        let roots = ModAssetRoots::default();
        roots.set_roots([("fox".into(), dir.path().to_path_buf())]);
        assert_eq!(
            roots.resolve(Path::new("mods/fox/Models/Fox.glb")),
            Some(dir.path().join("Models/Fox.glb"))
        );
        assert_eq!(
            roots.resolve(Path::new("mods/fox/Textures/Creatures/Fox.png")),
            Some(dir.path().join("Textures/Creatures/Fox.png"))
        );
        for rejected in [
            "mods/fox/server.wasm",
            "mods/fox/../Fox.png",
            "mods/unknown/Models/Fox.glb",
            "imported/Models/Fox.glb",
        ] {
            assert!(roots.resolve(Path::new(rejected)).is_none(), "{rejected}");
        }
        roots.clear();
        assert!(roots.resolve(Path::new("mods/fox/Models/Fox.glb")).is_none());
    }
}
