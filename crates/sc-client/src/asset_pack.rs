//! Optional runtime overrides for presentation assets and namespaced mod assets.
use bevy::asset::{
    AssetApp,
    io::{
        AssetReader, AssetReaderError, AssetSourceBuilder, AssetSourceId, PathStream, Reader,
        VecReader, file::FileAssetReader,
    },
};
use bevy::prelude::{App, Resource};
use std::{
    collections::BTreeMap,
    path::{Component, Path, PathBuf},
    sync::{Arc, RwLock},
};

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
        let candidate = root.join(rest);
        std::fs::symlink_metadata(&candidate)
            .is_ok_and(|m| m.is_file())
            .then_some(candidate)
    }
}

struct ReaderStack {
    base: FileAssetReader,
    pack: Option<FileAssetReader>,
    mods: ModAssetRoots,
}

impl ReaderStack {
    fn reader<'a>(&'a self, path: &'a Path) -> (&'a FileAssetReader, &'a Path) {
        if let Some(pack) = &self.pack
            && let Ok(relative) = path.strip_prefix("imported")
            && relative
                .components()
                .all(|component| matches!(component, Component::Normal(_)))
            && (relative.starts_with("Audio")
                || relative.starts_with("Music")
                || relative
                    .extension()
                    .is_some_and(|extension| extension == "png"))
            && pack.root_path().join(relative).is_file()
        {
            return (pack, relative);
        }
        (&self.base, path)
    }
}

impl AssetReader for ReaderStack {
    async fn read<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        if let Some(mod_file) = self.mods.resolve(path) {
            let bytes = std::fs::read(&mod_file)
                .map_err(|e| AssetReaderError::Io(Arc::new(e)))?;
            return Ok(Box::new(VecReader::new(bytes)) as Box<dyn Reader>);
        }
        let (reader, path) = self.reader(path);
        reader
            .read(path)
            .await
            .map(|r| Box::new(r) as Box<dyn Reader>)
    }

    async fn read_meta<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        let (reader, path) = self.reader(path);
        reader.read_meta(path).await
    }

    async fn read_directory(&self, path: &Path) -> Result<Box<PathStream>, AssetReaderError> {
        self.base.read_directory(path).await
    }

    async fn is_directory(&self, path: &Path) -> Result<bool, AssetReaderError> {
        self.base.is_directory(path).await
    }
}

pub fn install_with_mods(
    app: &mut App,
    base: PathBuf,
    pack: Option<PathBuf>,
    mods: ModAssetRoots,
) -> Result<(), std::io::Error> {
    let pack = match pack {
        Some(pack) => {
            let pack = pack.canonicalize()?;
            if !pack.is_dir() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "The asset pack must be a directory",
                ));
            }
            Some(pack)
        }
        None => None,
    };
    app.register_asset_source(
        AssetSourceId::Default,
        AssetSourceBuilder::new(move || {
            Box::new(ReaderStack {
                base: FileAssetReader::new(&base),
                pack: pack.as_ref().map(FileAssetReader::new),
                mods: mods.clone(),
            })
        }),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_overrides_media_and_leaves_game_data_on_the_base() {
        let base = tempfile::tempdir().unwrap();
        let pack = tempfile::tempdir().unwrap();
        for file in ["terrain.png", "Database.xml", "Audio/click.wav"] {
            let path = pack.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, []).unwrap();
        }
        let readers = ReaderStack {
            base: FileAssetReader::new(base.path()),
            pack: Some(FileAssetReader::new(pack.path())),
            mods: ModAssetRoots::default(),
        };
        for file in ["terrain.png", "Audio/click.wav"] {
            let path = Path::new("imported").join(file);
            let (reader, resolved) = readers.reader(&path);
            assert_eq!(reader.root_path(), pack.path());
            assert_eq!(resolved, Path::new(file));
        }
        for file in ["Database.xml", "missing.png"] {
            let path = Path::new("imported").join(file);
            let (reader, resolved) = readers.reader(&path);
            assert_eq!(reader.root_path(), base.path());
            assert_eq!(resolved, path);
        }
    }

    #[test]
    fn mod_asset_roots_resolve_glb_and_png_and_reject_traversal_or_other_types() {
        let dir = tempfile::tempdir().unwrap();
        for file in [
            "Models/Fox.glb",
            "Textures/Creatures/Fox.png",
            "server.wasm",
        ] {
            let path = dir.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"ok").unwrap();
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
