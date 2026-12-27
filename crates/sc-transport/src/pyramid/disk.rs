use super::*;
use rusqlite::{Connection, OptionalExtension, Result, params};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

const LIMIT: i64 = if cfg!(any(target_os = "android", target_os = "ios")) {
    256 << 20
} else {
    1 << 30
};

fn path() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    let root = bevy::android::ANDROID_APP.get()?.internal_data_path()?;
    #[cfg(not(target_os = "android"))]
    let root = directories::ProjectDirs::from("", "julyfun", "SurvivalcraftBevy")?
        .cache_dir()
        .to_owned();
    std::fs::create_dir_all(&root).ok()?;
    Some(root.join("visits.sqlite"))
}

pub fn delete_local(id: [u8; 16]) {
    if let Some(file) = path().filter(|p| p.exists())
        && let Ok(db) = Connection::open(file)
    {
        let _ = purge(&db, id);
    }
}

fn purge(db: &Connection, id: [u8; 16]) -> Result<usize> {
    let mut lo = [0u8; 49];
    lo[1..17].copy_from_slice(&id);
    let mut hi = lo;
    hi[17..].fill(255);
    let mut deleted = 0;
    for role in [0, 2] {
        lo[0] = role;
        hi[0] = role;
        deleted += db.execute(
            "DELETE FROM tiles WHERE ns BETWEEN ? AND ?",
            params![&lo[..], &hi[..]],
        )?;
    }
    Ok(deleted)
}

pub(super) struct Disk {
    db: Connection,
    ns: Namespace,
    dirty: HashSet<TileKey>,
    touched: HashSet<TileKey>,
    leaves: usize,
}

impl Disk {
    pub(super) fn connect(ns: Namespace) -> Option<Self> {
        Self::open(&path()?, ns).ok()
    }
    pub(super) fn open(file: &Path, ns: Namespace) -> Result<Self> {
        let db = Connection::open(file)?;
        db.busy_timeout(Duration::from_millis(50))?;
        db.execute_batch(
            "PRAGMA auto_vacuum=INCREMENTAL;
            CREATE TABLE IF NOT EXISTS tiles(ns BLOB, step INTEGER, x INTEGER, z INTEGER,
            used INTEGER, data BLOB, PRIMARY KEY(ns,step,x,z)) WITHOUT ROWID;
            CREATE INDEX IF NOT EXISTS lru ON tiles(substr(ns,1,1) IN (x'02',x'03') DESC,used,step);",
        )?;
        Ok(Self {
            db,
            ns,
            dirty: default(),
            touched: default(),
            leaves: 0,
        })
    }
    pub(super) fn read(&mut self, key: TileKey) -> Result<Option<Samples>> {
        let p = key.tile_xz;
        let mut query = self.db.prepare_cached(
            "SELECT data FROM tiles WHERE ns=? AND step=? AND x=? AND z=? AND length(data)<=9216",
        )?;
        let bytes: Option<Vec<u8>> = query
            .query_row(params![&self.ns[..], key.step, p.x, p.y], |r| r.get(0))
            .optional()?;
        Ok(bytes.and_then(|b| Samples::decompress(&b).ok()))
    }
    pub(super) fn mark(&mut self, key: TileKey) {
        self.dirty.insert(key);
        self.leaves += usize::from(key.step == 1);
    }
    pub(super) fn touch(&mut self, key: TileKey) {
        self.touched.insert(key);
    }
    pub(super) fn due(&self) -> bool {
        self.leaves >= 64 || self.touched.len() >= 64
    }
    pub(super) fn reset(&mut self) -> Result<()> {
        self.dirty.clear();
        self.touched.clear();
        self.leaves = 0;
        self.db
            .execute("DELETE FROM tiles WHERE ns=?", [&self.ns[..]])?;
        Ok(())
    }
    pub(super) fn flush(&mut self, tiles: &Tiles) -> Result<()> {
        if self.dirty.is_empty() && self.touched.is_empty() {
            return Ok(());
        }
        let tx = self.db.transaction()?;
        {
            let mut write =
                tx.prepare("INSERT OR REPLACE INTO tiles VALUES(?,?,?,?,unixepoch(),?)")?;
            for k in self.dirty.drain() {
                let p = k.tile_xz;
                let blob = tiles[&k]
                    .samples
                    .compress()
                    .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
                write.execute(params![&self.ns[..], k.step, p.x, p.y, blob])?;
            }
            let mut touch = tx.prepare(
                "UPDATE tiles SET used=unixepoch() WHERE ns=? AND step=? AND x=? AND z=?",
            )?;
            for k in self.touched.drain() {
                touch.execute(params![&self.ns[..], k.step, k.tile_xz.x, k.tile_xz.y])?;
            }
        }
        tx.commit()?;
        self.leaves = 0;
        self.trim(if self.ns[0] == 4 { 1 << 30 } else { LIMIT })
    }
    pub(super) fn trim(&self, limit: i64) -> Result<()> {
        let size = || {
            self.db.query_row(
                "SELECT (page_count-freelist_count)*page_size
                FROM pragma_page_count,pragma_freelist_count,pragma_page_size",
                [],
                |r| r.get::<_, i64>(0),
            )
        };
        if size()? > limit {
            while size()? > limit * 85 / 100 {
                if self.db.execute(
                    "DELETE FROM tiles WHERE (ns,step,x,z) IN
                  (SELECT ns,step,x,z FROM tiles
                   ORDER BY substr(ns,1,1) IN (x'02',x'03') DESC,used,step LIMIT 2048)",
                    [],
                )? == 0
                {
                    break;
                }
            }
            self.db.execute_batch("PRAGMA incremental_vacuum")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrupt_database_and_rows_are_disposable() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("cache");
        let ns = [1; 49];
        let key = TileKey::at(IVec2::ZERO, 1);
        {
            let mut db = Disk::open(&file, ns).unwrap();
            db.db
                .execute("INSERT INTO tiles VALUES(?,1,0,0,0,x'ff')", [&ns[..]])
                .unwrap();
            assert!(db.read(key).unwrap().is_none());
            db.trim(1).unwrap();
            assert_eq!(
                db.db
                    .query_row("SELECT count(*) FROM tiles", [], |r| r.get::<_, i64>(0))
                    .unwrap(),
                0
            );
        }
        std::fs::write(&file, b"broken database").unwrap();
        assert!(Disk::open(&file, ns).is_err());
    }
    #[test]
    fn reload_isolated_pyramid_reset_and_delete() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("visits.sqlite");
        let id = [7; 16];
        let ns = |server| namespace(id, server, 42, false, default(), [0; 32]).unwrap();
        let local = ns(None);
        let a = ns(Some("127.0.0.1:10".parse().unwrap()));
        let b = ns(Some("127.0.0.1:11".parse().unwrap()));
        assert_eq!(a, ns(Some("[::ffff:127.0.0.1]:10".parse().unwrap())));
        let canyon = namespace(id, None, 42, false, default(), [1; 32]).unwrap();
        assert_ne!(local, canyon);
        assert_ne!(
            local,
            namespace(id, None, 42, true, default(), [0; 32]).unwrap()
        );
        assert!(namespace([0; 16], None, 42, false, default(), [0; 32]).is_none());
        let open = |ns| Disk::open(&file, ns).unwrap();
        let k = IVec2::splat(-1);
        let leaf = TileKey::at(k * 16, 1);
        let parent = leaf.parent();
        for name in [a, local] {
            let mut store = Store {
                disk: Some(open(name)),
                ..default()
            };
            let mut chunk = Chunk::empty();
            chunk.set(0, 70, 0, 3);
            store.process(Batch {
                snapshots: HashMap::from([(k, (1, chunk))]),
                ..default()
            });
            store.flush();
            assert!(store.disk.is_some());
        }
        let mut server = Store::server(&file, id, [0; 32]);
        server.process(Batch {
            snapshots: HashMap::from([(k, (1, Chunk::empty()))]),
            ..default()
        });
        server.flush();
        let mut original = Store::server(&file, id, [0; 32]);
        original.load(leaf);
        assert!(original.fetch(leaf).is_some());
        let mut other = Store::server(&file, id, [1; 32]);
        other.load(leaf);
        assert!(other.fetch(leaf).is_none());
        let mut remote = local;
        remote[0] += 2;
        let mut history = Store {
            disk: Some(open(remote)),
            ..default()
        };
        history.remember(Arc::new(Tile {
            key: leaf,
            revision: 1,
            samples: Samples::from_chunk(&Chunk::empty()),
        }));
        history.flush();
        assert!(open(remote).read(leaf).unwrap().unwrap().top(0).is_none());
        assert!(open(remote).read(parent).unwrap().is_none());
        assert_eq!(
            open(local)
                .read(leaf)
                .unwrap()
                .unwrap()
                .top(0)
                .unwrap()
                .height,
            70
        );
        assert!(open(b).read(leaf).unwrap().is_none());
        assert!(open(canyon).read(leaf).unwrap().is_none());
        assert!(open(canyon).read(parent).unwrap().is_none());
        let mut store = Store {
            disk: Some(open(a)),
            ..default()
        };
        let out = store.process(Batch {
            window: vec![(2, k, k)],
            ..default()
        });
        let samples = &out.visible[&parent].samples;
        assert!(!samples.known(0));
        assert_eq!(samples.top(136).unwrap().height, 70);
        let mut db = open(a);
        assert!(purge(&db.db, id).unwrap() >= 2);
        assert!(open(local).read(leaf).unwrap().is_none());
        assert!(open(remote).read(leaf).unwrap().is_none());
        assert!(db.read(leaf).unwrap().is_some());
        db.reset().unwrap();
        assert!(open(a).read(parent).unwrap().is_none());
    }
}
