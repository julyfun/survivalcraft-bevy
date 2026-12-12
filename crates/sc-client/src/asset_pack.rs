//! Optional runtime overrides for the presentation assets. Gameplay data,
//! models, UI layout and shader paths still come from the base assets.
use bevy::asset::{
    AssetApp,
    io::{
        AssetReader, AssetReaderError, AssetSourceBuilder, AssetSourceId, PathStream, Reader,
        file::FileAssetReader,
    },
};
use bevy::prelude::App;
use std::path::{Path, PathBuf};

struct ReaderStack {
    base: FileAssetReader,
    pack: FileAssetReader,
}

impl ReaderStack {
    fn reader<'a>(&'a self, path: &'a Path) -> (&'a FileAssetReader, &'a Path) {
        if let Ok(relative) = path.strip_prefix("imported")
            && relative
                .components()
                .all(|component| matches!(component, std::path::Component::Normal(_)))
            && (relative.starts_with("Audio")
                || relative.starts_with("Music")
                || relative
                    .extension()
                    .is_some_and(|extension| extension == "png"))
            && self.pack.root_path().join(relative).is_file()
        {
            return (&self.pack, relative);
        }
        (&self.base, path)
    }
}

impl AssetReader for ReaderStack {
    async fn read<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        let (reader, path) = self.reader(path);
        reader.read(path).await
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

pub fn install(app: &mut App, base: PathBuf, pack: PathBuf) -> Result<(), std::io::Error> {
    let pack = pack.canonicalize()?;
    if !pack.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "The asset pack must be a directory",
        ));
    }
    app.register_asset_source(
        AssetSourceId::Default,
        AssetSourceBuilder::new(move || {
            Box::new(ReaderStack {
                base: FileAssetReader::new(&base),
                pack: FileAssetReader::new(&pack),
            })
        }),
    );
    Ok(())
}

#[cfg(test)]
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
        pack: FileAssetReader::new(pack.path()),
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
