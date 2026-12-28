use super::bundle::unpack_entries;
use super::*;

pub fn verify_cached_mod(cache_root: &Path, summary: &ModSummary) -> Option<ClientModMount> {
    if !valid_mod_id(&summary.id) || !valid_hash(&summary.content_hash) {
        return None;
    }
    let root = cache_root.join(&summary.content_hash);
    let meta = fs::symlink_metadata(&root).ok()?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return None;
    }
    let files = collect_dir_files(&root).ok()?;
    if files.keys().any(|k| is_wasm_path(k)) {
        return None;
    }
    let ParsedPackage {
        manifest,
        terrain,
        locale_en,
        locale_zh,
        ..
    } = parse_package_files(&summary.id, ModKind::ServerClient, &files).ok()?;
    let actual_hash = hash_entries(files.iter().map(|(k, v)| (k.as_str(), v.as_slice())));
    if actual_hash != summary.content_hash || manifest.version != summary.version {
        return None;
    }
    Some(ClientModMount {
        landform_hash: terrain.as_deref().map(crate::terrain::landform_hash),
        id: manifest.id,
        root,
        locale_en,
        locale_zh,
    })
}

pub fn unpack_client_bundle_to_cache(
    compressed: &[u8],
    expected_id: &str,
    expected_content_hash: &str,
    cache_root: &Path,
) -> Result<ClientModMount, String> {
    if !valid_mod_id(expected_id) || !valid_hash(expected_content_hash) {
        return Err("Invalid mod id or content hash".into());
    }
    let files = unpack_entries(compressed)?;
    let ParsedPackage {
        manifest,
        terrain,
        locale_en,
        locale_zh,
        ..
    } = parse_package_files(expected_id, ModKind::ServerClient, &files)?;
    let actual_hash = hash_entries(files.iter().map(|(k, v)| (k.as_str(), v.as_slice())));
    if actual_hash != expected_content_hash {
        return Err(format!(
            "Mod '{expected_id}': content hash mismatch (expected {expected_content_hash}, got {actual_hash})"
        ));
    }
    fs::create_dir_all(cache_root).map_err(|e| e.to_string())?;
    let target = cache_root.join(expected_content_hash);
    let summary = ModSummary {
        id: manifest.id.clone(),
        version: manifest.version.clone(),
        content_hash: expected_content_hash.to_owned(),
        size_bytes: compressed.len() as u64,
    };
    if let Some(existing) = verify_cached_mod(cache_root, &summary) {
        return Ok(existing);
    }
    let staging = tempfile::tempdir_in(cache_root).map_err(|e| e.to_string())?;
    for (rel, data) in &files {
        let dest = staging.path().join(rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&dest, data).map_err(|e| e.to_string())?;
    }
    if let Ok(meta) = fs::symlink_metadata(&target) {
        if meta.file_type().is_symlink() || !meta.is_dir() {
            fs::remove_file(&target).map_err(|e| e.to_string())?;
        } else {
            fs::remove_dir_all(&target).map_err(|e| e.to_string())?;
        }
    }
    let temp_path = staging.keep();
    if let Err(err) = fs::rename(&temp_path, &target) {
        let _ = fs::remove_dir_all(&temp_path);
        if let Some(existing) = verify_cached_mod(cache_root, &summary) {
            return Ok(existing);
        }
        return Err(format!("Cannot install cached mod '{expected_id}': {err}"));
    }
    Ok(ClientModMount {
        landform_hash: terrain.as_deref().map(crate::terrain::landform_hash),
        id: manifest.id,
        root: target,
        locale_en,
        locale_zh,
    })
}

fn dir_size_bytes(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            total = total.saturating_add(dir_size_bytes(&path));
        } else if meta.is_file() {
            total = total.saturating_add(meta.len());
        }
    }
    total
}

pub fn inspect_mod_cache(cache_root: &Path) -> ModCacheStats {
    let Ok(meta) = fs::symlink_metadata(cache_root) else {
        return ModCacheStats::default();
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return ModCacheStats::default();
    }
    let Ok(entries) = fs::read_dir(cache_root) else {
        return ModCacheStats::default();
    };
    let mut stats = ModCacheStats::default();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(entry_meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if entry_meta.file_type().is_symlink() || !entry_meta.is_dir() {
            continue;
        }
        stats.packages += 1;
        stats.total_bytes = stats.total_bytes.saturating_add(dir_size_bytes(&path));
    }
    stats
}

pub fn clear_mod_cache(cache_root: &Path) -> Result<(), String> {
    let meta = match fs::symlink_metadata(cache_root) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("Cannot inspect mod cache: {e}")),
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err("Refusing to clear non-directory mod cache path".into());
    }
    fs::remove_dir_all(cache_root).map_err(|e| format!("Cannot clear mod cache: {e}"))
}
