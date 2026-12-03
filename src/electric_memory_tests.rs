use crate::{
    authority::{Config, Core},
    catalog::Catalog,
    electric_memory::Store,
};
use std::{fs, path::Path};
fn config(path: &Path) -> Config {
    Config {
        natural_spawning: false,
        seed: 42,
        flat: true,
        survival: true,
        save: path.into(),
        source: None,
        legacy: None,
    }
}
fn open(c: Config) -> Result<Core, String> {
    Core::open(c, Catalog::load(Path::new("assets")).unwrap())
}
fn saved(path: &Path) -> serde_json::Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}
#[test]
fn electric_memory_save_versions_empty_state_corruption_and_old_compatibility() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("world.server.json");
    let cfg = config(&path);
    let mut core = open(cfg.clone()).unwrap();
    core.save().unwrap();
    let legacy = saved(&path);
    assert_eq!(legacy["version"], 2);
    assert!(legacy.get("electric_memory").is_none());
    core.simulation
        .circuit_mut()
        .state
        .persistent
        .write([1, 65, 0], -0f32);
    core.save().unwrap();
    let v8 = saved(&path);
    assert_eq!(v8["version"], 8);
    assert_eq!(
        open(cfg.clone())
            .unwrap()
            .simulation
            .circuit()
            .state
            .persistent
            .get([1, 65, 0])
            .unwrap()
            .to_bits(),
        (-0f32).to_bits()
    );
    for kind in 0..5 {
        let mut bad = v8.clone();
        match kind {
            0 => bad["version"] = 7.into(),
            1 => {
                bad.as_object_mut().unwrap().remove("electric_memory");
            }
            2 => bad["electric_memory"] = serde_json::json!([[[0, 65, 0], 2.]]),
            3 => bad["electric_memory"] = serde_json::json!([[[0, -1, 0], 1.]]),
            _ => bad["version"] = 9.into(),
        };
        fs::write(&path, serde_json::to_vec(&bad).unwrap()).unwrap();
        assert!(open(cfg.clone()).is_err());
    }
    core.simulation
        .circuit_mut()
        .state
        .persistent
        .remove([1, 65, 0]);
    core.save().unwrap();
    assert_eq!(saved(&path)["electric_memory"], serde_json::json!([]));
    let loaded = open(cfg.clone()).unwrap();
    assert!(loaded.simulation.circuit().state.persistent.active());
    assert!(loaded.simulation.circuit().state.nodes.is_empty());
    fs::write(&path, serde_json::to_vec(&legacy).unwrap()).unwrap();
    assert!(
        !open(cfg)
            .unwrap()
            .simulation
            .circuit()
            .state
            .persistent
            .active()
    );
}
#[test]
fn electric_memory_original_import_scope_legacy_edits_and_explicit_empty_override() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("original");
    fs::create_dir_all(source.join("Regions")).unwrap();
    fs::write(source.join("Project.xml"),r#"<Project><Entities><Entity><Values Name="Electricity"><Value Name="VoltagesByCell" Value="broken"/></Values></Entity></Entities><Subsystems><Values Name="GameInfo"><Value Name="WorldSeed" Value="42"/><Value Name="TerrainGenerationMode" Value="Flat"/></Values><Values Name="Electricity"><Value Name="VoltagesByCell" Value="0,65,0,-0;1,65,0,1;0,65,0,0.46666667;"/></Values></Subsystems></Project>"#).unwrap();
    let path = dir.path().join("world.server.json");
    let mut cfg = config(&path);
    cfg.source = Some(source.canonicalize().unwrap());
    let mut core = open(cfg.clone()).unwrap();
    assert_eq!(
        core.simulation.circuit().state.persistent.get([0, 65, 0]),
        Some(7. / 15.)
    );
    assert_eq!(
        core.simulation.circuit().state.persistent.get([1, 65, 0]),
        Some(1.)
    );
    core.save().unwrap();
    let mut legacy = saved(&path);
    legacy["version"] = 4.into();
    legacy.as_object_mut().unwrap().remove("electric_memory");
    legacy["edits"] = serde_json::json!([[[0, 65, 0], 0]]);
    fs::write(&path, serde_json::to_vec(&legacy).unwrap()).unwrap();
    let loaded = open(cfg.clone()).unwrap();
    assert_eq!(
        loaded.simulation.circuit().state.persistent.get([0, 65, 0]),
        None
    );
    assert_eq!(
        loaded.simulation.circuit().state.persistent.get([1, 65, 0]),
        Some(1.)
    );
    core.simulation.circuit_mut().state.persistent = Store::restore(Vec::new()).unwrap();
    core.save().unwrap();
    assert!(
        open(cfg)
            .unwrap()
            .simulation
            .circuit()
            .state
            .persistent
            .all()
            .is_empty()
    );
}
#[test]
fn electric_memory_mode_conversion_library_and_adventure_snapshot_preserve_version_eight() {
    use crate::{world_browser::Settings, world_library::Library, world_rules::Mode};
    let dir = tempfile::tempdir().unwrap();
    let library = Library {
        root: dir.path().to_path_buf(),
    };
    let (mut core, lease) = library
        .create(
            Settings {
                name: "Circuit".into(),
                seed: "42".into(),
                mode: 1,
                original_version: "2.4".into(),
                ..Default::default()
            },
            Catalog::load(Path::new("assets")).unwrap(),
            42,
        )
        .unwrap();
    core.simulation
        .circuit_mut()
        .state
        .persistent
        .write([1, 65, 0], -1.);
    core.save().unwrap();
    let path = core.config.save.clone();
    drop(core);
    drop(lease);
    for mode in [Mode::Creative, Mode::Survival, Mode::Adventure] {
        let cat = Catalog::load(Path::new("assets")).unwrap();
        let draft = library.properties(&path, &cat).unwrap();
        let mut rules = draft.rules.clone();
        rules.mode = mode;
        library.apply_properties(&draft, rules, &cat).unwrap();
        assert_eq!(saved(&path)["version"], 8);
        let cfg = crate::world_rules::saved_config(&path).unwrap();
        let mut loaded = open(cfg).unwrap();
        assert_eq!(
            loaded.simulation.circuit().state.persistent.get([1, 65, 0]),
            Some(-1.)
        );
        if mode == Mode::Adventure {
            loaded.ensure_adventure_snapshot().unwrap();
            loaded
                .simulation
                .circuit_mut()
                .state
                .persistent
                .remove([1, 65, 0]);
            loaded.restart_adventure().unwrap();
            assert_eq!(
                loaded.simulation.circuit().state.persistent.get([1, 65, 0]),
                Some(-1.)
            );
        }
    }
}

#[test]
fn electric_memory_chunk_discard_and_rescan_preserve_state_without_retaining_graph() {
    use bevy::math::{IVec2, IVec3};
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(config(&dir.path().join("world.server.json"))).unwrap();
    crate::electric_course::prepare_stateful(&mut core).unwrap();
    for _ in 0..20 {
        core.update_electricity();
    }
    let before = core.simulation.circuit().state.persistent.get([0, 65, 0]);
    assert_eq!(before, Some(14. / 15.));
    let retained = std::collections::BTreeSet::new();
    core.discard_electricity(&retained);
    core.world.chunks.clear();
    core.update_electricity();
    assert!(core.simulation.circuit().state.nodes.is_empty());
    assert_eq!(
        core.simulation.circuit().state.persistent.get([0, 65, 0]),
        before
    );
    core.world.ensure(IVec2::ZERO);
    core.world.ensure(IVec2::new(-1, 0));
    core.world.ensure(IVec2::new(0, -1));
    for _ in 0..20 {
        core.update_electricity();
    }
    assert_eq!(
        core.simulation.circuit().state.persistent.get([0, 65, 0]),
        before
    );
    assert_eq!(
        crate::electricity::intensity(core.world.value(IVec3::new(0, 65, -2))),
        13
    );
}
