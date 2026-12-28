use bevy::math::Vec3;
use sc_sim::authority::*;
use sc_world::catalog::Catalog;
use serde_json::{Value, json};
#[test]
fn roaming_save_library_headers_random_counter_and_template_validation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("roaming.server.json");
    let cfg = Config {
        natural_spawning: false,
        seed: 42,
        flat: true,
        survival: true,
        save: path.clone(),
        source: None,
    };
    let cat = Catalog::load(std::path::Path::new("assets")).unwrap();
    let mut c = Core::open(cfg.clone(), cat.clone()).unwrap();
    c.spawn_creature("Seagull", Vec3::new(0.5, 65., 0.5), 0., 2.)
        .unwrap();
    c.spawn_creature("Shark_Bull", Vec3::new(0.5, 65., -12.5), 0., 2.)
        .unwrap();
    c.save().unwrap();
    let initial: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(initial["version"], sc_sim::authority::SAVE_VERSION);
    Core::open(cfg.clone(), cat.clone()).unwrap();
    *c.simulation.population_state_mut() = Some(sc_world::natural_population::State::new(42));
    c.save().unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&std::fs::read(&path).unwrap()).unwrap()["version"],
        sc_sim::authority::SAVE_VERSION
    );
    Core::open(cfg.clone(), cat.clone()).unwrap();
    let resident_id = c.creatures().next().unwrap().view.id;
    c.configure_creature(resident_id, |creature| {
        creature.navigation.as_mut().unwrap().fly = Some(sc_world::creatures::roaming::State::new(17));
    });
    let resident_id = c.creatures().nth(1).unwrap().view.id;
    c.configure_creature(resident_id, |creature| {
        creature.navigation.as_mut().unwrap().swim = Some(sc_world::creatures::roaming::State::new(29));
    });
    c.save().unwrap();
    let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved["version"], sc_sim::authority::SAVE_VERSION);
    let loaded = Core::open(cfg.clone(), cat.clone()).unwrap();
    assert_eq!(
        loaded
            .creatures()
            .next()
            .unwrap()
            .navigation
            .as_ref()
            .unwrap()
            .fly
            .as_ref()
            .unwrap()
            .random
            .state(),
        sc_core::noise::Random::new(17).state()
    );
    assert_eq!(sc_sim::world_extensions::saved_config(&path).unwrap().seed, 42);
    let entries = sc_server::world_library::Library {
        root: dir.path().to_owned(),
    }
    .list()
    .unwrap();
    assert_eq!(entries.len(), 1);
    assert!(entries[0].error.is_none());
    let mut corruptions = Vec::new();
    for version in [10, 11] {
        let mut b = saved.clone();
        b["version"] = json!(version);
        corruptions.push(b);
    }
    let mut b = saved.clone();
    b.as_object_mut().unwrap().remove("next_creature");
    corruptions.push(b);
    let mut b = saved.clone();
    b["creatures"][0]["navigation"]["fly"]["random"] = json!({"a":0,"b":0});
    corruptions.push(b);
    let mut b = saved.clone();
    let v = b["creatures"][0]["navigation"].as_object_mut().unwrap();
    let state = v.remove("fly").unwrap();
    v.insert("swim".into(), state);
    corruptions.push(b);
    for bad in &corruptions {
        std::fs::write(&path, serde_json::to_vec(bad).unwrap()).unwrap();
        assert!(Core::open(cfg.clone(), cat.clone()).is_err());
    }
    std::fs::write(&path, serde_json::to_vec(&saved).unwrap()).unwrap();
    std::fs::write("validation/roaming-save-schema.json",serde_json::to_vec_pretty(&json!({"maximum_version":sc_sim::authority::SAVE_VERSION,"natural_plus_roaming_roundtrip":true,"library_and_load_headers_accept_current":true,"corruptions_rejected":corruptions.len(),"missing_counter_zero_random_downgrade_and_wrong_template_rejected":true,"component_probe_not_live_mutation":true})).unwrap()).unwrap();
}
