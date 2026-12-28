use super::dependencies::topo_sort;
use super::*;
use std::io::Read;

pub(super) fn load_server_mod_dir(root: &Path) -> Result<LoadedMod, String> {
    let manifest = read_manifest(root)?;
    if manifest.kind != ModKind::ServerClient {
        return Err(format!("Mod '{}' is not a server_client mod", manifest.id));
    }
    let files = collect_dir_files(root)?;
    let ParsedPackage {
        manifest,
        creatures,
        terrain,
        wasm,
        locale_en,
        locale_zh,
    } = parse_package_files(&manifest.id, ModKind::ServerClient, &files)?;
    let full_hash = hash_entries(files.iter().map(|(k, v)| (k.as_str(), v.as_slice())));
    let content_hash = hash_entries(
        files
            .iter()
            .filter(|(k, _)| k.as_str() != "server.wasm")
            .map(|(k, v)| (k.as_str(), v.as_slice())),
    );
    let client_bundle = pack_client_bundle(&files)?;
    Ok(LoadedMod {
        manifest,
        root: root.to_path_buf(),
        creatures,
        terrain,
        wasm,
        client_bundle,
        full_hash,
        content_hash,
        locale_en,
        locale_zh,
    })
}

fn list_mod_dirs(mods_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = match fs::read_dir(mods_dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("Cannot read {}: {e}", mods_dir.display())),
    };
    let mut dirs = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            continue;
        }
        if path.join("mod.toml").exists() {
            dirs.push(path);
        }
    }
    dirs.sort();
    Ok(dirs)
}

fn scan_server_mods(
    mods_dir: &Path,
    only: Option<&BTreeSet<&str>>,
) -> Result<BTreeMap<String, LoadedMod>, String> {
    let mut mods = BTreeMap::new();
    for dir in list_mod_dirs(mods_dir)? {
        let manifest = match read_manifest(&dir) {
            Ok(parsed) => parsed,
            Err(_) if only.is_some() => continue,
            Err(error) => return Err(error),
        };
        if manifest.kind != ModKind::ServerClient {
            continue;
        }
        if only.is_some_and(|filter| !filter.contains(manifest.id.as_str())) {
            continue;
        }
        let loaded = load_server_mod_dir(&dir)?;
        let id = loaded.manifest.id.clone();
        if mods.insert(id.clone(), loaded).is_some() {
            return Err(format!("Duplicate mod id '{id}'"));
        }
    }
    Ok(mods)
}

fn valid_wasm_header(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\0asm\x01\x00\x00\x00")
}

pub fn discover_server_mods(mods_dir: &Path) -> Result<Vec<LoadedMod>, String> {
    let mods = scan_server_mods(mods_dir, None)?;
    if mods.len() > MAX_SERVER_MODS {
        return Err(format!("Too many server mods (limit is {MAX_SERVER_MODS})"));
    }
    topo_sort(mods, |m| &m.manifest.dependencies, "Mod")
}

pub fn load_selected_server_mods(
    mods_dir: &Path,
    selected: &BTreeSet<String>,
) -> Result<Vec<LoadedMod>, String> {
    if selected.is_empty() {
        return Ok(Vec::new());
    }
    if selected.len() > MAX_SERVER_MODS {
        return Err(format!("Too many server mods (limit is {MAX_SERVER_MODS})"));
    }
    let filter: BTreeSet<&str> = selected.iter().map(String::as_str).collect();
    let mods = scan_server_mods(mods_dir, Some(&filter))?;
    for id in selected {
        if !mods.contains_key(id) {
            return Err(format!("Selected mod '{id}' is missing"));
        }
    }
    topo_sort(mods, |m| &m.manifest.dependencies, "Mod")
}

fn should_buffer_for_inspect(rel: &str) -> bool {
    matches!(
        rel,
        "mod.toml"
            | "creatures.json"
            | "terrain.json"
            | "server.wasm"
            | "locales/en-US.ftl"
            | "locales/zh-CN.ftl"
    )
}

pub(super) fn inspect_mod_dir(dir: &Path) -> Result<InstalledModInfo, String> {
    let manifest = read_manifest(dir)?;
    let (max_files, max_bytes) = if manifest.kind == ModKind::ClientOnly {
        (MAX_CLIENT_MOD_FILES, MAX_CLIENT_MOD_UNCOMPRESSED_BYTES)
    } else {
        (MAX_MOD_FILES, MAX_MOD_UNCOMPRESSED_BYTES)
    };
    let mut paths = BTreeMap::new();
    let mut total_bytes = 0usize;
    scan_dir_paths(dir, dir, &mut paths, &mut total_bytes, max_files, max_bytes)?;
    let mut hasher = blake3::Hasher::new();
    let mut metadata_files = BTreeMap::new();
    let mut buf = [0u8; 64 * 1024];
    for (rel, (path, expected_len)) in &paths {
        if !allowed_rel_path(rel, manifest.kind) {
            return Err(format!(
                "Mod '{}': disallowed package file '{rel}'",
                manifest.id
            ));
        }
        let mut file =
            fs::File::open(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
        let file_len = usize::try_from(file.metadata().map_err(|e| e.to_string())?.len())
            .map_err(|_| format!("File too large in mod package: {rel}"))?;
        if file_len != *expected_len {
            return Err(format!("File changed while reading mod package: {rel}"));
        }
        hasher.update(&(rel.len() as u64).to_le_bytes());
        hasher.update(rel.as_bytes());
        hasher.update(&(file_len as u64).to_le_bytes());
        let mut captured = should_buffer_for_inspect(rel).then(Vec::new);
        let mut read_total = 0usize;
        loop {
            let n = file
                .read(&mut buf)
                .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
            if n == 0 {
                break;
            }
            read_total += n;
            hasher.update(&buf[..n]);
            if let Some(out) = captured.as_mut() {
                out.extend_from_slice(&buf[..n]);
            }
        }
        if read_total != file_len {
            return Err(format!("File changed while reading mod package: {rel}"));
        }
        if let Some(data) = captured {
            metadata_files.insert(rel.clone(), data);
        }
    }
    let parsed = parse_package_files(&manifest.id, manifest.kind, &metadata_files)?;
    if let Some(wasm) = parsed.wasm.as_deref()
        && !valid_wasm_header(wasm)
    {
        return Err(format!(
            "Mod '{}': server.wasm is not a valid WebAssembly binary module",
            manifest.id
        ));
    }
    Ok(InstalledModInfo {
        manifest: parsed.manifest,
        root: dir.to_path_buf(),
        full_hash: hasher.finalize().to_hex().to_string(),
        creature_count: parsed.creatures.len(),
        has_wasm: parsed.wasm.is_some(),
        has_terrain: parsed.terrain.is_some(),
    })
}

pub fn inspect_local_mods(mods_dir: &Path) -> Result<LocalModInventory, String> {
    let entries = match fs::read_dir(mods_dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(LocalModInventory::default());
        }
        Err(e) => return Err(format!("Cannot read {}: {e}", mods_dir.display())),
    };
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("Cannot read entry in {}: {e}", mods_dir.display()))?;
        paths.push(entry.path());
    }
    paths.sort();

    let mut installed_by_id: BTreeMap<String, (String, InstalledModInfo)> = BTreeMap::new();
    let mut duplicate_ids: BTreeSet<String> = BTreeSet::new();
    let mut broken: Vec<BrokenModInfo> = Vec::new();
    for path in paths {
        let dir_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(e) => {
                broken.push(BrokenModInfo {
                    dir_name,
                    error: e.to_string(),
                });
                continue;
            }
        };
        if meta.file_type().is_symlink() {
            broken.push(BrokenModInfo {
                dir_name,
                error: "Symlinks are forbidden in mods directory".into(),
            });
            continue;
        }
        if !meta.is_dir() {
            continue;
        }
        match inspect_mod_dir(&path) {
            Ok(info) => {
                let id = info.manifest.id.clone();
                if duplicate_ids.contains(&id) {
                    broken.push(BrokenModInfo {
                        dir_name,
                        error: format!("Duplicate mod id '{id}'"),
                    });
                } else if let Some((prev_dir, _)) = installed_by_id.remove(&id) {
                    duplicate_ids.insert(id.clone());
                    let msg = format!("Duplicate mod id '{id}'");
                    broken.push(BrokenModInfo {
                        dir_name: prev_dir,
                        error: msg.clone(),
                    });
                    broken.push(BrokenModInfo {
                        dir_name,
                        error: msg,
                    });
                } else {
                    installed_by_id.insert(id, (dir_name, info));
                }
            }
            Err(error) => broken.push(BrokenModInfo { dir_name, error }),
        }
    }
    broken.sort_by(|a, b| a.dir_name.cmp(&b.dir_name));
    Ok(LocalModInventory {
        installed: installed_by_id
            .into_values()
            .map(|(_, info)| info)
            .collect(),
        broken,
    })
}

pub fn diagnose_saved_mod(inventory: &LocalModInventory, saved: &SavedMod) -> SavedModStatus {
    if let Some(info) = inventory
        .installed
        .iter()
        .find(|m| m.manifest.id == saved.id)
    {
        if info.manifest.kind != ModKind::ServerClient {
            return SavedModStatus::Invalid("Expected server_client mod, found client_only".into());
        }
        if info.manifest.version == saved.version && info.full_hash == saved.hash {
            return SavedModStatus::Ready;
        }
        return SavedModStatus::Mismatch {
            found_version: info.manifest.version.clone(),
            found_hash: info.full_hash.clone(),
        };
    }
    let id_colon = format!("Mod '{}':", saved.id);
    let id_space = format!("Mod '{}' ", saved.id);
    let id_dup = format!("Duplicate mod id '{}'", saved.id);
    if let Some(broken) = inventory.broken.iter().find(|b| {
        b.dir_name == saved.id
            || b.error.starts_with(&id_colon)
            || b.error.starts_with(&id_space)
            || b.error == id_dup
    }) {
        return SavedModStatus::Invalid(broken.error.clone());
    }
    SavedModStatus::Missing
}

pub fn load_saved_mods(mods_dir: &Path, saved: &[SavedMod]) -> Result<Vec<LoadedMod>, String> {
    if saved.is_empty() {
        return Ok(Vec::new());
    }
    if saved.len() > MAX_SERVER_MODS {
        return Err(format!("Too many saved mods (limit is {MAX_SERVER_MODS})"));
    }
    let mut filter = BTreeSet::new();
    for req in saved {
        if !filter.insert(req.id.as_str()) {
            return Err(format!("Duplicate saved mod entry '{}'", req.id));
        }
    }
    let mut available = scan_server_mods(mods_dir, Some(&filter))?;
    let mut selected = BTreeMap::new();
    for req in saved {
        let Some(loaded) = available.remove(&req.id) else {
            return Err(format!(
                "Required mod '{}' v{} is missing",
                req.id,
                req.version
            ));
        };
        if loaded.manifest.version != req.version || loaded.full_hash != req.hash {
            return Err(format!(
                "Mod '{}' does not match saved world (expected v{} {}, found v{} {})",
                req.id, req.version, req.hash, loaded.manifest.version, loaded.full_hash
            ));
        }
        selected.insert(req.id.clone(), loaded);
    }
    topo_sort(selected, |m| &m.manifest.dependencies, "Mod")
}

pub fn discover_enabled_client_only_mods(
    mods_dir: &Path,
    disabled: &BTreeSet<String>,
) -> Result<Vec<ClientModMount>, String> {
    let mut mounts = BTreeMap::new();
    for dir in list_mod_dirs(mods_dir)? {
        let Ok(manifest) = read_manifest(&dir) else {
            continue;
        };
        if manifest.kind != ModKind::ClientOnly || disabled.contains(&manifest.id) {
            continue;
        }
        let mut paths = BTreeMap::new();
        let mut total_bytes = 0usize;
        scan_dir_paths(
            &dir,
            &dir,
            &mut paths,
            &mut total_bytes,
            MAX_CLIENT_MOD_FILES,
            MAX_CLIENT_MOD_UNCOMPRESSED_BYTES,
        )?;
        let mut metadata_files = BTreeMap::new();
        for (rel, (path, _)) in &paths {
            if !allowed_rel_path(rel, ModKind::ClientOnly) {
                return Err(format!(
                    "Mod '{}': disallowed package file '{rel}'",
                    manifest.id
                ));
            }
            if should_buffer_for_inspect(rel) {
                let bytes = fs::read(path)
                    .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
                metadata_files.insert(rel.clone(), bytes);
            }
        }
        let ParsedPackage {
            manifest,
            locale_en,
            locale_zh,
            ..
        } = parse_package_files(&manifest.id, ModKind::ClientOnly, &metadata_files)?;
        if mounts.contains_key(&manifest.id) {
            return Err(format!("Duplicate client_only mod '{}'", manifest.id));
        }
        mounts.insert(
            manifest.id.clone(),
            ClientModMount {
                landform_hash: None,
                id: manifest.id,
                root: dir,
                locale_en,
                locale_zh,
            },
        );
    }
    Ok(mounts.into_values().collect())
}

pub fn discover_client_only_mods(mods_dir: &Path) -> Result<Vec<ClientModMount>, String> {
    discover_enabled_client_only_mods(mods_dir, &BTreeSet::new())
}
