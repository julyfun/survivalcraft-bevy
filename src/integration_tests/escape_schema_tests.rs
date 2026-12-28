use bevy::math::Vec3;
use sc_sim::authority::*;
use sc_world::catalog::Catalog;
use serde_json::{Value, json};
#[test]
fn escape_save_random_counter_template_and_world_headers() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("escape.server.json");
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
    c.spawn_creature("Seagull", Vec3::new(0.5, 65., 2.5), 0., 2.)
        .unwrap();
    c.spawn_creature("Bass_Freshwater", Vec3::new(0.5, 65., -22.5), 0., 2.)
        .unwrap();
    let resident_id = c.creatures().next().unwrap().view.id;
    c.configure_creature(resident_id, |creature| {
        creature.navigation.as_mut().unwrap().fly = Some(sc_world::creatures::roaming::State::new(17));
    });
    c.save().unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&std::fs::read(&path).unwrap()).unwrap()["version"],
        sc_sim::authority::SAVE_VERSION
    );
    Core::open(cfg.clone(), cat.clone()).unwrap();
    let resident_id = c.creatures().next().unwrap().view.id;
    c.configure_creature(resident_id, |creature| {
        creature.navigation.as_mut().unwrap().fly_escape =
            Some(sc_world::creatures::escape::Fly::new(29));
    });
    let resident_id = c.creatures().nth(1).unwrap().view.id;
    c.configure_creature(resident_id, |creature| {
        creature.navigation.as_mut().unwrap().swim_escape =
            Some(sc_world::creatures::escape::Swim::new(31));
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
            .fly_escape
            .as_ref()
            .unwrap()
            .random
            .state(),
        sc_core::noise::Random::new(29).state()
    );
    assert_eq!(sc_sim::world_extensions::saved_config(&path).unwrap().seed, 42);
    assert!(
        sc_server::world_library::Library {
            root: dir.path().to_owned()
        }
        .list()
        .unwrap()[0]
            .error
            .is_none()
    );
    let mut bad = Vec::new();
    let mut b = saved.clone();
    b["version"] = json!(12);
    bad.push(b);
    let mut b = saved.clone();
    b["version"] = json!(14);
    bad.push(b);
    let mut b = saved.clone();
    b.as_object_mut().unwrap().remove("next_creature");
    bad.push(b);
    let mut b = saved.clone();
    b["creatures"][0]["navigation"]["fly_escape"]["random"] = json!({"a":0,"b":0});
    bad.push(b);
    let mut b = saved;
    let n = b["creatures"][0]["navigation"].as_object_mut().unwrap();
    let state = n.remove("fly_escape").unwrap();
    n.insert("swim_escape".into(), state);
    bad.push(b);
    for b in &bad {
        std::fs::write(&path, serde_json::to_vec(b).unwrap()).unwrap();
        assert!(Core::open(cfg.clone(), cat.clone()).is_err());
    }
    std::fs::write("validation/escape-save-schema.json",serde_json::to_vec_pretty(&json!({"maximum_version":sc_sim::authority::SAVE_VERSION,"actual_load":true,"library_and_load_headers_accept_current":true,"corruptions_rejected":bad.len(),"component_probe_not_live_mutation":true})).unwrap()).unwrap();
}
