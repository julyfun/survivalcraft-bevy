//! Runtime mod packages: manifest validation, dual BLAKE3 hashing, dependency
//! ordering, and bounded client content archives (excluding server code).
use crate::creatures::CreatureDef;
use crate::geography::HeightProgram;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

mod bundle;
mod cache;
mod dependencies;
mod discovery;
#[cfg(test)]
mod tests;

pub use bundle::pack_client_bundle;
pub use cache::{
    clear_mod_cache, inspect_mod_cache, unpack_client_bundle_to_cache, verify_cached_mod,
};
pub use dependencies::{missing_dependencies, toggle_mod_with_deps};
pub use discovery::{
    diagnose_saved_mod, discover_client_only_mods, discover_enabled_client_only_mods,
    discover_server_mods, inspect_local_mods, load_saved_mods, load_selected_server_mods,
};

pub use sc_mod_api::{API_FLOOR, API_LEVEL};
pub const MAX_MOD_COMPRESSED_BYTES: usize = 1024 * 1024;
pub const MAX_MOD_UNCOMPRESSED_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_MOD_FILES: usize = 64;
pub const MAX_CLIENT_MOD_UNCOMPRESSED_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_CLIENT_MOD_FILES: usize = 512;
pub const MAX_SERVER_MODS: usize = 32;

pub use crate::protocol::codec::{decode_base64, encode_base64};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModKind {
    ClientOnly,
    ServerClient,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModManifest {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub version: String,
    pub kind: ModKind,
    pub min_api: u32,
    #[serde(default)]
    pub dependencies: Vec<String>,
}

impl ModManifest {
    pub fn display_name(&self) -> &str {
        if self.name.is_empty() {
            &self.id
        } else {
            &self.name
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedMod {
    pub id: String,
    pub version: String,
    pub hash: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModSummary {
    pub id: String,
    pub version: String,
    pub content_hash: String,
    pub size_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientModMount {
    pub landform_hash: Option<[u8; 32]>,
    pub id: String,
    pub root: PathBuf,
    pub locale_en: Option<String>,
    pub locale_zh: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledModInfo {
    pub manifest: ModManifest,
    pub root: PathBuf,
    pub full_hash: String,
    pub creature_count: usize,
    pub has_wasm: bool,
    pub has_terrain: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrokenModInfo {
    pub dir_name: String,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalModInventory {
    pub installed: Vec<InstalledModInfo>,
    pub broken: Vec<BrokenModInfo>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModCacheStats {
    pub packages: usize,
    pub total_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SavedModStatus {
    Ready,
    Missing,
    Mismatch {
        found_version: String,
        found_hash: String,
    },
    Invalid(String),
}

#[derive(Clone, Debug)]
pub struct LoadedMod {
    pub manifest: ModManifest,
    pub root: PathBuf,
    pub creatures: Vec<CreatureDef>,
    pub terrain: Option<Arc<HeightProgram>>,
    pub wasm: Option<Vec<u8>>,
    pub client_bundle: Vec<u8>,
    pub full_hash: String,
    pub content_hash: String,
    pub locale_en: Option<String>,
    pub locale_zh: Option<String>,
}

pub fn resolve_terrain_program(
    mods: &[LoadedMod],
    flat: bool,
    has_source: bool,
) -> Result<Option<Arc<HeightProgram>>, String> {
    let mut providers = mods
        .iter()
        .filter_map(|m| m.terrain.as_ref().map(|p| (&m.manifest.id, p)));
    let Some((id, program)) = providers.next() else {
        return Ok(None);
    };
    if let Some((other, _)) = providers.next() {
        return Err(format!(
            "Mods '{id}' and '{other}' both provide terrain.json"
        ));
    }
    if flat || has_source {
        return Err(format!(
            "Mod '{id}': terrain.json cannot be used with flat or imported worlds"
        ));
    }
    Ok(Some(program.clone()))
}

impl LoadedMod {
    pub fn saved_mod(&self) -> SavedMod {
        SavedMod {
            id: self.manifest.id.clone(),
            version: self.manifest.version.clone(),
            hash: self.full_hash.clone(),
        }
    }

    pub fn summary(&self) -> ModSummary {
        ModSummary {
            id: self.manifest.id.clone(),
            version: self.manifest.version.clone(),
            content_hash: self.content_hash.clone(),
            size_bytes: self.client_bundle.len() as u64,
        }
    }

    pub fn client_mount(&self) -> ClientModMount {
        ClientModMount {
            landform_hash: self.terrain.as_deref().map(crate::terrain::landform_hash),
            id: self.manifest.id.clone(),
            root: self.root.clone(),
            locale_en: self.locale_en.clone(),
            locale_zh: self.locale_zh.clone(),
        }
    }
}

pub fn valid_mod_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    (2..=32).contains(&bytes.len())
        && bytes[0].is_ascii_lowercase()
        && bytes[1..]
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_')
        && id != "imported"
        && id != "mods"
}

pub fn valid_version(v: &str) -> bool {
    let bytes = v.as_bytes();
    (1..=32).contains(&bytes.len())
        && bytes.iter().all(|b| {
            b.is_ascii_alphanumeric() || matches!(*b, b'.' | b'_' | b'-' | b'+')
        })
}

pub fn valid_hash(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

pub fn valid_rel_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 240
        && !path.bytes().any(|b| b < 0x20)
        && !path.contains('\\')
        && !path.contains(':')
        && !path.starts_with('/')
        && path
            .split('/')
            .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

fn is_wasm_path(rel: &str) -> bool {
    rel.to_ascii_lowercase().ends_with(".wasm")
}

fn allowed_rel_path(rel: &str, kind: ModKind) -> bool {
    if !valid_rel_path(rel) {
        return false;
    }
    match rel {
        "mod.toml" | "locales/en-US.ftl" | "locales/zh-CN.ftl" => true,
        "creatures.json" | "terrain.json" | "server.wasm" => kind == ModKind::ServerClient,
        _ => {
            if is_wasm_path(rel) {
                return false;
            }
            if !rel.starts_with("assets/") {
                return false;
            }
            let ext = Path::new(rel).extension().and_then(|e| e.to_str());
            if matches!(ext, Some("glb" | "png")) {
                return true;
            }
            kind == ModKind::ClientOnly
                && (rel == "assets/shaders/water.wesl"
                    || ((rel.starts_with("assets/Audio/") || rel.starts_with("assets/Music/"))
                        && matches!(ext, Some("wav" | "ogg"))))
        }
    }
}

fn validate_manifest(manifest: &ModManifest) -> Result<(), String> {
    if !valid_mod_id(&manifest.id) {
        return Err(format!("Invalid mod id '{}'", manifest.id));
    }
    if manifest.name.chars().count() > 64
        || manifest.name.chars().any(char::is_control)
        || manifest.name != manifest.name.trim()
    {
        return Err(format!("Mod '{}': invalid display name", manifest.id));
    }
    if !valid_version(&manifest.version) {
        return Err(format!(
            "Mod '{}': invalid version '{}'",
            manifest.id, manifest.version
        ));
    }
    if manifest.min_api < API_FLOOR || manifest.min_api > API_LEVEL {
        return Err(format!(
            "Mod '{}' requires API level {}, supported range is {}..={}",
            manifest.id, manifest.min_api, API_FLOOR, API_LEVEL
        ));
    }
    let mut seen = BTreeSet::new();
    for dep in &manifest.dependencies {
        if !valid_mod_id(dep) || dep == &manifest.id || !seen.insert(dep.as_str()) {
            return Err(format!(
                "Mod '{}': invalid or duplicate dependency '{}'",
                manifest.id, dep
            ));
        }
    }
    Ok(())
}

fn hash_entries<'a>(entries: impl Iterator<Item = (&'a str, &'a [u8])>) -> String {
    let mut hasher = blake3::Hasher::new();
    for (path, bytes) in entries {
        hasher.update(&(path.len() as u64).to_le_bytes());
        hasher.update(path.as_bytes());
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    }
    hasher.finalize().to_hex().to_string()
}

fn parse_creatures(id: &str, bytes: &[u8]) -> Result<Vec<CreatureDef>, String> {
    let defs: Vec<CreatureDef> = serde_json::from_slice(bytes)
        .map_err(|e| format!("Mod '{id}': invalid creatures.json: {e}"))?;
    let prefix = format!("{id}:");
    let mut names = BTreeSet::new();
    for def in &defs {
        let Some(suffix) = def.name.strip_prefix(&prefix) else {
            return Err(format!(
                "Mod '{id}': creature '{}' must use namespace '{prefix}'",
                def.name
            ));
        };
        if suffix.is_empty() || !def.valid_name() || !names.insert(def.name.as_str()) {
            return Err(format!(
                "Mod '{id}': invalid or duplicate creature name '{}'",
                def.name
            ));
        }
    }
    Ok(defs)
}

fn parse_locale(id: &str, path: &str, bytes: &[u8]) -> Result<String, String> {
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .map_err(|e| format!("Mod '{id}': {path} is not valid UTF-8: {e}"))
}

fn scan_dir_paths(
    root: &Path,
    dir: &Path,
    out: &mut BTreeMap<String, (PathBuf, usize)>,
    total_bytes: &mut usize,
    max_files: usize,
    max_bytes: usize,
) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("Cannot read {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("Cannot read entry in {}: {e}", dir.display()))?;
        let path = entry.path();
        let meta =
            fs::symlink_metadata(&path).map_err(|e| format!("Cannot stat {}: {e}", path.display()))?;
        if meta.file_type().is_symlink() {
            return Err(format!("Symlinks are forbidden in mod packages: {}", path.display()));
        }
        if meta.is_dir() {
            scan_dir_paths(root, &path, out, total_bytes, max_files, max_bytes)?;
            continue;
        }
        if !meta.is_file() {
            return Err(format!("Unsupported file type in mod package: {}", path.display()));
        }
        if out.len() >= max_files {
            return Err(format!("Mod package exceeds file limit ({max_files})"));
        }
        let rel = path
            .strip_prefix(root)
            .map_err(|e| e.to_string())?
            .components()
            .map(|c| c.as_os_str().to_str().ok_or("Non-UTF-8 path in mod package"))
            .collect::<Result<Vec<_>, _>>()?
            .join("/");
        if !valid_rel_path(&rel) {
            return Err(format!("Invalid relative path in mod package: '{rel}'"));
        }
        let len = usize::try_from(meta.len())
            .map_err(|_| format!("Mod package exceeds uncompressed size limit ({max_bytes} bytes)"))?;
        *total_bytes = total_bytes
            .checked_add(len)
            .filter(|&total| total <= max_bytes)
            .ok_or_else(|| {
                format!("Mod package exceeds uncompressed size limit ({max_bytes} bytes)")
            })?;
        if out.insert(rel, (path, len)).is_some() {
            return Err("Duplicate path in mod package".into());
        }
    }
    Ok(())
}

fn collect_dir_files(root: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut paths = BTreeMap::new();
    let mut total_bytes = 0;
    scan_dir_paths(
        root,
        root,
        &mut paths,
        &mut total_bytes,
        MAX_MOD_FILES,
        MAX_MOD_UNCOMPRESSED_BYTES,
    )?;
    let mut files = BTreeMap::new();
    for (rel, (path, expected_len)) in paths {
        let bytes = fs::read(&path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
        if bytes.len() != expected_len {
            return Err(format!("File changed while reading mod package: {rel}"));
        }
        files.insert(rel, bytes);
    }
    Ok(files)
}

fn read_manifest(root: &Path) -> Result<ModManifest, String> {
    let manifest_path = root.join("mod.toml");
    let meta = fs::symlink_metadata(&manifest_path)
        .map_err(|e| format!("Missing or unreadable {}: {e}", manifest_path.display()))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(format!("Invalid mod.toml at {}", manifest_path.display()));
    }
    if meta.len() as usize > MAX_MOD_UNCOMPRESSED_BYTES {
        return Err("mod.toml exceeds size limit".into());
    }
    let bytes =
        fs::read(&manifest_path).map_err(|e| format!("Cannot read {}: {e}", manifest_path.display()))?;
    let text =
        std::str::from_utf8(&bytes).map_err(|e| format!("mod.toml is not valid UTF-8: {e}"))?;
    let manifest: ModManifest =
        toml::from_str(text).map_err(|e| format!("Invalid mod.toml in {}: {e}", root.display()))?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

struct ParsedPackage {
    manifest: ModManifest,
    creatures: Vec<CreatureDef>,
    terrain: Option<Arc<HeightProgram>>,
    wasm: Option<Vec<u8>>,
    locale_en: Option<String>,
    locale_zh: Option<String>,
}

fn parse_package_files(
    id: &str,
    kind: ModKind,
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<ParsedPackage, String> {
    let Some(manifest_bytes) = files.get("mod.toml") else {
        return Err(format!("Mod '{id}': missing mod.toml"));
    };
    let manifest_text = std::str::from_utf8(manifest_bytes)
        .map_err(|e| format!("Mod '{id}': mod.toml is not valid UTF-8: {e}"))?;
    let manifest: ModManifest =
        toml::from_str(manifest_text).map_err(|e| format!("Mod '{id}': invalid mod.toml: {e}"))?;
    validate_manifest(&manifest)?;
    if manifest.id != id {
        return Err(format!(
            "Mod manifest id '{}' does not match expected '{id}'",
            manifest.id
        ));
    }
    if manifest.kind != kind {
        return Err(format!("Mod '{id}': unexpected mod kind"));
    }
    for rel in files.keys() {
        if !allowed_rel_path(rel, kind) {
            return Err(format!("Mod '{id}': disallowed package file '{rel}'"));
        }
    }
    let creatures = match files.get("creatures.json") {
        Some(bytes) => parse_creatures(id, bytes)?,
        None => Vec::new(),
    };
    let terrain = files
        .get("terrain.json")
        .map(|bytes| {
            let program: HeightProgram =
                serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
            program.validate()?;
            Ok::<_, String>(Arc::new(program))
        })
        .transpose()
        .map_err(|e| format!("Mod '{id}': invalid terrain.json: {e}"))?;
    let wasm = files.get("server.wasm").cloned();
    let locale_en = files
        .get("locales/en-US.ftl")
        .map(|b| parse_locale(id, "locales/en-US.ftl", b))
        .transpose()?;
    let locale_zh = files
        .get("locales/zh-CN.ftl")
        .map(|b| parse_locale(id, "locales/zh-CN.ftl", b))
        .transpose()?;
    Ok(ParsedPackage {
        manifest,
        creatures,
        terrain,
        wasm,
        locale_en,
        locale_zh,
    })
}

pub fn save_root_for_world(save_path: &Path) -> Option<PathBuf> {
    let parent = save_path.parent()?;
    if parent.as_os_str().is_empty() {
        return None;
    }
    if let Some(worlds) = parent.parent()
        && worlds.file_name().is_some_and(|name| name == "Worlds")
    {
        return worlds
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf);
    }
    Some(parent.to_path_buf())
}

pub fn mods_dir_for_save(save_path: &Path) -> Option<PathBuf> {
    save_root_for_world(save_path).map(|root| root.join("mods"))
}
