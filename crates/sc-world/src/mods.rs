//! Runtime mod packages: manifest validation, dual BLAKE3 hashing, dependency
//! ordering, and bounded client content archives (excluding server code).
use crate::creatures::CreatureDef;
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use sc_core::noise::HeightProgram;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

pub use sc_mod_api::{API_FLOOR, API_LEVEL};
pub const MAX_MOD_COMPRESSED_BYTES: usize = 1024 * 1024;
pub const MAX_MOD_UNCOMPRESSED_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_MOD_FILES: usize = 64;
pub const MAX_CLIENT_MOD_UNCOMPRESSED_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_CLIENT_MOD_FILES: usize = 512;
pub const MAX_SERVER_MODS: usize = 32;

pub use crate::wire_codec::{decode_base64, encode_base64};

const ARCHIVE_MAGIC: &[u8; 4] = b"SCM1";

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

fn collect_dir_files(
    root: &Path,
    dir: &Path,
    out: &mut BTreeMap<String, Vec<u8>>,
    total_bytes: &mut usize,
    max_files: usize,
    max_bytes: usize,
) -> Result<(), String> {
    let mut paths = BTreeMap::new();
    scan_dir_paths(root, dir, &mut paths, total_bytes, max_files, max_bytes)?;
    for (rel, (path, expected_len)) in paths {
        let bytes = fs::read(&path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
        if bytes.len() != expected_len {
            return Err(format!("File changed while reading mod package: {rel}"));
        }
        out.insert(rel, bytes);
    }
    Ok(())
}

fn read_manifest(root: &Path) -> Result<(ModManifest, Vec<u8>), String> {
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
    Ok((manifest, bytes))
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

pub fn pack_client_bundle(files: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, String> {
    let client_entries: Vec<_> = files
        .iter()
        .filter(|(rel, _)| rel.as_str() != "server.wasm")
        .collect();
    if client_entries.len() > MAX_MOD_FILES {
        return Err(format!("Mod bundle exceeds file limit ({MAX_MOD_FILES})"));
    }
    let mut raw = Vec::new();
    raw.extend_from_slice(ARCHIVE_MAGIC);
    raw.extend_from_slice(&(client_entries.len() as u32).to_le_bytes());
    for (rel, data) in client_entries {
        if is_wasm_path(rel) || !valid_rel_path(rel) {
            return Err(format!("Disallowed entry in client mod bundle: '{rel}'"));
        }
        let path_bytes = rel.as_bytes();
        let path_len = u16::try_from(path_bytes.len())
            .map_err(|_| "Mod entry path too long".to_owned())?;
        let data_len =
            u32::try_from(data.len()).map_err(|_| "Mod entry data too large".to_owned())?;
        raw.extend_from_slice(&path_len.to_le_bytes());
        raw.extend_from_slice(path_bytes);
        raw.extend_from_slice(&data_len.to_le_bytes());
        raw.extend_from_slice(data);
        if raw.len() > MAX_MOD_UNCOMPRESSED_BYTES {
            return Err(format!(
                "Mod bundle exceeds uncompressed limit ({MAX_MOD_UNCOMPRESSED_BYTES} bytes)"
            ));
        }
    }
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&raw).map_err(|e| e.to_string())?;
    let compressed = encoder.finish().map_err(|e| e.to_string())?;
    if compressed.len() > MAX_MOD_COMPRESSED_BYTES {
        return Err(format!(
            "Mod bundle exceeds compressed limit ({MAX_MOD_COMPRESSED_BYTES} bytes)"
        ));
    }
    Ok(compressed)
}

fn take_bytes<'a>(input: &mut &'a [u8], len: usize) -> Result<&'a [u8], String> {
    if input.len() < len {
        return Err("Truncated mod bundle".into());
    }
    let (head, tail) = input.split_at(len);
    *input = tail;
    Ok(head)
}

fn unpack_entries(compressed: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    if compressed.len() > MAX_MOD_COMPRESSED_BYTES {
        return Err(format!(
            "Mod bundle exceeds compressed limit ({MAX_MOD_COMPRESSED_BYTES} bytes)"
        ));
    }
    let mut raw = Vec::new();
    GzDecoder::new(compressed)
        .take((MAX_MOD_UNCOMPRESSED_BYTES + 1) as u64)
        .read_to_end(&mut raw)
        .map_err(|e| format!("Invalid gzip mod bundle: {e}"))?;
    if raw.len() > MAX_MOD_UNCOMPRESSED_BYTES {
        return Err(format!(
            "Mod bundle exceeds uncompressed limit ({MAX_MOD_UNCOMPRESSED_BYTES} bytes)"
        ));
    }
    let mut input = raw.as_slice();
    if take_bytes(&mut input, 4)? != ARCHIVE_MAGIC {
        return Err("Invalid mod bundle magic".into());
    }
    let count_bytes: [u8; 4] = take_bytes(&mut input, 4)?
        .try_into()
        .map_err(|_| "Truncated mod bundle count".to_owned())?;
    let count = u32::from_le_bytes(count_bytes) as usize;
    if count > MAX_MOD_FILES {
        return Err(format!("Mod bundle exceeds file limit ({MAX_MOD_FILES})"));
    }
    let mut files = BTreeMap::new();
    let mut previous: Option<String> = None;
    for _ in 0..count {
        let plen_bytes: [u8; 2] = take_bytes(&mut input, 2)?
            .try_into()
            .map_err(|_| "Truncated mod entry path length".to_owned())?;
        let plen = u16::from_le_bytes(plen_bytes) as usize;
        let path_str = std::str::from_utf8(take_bytes(&mut input, plen)?)
            .map_err(|_| "Non-UTF-8 path in mod bundle".to_owned())?
            .to_owned();
        if !valid_rel_path(&path_str) || is_wasm_path(&path_str) {
            return Err(format!("Disallowed path in mod bundle: '{path_str}'"));
        }
        if previous.as_deref().is_some_and(|prev| prev >= path_str.as_str()) {
            return Err("Mod bundle paths must be strictly sorted and unique".into());
        }
        let dlen_bytes: [u8; 4] = take_bytes(&mut input, 4)?
            .try_into()
            .map_err(|_| "Truncated mod entry length".to_owned())?;
        let dlen = u32::from_le_bytes(dlen_bytes) as usize;
        let data = take_bytes(&mut input, dlen)?.to_vec();
        previous = Some(path_str.clone());
        files.insert(path_str, data);
    }
    if !input.is_empty() {
        return Err("Trailing bytes in mod bundle".into());
    }
    Ok(files)
}

fn load_server_mod_dir(root: &Path) -> Result<LoadedMod, String> {
    let (manifest, _) = read_manifest(root)?;
    if manifest.kind != ModKind::ServerClient {
        return Err(format!("Mod '{}' is not a server_client mod", manifest.id));
    }
    let mut files = BTreeMap::new();
    let mut total_bytes = 0usize;
    collect_dir_files(
        root,
        root,
        &mut files,
        &mut total_bytes,
        MAX_MOD_FILES,
        MAX_MOD_UNCOMPRESSED_BYTES,
    )?;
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

pub fn valid_hash(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

pub fn verify_cached_mod(cache_root: &Path, summary: &ModSummary) -> Option<ClientModMount> {
    if !valid_mod_id(&summary.id) || !valid_hash(&summary.content_hash) {
        return None;
    }
    let root = cache_root.join(&summary.content_hash);
    let meta = fs::symlink_metadata(&root).ok()?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return None;
    }
    let mut files = BTreeMap::new();
    let mut total_bytes = 0usize;
    collect_dir_files(
        &root,
        &root,
        &mut files,
        &mut total_bytes,
        MAX_MOD_FILES,
        MAX_MOD_UNCOMPRESSED_BYTES,
    )
    .ok()?;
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

fn topo_sort<T>(
    items: BTreeMap<String, T>,
    deps_of: impl Fn(&T) -> &[String],
    label: &str,
) -> Result<Vec<T>, String> {
    let mut indegree: BTreeMap<String, usize> = BTreeMap::new();
    let mut dependents: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (id, item) in &items {
        indegree.entry(id.clone()).or_insert(0);
        for dep in deps_of(item) {
            if !items.contains_key(dep) {
                return Err(format!("{label} '{id}' requires missing dependency '{dep}'"));
            }
            *indegree.entry(id.clone()).or_insert(0) += 1;
            dependents.entry(dep.clone()).or_default().push(id.clone());
        }
    }
    let mut ready: BTreeSet<String> = indegree
        .iter()
        .filter(|(_, count)| **count == 0)
        .map(|(id, _)| id.clone())
        .collect();
    let mut ordered = Vec::with_capacity(items.len());
    let mut remaining = items;
    while let Some(id) = ready.pop_first() {
        if let Some(item) = remaining.remove(&id) {
            ordered.push(item);
        }
        if let Some(children) = dependents.remove(&id) {
            for child in children {
                if let Some(count) = indegree.get_mut(&child) {
                    *count = count.saturating_sub(1);
                    if *count == 0 {
                        ready.insert(child);
                    }
                }
            }
        }
    }
    if ordered.len() != indegree.len() {
        return Err(format!("Cyclic dependency detected among {label}s"));
    }
    Ok(ordered)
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
        let (manifest, _) = match read_manifest(&dir) {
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

fn inspect_mod_dir(dir: &Path) -> Result<InstalledModInfo, String> {
    let (manifest, _) = read_manifest(dir)?;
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

fn dependency_closure(
    id: &str,
    available: &BTreeMap<String, ModManifest>,
) -> (BTreeSet<String>, BTreeSet<String>, bool) {
    let mut resolved = BTreeSet::new();
    let mut missing = BTreeSet::new();
    let mut visiting = BTreeSet::new();
    let mut visited = BTreeSet::new();
    let mut cyclic = false;

    fn dfs(
        current: &str,
        available: &BTreeMap<String, ModManifest>,
        resolved: &mut BTreeSet<String>,
        missing: &mut BTreeSet<String>,
        visiting: &mut BTreeSet<String>,
        visited: &mut BTreeSet<String>,
        cyclic: &mut bool,
    ) {
        if visited.contains(current) {
            return;
        }
        if !visiting.insert(current.to_owned()) {
            *cyclic = true;
            return;
        }
        let Some(manifest) = available.get(current) else {
            missing.insert(current.to_owned());
            visiting.remove(current);
            return;
        };
        resolved.insert(current.to_owned());
        for dep in &manifest.dependencies {
            dfs(dep, available, resolved, missing, visiting, visited, cyclic);
        }
        visiting.remove(current);
        visited.insert(current.to_owned());
    }

    dfs(
        id,
        available,
        &mut resolved,
        &mut missing,
        &mut visiting,
        &mut visited,
        &mut cyclic,
    );
    (resolved, missing, cyclic)
}

pub fn missing_dependencies(id: &str, available: &BTreeMap<String, ModManifest>) -> Vec<String> {
    let (_, missing, _) = dependency_closure(id, available);
    missing.into_iter().collect()
}

pub fn toggle_mod_with_deps(
    selected: &mut BTreeSet<String>,
    id: &str,
    available: &BTreeMap<String, ModManifest>,
) -> Result<(), String> {
    if selected.contains(id) {
        let mut removed: BTreeSet<String> = [id.to_owned()].into_iter().collect();
        loop {
            let mut added = false;
            for candidate in selected.iter() {
                if removed.contains(candidate) {
                    continue;
                }
                if let Some(manifest) = available.get(candidate)
                    && manifest.dependencies.iter().any(|dep| removed.contains(dep))
                {
                    removed.insert(candidate.clone());
                    added = true;
                }
            }
            if !added {
                break;
            }
        }
        selected.retain(|entry| !removed.contains(entry));
        return Ok(());
    }
    if !available.contains_key(id) {
        return Err(format!("Unknown mod '{id}'"));
    }
    let (closure, missing, cyclic) = dependency_closure(id, available);
    if !missing.is_empty() {
        let list = missing.into_iter().collect::<Vec<_>>().join(", ");
        return Err(format!("Mod '{id}' is missing dependencies: {list}"));
    }
    if cyclic {
        return Err(format!("Cyclic dependency involving mod '{id}'"));
    }
    let next_count = selected.union(&closure).count();
    if next_count > MAX_SERVER_MODS {
        return Err(format!("Too many server mods (limit is {MAX_SERVER_MODS})"));
    }
    selected.extend(closure);
    Ok(())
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
        let Ok((manifest, _)) = read_manifest(&dir) else {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_population_delimiters_in_creature_names() {
        for name in ["fox:a,b", "fox:a;b"] {
            let defs = serde_json::json!([{"name": name, "parent": "Wolf_Gray"}]);
            assert!(parse_creatures("fox", defs.to_string().as_bytes()).is_err());
        }
    }

    fn write_file(root: &Path, rel: &str, data: &[u8]) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }

    fn make_mod(root: &Path, id: &str, version: &str, deps: &[&str], wasm: Option<&[u8]>) {
        let deps_toml = deps
            .iter()
            .map(|d| format!("\"{d}\""))
            .collect::<Vec<_>>()
            .join(", ");
        write_file(
            root,
            "mod.toml",
            format!(
                "id = \"{id}\"\nversion = \"{version}\"\nkind = \"server_client\"\nmin_api = 2\ndependencies = [{deps_toml}]\n"
            )
            .as_bytes(),
        );
        write_file(
            root,
            "creatures.json",
            format!(
                r#"[{{"name":"{id}:Beast","parent":"Wolf_Gray","tables":{{"navigation":{{"climb":true}}}}}}]"#
            )
            .as_bytes(),
        );
        write_file(root, "assets/Textures/Creatures/Beast.png", b"pngdata");
        write_file(root, "locales/en-US.ftl", b"fox-name = Fox\n");
        if let Some(wasm) = wasm {
            write_file(root, "server.wasm", wasm);
        }
    }

    #[test]
    fn landform_packages_are_exclusive_and_verified_in_cache() {
        let dir = tempfile::tempdir().unwrap();
        let mods = dir.path().join("mods");
        let cache = dir.path().join("cache");
        let bytes = include_bytes!("../../../examples/canyon_mod/package/terrain.json");
        for id in ["alpha", "beta"] {
            let root = mods.join(id);
            make_mod(&root, id, "1.0.0", &[], None);
            write_file(&root, "terrain.json", bytes);
            assert!(inspect_mod_dir(&root).unwrap().has_terrain);
        }
        let loaded = discover_server_mods(&mods).unwrap();
        let err = resolve_terrain_program(&loaded, false, false).unwrap_err();
        assert!(err.contains("alpha") && err.contains("beta"));
        let one = &loaded[..1];
        assert!(resolve_terrain_program(one, true, false).is_err());
        assert!(resolve_terrain_program(one, false, true).is_err());
        let m = &one[0];
        let p = resolve_terrain_program(one, false, false).unwrap().unwrap();
        let mounted =
            unpack_client_bundle_to_cache(&m.client_bundle, "alpha", &m.content_hash, &cache)
                .unwrap();
        assert_eq!(
            mounted.landform_hash,
            Some(crate::terrain::landform_hash(&p))
        );
        assert_eq!(
            verify_cached_mod(&cache, &m.summary()),
            Some(mounted.clone())
        );
        let mut files = unpack_entries(&m.client_bundle).unwrap();
        files.insert("terrain.json".into(), br#"{"version":1,"nodes":[],"height":0}"#.to_vec());
        let mut summary = m.summary();
        summary.content_hash = hash_entries(files.iter().map(|(k,v)| (k.as_str(), v.as_slice())));
        let bundle = pack_client_bundle(&files).unwrap();
        assert!(unpack_client_bundle_to_cache(&bundle, "alpha", &summary.content_hash, &cache)
            .unwrap_err().contains("invalid terrain.json"));
        for (path, bytes) in files {
            write_file(&cache.join(&summary.content_hash), &path, &bytes);
        }
        assert!(verify_cached_mod(&cache, &summary).is_none());

        let client = mods.join("ui");
        write_file(
            &client,
            "mod.toml",
            br#"id = "ui"
version = "1.0.0"
kind = "client_only"
min_api = 2
"#,
        );
        write_file(&client, "terrain.json", bytes);
        assert!(
            inspect_mod_dir(&client)
                .unwrap_err()
                .contains("terrain.json")
        );
    }

    #[test]
    fn manifest_deps_and_dual_hashing() {
        let dir = tempfile::tempdir().unwrap();
        let mods_dir = dir.path().join("mods");
        make_mod(&mods_dir.join("beta"), "beta", "1.0.0", &["alpha"], Some(b"v1"));
        make_mod(&mods_dir.join("alpha"), "alpha", "1.0.0", &[], Some(b"a1"));

        let loaded = discover_server_mods(&mods_dir).unwrap();
        let ids: Vec<_> = loaded.iter().map(|m| m.manifest.id.as_str()).collect();
        assert_eq!(ids, ["alpha", "beta"]);
        let beta_v1 = &loaded[1];

        // Changing server.wasm changes full_hash ONLY, leaving content_hash & bundle identical.
        write_file(&mods_dir.join("beta"), "server.wasm", b"v2");
        let loaded_v2 = discover_server_mods(&mods_dir).unwrap();
        let beta_v2 = &loaded_v2[1];
        assert_ne!(beta_v1.full_hash, beta_v2.full_hash);
        assert_eq!(beta_v1.content_hash, beta_v2.content_hash);
        assert_eq!(beta_v1.client_bundle, beta_v2.client_bundle);

        // Save lock rejects tampered wasm and missing mods.
        assert!(load_saved_mods(&mods_dir, &[beta_v1.saved_mod()]).is_err());
        assert!(load_saved_mods(&mods_dir, &[beta_v2.saved_mod()]).is_err()); // missing alpha dep
        assert!(
            load_saved_mods(
                &mods_dir,
                &[loaded_v2[0].saved_mod(), beta_v2.saved_mod()],
            )
            .is_ok()
        );

        // Reject cyclic dependencies and bad min_api.
        make_mod(&mods_dir.join("alpha"), "alpha", "1.0.0", &["beta"], None);
        assert!(discover_server_mods(&mods_dir).is_err());

        let old_api = tempfile::tempdir().unwrap();
        write_file(
            old_api.path(),
            "mod.toml",
            b"id = \"legacy\"\nversion = \"1.0.0\"\nkind = \"server_client\"\nmin_api = 1\n",
        );
        let old_err = load_server_mod_dir(old_api.path()).unwrap_err();
        assert!(
            old_err.contains(&format!(
                "requires API level 1, supported range is {API_FLOOR}..={API_LEVEL}"
            )),
            "{old_err}"
        );

        let bad_api = tempfile::tempdir().unwrap();
        write_file(
            bad_api.path(),
            "mod.toml",
            b"id = \"future\"\nversion = \"1.0.0\"\nkind = \"server_client\"\nmin_api = 99\n",
        );
        assert!(load_server_mod_dir(bad_api.path()).is_err());
    }

    #[test]
    fn bundle_rejects_wasm_traversal_bombs_and_hash_mismatch() {
        let dir = tempfile::tempdir().unwrap();
        let mod_dir = dir.path().join("fox");
        let cache = dir.path().join("cache");
        make_mod(&mod_dir, "fox", "1.0.0", &[], Some(b"secret"));
        let loaded = load_server_mod_dir(&mod_dir).unwrap();

        // Valid unpack omits server.wasm and verifies content_hash.
        let mount = unpack_client_bundle_to_cache(
            &loaded.client_bundle,
            "fox",
            &loaded.content_hash,
            &cache,
        )
        .unwrap();
        assert!(!mount.root.join("server.wasm").exists());
        assert!(mount.root.join("assets/Textures/Creatures/Beast.png").is_file());

        // Mismatched hash fails without leaving junk in a fresh cache.
        let bad_cache = dir.path().join("bad_cache");
        let wrong_hash = "0".repeat(64);
        assert!(
            unpack_client_bundle_to_cache(&loaded.client_bundle, "fox", &wrong_hash, &bad_cache)
                .is_err()
        );
        assert!(!bad_cache.join(&wrong_hash).exists());

        // Craft raw bundles containing .wasm or traversal paths.
        for bad_path in ["evil.wasm", "../escape.png", "assets/a\\b.png", "/abs.png"] {
            let mut raw = Vec::new();
            raw.extend_from_slice(ARCHIVE_MAGIC);
            raw.extend_from_slice(&1u32.to_le_bytes());
            raw.extend_from_slice(&(bad_path.len() as u16).to_le_bytes());
            raw.extend_from_slice(bad_path.as_bytes());
            raw.extend_from_slice(&1u32.to_le_bytes());
            raw.push(0);
            let mut gz = GzEncoder::new(Vec::new(), Compression::default());
            gz.write_all(&raw).unwrap();
            let compressed = gz.finish().unwrap();
            assert!(unpack_entries(&compressed).is_err(), "accepted {bad_path}");
        }

        // Gzip bomb (> MAX_MOD_UNCOMPRESSED_BYTES) is rejected.
        let mut gz = GzEncoder::new(Vec::new(), Compression::fast());
        let chunk = vec![0u8; 64 * 1024];
        for _ in 0..((MAX_MOD_UNCOMPRESSED_BYTES / chunk.len()) + 2) {
            gz.write_all(&chunk).unwrap();
        }
        let bomb = gz.finish().unwrap();
        assert!(bomb.len() < MAX_MOD_COMPRESSED_BYTES);
        assert!(unpack_entries(&bomb).is_err());

        // Too many files rejected.
        let mut many = BTreeMap::new();
        for i in 0..=MAX_MOD_FILES {
            many.insert(format!("assets/f{i}.png"), vec![1]);
        }
        assert!(pack_client_bundle(&many).is_err());
    }

    #[test]
    fn inspect_toggle_selection_diagnose_and_cache_helpers() {
        let dir = tempfile::tempdir().unwrap();
        let mods_dir = dir.path().join("mods");
        let valid_wasm = b"\0asm\x01\x00\x00\x00";
        make_mod(&mods_dir.join("base"), "base", "1.0.0", &[], Some(valid_wasm));
        make_mod(
            &mods_dir.join("addon"),
            "addon",
            "1.0.0",
            &["base"],
            Some(valid_wasm),
        );
        make_mod(
            &mods_dir.join("orphan"),
            "orphan",
            "1.0.0",
            &["ghost"],
            Some(valid_wasm),
        );
        make_mod(
            &mods_dir.join("dup_base"),
            "base",
            "1.0.0",
            &[],
            Some(valid_wasm),
        );
        write_file(
            &mods_dir.join("ui_pack"),
            "mod.toml",
            b"id = \"ui_pack\"\nversion = \"2.0.0\"\nkind = \"client_only\"\nmin_api = 2\n",
        );
        write_file(&mods_dir.join("ui_pack"), "locales/zh-CN.ftl", "hi = 你好\n".as_bytes());
        write_file(
            &mods_dir.join("bad_api"),
            "mod.toml",
            b"id = \"bad_api\"\nversion = \"1.0.0\"\nkind = \"server_client\"\nmin_api = 99\n",
        );
        write_file(&mods_dir.join("empty_dir"), "README.txt", b"ignored?");

        let dup_inv = inspect_local_mods(&mods_dir).unwrap();
        let dup_ids: Vec<_> = dup_inv
            .installed
            .iter()
            .map(|m| m.manifest.id.as_str())
            .collect();
        assert_eq!(dup_ids, ["addon", "orphan", "ui_pack"]);
        let dup_broken: Vec<_> = dup_inv.broken.iter().map(|b| b.dir_name.as_str()).collect();
        assert_eq!(dup_broken, ["bad_api", "base", "dup_base", "empty_dir"]);

        // Remove colliding directory before testing selection and diagnostics.
        fs::remove_dir_all(mods_dir.join("dup_base")).unwrap();

        let inv = inspect_local_mods(&mods_dir).unwrap();
        let ids: Vec<_> = inv.installed.iter().map(|m| m.manifest.id.as_str()).collect();
        assert_eq!(ids, ["addon", "base", "orphan", "ui_pack"]);
        let broken_names: Vec<_> = inv.broken.iter().map(|b| b.dir_name.as_str()).collect();
        assert_eq!(broken_names, ["bad_api", "empty_dir"]);

        // Empty selection succeeds even when broken/orphan mods exist on disk.
        assert!(load_selected_server_mods(&mods_dir, &BTreeSet::new()).unwrap().is_empty());

        // Toggle with transitive dependencies and reverse-uncheck.
        let avail: BTreeMap<_, _> = inv
            .installed
            .iter()
            .filter(|m| m.manifest.kind == ModKind::ServerClient)
            .map(|m| (m.manifest.id.clone(), m.manifest.clone()))
            .collect();
        assert_eq!(missing_dependencies("orphan", &avail), vec!["ghost"]);
        let mut selected = BTreeSet::new();
        assert!(toggle_mod_with_deps(&mut selected, "orphan", &avail).is_err());
        assert!(selected.is_empty());
        toggle_mod_with_deps(&mut selected, "addon", &avail).unwrap();
        assert_eq!(
            selected.iter().map(String::as_str).collect::<Vec<_>>(),
            ["addon", "base"]
        );
        let loaded = load_selected_server_mods(&mods_dir, &selected).unwrap();
        assert_eq!(
            loaded.iter().map(|m| m.manifest.id.as_str()).collect::<Vec<_>>(),
            ["base", "addon"]
        );
        toggle_mod_with_deps(&mut selected, "base", &avail).unwrap();
        assert!(selected.is_empty());

        // Saved-mod diagnostics.
        let saved_base = loaded[0].saved_mod();
        assert_eq!(diagnose_saved_mod(&inv, &saved_base), SavedModStatus::Ready);
        let mut mismatch = saved_base;
        mismatch.version = "0.9.0".into();
        assert!(matches!(
            diagnose_saved_mod(&inv, &mismatch),
            SavedModStatus::Mismatch { .. }
        ));
        let missing = SavedMod {
            id: "nope".into(),
            version: "1.0.0".into(),
            hash: "0".repeat(64),
        };
        assert_eq!(diagnose_saved_mod(&inv, &missing), SavedModStatus::Missing);
        let invalid = SavedMod {
            id: "bad_api".into(),
            version: "1.0.0".into(),
            hash: "0".repeat(64),
        };
        assert!(matches!(
            diagnose_saved_mod(&inv, &invalid),
            SavedModStatus::Invalid(_)
        ));

        // Broken unrelated dir must not block loading selected mods or client-only mods.
        assert_eq!(
            load_selected_server_mods(&mods_dir, &["base".to_owned()].into_iter().collect())
                .unwrap()
                .len(),
            1
        );
        assert_eq!(discover_client_only_mods(&mods_dir).unwrap().len(), 1);
        let disabled: BTreeSet<String> = ["ui_pack".to_owned()].into_iter().collect();
        assert!(
            discover_enabled_client_only_mods(&mods_dir, &disabled)
                .unwrap()
                .is_empty()
        );

        // Cache stats and clear.
        let cache = dir.path().join("mod_cache");
        assert_eq!(inspect_mod_cache(&cache), ModCacheStats::default());
        write_file(&cache.join("abcd"), "assets/a.png", &[1, 2, 3, 4, 5]);
        assert_eq!(
            inspect_mod_cache(&cache),
            ModCacheStats {
                packages: 1,
                total_bytes: 5,
            }
        );
        clear_mod_cache(&cache).unwrap();
        assert!(!cache.exists());
        clear_mod_cache(&cache).unwrap();
    }

    #[test]
    fn client_only_packs_support_display_name_audio_and_larger_quota() {
        let dir = tempfile::tempdir().unwrap();
        let client_dir = dir.path().join("patrix");
        write_file(
            &client_dir,
            "mod.toml",
            b"id = \"patrix\"\nname = \"Patrix 32x\"\nversion = \"0.1.0\"\nkind = \"client_only\"\nmin_api = 2\n",
        );
        write_file(&client_dir, "assets/Textures/Blocks.png", &vec![1u8; MAX_MOD_UNCOMPRESSED_BYTES + 1024]);
        write_file(&client_dir, "assets/Audio/click.wav", b"wav");
        write_file(&client_dir, "assets/Music/theme.ogg", b"ogg");

        let info = inspect_mod_dir(&client_dir).unwrap();
        assert_eq!(info.manifest.display_name(), "Patrix 32x");
        assert_eq!(info.root, client_dir);
        assert!(allowed_rel_path("assets/Audio/click.wav", ModKind::ClientOnly));
        assert!(allowed_rel_path("assets/Music/theme.ogg", ModKind::ClientOnly));
        assert!(allowed_rel_path("assets/shaders/water.wesl", ModKind::ClientOnly));
        assert!(!allowed_rel_path("assets/shaders/other.wesl", ModKind::ClientOnly));
        assert!(!allowed_rel_path("assets/shaders/water.wesl", ModKind::ServerClient));
        assert!(!allowed_rel_path("assets/Other/clip.wav", ModKind::ClientOnly));

        let fallback_dir = dir.path().join("plain");
        write_file(
            &fallback_dir,
            "mod.toml",
            b"id = \"plain\"\nversion = \"1.0.0\"\nkind = \"client_only\"\nmin_api = 2\n",
        );
        assert_eq!(inspect_mod_dir(&fallback_dir).unwrap().manifest.display_name(), "plain");

        let bad_name = dir.path().join("bad_name");
        write_file(
            &bad_name,
            "mod.toml",
            b"id = \"bad_name\"\nname = \"bad\\nname\"\nversion = \"1.0.0\"\nkind = \"client_only\"\nmin_api = 2\n",
        );
        assert!(inspect_mod_dir(&bad_name).is_err());

        let ws_name = dir.path().join("ws_name");
        write_file(
            &ws_name,
            "mod.toml",
            b"id = \"ws_name\"\nname = \"   \"\nversion = \"1.0.0\"\nkind = \"client_only\"\nmin_api = 2\n",
        );
        assert!(inspect_mod_dir(&ws_name).is_err());

        // ServerClient keeps strict audio exclusion and 4 MiB cap.
        assert!(!allowed_rel_path("assets/Audio/click.wav", ModKind::ServerClient));
        let server_dir = dir.path().join("srv");
        make_mod(&server_dir, "srv", "1.0.0", &[], None);
        write_file(&server_dir, "assets/big.png", &vec![2u8; MAX_MOD_UNCOMPRESSED_BYTES + 1]);
        assert!(load_server_mod_dir(&server_dir).is_err());
        assert!(inspect_mod_dir(&server_dir).is_err());
    }
}
