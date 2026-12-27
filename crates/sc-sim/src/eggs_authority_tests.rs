use super::*;
use serde_json::{Value, json};
fn open(path: std::path::PathBuf) -> Core {
    Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival: true,
            save: path,
            source: None,
        },
        sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap()
}
fn throw_egg(c: &mut Core, value: u32) {
    c.simulation
        .add_projectile(
            sc_world::explosions::Debris {
                value,
                position: [4.5, 66., 0.5],
                velocity: [0., -12., 0.],
                angular: [0.; 3],
                incendiary: false,
                stop: 0,
                trail: None,
            },
            0.,
            None,
        )
        .unwrap();
}

#[test]
fn creative_eggs_hit_terrain_and_only_raw_spawners_hatch() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = open(dir.path().join("eggs.json"));
    c.simulation.terrain_mut().ensure(IVec2::ZERO);
    c.simulation.set_step_delta(1. / 30.);
    let throwing = sc_world::throwable::Profiles::load().unwrap();
    let mut counts = [0; 2];
    for entry in &sc_world::creative::catalog().entries {
        let value = entry.value;
        if value & 1023 != 118 {
            continue;
        }
        assert!(throwing.supported(value));
        c.simulation.clear_creatures();
        throw_egg(&mut c, value);
        for _ in 0..8 {
            c.update_blasts();
            assert_eq!(c.simulation_error, None);
        }
        assert_eq!(c.simulation.projectile_count(), 0, "{}", entry.name);
        let cooked = (value >> 14 & 1) as usize;
        counts[cooked] += 1;
        assert_eq!(c.simulation.creature_count(), 1 - cooked, "{}", entry.name);
        if cooked == 0 {
            let egg = &c.simulation.catalog().creatures.egg_types[(value >> 18) as usize];
            assert_eq!(c.creatures().next().unwrap().view.model, &egg.template);
        }
    }
    assert_eq!(counts, [46, 7]);
}

#[test]
fn werewolf_spawner_egg_reverts_after_three_seconds_with_supernatural_disabled() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = open(dir.path().join("egg.json"));
    c.simulation.clear_creatures();
    c.apply_initial_rules(sc_world::world_rules::Rules {
        supernatural: false,
        ..c.rules()
    })
    .unwrap();
    c.simulation.time_mut().calendar.mode = 2;
    c.simulation
        .set_spawn_point([0.5, 65. + sc_world::locomotion::EYE, 0.5]);
    let (player, _) = c.join("Player".into(), None).unwrap();
    let index = c
        .simulation
        .catalog()
        .creatures
        .egg_type("Werewolf")
        .unwrap()
        .index;
    throw_egg(&mut c, 118 | (index << 18));
    let step = |c: &mut Core| {
        let seq = c.player(player).unwrap().view.acknowledged + 1;
        c.command(
            player,
            seq,
            c.tick(),
            Intent::Input(Input {
                active: true,
                ..Default::default()
            }),
        )
        .unwrap();
        c.step();
        assert_eq!(c.simulation_error, None);
    };
    for _ in 0..30 {
        step(&mut c);
        if c.simulation.creature_count() != 0 {
            break;
        }
    }
    let id = c.creatures().next().unwrap().view.id;
    assert_eq!(c.simulation.creature(id).unwrap().view.model, "Werewolf");
    for _ in 1..(3. * HZ) as usize {
        step(&mut c);
    }
    assert_eq!(c.simulation.creature(id).unwrap().view.model, "Werewolf");
    for _ in 0..2 {
        step(&mut c);
    }
    assert_eq!(c.simulation.creature(id).unwrap().view.model, "Wolf_Gray");
    assert_eq!(c.simulation.creature_count(), 1);
}

#[test]
fn eggs_dynamic_all_50_factories_body_space_monotonic_ids_save11_validation_and_spawn_reload() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("entities.json");
    let mut c = open(path.clone());
    c.simulation.clear_creatures();
    let mut ids = Vec::new();
    let egg_types = c.simulation.catalog().creatures.egg_types.clone();
    for t in &egg_types {
        let pos = Vec3::new(t.index as f32, 65., 4.);
        let id = c.spawn_creature(&t.template, pos, 0.6, 0.25).unwrap();
        let a = c.creatures().last().unwrap();
        assert_eq!(a.view.id, id);
        assert_eq!(
            a.body.as_ref().unwrap().profile,
            c.simulation.catalog().creatures.bodies[&t.template]
        );
        assert!(
            c.simulation
                .body_space()
                .around(pos, 1.)
                .contains(&sc_world::locomotion::BodyId::Creature(id))
        );
        assert_eq!(a.model_state.as_ref().unwrap().spawn_duration, 0.25);
        assert!(a.navigation.is_some());
        ids.push(id);
    }
    assert!(ids.windows(2).all(|w| w[1] == w[0] + 1));
    let next = c.simulation.next_creature().unwrap();
    assert!(c.spawn_creature("unknown", Vec3::ZERO, 0., 0.25).is_err());
    assert_eq!(c.simulation.next_creature(), Some(next));
    let last = c.creatures().last().unwrap().view.id;
    c.simulation.remove_creature(last);
    c.save().unwrap();
    let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved["version"], crate::authority::SAVE_VERSION);
    assert!(
        c.creatures()
            .any(|e| e.constant_spawn && e.view.model == "Werewolf")
    );
    assert_eq!(saved["next_creature"], next);
    assert!(
        saved["creatures"][0]["model_state"]
            .get("spawn_duration")
            .is_none()
    );
    let mut loaded = open(path.clone());
    assert_eq!(loaded.simulation.creature_count(), 49);
    assert!(
        loaded
            .creatures()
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
            Core::open(loaded.launch_config(), loaded.simulation.catalog().clone()).is_err(),
            "{label}"
        );
    }
    let mut bad = saved.clone();
    bad["version"] = json!(9);
    std::fs::write(&path, serde_json::to_vec(&bad).unwrap()).unwrap();
    assert!(Core::open(loaded.launch_config(), loaded.simulation.catalog().clone()).is_err());
    bad = saved;
    bad.as_object_mut().unwrap().remove("next_creature");
    std::fs::write(&path, serde_json::to_vec(&bad).unwrap()).unwrap();
    assert!(Core::open(loaded.launch_config(), loaded.simulation.catalog().clone()).is_err());
}
#[test]
fn eggs_original_spawn_fade_025_duration_and_nonpositive_gate() {
    let mut model = sc_world::quadruped::State::new(42, 100.);
    model.spawn_duration = 0.25;
    for (age, opacity) in [(100., 0.), (100.125, 0.5), (100.25, 1.), (100.4, 1.)] {
        model.refresh_opacity(age, None);
        assert_eq!(model.view.opacity, opacity);
    }
    let bytes = serde_json::to_vec(&model).unwrap();
    let mut loaded: sc_world::quadruped::State = serde_json::from_slice(&bytes).unwrap();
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
    assert_eq!(live.imported_projectiles.items.len(), 1);
    value["retired"] = json!([1]);
    let retired = crate::blast::State::load(serde_json::from_value(value).unwrap()).unwrap();
    assert!(retired.imported_projectiles.items.is_empty());
}

#[test]
fn natural_legacy_population_reserves_identity_before_any_successful_spawn_or_removal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("legacy-residents.json");
    let mut c = open(path);
    c.spawn_creature("Cow_Brown", Vec3::new(0.5, 65., 0.5), 0., 2.)
        .unwrap();
    // Declared legacy input, before any Runtime: old resident formats had no allocator.
    let mut imported = c.simulation.saved_creatures();
    imported[0].view.id = 900;
    c.replace_creatures(imported);
    c.simulation.set_next_creature(None);
    *c.simulation.body_space_mut() = Default::default();
    c.simulation.set_natural_spawning(true);
    c.simulation.time_mut().calendar.game_time = 1.;
    c.simulation.time_mut().elapsed = 1.;
    c.update_natural_population().unwrap();
    assert_eq!(c.simulation.next_creature(), Some(901));
    // No cameras or ready terrain: no successful population creation can initialize it for us.
    assert_eq!(c.simulation.creature_count(), 1);
    c.simulation.clear_creatures();
    *c.simulation.body_space_mut() = Default::default();
    c.save().unwrap();
    let mut loaded = Core::open(c.launch_config(), c.simulation.catalog().clone()).unwrap();
    assert_eq!(loaded.simulation.next_creature(), Some(901));
    assert_eq!(
        loaded
            .spawn_creature("Cow_Brown", Vec3::new(0.5, 65., 0.5), 0., 2.)
            .unwrap(),
        901
    );
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/natural-legacy-allocator.json"),serde_json::to_vec_pretty(&json!({"legacy_highest_id":900,"next_after_no_successful_spawns_and_removal_and_actual_load":901,"counter_reserved_before_population_manager":true,"component_probe_not_live_runtime_injection":true})).unwrap()).unwrap();
}
