use bevy::math::{IVec3, Vec3};
use sc_sim::authority::*;
use sc_world::{
    catalog::Catalog,
    inventory::Inventory,
    locomotion::{Body, BodyId},
    protocol::{CreatureView, Input, ServerMessage, Target},
    terrain::key,
};
use std::{fs, path::PathBuf};
use serde_json::{Value, json};
fn reference() -> Value {
    serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../tests/fixtures/milking24/reference.json.gz")[..],
    ))
    .unwrap()
}
fn open(path: PathBuf, survival: bool) -> Core {
    Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival,
            save: path,
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap()
}
fn creature(id: u64, model: &str, position: [f32; 3], size: [f32; 3], health: f32) -> Creature {
    Creature {
        constant_spawn: false,
        udder: None,
        navigation: None,
        model_state: None,
        loot: None,
        life: None,
        home: [position[0], position[2]],
        body: Some(Body {
            position,
            profile: sc_world::body_profile::BodyProfile {
                size,
                ..Default::default()
            },
            ..Default::default()
        }),
        view: CreatureView {
            id,
            model: model.into(),
            position,
            yaw: 0.,
            phase: 0.,
            speed: 0.,
            health,
            pose: None,
        },
    }
}
#[test]
fn original_bucket_on_use_all_132_normal_creative_body_fluid_occlusion_and_full_buckets() {
    let r = reference();
    let dir = tempfile::tempdir().unwrap();
    let mut count = 0;
    for row in r["uses"].as_array().unwrap() {
        let mut c = open(
            dir.path().join(format!("{count}.json")),
            row["creative"] != true,
        );
        c.simulation.clear_creatures();
        c.simulation.time_mut().elapsed = 100.;
        c.simulation.time_mut().calendar.game_time = 100.;
        let (id, _) = c.join("Milker".into(), None).unwrap();
        let mut a = c.player(id).unwrap().saved();
        a.view.position = serde_json::from_value(row["eye"].clone()).unwrap();
        a.body = Some(Body::from_eye(Vec3::from_array(a.view.position)));
        a.view.inventory = if row["creative"] == true {
            Inventory::creative()
        } else {
            Inventory::default()
        };
        let item = row["item"].as_u64().unwrap() as u32;
        assert!(a.view.inventory.add_slot(0, item, 1));
        a.view.selected = 0;
        let dir: [f32; 3] = serde_json::from_value(row["direction"].clone()).unwrap();
        let d = Vec3::from_array(dir);
        a.view.yaw = (-d.x).atan2(-d.z);
        a.view.pitch = d.y.asin();
        let mut cow = creature(
            900,
            row["template"].as_str().unwrap(),
            serde_json::from_value(row["body_position"].clone()).unwrap(),
            serde_json::from_value(row["body_size"].clone()).unwrap(),
            if row["context"] == "dead" { 0. } else { 1. },
        );
        if row["context"] == "dry"
            && sc_world::creatures::test_defs()
                .unwrap()
                .milking
                .get(&cow.view.model)
                .unwrap()
                .udder
                .is_some()
        {
            cow.udder = Some(sc_world::milking::State { last: 100. });
        }
        c.import_creature(cow);
        if row["context"] == "other-body" {
            c.import_creature(creature(
                901,
                "Bull_Brown",
                [0.5, 65., 2.],
                [1., 1.8, 1.],
                1.,
            ));
        }
        let cell = IVec3::new(0, 66, 2);
        let word = if row["context"] == "water" {
            18
        } else if row["context"] == "stone" {
            3
        } else {
            0
        };
        c.edit(cell, word);
        a.input = Input {
            active: true,
            use_item: true,
            target: Some(Target {
                cell: cell.to_array(),
                value: c.simulation.terrain().value(cell),
                revision: c
                    .simulation
                    .chunk_revisions()
                    .get(&key(cell))
                    .copied()
                    .unwrap_or(0),
            }),
            ..Default::default()
        };
        let id = a.view.id;
        c.put_player(id, a);
        c.interact_player(id).unwrap();
        let a = c.player(id).unwrap();
        assert_eq!(
            a.view.inventory.slot(0).value,
            row["after"][0].as_u64().unwrap() as u32,
            "{row}"
        );
        assert_eq!(
            a.view.inventory.slot(0).count,
            row["after"][1].as_u64().unwrap() as u32,
            "{row}"
        );
        assert_eq!(
            c.simulation.terrain().value(cell),
            row["terrain"].as_u64().unwrap() as u32,
            "{row}"
        );
        if !row["last"].is_null() {
            assert_eq!(
                c.creatures()
                    .next()
                    .unwrap()
                    .udder
                    .as_ref()
                    .map_or(-1., |s| s.last),
                row["last"].as_f64().unwrap(),
                "{row}"
            );
        }
        let milk = c
            .simulation
            .outbox()
            .iter()
            .filter(|(owner, event)| {
                *owner == id
                    && matches!(event,ServerMessage::MaterialSound(s) if s.name=="Audio/Milked")
            })
            .count();
        let expected = row["before"][0].as_u64().unwrap() & 1023 == 90
            && row["after"][0].as_u64().unwrap() & 1023 == 110;
        assert_eq!(milk, usize::from(expected), "{row}");
        count += 1;
    }
    assert_eq!(count, 132);
    fs::write("validation/milking-bucket-source-parity.json",serde_json::to_vec_pretty(&json!({"reference_use_rows":count,"differences":0,"normal_and_creative":true,"production_interact":true,"runtime_claimed":false})).unwrap()).unwrap();
}
#[test]
fn udder_save_optional_electric_memory_and_corruption() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("world.json");
    let mut c = open(path.clone(), true);
    c.simulation.clear_creatures();
    c.import_creature(creature(
        900,
        "Cow_Brown",
        [0.5, 65., 0.5],
        [1., 1.7, 1.],
        1.,
    ));
    c.save().unwrap();
    let without_udder: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(without_udder["version"], sc_sim::authority::SAVE_VERSION);
    assert!(
        open(path.clone(), true)
            .creatures()
            .next()
            .unwrap()
            .udder
            .is_none()
    );
    for electric in [false, true] {
        let resident_id = c.creatures().next().unwrap().view.id;
        c.configure_creature(resident_id, |creature| {
            creature.udder = Some(sc_world::milking::State { last: 1234.5 });
        });
        if electric {
            c.simulation
                .circuit_mut()
                .state
                .persistent
                .write([1, 65, 0], -0f32);
        }
        c.save().unwrap();
        let good: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(good["version"], sc_sim::authority::SAVE_VERSION);
        let cfg = c.launch_config();
        let reloaded = Core::open(cfg.clone(), c.simulation.catalog().clone()).unwrap();
        assert_eq!(
            reloaded
                .creatures()
                .next()
                .unwrap()
                .udder
                .as_ref()
                .unwrap()
                .last,
            1234.5
        );
        assert_eq!(
            reloaded.simulation.circuit().state.persistent.active(),
            electric
        );
        for kind in 0..3 {
            let mut bad = good.clone();
            match kind {
                0 => bad["version"] = 8.into(),
                1 => bad["creatures"][0]["view"]["model"] = "Horse_Bay".into(),
                _ => bad["creatures"][0]["udder"]["last"] = Value::Null,
            }
            fs::write(&path, serde_json::to_vec(&bad).unwrap()).unwrap();
            assert!(
                Core::open(cfg.clone(), c.simulation.catalog().clone()).is_err(),
                "{kind}/{electric}"
            );
        }
    }
    fs::write(&path, serde_json::to_vec(&without_udder).unwrap()).unwrap();
    assert!(open(path, true).creatures().next().unwrap().udder.is_none());
}

#[test]
fn udder_world_library_mode_conversion_and_adventure_restart_preserve_cooldown_and_memory() {
    use sc_world::{
        world_browser::Settings,
        world_rules::Mode,
    };
    use sc_server::world_library::Library;
    let dir = tempfile::tempdir().unwrap();
    let library = Library {
        root: dir.path().into(),
    };
    let (mut c, lease) = library
        .create(
            Settings {
                name: "Milking".into(),
                seed: "42".into(),
                mode: 1,
                original_version: "2.4".into(),
                ..Default::default()
            },
            None,
            &std::collections::BTreeSet::new(),
            Catalog::load(std::path::Path::new("assets")).unwrap(),
            42,
        )
        .unwrap();
    c.simulation.clear_creatures();
    c.import_creature(creature(
        900,
        "Cow_Brown",
        [0.5, 65., 0.5],
        [1.3, 1.4, 1.3],
        1.,
    ));
    let resident_id = c.creatures().next().unwrap().view.id;
    c.configure_creature(resident_id, |creature| {
        creature.udder = Some(sc_world::milking::State { last: 1234.5 });
    });
    c.simulation
        .circuit_mut()
        .state
        .persistent
        .write([1, 65, 0], -1.);
    c.save().unwrap();
    let path = c.storage.save.clone();
    drop(c);
    drop(lease);
    for mode in [Mode::Creative, Mode::Survival, Mode::Adventure] {
        let catalog = Catalog::load(std::path::Path::new("assets")).unwrap();
        let draft = library.properties(&path, &catalog).unwrap();
        let mut rules = draft.rules.clone();
        rules.mode = mode;
        library.apply_properties(&draft, rules, None, &catalog).unwrap();
        assert!(library.list().unwrap().iter().all(|e| e.error.is_none()));
        let cfg = sc_sim::world_extensions::saved_config(&path).unwrap();
        let mut c = Core::open(cfg, catalog).unwrap();
        assert_eq!(
            c.creatures().next().unwrap().udder.as_ref().unwrap().last,
            1234.5
        );
        assert_eq!(
            c.simulation.circuit().state.persistent.get([1, 65, 0]),
            Some(-1.)
        );
        if mode == Mode::Adventure {
            c.ensure_adventure_snapshot().unwrap();
            let resident_id = c.creatures().next().unwrap().view.id;
            c.configure_creature(resident_id, |creature| {
                creature.udder.as_mut().unwrap().last = 2000.;
            });
            c.save().unwrap();
            c.restart_adventure().unwrap();
            assert_eq!(
                c.creatures().next().unwrap().udder.as_ref().unwrap().last,
                1234.5
            );
        }
    }
}

#[test]
fn health_attacked_callback_recruits_matching_bull_for_thirty_seconds() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = open(dir.path().join("world.json"), true);
    c.simulation.clear_creatures();
    for (id, model, x) in [
        (900, "Cow_Brown", 20.5),
        (901, "Bull_Brown", 15.999),
        (902, "Bull_Black", 1.),
    ] {
        c.import_creature(creature(id, model, [x, 65., 0.], [1.3, 1.4, 1.3], 1.));
    }
    let (id, _) = c.join("Attacker".into(), None).unwrap();
    let mut a = c.player(id).unwrap().saved();
    a.body = Some(Body {
        position: [0., 65., 0.],
        ..Default::default()
    });
    c.put_player(a.view.id, a);
    let frame = c.simulation.player_frame(id).unwrap();
    c.creature_attacked_by(900, BodyId::Player(id), frame.position, Some(&frame));
    let chase = c
        .creatures()
        .nth(1)
        .unwrap()
        .navigation
        .as_ref()
        .unwrap()
        .chase
        .as_ref()
        .unwrap();
    assert_eq!(chase.target, Some(BodyId::Player(id)));
    assert_eq!(chase.range, 20.);
    assert_eq!(chase.remaining, 30.);
    assert_eq!(chase.importance, 200.);
    assert!(!chase.persistent);
    assert!(
        c.creatures()
            .nth(2)
            .unwrap()
            .navigation
            .as_ref()
            .and_then(|n| n.chase.as_ref())
            .is_none()
    );
}
