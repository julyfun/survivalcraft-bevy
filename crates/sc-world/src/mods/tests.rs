use super::bundle::{ARCHIVE_MAGIC, unpack_entries};
use super::discovery::{inspect_mod_dir, load_server_mod_dir};
use super::*;
use flate2::{Compression, write::GzEncoder};
use std::io::Write;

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
    let bytes = include_bytes!("../../../../examples/canyon_mod/package/terrain.json");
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
        Some(mounted)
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
