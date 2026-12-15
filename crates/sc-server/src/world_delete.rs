//! Confirmed offline deletion. Stage data before releasing the world lease:
//! an on-disk barrier prevents old servers from recreating the selected save.
//! Journals contain library-relative paths only; recovery never follows links.
use crate::{
    server::WorldLock,
    world_library::Entry,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

const TRASH: &str = ".world-deletions";
const MARKER: &str = "deletion-owner";
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    version: u8,
    save: PathBuf,
    #[serde(default)]
    finished: bool,
}
fn complete(stage: &Path, journal: &Journal) -> Result<(), String> {
    sc_core::save::write_atomic(
        &stage.join("journal.json"),
        &Journal {
            version: journal.version,
            save: journal.save.clone(),
            finished: true,
        },
    )
}
fn io(e: std::io::Error) -> String {
    e.to_string()
}
fn linked(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}
fn plain(path: &Path) -> Result<fs::Metadata, String> {
    let metadata = fs::symlink_metadata(path).map_err(io)?;
    if linked(&metadata) {
        return Err("World deletion cannot follow symbolic links or junctions".into());
    }
    Ok(metadata)
}
/// Check every entry before moving/deleting an owned tree, including Windows
/// junctions (which need not report themselves as symbolic links).
fn tree(path: &Path) -> Result<(), String> {
    let metadata = plain(path)?;
    if metadata.permissions().readonly() {
        return Err("World deletion contains read-only data".into());
    }
    if metadata.is_dir() {
        for child in fs::read_dir(path).map_err(io)? {
            tree(&child.map_err(io)?.path())?;
        }
    } else if !metadata.is_file() {
        return Err("World deletion contains an unsupported file type".into());
    }
    Ok(())
}
/// Only the two layouts owned by Library may participate in a transaction.
fn managed(relative: &Path) -> Result<bool, String> {
    let parts = relative
        .components()
        .map(|p| match p {
            Component::Normal(p) => Ok(p.to_string_lossy().into_owned()),
            _ => Err("Invalid world deletion path".to_string()),
        })
        .collect::<Result<Vec<_>, _>>()?;
    match parts.as_slice() {
        [file] if file.ends_with(".server.json") => Ok(false),
        [worlds, _, file] if worlds == "Worlds" && file == "world.server.json" => Ok(true),
        _ => Err("World deletion path is outside the library layouts".into()),
    }
}
fn remove_stage(root: &Path, stage: &Path) -> Result<(), String> {
    // All recursive operations use a canonical, checked descendant of this
    // library's dedicated staging directory, never a computed unchecked path.
    let trash = root.join(TRASH);
    plain(&trash)?;
    let actual = stage.canonicalize().map_err(io)?;
    if actual.parent() != Some(trash.canonicalize().map_err(io)?.as_path()) {
        return Err("Invalid world deletion staging directory".into());
    }
    tree(&actual)?;
    // Keep the journal until every payload is gone. A failed recursive cleanup
    // must remain recoverable even when Windows refuses one open child file.
    for child in fs::read_dir(&actual).map_err(io)? {
        let child = child.map_err(io)?;
        if child.file_name() == "journal.json" {
            continue;
        }
        let path = child.path();
        if plain(&path)?.is_dir() {
            fs::remove_dir_all(path).map_err(io)?;
        } else {
            fs::remove_file(path).map_err(io)?;
        }
    }
    fs::remove_file(actual.join("journal.json")).map_err(io)?;
    fs::remove_dir(actual).map_err(io)
}
fn marker(stage: &Path) -> Result<String, String> {
    stage
        .file_name()
        .and_then(|s| s.to_str())
        .map(str::to_owned)
        .ok_or_else(|| "Invalid deletion transaction name".into())
}
fn barrier(save: &Path, stage: &Path) -> Result<(), String> {
    let token = marker(stage)?;
    if save.exists() {
        if !plain(save)?.is_dir() {
            return Err("A replacement world exists; pending deletion left untouched".into());
        }
        // A crash between mkdir and marker creation leaves an empty barrier.
        let entries = fs::read_dir(save)
            .map_err(io)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(io)?;
        if !entries.is_empty() && (entries.len() != 1 || entries[0].file_name() != MARKER) {
            return Err("Unrecognized world deletion barrier".into());
        }
        if !entries.is_empty() && fs::read_to_string(save.join(MARKER)).map_err(io)? != token {
            return Err("World deletion barrier belongs to another transaction".into());
        }
    } else {
        fs::create_dir(save).map_err(io)?;
    }
    sc_core::save::write_bytes_atomic(&save.join(MARKER), token.as_bytes())
}
fn sidecars(save: &Path) -> [PathBuf; 4] {
    [
        save.with_extension("world-edit.json"),
        save.with_extension("adventure-restart.json"),
        save.with_extension("adventure-restart-source"),
        sc_world::region_store::directory(save),
    ]
}
fn finish(
    root: &Path,
    stage: &Path,
    journal: &Journal,
    lease: Option<WorldLock>,
) -> Result<(), String> {
    if journal.version != 1 {
        return Err("Unsupported world deletion journal".into());
    }
    let is_managed = managed(&journal.save)?;
    let save = root.join(&journal.save);
    let payload = stage.join("save.json");
    let moved = stage.join("world");
    tree(stage)?;
    if journal.finished {
        drop(lease);
        return remove_stage(root, stage);
    }
    if moved.is_dir() {
        drop(lease);
        complete(stage, journal)?;
        return remove_stage(root, stage);
    }
    if !payload.is_file() {
        // Prepared but never committed: no world data has been staged.
        if save.is_file() {
            drop(lease);
            return remove_stage(root, stage);
        }
        return Err("Incomplete world deletion journal; retained for inspection".into());
    }
    let save_parent = save.parent().ok_or("World has no directory")?;
    if !save_parent.exists() {
        // Original managed directory was already removed. Do not acquire a
        // lease here: acquire would create a new empty world directory.
        drop(lease);
        complete(stage, journal)?;
        return remove_stage(root, stage);
    }
    plain(save_parent)?;
    let parent = save_parent.canonicalize().map_err(io)?;
    if !parent.starts_with(root) {
        return Err("World deletion escaped the library".into());
    }
    // Check components before lock acquisition, which creates its lock file.
    if is_managed {
        plain(&root.join("Worlds"))?;
        plain(&parent)?;
    }
    let lease = match lease {
        Some(v) => v,
        None => WorldLock::acquire(&save)?,
    };
    barrier(&save, stage)?;
    if is_managed {
        tree(&parent)?;
        // Windows cannot rename the directory while its lease file is open.
        // The barrier remains after releasing it, so Core::open must fail.
        drop(lease);
        let mut result = fs::rename(&parent, &moved);
        for _ in 0..10 {
            if result.is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
            result = fs::rename(&parent, &moved);
        }
        result.map_err(io)?;
    } else {
        for (index, path) in sidecars(&save).iter().enumerate() {
            if path.exists() {
                tree(path)?;
                fs::rename(path, stage.join(format!("sidecar-{index}"))).map_err(io)?;
            }
        }
        drop(lease);
        fs::remove_file(save.join(MARKER)).map_err(io)?;
        fs::remove_dir(&save).map_err(io)?;
        // Legacy layouts share a directory. Never remove the parent, unrelated
        // credentials, or original v1 import files; their data is independent.
    }
    complete(stage, journal)?;
    remove_stage(root, stage)
}
pub fn delete(root: &Path, entry: &Entry) -> Result<(), String> {
    let root = root.canonicalize().map_err(io)?;
    let _allocation = WorldLock::acquire(&root.join("world-library"))?;
    plain(&entry.path)?;
    let entry_parent = entry.path.parent().ok_or("World has no directory")?;
    plain(entry_parent)?;
    if let Some(worlds) = entry_parent.parent()
        && worlds.ends_with("Worlds")
    {
        plain(worlds)?;
    }
    let save = entry.path.canonicalize().map_err(io)?;
    let relative = save
        .strip_prefix(&root)
        .map_err(|_| "World is outside this library")?
        .to_path_buf();
    let is_managed = managed(&relative)?;
    let save_parent = save.parent().ok_or("World has no directory")?;
    if is_managed {
        plain(&root.join("Worlds"))?;
        plain(save_parent)?;
    }
    let lease = WorldLock::acquire(&save)?;
    let metadata = plain(&save)?;
    let current = crate::world_library::Entry::from_save(
        save.clone(),
        metadata.modified().map_err(io)?,
        metadata.len(),
        &fs::read(&save).map_err(io)?,
    );
    if !metadata.is_file() || current.bytes != entry.bytes || current.saved != entry.saved {
        return Err("World changed since deletion was confirmed; select it again".into());
    }
    tree(&save)?;
    if is_managed {
        tree(save_parent)?;
    } else {
        for path in sidecars(&save) {
            if path.exists() {
                tree(&path)?;
            }
        }
    }
    let trash = root.join(TRASH);
    match fs::create_dir(&trash) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(io(e)),
    }
    if !plain(&trash)?.is_dir() {
        return Err("Invalid world deletion staging root".into());
    }
    let stage = tempfile::Builder::new()
        .prefix("delete-")
        .tempdir_in(&trash)
        .map_err(io)?
        .keep();
    let journal = Journal {
        version: 1,
        save: relative,
        finished: false,
    };
    sc_core::save::write_atomic(&stage.join("journal.json"), &journal)?;
    fs::rename(&save, stage.join("save.json")).map_err(io)?;
    finish(&root, &stage, &journal, Some(lease)).map_err(|e| {
        format!(
            "Deletion pending; remaining data retained at {}: {e}",
            stage.display()
        )
    })
}
/// Refresh workers can finish an already confirmed deletion after a crash.
/// Errors are returned as warnings so healthy worlds remain visible.
pub fn recover(root: &Path) -> Vec<String> {
    let trash = root.join(TRASH);
    if !trash.exists() {
        return Vec::new();
    }
    let result = (|| -> Result<Vec<String>, String> {
        let root = root.canonicalize().map_err(io)?;
        let _allocation = WorldLock::acquire(&root.join("world-library"))?;
        if !plain(&trash)?.is_dir() {
            return Err("Invalid world deletion staging root".into());
        }
        let mut errors = Vec::new();
        for child in fs::read_dir(&trash).map_err(io)? {
            let path = child.map_err(io)?.path();
            let result = (|| {
                if !plain(&path)?.is_dir() {
                    return Err("Invalid deletion transaction".into());
                }
                if fs::read_dir(&path).map_err(io)?.next().is_none() {
                    return fs::remove_dir(&path).map_err(io);
                }
                let journal: Journal =
                    serde_json::from_slice(&fs::read(path.join("journal.json")).map_err(io)?)
                        .map_err(|e| e.to_string())?;
                finish(&root, &path, &journal, None)
            })();
            if let Err(e) = result {
                errors.push(format!("{}: {e}", path.display()));
            }
        }
        Ok(errors)
    })();
    result.unwrap_or_else(|e| vec![e])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world_library::Library;
    use sc_world::world_rules::Mode;
    fn entry(path: &Path) -> Entry {
        let m = fs::metadata(path).unwrap();
        Entry {
            path: path.into(),
            name: "Private test".into(),
            mode: Mode::Survival,
            saved: m.modified().unwrap(),
            bytes: m.len(),
            has_owner: false,
            error: None,
        }
    }
    fn save(root: &Path, relative: &str) -> PathBuf {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"private authoritative state").unwrap();
        path
    }
    fn staged(root: &Path, path: &Path, barrier_present: bool) -> PathBuf {
        let trash = root.join(TRASH);
        fs::create_dir_all(&trash).unwrap();
        let stage = tempfile::Builder::new()
            .prefix("delete-")
            .tempdir_in(&trash)
            .unwrap()
            .keep();
        sc_core::save::write_atomic(
            &stage.join("journal.json"),
            &Journal {
                version: 1,
                save: path.strip_prefix(root).unwrap().into(),
                finished: false,
            },
        )
        .unwrap();
        fs::rename(path, stage.join("save.json")).unwrap();
        if barrier_present {
            barrier(path, &stage).unwrap();
        }
        stage
    }
    #[test]
    fn world_delete_removes_owned_tree_but_preserves_other_worlds_and_import_source() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let first = save(&root, "Worlds/World/world.server.json");
        let second = save(&root, "Worlds/World1/world.server.json");
        let external = save(&root, "original-import/Project.xml");
        let original = fs::read(&second).unwrap();
        fs::create_dir_all(first.with_extension("adventure-restart-source")).unwrap();
        fs::write(first.with_extension("adventure-restart.json"), b"baseline").unwrap();
        Library { root: root.clone() }
            .delete(&entry(&first))
            .unwrap();
        assert!(!first.parent().unwrap().exists());
        assert_eq!(fs::read(second).unwrap(), original);
        assert!(external.is_file());
        assert!(recover(&root).is_empty());
    }
    #[test]
    fn world_delete_rejects_open_world_and_stale_confirmation_without_mutation() {
        let dir = tempfile::tempdir().unwrap();
        let path = save(dir.path(), "Worlds/World/world.server.json");
        let selected = entry(&path);
        let lease = WorldLock::acquire(&path).unwrap();
        assert!(delete(dir.path(), &selected).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"private authoritative state");
        assert!(!dir.path().join(TRASH).exists());
        drop(lease);
        fs::write(&path, b"newer authoritative state with more bytes").unwrap();
        assert!(
            delete(dir.path(), &selected)
                .unwrap_err()
                .contains("changed")
        );
        assert_eq!(
            fs::read(path).unwrap(),
            b"newer authoritative state with more bytes"
        );
        assert!(!dir.path().join(TRASH).exists());
    }
    #[test]
    fn world_delete_legacy_layout_preserves_shared_files_and_original_import() {
        let dir = tempfile::tempdir().unwrap();
        let path = save(dir.path(), "legacy.server.json");
        for p in sidecars(&path) {
            if p.extension().is_some() {
                fs::write(p, b"owned").unwrap();
            }
        }
        let credential = save(dir.path(), "legacy.client.json");
        let v1 = save(dir.path(), "legacy.json");
        delete(dir.path(), &entry(&path)).unwrap();
        assert!(!path.exists());
        assert!(sidecars(&path).iter().all(|p| !p.exists()));
        assert!(credential.is_file() && v1.is_file());
        assert!(dir.path().is_dir());
        assert!(recover(dir.path()).is_empty());
    }
    #[test]
    fn world_delete_recovers_crashes_before_barrier_after_barrier_and_after_move() {
        for phase in 0..4 {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().canonicalize().unwrap();
            let path = save(&root, "Worlds/World/world.server.json");
            let stage = staged(&root, &path, phase >= 1);
            if phase == 2 {
                fs::remove_file(path.join(MARKER)).unwrap(); // crash after mkdir
            }
            if phase == 3 {
                fs::rename(path.parent().unwrap(), stage.join("world")).unwrap();
            }
            assert!(recover(&root).is_empty(), "phase {phase}");
            assert!(!path.parent().unwrap().exists());
            assert!(!stage.exists());
            assert!(recover(&root).is_empty());
        }
    }
    #[test]
    fn world_delete_recovery_preserves_replacement_world_and_staged_original() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let path = save(&root, "Worlds/World/world.server.json");
        let stage = staged(&root, &path, false);
        fs::write(&path, b"replacement world").unwrap();
        assert!(!recover(&root).is_empty());
        assert_eq!(fs::read(&path).unwrap(), b"replacement world");
        assert_eq!(
            fs::read(stage.join("save.json")).unwrap(),
            b"private authoritative state"
        );
    }
    #[test]
    fn world_delete_uncommitted_journal_does_not_delete_its_world() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let path = save(&root, "Worlds/World/world.server.json");
        let stage = staged(&root, &path, false);
        fs::rename(stage.join("save.json"), &path).unwrap();
        assert!(recover(&root).is_empty());
        assert_eq!(fs::read(&path).unwrap(), b"private authoritative state");
        assert!(!stage.exists());
    }
    #[test]
    fn world_delete_pending_recovery_still_respects_the_world_lease() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let path = save(&root, "Worlds/World/world.server.json");
        let stage = staged(&root, &path, true);
        let lease = WorldLock::acquire(&path).unwrap();
        assert!(!recover(&root).is_empty());
        assert!(stage.join("save.json").is_file() && path.is_dir());
        drop(lease);
        assert!(recover(&root).is_empty());
        assert!(!stage.exists() && !path.parent().unwrap().exists());
    }
    #[cfg(windows)]
    #[test]
    fn world_delete_open_file_failure_preserves_journal_and_can_resume() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let path = save(&root, "Worlds/World/world.server.json");
        let other = save(&root, "Worlds/World1/world.server.json");
        let held = save(&root, "Worlds/World/held.bin");
        let file = fs::OpenOptions::new()
            .read(true)
            .share_mode(3)
            .open(held)
            .unwrap();
        assert!(
            delete(&root, &entry(&path))
                .unwrap_err()
                .contains("retained")
        );
        assert!(path.is_dir());
        let stage = fs::read_dir(root.join(TRASH))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        assert_eq!(
            fs::read(stage.join("save.json")).unwrap(),
            b"private authoritative state"
        );
        assert!(stage.join("journal.json").is_file());
        let library = Library { root: root.clone() };
        assert_eq!(library.list().unwrap().len(), 1);
        assert!(other.is_file());
        assert!(!recover(&root).is_empty());
        drop(file);
        assert!(recover(&root).is_empty());
        assert!(!stage.exists() && !path.parent().unwrap().exists());
        assert!(other.is_file());
    }
    #[test]
    fn world_delete_recovery_does_not_create_missing_world_directory() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let path = save(&root, "Worlds/World/world.server.json");
        let stage = staged(&root, &path, false);
        fs::remove_dir(path.parent().unwrap()).unwrap();
        assert!(recover(&root).is_empty());
        assert!(!path.parent().unwrap().exists() && !stage.exists());
    }
    #[test]
    fn world_delete_rejects_foreign_paths_and_malformed_recovery_paths() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let path = save(outside.path(), "foreign.server.json");
        assert!(delete(dir.path(), &entry(&path)).is_err());
        for relative in [
            "../foreign.server.json",
            "Worlds/../foreign.server.json",
            "foreign/other.server.json",
            "Worlds/World/other.server.json",
        ] {
            assert!(managed(Path::new(relative)).is_err());
        }
        assert!(path.is_file());
    }
    #[test]
    fn world_delete_read_only_failure_keeps_every_byte_before_commit() {
        let dir = tempfile::tempdir().unwrap();
        let path = save(dir.path(), "Worlds/World/world.server.json");
        let owned = path.parent().unwrap().join("protected.bin");
        fs::write(&owned, b"protected").unwrap();
        let initial = fs::metadata(&owned).unwrap().permissions();
        let mut permissions = initial.clone();
        permissions.set_readonly(true);
        fs::set_permissions(&owned, permissions).unwrap();
        let result = delete(dir.path(), &entry(&path));
        fs::set_permissions(&owned, initial).unwrap();
        assert!(result.is_err());
        assert_eq!(fs::read(path).unwrap(), b"private authoritative state");
        assert_eq!(fs::read(owned).unwrap(), b"protected");
        assert!(!dir.path().join(TRASH).exists());
    }
    #[test]
    fn world_delete_barrier_blocks_production_core_open() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let path = save(&root, "Worlds/World/world.server.json");
        staged(&root, &path, true);
        let catalog = sc_world::catalog::Catalog::load(Path::new("assets")).unwrap();
        assert!(
            sc_sim::authority::Core::open(
                sc_sim::authority::Config {
                    seed: 42,
                    flat: true,
                    survival: true,
                    save: path.clone(),
                    source: None,
                    natural_spawning: false,
                },
                catalog
            )
            .is_err()
        );
        assert!(path.is_dir());
        assert!(recover(&root).is_empty());
    }
    #[cfg(windows)]
    #[test]
    fn world_delete_cleanup_failure_keeps_completion_marker_until_final_removal() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let path = save(&root, "Worlds/World/world.server.json");
        let stage = staged(&root, &path, true);
        fs::rename(path.parent().unwrap(), stage.join("world")).unwrap();
        let journal: Journal =
            serde_json::from_slice(&fs::read(stage.join("journal.json")).unwrap()).unwrap();
        complete(&stage, &journal).unwrap();
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(3)
            .open(stage.join("journal.json"))
            .unwrap();
        assert!(!recover(&root).is_empty());
        assert!(!path.parent().unwrap().exists());
        assert!(stage.join("journal.json").is_file());
        // The payload tree can already be gone, so its presence cannot be used
        // as the only durable completion marker.
        let journal: Journal =
            serde_json::from_slice(&fs::read(stage.join("journal.json")).unwrap()).unwrap();
        assert!(journal.finished);
        assert!(!stage.join("world").exists() && !stage.join("save.json").exists());
        drop(held);
        assert!(recover(&root).is_empty());
        assert!(!stage.exists());
    }
    #[cfg(windows)]
    #[test]
    fn world_delete_rejects_junctions_inside_owned_world_without_touching_target() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let path = save(dir.path(), "Worlds/World/world.server.json");
        let protected = save(outside.path(), "protected.txt");
        let link = path.parent().unwrap().join("junction");
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link.to_string_lossy().replace('/', "\\"))
            .arg(outside.path())
            .output()
            .unwrap();
        assert!(
            status.status.success(),
            "{}",
            String::from_utf8_lossy(&status.stderr)
        );
        let result = delete(dir.path(), &entry(&path));
        // Remove only the junction itself; never recursively traverse it.
        fs::remove_dir(&link).unwrap();
        assert!(result.unwrap_err().contains("junctions"));
        assert!(path.is_file() && protected.is_file());
    }
}
