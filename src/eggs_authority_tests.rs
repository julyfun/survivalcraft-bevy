use super::*;
use serde_json::{Value, json};
fn open(path: std::path::PathBuf) -> Core {
    Core::open(
        Config {
            seed: 42,
            flat: true,
            survival: true,
            save: path,
            legacy: None,
            source: None,
        },
        crate::catalog::Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap()
}
#[test]
fn eggs_dynamic_all_50_factories_body_space_monotonic_ids_save10_validation_and_spawn_reload() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("entities.json");
    let mut c = open(path.clone());
    c.creatures.clear();
    let mut ids = Vec::new();
    for t in &crate::eggs::data().types {
        let pos = Vec3::new(t.index as f32, 65., 4.);
        let id = c.spawn_creature(&t.template, pos, 0.6, 0.25).unwrap();
        let a = c.creatures.last().unwrap();
        assert_eq!(a.view.id, id);
        assert_eq!(
            a.body.as_ref().unwrap().profile,
            c.catalog.bodies[&t.template]
        );
        assert!(
            c.body_space
                .around(pos, 1.)
                .contains(&crate::locomotion::BodyId::Creature(id))
        );
        assert_eq!(a.model_state.as_ref().unwrap().spawn_duration, 0.25);
        assert!(a.navigation.is_some());
        ids.push(id);
    }
    assert!(ids.windows(2).all(|w| w[1] == w[0] + 1));
    let next = c.next_creature.unwrap();
    assert!(c.spawn_creature("unknown", Vec3::ZERO, 0., 0.25).is_err());
    assert_eq!(c.next_creature, Some(next));
    c.creatures.pop();
    c.save().unwrap();
    let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved["version"], 10);
    assert_eq!(saved["next_creature"], next);
    assert!(
        saved["creatures"][0]["model_state"]
            .get("spawn_duration")
            .is_none()
    );
    let mut loaded = open(path.clone());
    assert_eq!(loaded.creatures.len(), 49);
    assert!(
        loaded
            .creatures
            .iter()
            .all(|c| c.model_state.as_ref().unwrap().spawn_duration == 2.)
    );
    let new = loaded
        .spawn_creature("Ostrich", Vec3::new(0., 65., 0.), 0., 0.25)
        .unwrap();
    assert_eq!(new, next);
    assert!(!ids.contains(&new));
    for (label, changed) in [
        ("zero", json!(0)),
        ("reused", json!(ids[0])),
        ("overflow", json!(u64::MAX)),
    ] {
        let mut bad = saved.clone();
        bad["next_creature"] = changed;
        std::fs::write(&path, serde_json::to_vec(&bad).unwrap()).unwrap();
        assert!(
            Core::open(loaded.config.clone(), loaded.catalog.clone()).is_err(),
            "{label}"
        );
    }
    let mut bad = saved.clone();
    bad["version"] = json!(9);
    std::fs::write(&path, serde_json::to_vec(&bad).unwrap()).unwrap();
    assert!(Core::open(loaded.config.clone(), loaded.catalog.clone()).is_err());
    bad = saved;
    bad.as_object_mut().unwrap().remove("next_creature");
    std::fs::write(&path, serde_json::to_vec(&bad).unwrap()).unwrap();
    assert!(Core::open(loaded.config.clone(), loaded.catalog.clone()).is_err());
    std::fs::write("validation/eggs-authority-factory-schema.json",serde_json::to_vec_pretty(&json!({"full_domain_factories":50,"immediate_body_space_registration":true,"save_version":10,"counter_survives_entity_removal_and_reload":true,"duration_025_resets_to_2_on_reload":true,"invalid_counters_and_versions_rejected":true,"full_flying_swimming_humanoid_ai_claimed":false})).unwrap()).unwrap();
}
#[test]
fn eggs_original_spawn_fade_025_duration_and_nonpositive_gate() {
    let mut model = crate::quadruped::State::new(42, 100.);
    model.spawn_duration = 0.25;
    for (age, opacity) in [(100., 0.), (100.125, 0.5), (100.25, 1.), (100.4, 1.)] {
        model.refresh_opacity(age, None);
        assert_eq!(model.view.opacity, opacity);
    }
    let bytes = serde_json::to_vec(&model).unwrap();
    let mut loaded: crate::quadruped::State = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(loaded.spawn_duration, 2.);
    loaded.refresh_opacity(100.125, None);
    assert_eq!(loaded.view.opacity, 0.0625);
    model.spawn_duration = 0.;
    model.refresh_opacity(100., None);
    assert_eq!(model.view.opacity, 1.);
}

#[test]
fn eggs_authoritative_retired_projectile_receipts_reject_missing_and_duplicate_ids() {
    let mut value = serde_json::to_value(crate::blast::State::new(42).save()).unwrap();
    value["state"]["next_projectile"] = json!(2);
    value["entities"] = json!([{"id":1,"value":118,"position":[0.5,65.,0.5],"velocity":[0.,0.,0.],"creation_time":0.}]);
    for retired in [json!([0]), json!([2]), json!([1, 1])] {
        let mut bad = value.clone();
        bad["retired"] = retired;
        assert!(crate::blast::State::load(serde_json::from_value(bad).unwrap()).is_err());
    }
    let live = crate::blast::State::load(serde_json::from_value(value.clone()).unwrap()).unwrap();
    assert_eq!(live.projectiles.items.len(), 1);
    value["retired"] = json!([1]);
    let retired = crate::blast::State::load(serde_json::from_value(value).unwrap()).unwrap();
    assert!(retired.projectiles.items.is_empty());
}
