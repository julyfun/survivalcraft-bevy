use sc_world::{
    catalog::Catalog,
    inventory::Inventory,
    inventory_modes::{self, Inactive},
    world_browser::Settings,
    world_rules::Mode,
};
use sc_client::client::Client;
use sc_server::world_library::Library;
use std::{fs, path::Path};
fn catalog() -> Catalog {
    Catalog::load(Path::new("assets")).unwrap()
}
fn create(library: &Library, mode: u8) -> std::path::PathBuf {
    let (mut core, lease) = library
        .create(
            Settings {
                name: "Before".into(),
                seed: "42".into(),
                mode,
                original_version: "2.4".into(),
                ..Default::default()
            },
            None,
            &std::collections::BTreeSet::new(),
            catalog(),
            42,
        )
        .unwrap();
    let (id, _) = core.join("Owner".into(), None).unwrap();
    core.disconnect(id);
    core.local_owner = Some(id);
    let mut actor = core.player(id).unwrap().saved();
    actor.view.inventory.add_slot(10, 9, 12);
    actor.view.selected = 3;
    core.put_player(actor.view.id, actor);
    let path = core.storage.save.clone();
    core.save().unwrap();
    drop(core);
    drop(lease);
    path
}
fn change(library: &Library, path: &Path, mode: Mode, name: &str) {
    let draft = library.properties(path, &catalog()).unwrap();
    let mut rules = draft.rules.clone();
    rules.mode = mode;
    rules.name = name.into();
    library.apply_properties(&draft, rules, None, &catalog()).unwrap();
}
fn json(path: &Path) -> serde_json::Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn inventory_modes_match_reference_roundtrips() {
    let source: serde_json::Value = serde_json::from_slice(sc_core::test_fixtures::include_json!(
        "inventorymodes24/reference.json"
    ))
    .unwrap();
    let inventory = |v: &serde_json::Value| -> Inventory {
        serde_json::from_value(serde_json::json!({"slots":v["slots"],"visible":10,"creative":v["creative"],"category":v["category"],"page":v["page"]})).unwrap()
    };
    let first = &source["cases"][0];
    let mut active = inventory(&first["normal"]);
    let mut selected = 3;
    let mut inactive = Some(Inactive {
        inventory: inventory(&first["creative"]),
        selected: 5,
    });
    let project = |v: &Inventory, selected: u8| serde_json::json!({"creative":v.creative,"selected":selected,"category":v.category,"page":v.page,"slots":(0..26).map(|i|{let s=v.slot(i);serde_json::json!({"value":if s.count==0{0}else{s.value},"count":s.count})}).collect::<Vec<_>>()});
    for case in source["cases"].as_array().unwrap() {
        inventory_modes::select(&mut active, &mut selected, &mut inactive, case["mode"] == 0)
            .unwrap();
        assert_eq!(project(&active, selected), case["active"]);
        let other = inactive.as_ref().unwrap();
        assert_eq!(
            project(&other.inventory, other.selected),
            case[if active.creative {
                "normal"
            } else {
                "creative"
            }]
        );
        (active, inactive) =
            serde_json::from_slice(&serde_json::to_vec(&(active, inactive)).unwrap()).unwrap();
    }
}

#[test]
fn world_edit_seasons_follow_the_saved_calendar() {
    let dir = tempfile::tempdir().unwrap();
    let library = Library { root: dir.path().into() };
    let cat = catalog();
    let (mut core, lease) = library.create(
        Settings {
            name: "Seasons".into(),
            mode: Mode::Creative as u8,
            year: 0.625,
            year_days: 12.,
            seasons: false,
            ..Default::default()
        },
        None,
        &std::collections::BTreeSet::new(),
        cat.clone(),
        42,
    ).unwrap();
    let path = core.storage.save.clone();
    let winter = core.simulation.time().calendar.starts;
    let summer = sc_world::calendar::State::default().starts;
    assert_ne!(winter, summer);
    core.simulation.time_mut().calendar.advance(5.);
    assert_eq!(core.simulation.time().calendar.year, 0.625);
    assert_eq!(core.simulation.time().calendar.year_days, 12.);
    drop(core);
    drop(lease);
    let draft = library.properties(&path, &cat).unwrap();
    let mut rules = draft.rules.clone();
    rules.changing_seasons = true;
    rules.year_days = 48.;
    rules.year = 0.125;
    library.apply_properties(&draft, rules, None, &cat).unwrap();
    let (mut core, lease) = library.load(&path, cat.clone()).unwrap();
    {
        let clock = &mut core.simulation.time_mut().calendar;
        assert_eq!(clock.starts, summer);
        assert_eq!(clock.year_days, 48.);
        clock.advance(5.);
        assert!(clock.year > 0.125);
        clock.year = 0.9995;
    }
    core.save().unwrap();
    drop(core);
    drop(lease);
    let draft = library.properties(&path, &cat).unwrap();
    assert_eq!(draft.rules.year, 0.9995);
    let mut rules = draft.rules.clone();
    rules.name = "Renamed".into();
    rules.mode = Mode::Survival;
    library.apply_properties(&draft, rules, None, &cat).unwrap();
    let draft = library.properties(&path, &cat).unwrap();
    assert_eq!(draft.rules.year, 0.9995);
    let mut rules = draft.rules.clone();
    rules.year = 0.5;
    assert!(library.apply_properties(&draft, rules, None, &cat).is_err());
}

#[test]
fn world_edit_preserves_both_families_and_all_unrelated_persistent_state() {
    let dir = tempfile::tempdir().unwrap();
    let library = Library {
        root: dir.path().into(),
    };
    let path = create(&library, 2);
    assert_eq!(library.properties(&path, &catalog()).unwrap().seed, "42");
    let before = json(&path);
    change(&library, &path, Mode::Survival, "../世界🌍");
    let renamed = json(&path);
    assert_eq!(renamed["world_rules"]["name"], "../世界🌍");
    assert_eq!(renamed["world_settings"]["WorldName"], "../世界🌍");
    for key in [
        "players",
        "tick",
        "elapsed",
        "regions",
        "creatures",
        "calendar",
        "weather",
        "lightning",
        "pickables",
        "combat",
    ] {
        assert_eq!(before[key], renamed[key], "Name edit changed {key}");
    }
    change(&library, &path, Mode::Creative, "Creative");
    let creative = json(&path);
    assert_eq!(creative["version"], sc_sim::authority::SAVE_VERSION);
    let actor = &creative["players"]["1"];
    assert_eq!(actor["view"]["inventory"]["creative"], true);
    assert_eq!(actor["view"]["inventory"]["slots"][10]["count"], 0);
    assert_eq!(
        actor["inactive_inventory"]["inventory"],
        before["players"]["1"]["view"]["inventory"]
    );
    for key in [
        "token",
        "clothing",
        "vitals",
        "food_statistics",
        "vital_sounds",
        "combat",
        "life",
    ] {
        assert_eq!(actor[key], before["players"]["1"][key]);
    }
    let (mut core, lease) = library.load(&path, catalog()).unwrap();
    let mut a = core.player(1).unwrap().saved();
    a.view.inventory.add_slot(10, 21, 9999);
    a.view.inventory.category = 4;
    a.view.inventory.page = 2;
    a.view.selected = 5;
    a.view.flying = true;
    core.put_player(a.view.id, a);
    core.save().unwrap();
    drop(core);
    drop(lease);
    change(&library, &path, Mode::Challenging, "Normal");
    let normal = json(&path);
    assert_eq!(
        normal["players"]["1"]["view"]["inventory"],
        before["players"]["1"]["view"]["inventory"]
    );
    assert_eq!(normal["players"]["1"]["view"]["selected"], 3);
    let (mut core, lease) = library.load(&path, catalog()).unwrap();
    let token = core.player(1).unwrap().token.clone();
    let (id, _) = core.join("Owner".into(), Some(&token)).unwrap();
    core.command(
        id,
        core.player(id).unwrap().view.acknowledged + 1,
        core.tick(),
        sc_world::protocol::Intent::Input(sc_world::protocol::Input {
            active: true,
            selected: 3,
            ..Default::default()
        }),
    )
    .unwrap();
    core.step();
    assert!(!core.player(id).unwrap().view.flying);
    core.save().unwrap();
    drop(core);
    drop(lease);
    change(&library, &path, Mode::Creative, "Again");
    let final_save = json(&path);
    assert_eq!(
        final_save["players"]["1"]["view"]["inventory"]["slots"][10]["count"],
        9999
    );
    assert_eq!(
        final_save["players"]["1"]["view"]["inventory"]["category"],
        4
    );
    assert_eq!(final_save["players"]["1"]["view"]["selected"], 5);
    assert_eq!(final_save["seed"], 1552);
    assert_eq!(final_save["world_settings"]["WorldSeedString"], "42");
}

#[test]
fn world_edit_rejects_stale_drafts_invalid_names_and_cruel_mode_changes() {
    let dir = tempfile::tempdir().unwrap();
    let library = Library {
        root: dir.path().into(),
    };
    let path = create(&library, 2);
    let old = library.properties(&path, &catalog()).unwrap();
    change(&library, &path, Mode::Survival, "Changed");
    let bytes = fs::read(&path).unwrap();
    assert!(
        library
            .apply_properties(&old, old.rules.clone(), None, &catalog())
            .is_err()
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);
    change(&library, &path, Mode::Cruel, "Cruel");
    let draft = library.properties(&path, &catalog()).unwrap();
    let mut rules = draft.rules.clone();
    rules.mode = Mode::Creative;
    assert!(library.apply_properties(&draft, rules, None, &catalog()).is_err());
    let mut rules = draft.rules.clone();
    rules.name = " invalid".into();
    assert!(library.apply_properties(&draft, rules, None, &catalog()).is_err());
    change(&library, &path, Mode::Cruel, "Still Cruel");
    assert_eq!(json(&path)["world_rules"]["name"], "Still Cruel");
}

#[test]
fn world_edit_lock_is_enforced_by_the_running_server() {
    let dir = tempfile::tempdir().unwrap();
    let library = Library {
        root: dir.path().into(),
    };
    let path = create(&library, 2);
    let draft = library.properties(&path, &catalog()).unwrap();
    let (core, lease) = library.load(&path, catalog()).unwrap();
    let (host, io, resume, local_mods) = sc_server::server::start_local_with_lock(core, None, lease, &Default::default()).unwrap();
    let (mut client, _) = Client::connect_local(host, io, None, resume, local_mods).unwrap();
    assert!(library.properties(&path, &catalog()).is_err());
    assert!(
        library
            .apply_properties(&draft, draft.rules.clone(), None, &catalog())
            .is_err()
    );
    client.shutdown().unwrap();
    assert!(
        library
            .apply_properties(&draft, draft.rules.clone(), None, &catalog())
            .is_err()
    );
}

#[test]
fn local_owner_is_not_the_first_player_and_deletion_keeps_the_world_and_counter() {
    use sc_sim::authority::edit::PlayerEdit;
    let dir = tempfile::tempdir().unwrap();
    let library = Library {
        root: dir.path().into(),
    };
    let path = create(&library, 2);
    let (mut core, lease) = library.load(&path, catalog()).unwrap();
    let (id, _) = core.join("Second".into(), None).unwrap();
    core.disconnect(id);
    core.local_owner = Some(id);
    core.save().unwrap();
    drop((core, lease));

    let draft = library.properties(&path, &catalog()).unwrap();
    assert_eq!(draft.owner().unwrap().name, "Second");
    let mut pending = draft.rules.clone();
    pending.name = "Pending".into();
    let updated = library
        .apply_player(
            &draft,
            PlayerEdit::Update {
                id,
                name: "Changed".into(),
                female: true,
                skin: "HumanFemale2".into(),
            },
            &catalog(),
        )
        .unwrap();
    let owner = updated.owner().unwrap();
    assert_eq!(
        (owner.name.as_str(), owner.female, owner.skin.as_str()),
        ("Changed", true, "HumanFemale2")
    );
    assert!(
        library
            .apply_player(
                &updated,
                PlayerEdit::Update {
                    id,
                    name: "owner".into(),
                    female: false,
                    skin: String::new(),
                },
                &catalog()
            )
            .is_err()
    );
    assert_eq!(updated.characters[0].name, "Owner");
    assert!(
        library
            .apply_player(&draft, PlayerEdit::Delete(id), &catalog())
            .is_err()
    );
    let updated = library
        .apply_player(&updated, PlayerEdit::Delete(id), &catalog())
        .unwrap();
    assert!(updated.owner().is_none());
    assert!(!library.list().unwrap()[0].has_owner);
    assert_eq!(updated.characters.len(), 1);
    assert_eq!(updated.characters[0].id, 1);
    assert_eq!(updated.rules.name, "Before");
    library
        .apply_properties(&updated, pending, None, &catalog())
        .unwrap();
    let updated = library.properties(&path, &catalog()).unwrap();
    let empty = library
        .apply_player(&updated, PlayerEdit::Delete(1), &catalog())
        .unwrap();
    assert!(empty.characters.is_empty());
    let (mut core, _lease) = library.load(&path, catalog()).unwrap();
    assert_eq!(core.rules().name, "Pending");
    assert!(core.local_owner.is_none());
    assert!(core.join("Next".into(), None).unwrap().0 > id);
}

#[test]
fn deleting_a_character_rolls_back_on_save_failure_and_survives_adventure_restart() {
    let dir = tempfile::tempdir().unwrap();
    let library = Library {
        root: dir.path().into(),
    };
    let path = create(&library, 2);
    change(&library, &path, Mode::Adventure, "Baseline");
    let (mut core, _lease) = library.load(&path, catalog()).unwrap();
    let token = core.player(1).unwrap().token.clone();
    let original = fs::read(&path).unwrap();
    core.simulation_error = Some("Save blocked".into());
    assert!(core.delete_character_by_id(1).is_err());
    assert_eq!(core.local_owner, Some(1));
    assert_eq!(core.resume_player(&token), Some(1));
    assert_eq!(fs::read(&path).unwrap(), original);
    core.simulation_error = None;
    core.delete_character_by_id(1).unwrap();
    assert!(core.local_owner.is_none());
    core.restart_adventure().unwrap();
    assert!(core.characters().is_empty());
    assert!(core.resume_player(&token).is_none());
    assert!(core.join("New".into(), None).unwrap().0 > 1);
}

#[test]
fn world_edit_adventure_baseline_survives_renaming_and_restarts_original_state() {
    let dir = tempfile::tempdir().unwrap();
    let library = Library {
        root: dir.path().into(),
    };
    let path = create(&library, 2);
    change(&library, &path, Mode::Creative, "Build");
    let cell = bevy::math::IVec3::new(-512, 220, 0);
    {
        let (mut core, _lease) = library.load(&path, catalog()).unwrap();
        core.simulation.terrain_mut().edit(cell, 3);
        core.save().unwrap();
    }
    change(&library, &path, Mode::Adventure, "Baseline");
    let snapshot = path.with_extension("adventure-restart.json");
    let baseline = fs::read(&snapshot).unwrap();
    assert_eq!(baseline, fs::read(&path).unwrap());
    let draft = library.properties(&path, &catalog()).unwrap();
    let mut rules = draft.rules.clone();
    rules.name = "Later".into();
    rules.adventure_respawn = false;
    rules.live_terrain = sc_world::horizon::LiveDistance::M4096;
    let live_terrain = rules.live_terrain;
    library.apply_properties(&draft, rules, None, &catalog()).unwrap();
    assert_eq!(fs::read(&snapshot).unwrap(), baseline);
    let (mut core, lease) = library.load(&path, catalog()).unwrap();
    core.simulation
        .configure_player(1, |actor| {
            actor.view.inventory.remove_slot(10, 12);
        })
        .unwrap();
    core.simulation.time_mut().elapsed += 100.;
    core.simulation.terrain_mut().edit(cell, 23);
    core.save().unwrap();
    core.restart_adventure().unwrap();
    core.simulation
        .terrain_mut()
        .ensure(sc_world::terrain::key(cell));
    assert_eq!(core.simulation.terrain().value(cell), 3);
    let rules = core.rules();
    assert_eq!(rules.name, "Baseline");
    assert!(rules.adventure_respawn);
    assert_eq!(rules.live_terrain, live_terrain);
    assert_eq!(core.simulation.world_settings().unwrap().live_terrain, live_terrain);
    assert_eq!(core.player(1).unwrap().view.inventory.slot(10).count, 12);
    drop(core);
    drop(lease);
    change(&library, &path, Mode::Survival, "Leave");
    assert!(!snapshot.exists());
    change(&library, &path, Mode::Adventure, "New Baseline");
    assert_ne!(baseline, fs::read(&snapshot).unwrap());
}

#[test]
fn world_edit_recovers_failed_snapshot_commit_without_replacing_unrelated_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let library = Library {
        root: dir.path().into(),
    };
    let path = create(&library, 2);
    let snapshot = path.with_extension("adventure-restart.json");
    fs::create_dir(&snapshot).unwrap();
    let draft = library.properties(&path, &catalog()).unwrap();
    let before = fs::read(&path).unwrap();
    let mut rules = draft.rules.clone();
    rules.mode = Mode::Adventure;
    assert!(library.apply_properties(&draft, rules, None, &catalog()).is_err());
    assert_eq!(before, fs::read(&path).unwrap());
    assert!(path.with_extension("world-edit.json").is_file());
    // A manual or broken external writer must never be silently overwritten.
    let mut external = before.clone();
    external.push(b' ');
    fs::write(&path, &external).unwrap();
    fs::remove_dir(&snapshot).unwrap();
    assert!(library.load(&path, catalog()).is_err());
    assert_eq!(external, fs::read(&path).unwrap());
    fs::write(&path, &before).unwrap();
    let (core, lease) = library.load(&path, catalog()).unwrap();
    assert_eq!(core.mode(), Mode::Adventure);
    assert!(snapshot.is_file());
    assert!(!path.with_extension("world-edit.json").exists());
    drop(core);
    drop(lease);
}
