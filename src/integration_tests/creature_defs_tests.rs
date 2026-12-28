use bevy::prelude::*;
use sc_client::{Session, client::Client};
use sc_sim::authority::{Config, Core, Creature};
use sc_world::{
    catalog::Catalog,
    creatures::CreatureDef,
    protocol::CreatureView,
    terrain::Terrain,
};
use serde_json::json;
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

fn test_fox() -> CreatureDef {
    CreatureDef {
        name: "test:Fox".into(),
        parent: "Wolf_Gray".into(),
        tables: BTreeMap::from([
            (
                "body".into(),
                json!({ "mass": 18.0, "size": [0.6, 0.65, 0.6] }),
            ),
            ("navigation".into(), json!({ "walk_speed": 4.9 })),
            ("chase".into(), json!({ "mask": 16, "day_range": 18.0 })),
            (
                "visual".into(),
                json!({ "texture": "Textures/Creatures/Wolf_Coyote" }),
            ),
        ]),
    }
}

#[test]
fn extended_creature_def_ticks_and_round_trips_over_tcp_and_world_session() {
    let base_catalog = Catalog::load(Path::new("assets")).unwrap();
    let fox = test_fox();
    let mut extended_catalog = base_catalog.clone();
    extended_catalog.creatures = base_catalog
        .creatures
        .extend(std::slice::from_ref(&fox))
        .unwrap();

    let dir = tempfile::tempdir().unwrap();
    let mut core = Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival: true,
            save: dir.path().join("fox.server.json"),
            source: None,
        },
        extended_catalog,
    )
    .unwrap();
    let (player_id, _) = core.join("Tester".into(), None).unwrap();
    core.local_owner = Some(player_id);
    let player_pos = core.player(player_id).unwrap().view.position;
    let world_cred = sc_transport::server_connection::world_credentials(dir.path(), core.world_id);
    std::fs::write(
        &world_cred,
        serde_json::to_vec(&core.player(player_id).unwrap().token).unwrap(),
    )
    .unwrap();
    let credentials = dir.path().join("server.json");

    core.import_creature(Creature {
        constant_spawn: false,
        udder: None,
        navigation: None,
        model_state: None,
        loot: None,
        life: None,
        view: CreatureView {
            pose: None,
            id: 700,
            health: 1.,
            model: "test:Fox".into(),
            position: [player_pos[0] + 2.0, player_pos[1], player_pos[2]],
            yaw: 0.,
            phase: 0.,
            speed: 0.,
        },
        home: [player_pos[0] + 2.0, player_pos[2]],
        body: None,
    });
    for _ in 0..10 {
        core.step();
        assert!(
            core.simulation_error.is_none(),
            "simulation fault: {:?}",
            core.simulation_error
        );
    }

    let nearby = core.nearby_creatures(Vec3::from_array(player_pos));
    assert!(
        nearby
            .iter()
            .any(|(_, view)| view.id == 700 && view.model == "test:Fox"),
        "expected replicated CreatureView for test:Fox, got {nearby:?}"
    );

    core.disconnect(player_id);
    let stop = Arc::new(AtomicBool::new(false));
    let runtime = sc_server::server::Runtime::new(
        core,
        Some("127.0.0.1:0".parse().unwrap()),
        stop.clone(),
        None,
    )
    .unwrap();
    let addr = runtime.address().unwrap();
    let thread = std::thread::spawn(move || sc_server::server::run(runtime, false));

    let (client, welcome) = Client::remote(addr, "Tester".into(), &credentials).unwrap();
    assert_eq!(welcome.creatures, std::slice::from_ref(&fox));

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .insert_resource(base_catalog)
        .insert_resource(Session::from_welcome(&sc_client::client::Welcome::menu()))
        .insert_resource(Terrain::new(1, true))
        .init_resource::<sc_client::options::Options>()
        .insert_resource(Time::<()>::default())
        .insert_resource(Time::<Real>::default())
        .insert_resource(sc_i18n::i18n::I18n::new(Some("en-US"), None).unwrap())
        .add_systems(
            Update,
            (sc_client::client::receive, sc_client::client::send_input).chain(),
        );

    assert!(
        !app.world()
            .resource::<Catalog>()
            .creatures
            .bodies
            .contains_key("test:Fox")
    );

    crate::world_session::enter(app.world_mut(), client, welcome).unwrap();
    app.world_mut().resource_mut::<Session>().resume();
    {
        let creatures = &app.world().resource::<Catalog>().creatures;
        assert!(creatures.bodies.contains_key("test:Fox"));
        assert_eq!(creatures.bodies["test:Fox"].mass, 18.0);
        assert_eq!(creatures.visual_model("test:Fox"), "Wolf");
        assert_eq!(creatures.extra(), std::slice::from_ref(&fox));
    }

    let mut replicated = false;
    for _ in 0..500 {
        app.update();
        if app
            .world()
            .resource::<Client>()
            .creatures
            .iter()
            .any(|view| view.id == 700 && view.model == "test:Fox")
        {
            replicated = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        replicated,
        "expected TCP client to receive CreatureView for test:Fox"
    );

    crate::world_session::clear(app.world_mut());
    {
        let creatures = &app.world().resource::<Catalog>().creatures;
        assert!(!creatures.bodies.contains_key("test:Fox"));
        assert!(creatures.extra().is_empty());
    }

    let mut bad_welcome = sc_client::client::Welcome::menu();
    bad_welcome.creatures.push(CreatureDef {
        name: "test:Bad".into(),
        parent: "UnknownParent".into(),
        tables: BTreeMap::new(),
    });
    assert!(
        crate::world_session::enter(app.world_mut(), Client::dormant(), bad_welcome).is_err()
    );
    assert!(app.world().resource::<Catalog>().creatures.extra().is_empty());

    drop(app);
    stop.store(true, Ordering::Release);
    thread.join().unwrap().unwrap();
}

#[test]
fn climber_ascends_tree_walks_canopy_and_descends_with_pitch() {
    use sc_mod_api::{BrainComponent, BrainContext, Pilot};
    use std::sync::{Arc, Mutex};

    struct GoalBrain(Arc<Mutex<[f32; 3]>>);
    impl BrainComponent for GoalBrain {
        fn update(&mut self, ctx: &BrainContext<'_>, pilot: &mut Pilot) -> f32 {
            if ctx.active {
                let goal = *self.0.lock().unwrap();
                pilot.move_to(goal, 1.0, 0.75, 400);
            }
            200.
        }
    }

    let base_catalog = Catalog::load(Path::new("assets")).unwrap();
    let climber = CreatureDef {
        name: "test:Climber".into(),
        parent: "Wolf_Gray".into(),
        tables: BTreeMap::from([("navigation".into(), json!({ "climb": true }))]),
    };
    let mut catalog = base_catalog.clone();
    catalog.creatures = base_catalog.creatures.extend(&[climber]).unwrap();

    let dir = tempfile::tempdir().unwrap();
    let mut core = Core::open(
        Config {
            natural_spawning: false,
            seed: 7,
            flat: true,
            survival: true,
            save: dir.path().join("climber.server.json"),
            source: None,
        },
        catalog,
    )
    .unwrap();
    let (player_id, _) = core.join("Observer".into(), None).unwrap();
    core.local_owner = Some(player_id);

    let px = core.player(player_id).unwrap().view.position[0].floor() as i32;
    let py = 65i32;
    let pz = core.player(player_id).unwrap().view.position[2].floor() as i32;
    let trunk_x = px + 4;
    let trunk_z = pz;
    let canopy_goal = [(trunk_x - 2) as f32 + 0.5, (py + 6) as f32, trunk_z as f32 + 0.5];
    let ground_goal = [(trunk_x + 3) as f32 + 0.5, py as f32, (trunk_z + 1) as f32 + 0.5];

    {
        let terrain = core.simulation.terrain_mut();
        for cx in -1..=1 {
            for cz in -1..=1 {
                terrain.ensure(sc_world::terrain::key(IVec3::new(trunk_x, py, trunk_z)) + IVec2::new(cx, cz));
            }
        }
        // 6-block tall oak trunk (block 9) with open climb face on +X side.
        for y in py..=(py + 5) {
            terrain.edit(IVec3::new(trunk_x, y, trunk_z), 9);
        }
        // Leaf canopy (block 12) at y = py + 5 around trunk and extending west.
        for x in (trunk_x - 2)..=trunk_x {
            for z in (trunk_z - 1)..=(trunk_z + 1) {
                if (x, z) != (trunk_x, trunk_z) {
                    terrain.edit(IVec3::new(x, py + 5, z), 12);
                }
            }
        }
    }

    let goal = Arc::new(Mutex::new(canopy_goal));
    core.simulation
        .brain_registry_mut()
        .register("test:Climber", "test_climb", {
            let goal = goal.clone();
            move |_| Box::new(GoalBrain(goal.clone()))
        })
        .unwrap();

    core.import_creature(Creature {
        constant_spawn: false,
        udder: None,
        navigation: None,
        model_state: None,
        loot: None,
        life: None,
        view: CreatureView {
            pose: None,
            id: 901,
            health: 1.,
            model: "test:Climber".into(),
            position: ground_goal,
            yaw: 0.,
            phase: 0.,
            speed: 0.,
        },
        home: [ground_goal[0], ground_goal[2]],
        body: None,
    });

    let mut seq = 1u64;
    let mut keep_active = |core: &mut Core, tick: usize| {
        if tick.is_multiple_of(15) {
            let _ = core.command(
                player_id,
                seq,
                core.tick(),
                sc_world::protocol::Intent::Input(sc_world::protocol::Input {
                    active: true,
                    ..Default::default()
                }),
            );
            seq += 1;
        }
    };
    let mut max_climb_pitch = 0_f32;
    let mut reached_canopy = false;
    for tick in 0..450 {
        keep_active(&mut core, tick);
        core.step();
        assert!(core.simulation_error.is_none(), "{:?}", core.simulation_error);
        let Some((_, view)) = core
            .nearby_creatures(Vec3::from_array(canopy_goal))
            .into_iter()
            .find(|(_, v)| v.id == 901)
        else {
            continue;
        };
        let pitch = view.pose.as_ref().map_or(0., |p| p.pitch);
        if view.position[1] > py as f32 + 1.0 && view.position[1] < py as f32 + 5.5 {
            max_climb_pitch = max_climb_pitch.max(pitch);
        }
        if view.position[1] >= py as f32 + 5.9 && (view.position[0] - canopy_goal[0]).abs() < 1.2 {
            reached_canopy = true;
            break;
        }
    }
    assert!(reached_canopy, "climber failed to reach canopy");
    assert!(
        max_climb_pitch > 1.0,
        "expected vertical pitch while climbing, got {max_climb_pitch}"
    );

    // Let pitch settle back to horizontal on the canopy.
    for tick in 0..30 {
        keep_active(&mut core, tick);
        core.step();
        assert!(core.simulation_error.is_none(), "{:?}", core.simulation_error);
    }
    let settled_pitch = core
        .nearby_creatures(Vec3::from_array(canopy_goal))
        .into_iter()
        .find(|(_, v)| v.id == 901)
        .and_then(|(_, v)| v.pose.map(|p| p.pitch))
        .unwrap_or(1.);
    assert!(
        settled_pitch < 0.2,
        "expected horizontal pitch on canopy, got {settled_pitch}"
    );

    // Descend back to ground.
    *goal.lock().unwrap() = ground_goal;
    let mut reached_ground = false;
    for tick in 0..450 {
        keep_active(&mut core, tick);
        core.step();
        assert!(core.simulation_error.is_none(), "{:?}", core.simulation_error);
        if let Some((_, view)) = core
            .nearby_creatures(Vec3::from_array(ground_goal))
            .into_iter()
            .find(|(_, v)| v.id == 901)
            && view.position[1] <= py as f32 + 0.2
            && view.position[0] > trunk_x as f32 + 0.5
        {
            reached_ground = true;
            break;
        }
    }
    assert!(reached_ground, "climber failed to descend to ground");
}

#[test]
fn landform_snow_cover_and_flooded_join() {
    let dir = tempfile::tempdir().unwrap();
    let package = dir.path().join("mods/canyon");
    copy_dir_all(Path::new("examples/canyon_mod/package"), &package);
    std::fs::write(
        package.join("terrain.json"),
        br#"{
        "version":1, "nodes":[{"input":"sea"},{"linear":{"src":0,"scale":0,"bias":180}},
        {"linear":{"src":0,"scale":0,"bias":0}}], "height":1, "ridge":2
    }"#,
    )
    .unwrap();
    let save = dir.path().join("Worlds/Plateau/world.server.json");
    std::fs::create_dir_all(save.parent().unwrap()).unwrap();
    let config = Config {
        seed: 42,
        flat: false,
        natural_spawning: false,
        survival: true,
        save,
        source: None,
    };
    let mut rules = sc_world::world_rules::Rules::default();
    rules.continent.temperature = -16.;
    let mut core =
        Core::new_world(config, Catalog::load(Path::new("assets")).unwrap(), rules).unwrap();
    let initial = core.simulation.spawn_point();
    let p = Vec3::from_array(initial).floor().as_ivec3();
    let terrain = core.simulation.terrain_mut();
    let y = terrain.safe_spawn_column(p.x, p.z).unwrap();
    assert!((175..=185).contains(&y));
    assert_eq!(terrain.get(p.with_y(y + 1)), 61);
    for hazard in [127, 86, 12, 18, 92, 226, 229, 232, 233] {
        terrain.edit(p.with_y(y), hazard);
        assert_eq!(terrain.safe_spawn_column(p.x, p.z), None);
    }
    for x in p.x - 6..=p.x + 6 {
        for z in p.z - 6..=p.z + 6 {
            terrain.edit(IVec3::new(x, 200, z), 18);
        }
    }
    let (id, _) = core.join("Traveller".into(), None).unwrap();
    let replacement = core.simulation.spawn_point();
    assert_ne!(replacement, initial);
    assert_eq!(core.player(id).unwrap().view.position, replacement);
    let pos = Vec3::from_array(replacement).floor().as_ivec3();
    assert!(
        core.simulation
            .terrain()
            .safe_spawn_column(pos.x, pos.z)
            .is_some()
    );
}

#[test]
fn landform_all_ocean_refuses_world_creation() {
    let dir = tempfile::tempdir().unwrap();
    let package = dir.path().join("mods/canyon");
    copy_dir_all(Path::new("examples/canyon_mod/package"), &package);
    std::fs::write(package.join("terrain.json"), br#"{
        "version":1, "nodes":[{"input":"sea"},{"linear":{"src":0,"scale":0,"bias":10}}], "height":1
    }"#).unwrap();
    let save = dir.path().join("Worlds/Ocean/world.server.json");
    std::fs::create_dir_all(save.parent().unwrap()).unwrap();
    let config = Config {
        seed: 42, flat: false, natural_spawning: true, survival: true, save: save.clone(), source: None,
    };
    let error = Core::open(config, Catalog::load(Path::new("assets")).unwrap()).err().unwrap();
    assert!(error.contains("No safe land spawn"), "{error}");
    assert!(!save.exists());
}

#[test]
fn mod_package_save_lock_and_confirmed_remote_transfer_roundtrip() {
    crate::plugins::register();
    let init_json = r#"{"min_api":2,"encoding":"bin-v1","brains":[]}"#;
    let init_esc = init_json.replace('"', "\\\"");
    let minimal_wasm = wat::parse_str(format!(
        r#"(module
            (memory (export "memory") 1)
            (global $bump (mut i32) (i32.const 256))
            (data (i32.const 0) "{init_esc}")
            (func (export "sc_alloc") (param $n i32) (result i32)
                (local $p i32)
                (local.set $p (global.get $bump))
                (global.set $bump (i32.add (local.get $p) (local.get $n)))
                (local.get $p))
            (func (export "sc_free") (param i32 i32))
            (func (export "sc_init") (param i32 i32) (result i64)
                (i64.const {})))"#,
        init_json.len()
    ))
    .unwrap();
    let host_dir = tempfile::tempdir().unwrap();
    let guest_dir = tempfile::tempdir().unwrap();
    copy_dir_all(
        Path::new("examples/canyon_mod/package"),
        &host_dir.path().join("mods/canyon"),
    );
    let fox_dir = host_dir.path().join("mods/fox");
    let write = |rel: &str, bytes: &[u8]| {
        let p = fox_dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    };
    write(
        "mod.toml",
        b"id = \"fox\"\nversion = \"1.0.0\"\nkind = \"server_client\"\nmin_api = 2\n",
    );
    write(
        "creatures.json",
        br#"[{"name":"fox:Fox","parent":"Wolf_Gray","tables":{"navigation":{"climb":true},"visual":{"texture":"fox:Textures/Creatures/Fox"}}}]"#,
    );
    write("assets/Textures/Creatures/Fox.png", b"fakepng");
    write("locales/en-US.ftl", b"fox-title = Red Fox\n");
    write("locales/zh-CN.ftl", "fox-title = 赤狐\n".as_bytes());
    write("server.wasm", &minimal_wasm);

    let base_catalog = Catalog::load(Path::new("assets")).unwrap();
    let save_path = host_dir.path().join("Worlds/ModWorld/world.server.json");
    std::fs::create_dir_all(save_path.parent().unwrap()).unwrap();
    let cfg = Config {
        natural_spawning: false,
        seed: 9,
        flat: false,
        survival: true,
        save: save_path,
        source: None,
    };

    // Create, verify active mod loaded, and persist.
    let mut core = Core::open(cfg.clone(), base_catalog.clone()).unwrap();
    assert_eq!(core.active_mods.len(), 2);
    let spawn = Vec3::from_array(core.simulation.free_spawn().unwrap());
    let ground = (spawn - Vec3::Y * sc_world::locomotion::EYE).floor().as_ivec3() - IVec3::Y;
    let terrain = core.simulation.terrain();
    assert_eq!(terrain.safe_spawn_column(ground.x, ground.z), Some(ground.y));
    assert!(terrain.collidable[terrain.get(ground) as usize]);
    assert!(!sc_world::block_properties::is_leaf(terrain.value(ground)));
    for dy in 0..=2 {
        let id = terrain.get(ground + dy * IVec3::Y);
        assert!(sc_world::fluids::max_level(id).is_none());
        assert!(dy == 0 || id == 0 || !terrain.collidable[id as usize]);
    }
    let hash = terrain.landform_hash();
    assert_ne!(hash, [0; 32]);
    assert!(
        core.simulation
            .catalog()
            .creatures
            .bodies
            .contains_key("fox:Fox")
    );
    let content_hash = core
        .active_mods
        .iter()
        .find(|m| m.manifest.id == "fox")
        .unwrap()
        .content_hash
        .clone();
    core.save().unwrap();
    drop(core);

    // Tampering with server.wasm must reject reopening the saved world.
    write("server.wasm", b"\x00asm\x01\x00\x00\x01");
    assert!(Core::open(cfg.clone(), base_catalog.clone()).is_err());

    // Restore server.wasm and reopen cleanly.
    write("server.wasm", &minimal_wasm);
    let core = Core::open(cfg.clone(), base_catalog.clone()).unwrap();

    // Start TCP server and verify remote download requires explicit confirmation.
    let stop = Arc::new(AtomicBool::new(false));
    let runtime = sc_server::server::Runtime::new(
        core,
        Some("127.0.0.1:0".parse().unwrap()),
        stop.clone(),
        None,
    )
    .unwrap();
    let addr = runtime.address().unwrap();
    let thread = std::thread::spawn(move || sc_server::server::run(runtime, false));

    let guest_cred = guest_dir.path().join("server.json");
    let err = Client::remote(addr, "Guest".into(), &guest_cred)
        .err()
        .expect("expected confirmation prompt error");
    assert!(
        err.starts_with("ui-server-mod-download-required:"),
        "unexpected error: {err}"
    );
    assert!(
        !guest_dir.path().join("mod_cache").exists(),
        "nothing may be downloaded before player confirmation"
    );

    // Confirm download: fetches bundle, verifies content_hash, omits server.wasm.
    let (client, mut welcome) = Client::remote_with_options(
        addr,
        ("Guest".into(), false, String::new()),
        &guest_cred,
        None,
        true,
        false,
        None,
        None,
        true,
        None,
    )
    .unwrap();
    let cached_root = guest_dir.path().join("mod_cache").join(&content_hash);
    assert!(cached_root.is_dir());
    assert!(!cached_root.join("server.wasm").exists());
    assert!(cached_root.join("assets/Textures/Creatures/Fox.png").is_file());
    assert!(client.seed_terrain_available);
    assert_eq!(welcome.mods.len(), 2);
    assert!(welcome.mods.iter().any(|m| m.id == "fox"));
    let program = welcome.terrain.take().unwrap();
    assert_eq!(sc_world::terrain::landform_hash(&program), hash);
    assert!(
        crate::world_session::apply_welcome_mods(&mut base_catalog.clone(), None, None, &welcome,)
            .is_err()
    );
    welcome.terrain = Some(program);

    let mod_assets = sc_client::asset_pack::ModAssetRoots::default();
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .insert_resource(base_catalog)
        .insert_resource(mod_assets)
        .insert_resource(Session::from_welcome(&sc_client::client::Welcome::menu()))
        .insert_resource(Terrain::new(1, true))
        .init_resource::<sc_client::options::Options>()
        .insert_resource(Time::<()>::default())
        .insert_resource(Time::<Real>::default())
        .insert_resource(sc_i18n::i18n::I18n::new(Some("zh-CN"), None).unwrap());

    crate::world_session::enter(app.world_mut(), client, welcome).unwrap();
    assert_eq!(app.world().resource::<Terrain>().landform_hash(), hash);
    assert!(
        app.world()
            .resource::<Catalog>()
            .creatures
            .bodies
            .contains_key("fox:Fox")
    );
    assert_eq!(
        app.world()
            .resource::<sc_i18n::i18n::I18n>()
            .text("fox-title"),
        "赤狐"
    );
    assert_eq!(
        sc_render::creature_visual::texture_asset_path(
            app.world().resource::<Catalog>(),
            "fox:Fox"
        )
        .as_deref(),
        Some("mods/fox/Textures/Creatures/Fox.png")
    );

    crate::world_session::clear(app.world_mut());
    assert!(app.world().resource::<Terrain>().landform().is_none());
    assert!(
        !app.world()
            .resource::<Catalog>()
            .creatures
            .bodies
            .contains_key("fox:Fox")
    );
    assert!(
        app.world()
            .resource::<sc_i18n::i18n::I18n>()
            .try_format("fox-title", None)
            .is_none()
    );

    drop(app);
    stop.store(true, Ordering::Release);
    thread.join().unwrap().unwrap();

    // Deleting the mod directory must reject reopening the saved world.
    std::fs::remove_dir_all(&fox_dir).unwrap();
    assert!(Core::open(cfg, Catalog::load(Path::new("assets")).unwrap()).is_err());
}

fn copy_dir_all(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let target = dst.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir_all(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn fox_package() -> (tempfile::TempDir, Catalog, std::path::PathBuf) {
    crate::plugins::register();
    let dir = tempfile::tempdir().unwrap();
    copy_dir_all(
        Path::new("examples/fox_mod/package"),
        &dir.path().join("mods/fox"),
    );
    let save = dir.path().join("Worlds/FoxWorld/world.server.json");
    std::fs::create_dir_all(save.parent().unwrap()).unwrap();
    (dir, Catalog::load(Path::new("assets")).unwrap(), save)
}

fn fox_slot(core: &Core, id: u64) -> &sc_sim::simulation::brains::ModBrainSlot {
    let entity = core.simulation.creature(id).unwrap().entity;
    &core
        .simulation
        .world
        .get::<sc_sim::simulation::brains::ModBrains>(entity)
        .unwrap()
        .slots[0]
}

fn hold_meat(core: &mut Core, pid: u64) {
    core.configure_player(pid, |actor| {
        let sel = actor.view.selected as usize;
        actor.view.inventory.slots[sel].value = 88;
        actor.view.inventory.slots[sel].count = 4;
    });
}

fn step_active(core: &mut Core, pid: u64, tick: u64) {
    use sc_world::protocol::{Input, Intent};

    if tick.is_multiple_of(15) {
        core.command(
            pid,
            tick / 15 + 1,
            core.tick(),
            Intent::Input(Input {
                active: true,
                ..Default::default()
            }),
        )
        .unwrap();
    }
    core.step();
    assert!(
        core.simulation_error.is_none(),
        "{:?}",
        core.simulation_error
    );
}

#[test]
fn fox_survival_natural_population_and_passive_brain_round_trip() {
    let (_dir, catalog, save) = fox_package();
    let config = Config {
        natural_spawning: true,
        survival: true,
        flat: true,
        seed: 2792,
        save,
        source: None,
    };
    let mut core = Core::open(config.clone(), catalog.clone()).unwrap();
    core.simulation.set_spawn_point([8.5, 67., 8.5]);
    let (_, token) = core.join("Observer".into(), None).unwrap();
    core.simulation.time_mut().calendar.game_time = 1.;
    core.simulation.time_mut().elapsed = 1.;
    for _ in 0..2 {
        core.simulation.update_logical_lighting().unwrap();
    }
    assert!(core.simulation.lighting().ready([0, 0]));
    core.update_natural_population().unwrap();
    let find = |template: &str| {
        core.creatures()
            .find(|c| c.view.model == template && !c.constant_spawn)
            .unwrap_or_else(|| panic!("Missing natural {template}"))
            .view
            .id
    };
    let (fox, hare) = (find("fox:Fox"), find("fox:Hare"));
    core.save().unwrap();
    drop(core);

    let mut loaded = Core::open(config, catalog).unwrap();
    let (pid, _) = loaded.join("Observer".into(), Some(&token)).unwrap();
    assert_eq!(
        loaded.simulation.creature(fox).unwrap().view.model,
        "fox:Fox"
    );
    assert_eq!(
        loaded.simulation.creature(hare).unwrap().view.model,
        "fox:Hare"
    );
    step_active(&mut loaded, pid, 0);
    assert_eq!(fox_slot(&loaded, fox).importance, 90.);
    for tick in 1..45 {
        step_active(&mut loaded, pid, tick);
    }
    // Isolate the fox after the nearby chunks have populated.
    let others: Vec<_> = loaded
        .creatures()
        .map(|c| c.view.id)
        .filter(|&id| id != fox)
        .collect();
    for id in others {
        loaded.simulation.remove_creature(id);
    }
    let mut native_idle = false;
    for tick in 45..120 {
        step_active(&mut loaded, pid, tick);
        let slot = fox_slot(&loaded, fox);
        assert!(slot.ticked && slot.last_move.is_none());
        assert_eq!(slot.importance, 0.);
        let f = loaded.simulation.creature(fox).unwrap();
        let behavior = f.navigation.as_ref().unwrap().behavior.as_ref().unwrap();
        native_idle |= behavior.walk.active || behavior.look.active;
    }
    assert!(native_idle);

    let distance = |core: &Core| {
        Vec3::from_array(core.simulation.creature(fox).unwrap().view.position)
            .distance(Vec3::from_array(core.player(pid).unwrap().view.position))
    };
    let before = distance(&loaded);
    hold_meat(&mut loaded, pid);
    for tick in 120..210 {
        step_active(&mut loaded, pid, tick);
    }
    assert_eq!(fox_slot(&loaded, fox).importance, 45.);
    assert!(distance(&loaded) < before - 1.);
}

fn escape_scene(core: &mut Core, x: i32) -> (u64, u64) {
    let terrain = core.simulation.terrain_mut();
    for dx in -1..=1 {
        for dz in -1..=1 {
            terrain.ensure(IVec2::new((x >> 4) + dx, dz));
        }
    }
    for y in 65..=70 {
        terrain.edit(IVec3::new(x, y, 8), 9);
    }
    // Leave the east face open from the base to the crown.
    for lx in x - 2..=x {
        for z in 7..=9 {
            if (lx, z) != (x, 8) {
                terrain.edit(IVec3::new(lx, 70, z), 12);
            }
        }
    }
    let mut spawn = |name, dx| {
        core.simulation
            .spawn_creature_from_template(42, name, Vec3::new(x as f32 + dx, 65., 9.5), 0., 0.)
            .unwrap()
    };
    (spawn("fox:Fox", 3.5), spawn("Wolf_Gray", 8.5))
}

#[test]
fn fox_avoids_broken_trunks_and_flees_when_support_is_lost() {
    let (_dir, catalog, save) = fox_package();
    let mut core = Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival: false,
            save,
            source: None,
        },
        catalog,
    )
    .unwrap();
    let (pid, _) = core.join("Observer".into(), None).unwrap();
    let (fox, _) = escape_scene(&mut core, 8);
    let (ground, _) = escape_scene(&mut core, 72);
    core.simulation.terrain_mut().edit(IVec3::new(72, 67, 8), 0);

    for tick in 0..180 {
        step_active(&mut core, pid, tick);
        if tick == 15 {
            let target = fox_slot(&core, ground).last_move.unwrap().point;
            assert_eq!(target[1], 65.);
            assert!(target[0] < 75.5);
        }
    }
    assert!(core.simulation.creature(ground).unwrap().view.position[0] < 73.);
    assert_eq!(fox_slot(&core, fox).importance, 120.);
    for x in 6..=8 {
        for z in 7..=9 {
            core.simulation.terrain_mut().edit(IVec3::new(x, 70, z), 0);
        }
    }
    for y in 65..70 {
        core.simulation.terrain_mut().edit(IVec3::new(8, y, 8), 0);
    }
    for tick in 180..240 {
        step_active(&mut core, pid, tick);
    }
    let slot = fox_slot(&core, fox);
    assert_eq!(slot.importance, 220.);
    assert_eq!(slot.last_move.unwrap().point[1], 65.);
    assert!(core.simulation.creature(fox).unwrap().view.position[0] < 8.);
}

#[test]
fn fox_wasm_mod_spawn_hunt_flee_climb_and_curiosity() {
    let (_dir, base_catalog, save_path) = fox_package();

    // Survival mode must reject /spawn.
    let mut survival_core = Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival: true,
            save: save_path.clone(),
            source: None,
        },
        base_catalog.clone(),
    )
    .unwrap();
    let (surv_pid, _) = survival_core.join("Surv".into(), None).unwrap();
    assert!(
        survival_core
            .send_chat(surv_pid, None, "/spawn fox:Fox 3 0 0".into())
            .is_err()
    );
    drop(survival_core);

    // Creative mode loads fox WASM mod and accepts /spawn.
    let mut core = Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival: false,
            save: save_path,
            source: None,
        },
        base_catalog,
    )
    .unwrap();
    let (pid, _) = core.join("Observer".into(), None).unwrap();
    core.local_owner = Some(pid);
    assert!(
        core.simulation
            .catalog()
            .creatures
            .bodies
            .contains_key("fox:Fox")
    );
    assert!(
        core.simulation
            .catalog()
            .creatures
            .bodies
            .contains_key("fox:Hare")
    );
    assert_eq!(
        core.simulation.catalog().creatures.fear["fox:Fox"].flee_mask,
        1
    );
    assert_eq!(
        core.simulation.catalog().creatures.chase["fox:Fox"].mask,
        48
    );
    assert_eq!(
        sc_render::creature_visual::model(core.simulation.catalog(), "fox:Fox"),
        "fox:Fox"
    );
    assert_eq!(
        sc_render::creature_visual::texture(core.simulation.catalog(), "fox:Fox"),
        None
    );
    assert_eq!(
        sc_render::creature_visual::model_glb_path(core.simulation.catalog(), "fox:Fox"),
        "mods/fox/Models/Fox.glb"
    );
    assert!(
        (sc_render::creature_visual::scale(core.simulation.catalog(), "fox:Fox") - 0.0085).abs()
            < 1e-5
    );
    assert!(
        (sc_render::creature_visual::yaw_offset(core.simulation.catalog(), "fox:Fox")
            - std::f32::consts::PI)
            .abs()
            < 1e-4
    );
    assert_eq!(
        sc_render::creature_visual::animations(core.simulation.catalog(), "fox:Fox"),
        Some(sc_world::creatures::GltfAnimations {
            idle: 0,
            walk: 1,
            run: 2,
        })
    );

    let p0 = core.player(pid).unwrap().view.position;
    let px = p0[0].floor() as i32;
    let py = 65i32;
    let pz = p0[2].floor() as i32;

    // 1. Creative /spawn works.
    let before = core.simulation.creature_count();
    core.send_chat(pid, None, "/spawn fox:Fox 4 0 0".into())
        .unwrap();
    assert_eq!(core.simulation.creature_count(), before + 1);
    let fox_curious = core.creatures().next_back().unwrap().view.id;

    // Give observer raw meat (block 88) so the nearby fox approaches curiously.
    assert!(sc_world::food::properties(88).unwrap().nutrition > 0.);
    hold_meat(&mut core, pid);

    // 2. Hunting scene (offset +160, 0).
    let hx = px + 160;
    let hz = pz;
    let fox_hunt = {
        let terrain = core.simulation.terrain_mut();
        terrain.ensure(sc_world::terrain::key(IVec3::new(hx, py, hz)));
        core.simulation
            .spawn_creature_from_template(42, "fox:Fox", Vec3::new(hx as f32 + 0.5, py as f32, hz as f32 + 0.5), 0., 0.)
            .unwrap()
    };
    let hare = core
        .simulation
        .spawn_creature_from_template(42, "fox:Hare", Vec3::new(hx as f32 + 7.5, py as f32, hz as f32 + 0.5), 0., 0.)
        .unwrap();
    let start_hare_dist = Vec3::from_array(core.simulation.creature(fox_hunt).unwrap().view.position)
        .distance(Vec3::from_array(core.simulation.creature(hare).unwrap().view.position));

    let (fox_flee, wolf) = escape_scene(&mut core, 8);
    let mut saw_climb_pitch = false;
    let mut min_curious_dist = f32::MAX;
    let mut min_hunt_dist = start_hare_dist;
    let mut hare_damaged = false;

    for tick in 0..360 {
        step_active(&mut core, pid, tick);
        let ppos = Vec3::from_array(core.player(pid).unwrap().view.position);
        if let Some(f) = core.simulation.creature(fox_curious) {
            let d = Vec3::from_array(f.view.position).distance(ppos);
            min_curious_dist = min_curious_dist.min(d);
        }
        if let Some(f) = core.simulation.creature(fox_hunt) {
            match core.simulation.creature(hare) {
                Some(h) => {
                    let d = Vec3::from_array(f.view.position)
                        .distance(Vec3::from_array(h.view.position));
                    min_hunt_dist = min_hunt_dist.min(d);
                    if h.view.health < 1.0 {
                        hare_damaged = true;
                    }
                }
                None => hare_damaged = true,
            }
        }
        let f = core.simulation.creature(fox_flee).unwrap();
        if (190..=320).contains(&tick) {
            assert_eq!(fox_slot(&core, fox_flee).importance, 120.);
            assert!(f.view.position[1] >= py as f32 + 5.5);
            assert!(f.body.as_ref().unwrap().standing.is_some());
        }
        if f.view
            .pose
            .as_ref()
            .is_some_and(|pose| pose.pitch.abs() > 0.2)
        {
            saw_climb_pitch = true;
        }
        if tick == 210 {
            core.simulation.remove_creature(wolf);
        }
        if tick >= 332 {
            assert_eq!(fox_slot(&core, fox_flee).importance, 0.);
        }
    }

    assert!(
        min_curious_dist < 3.6,
        "curious fox should approach food-holding player (min_dist={min_curious_dist})"
    );
    assert!(
        min_hunt_dist < start_hare_dist - 2.0,
        "hunting fox should close on hare (start={start_hare_dist}, min={min_hunt_dist})"
    );
    assert!(
        hare_damaged || min_hunt_dist < 2.0,
        "hunting fox should damage or pounce onto hare (min={min_hunt_dist}, damaged={hare_damaged})"
    );
    assert!(
        saw_climb_pitch,
        "fleeing fox should report nonzero climb pitch while ascending"
    );
}

#[test]
fn fox_and_canyon_dual_mod_survival_and_handshake() {
    crate::plugins::register();
    let dir = tempfile::tempdir().unwrap();
    copy_dir_all(Path::new("examples/fox_mod/package"), &dir.path().join("mods/fox"));
    copy_dir_all(
        Path::new("examples/canyon_mod/package"),
        &dir.path().join("mods/canyon"),
    );
    let base_catalog = Catalog::load(Path::new("assets")).unwrap();
    let save_path = dir.path().join("Worlds/DualMod/world.server.json");
    std::fs::create_dir_all(save_path.parent().unwrap()).unwrap();
    let cfg = Config {
        natural_spawning: true,
        seed: 42,
        flat: false,
        survival: true,
        save: save_path.clone(),
        source: None,
    };
    let mut core = Core::open(cfg, base_catalog).unwrap();
    assert_eq!(core.active_mods.len(), 2);
    assert!(core.simulation.terrain().landform().is_some());
    assert!(
        core.simulation
            .catalog()
            .creatures
            .extra_spawns()
            .iter()
            .any(|e| e.template == "fox:Fox")
    );
    assert!(
        core.simulation
            .catalog()
            .creatures
            .extra_spawns()
            .iter()
            .any(|e| e.template == "fox:Hare")
    );
    let (pid, _) = core.join("Explorer".into(), None).unwrap();
    core.local_owner = Some(pid);
    let spawn = Vec3::from_array(core.player(pid).unwrap().view.position);
    let ground = (spawn - Vec3::Y * sc_world::locomotion::EYE)
        .floor()
        .as_ivec3()
        - IVec3::Y;
    assert_eq!(
        core.simulation.terrain().safe_spawn_column(ground.x, ground.z),
        Some(ground.y)
    );
    let vanilla_geo = sc_world::geography::Geography::new(42, Default::default());
    let canyon_geo = core.simulation.terrain().geography();
    let mut diffs = 0usize;
    for dx in (-160..=160).step_by(32) {
        for dz in (-160..=160).step_by(32) {
            let (x, z) = (ground.x as f32 + dx as f32, ground.z as f32 + dz as f32);
            let s = vanilla_geo.shore(x, z);
            if (canyon_geo.height(x, z, s) - vanilla_geo.height(x, z, s)).abs() > 4.0 {
                diffs += 1;
            }
        }
    }
    assert!(diffs >= 20, "canyon landform must diverge from vanilla (diffs={diffs})");

    // Spawn a real fox on the canyon terrain and run active WASM brain ticks alongside natural population.
    let fox = core
        .simulation
        .spawn_creature_from_template(
            42,
            "fox:Fox",
            Vec3::new(spawn.x + 2.0, ground.y as f32 + 1.0, spawn.z),
            0.0,
            0.0,
        )
        .unwrap();
    hold_meat(&mut core, pid);
    core.simulation.terrain_mut().ensure(sc_world::terrain::key(ground));
    for tick in 0..40 {
        step_active(&mut core, pid, tick);
    }
    let alive_fox = core.simulation.creature(fox).expect("fox present");
    assert!(alive_fox.view.health > 0.0, "fox should remain alive");
    assert!(alive_fox.view.position[1].is_finite());
    assert!(
        fox_slot(&core, fox).importance > 0.0,
        "fox WASM brain must stay enabled and emit positive importance on canyon terrain"
    );
    let saved_landform_hash = core.simulation.terrain().landform_hash();
    let saved_landform = core
        .simulation
        .terrain()
        .landform()
        .cloned()
        .expect("canyon landform present before save");
    core.save().unwrap();
    drop(core);

    let library = sc_server::world_library::Library {
        root: dir.path().into(),
    };
    let (reloaded, lease) = library
        .load(&save_path, Catalog::load(Path::new("assets")).unwrap())
        .unwrap();
    assert_eq!(
        reloaded.simulation.terrain().landform_hash(),
        saved_landform_hash
    );
    let (host, io, resume, local_mods) =
        sc_server::server::start_local_with_lock(reloaded, None, lease, &Default::default())
            .unwrap();
    let (_, welcome) = Client::connect_local(host, io, None, resume, local_mods).unwrap();
    assert!(welcome.mods.iter().any(|m| m.id == "fox"));
    assert!(welcome.mods.iter().any(|m| m.id == "canyon"));
    assert!(welcome.creatures.iter().any(|c| c.name == "fox:Fox"));
    assert!(welcome.creatures.iter().any(|c| c.name == "fox:Hare"));
    assert_eq!(welcome.terrain.as_ref(), Some(&saved_landform));
}

#[test]
fn library_selected_mods_draft_diagnosis_and_client_only_filter() {
    crate::plugins::register();
    let dir = tempfile::tempdir().unwrap();
    let mods_dir = dir.path().join("mods");
    let init_json = r#"{"min_api":2,"encoding":"bin-v1","brains":[]}"#;
    let init_esc = init_json.replace('"', "\\\"");
    let valid_wasm = wat::parse_str(format!(
        r#"(module
            (memory (export "memory") 1)
            (global $bump (mut i32) (i32.const 256))
            (data (i32.const 0) "{init_esc}")
            (func (export "sc_alloc") (param $n i32) (result i32)
                (local $p i32)
                (local.set $p (global.get $bump))
                (global.set $bump (i32.add (local.get $p) (local.get $n)))
                (local.get $p))
            (func (export "sc_free") (param i32 i32))
            (func (export "sc_init") (param i32 i32) (result i64)
                (i64.const {})))"#,
        init_json.len()
    ))
    .unwrap();
    let write = |rel: &str, bytes: &[u8]| {
        let p = mods_dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    };
    write(
        "fox/mod.toml",
        b"id = \"fox\"\nversion = \"1.0.0\"\nkind = \"server_client\"\nmin_api = 2\n",
    );
    write(
        "fox/creatures.json",
        br#"[{"name":"fox:Fox","parent":"Wolf_Gray","tables":{"navigation":{"climb":true}}}]"#,
    );
    write("fox/server.wasm", &valid_wasm);
    write(
        "ui_pack/mod.toml",
        b"id = \"ui_pack\"\nversion = \"1.0.0\"\nkind = \"client_only\"\nmin_api = 2\n",
    );
    write(
        "ui_pack/locales/zh-CN.ftl",
        "ui-pack-hello = 你好模组\n".as_bytes(),
    );

    let library = sc_server::world_library::Library {
        root: dir.path().into(),
    };
    let base_catalog = Catalog::load(Path::new("assets")).unwrap();
    let settings = sc_world::world_browser::Settings {
        name: "Vanilla".into(),
        ..Default::default()
    };

    // Empty selection creates a vanilla world even with mods installed on disk.
    let (vanilla, lease) = library
        .create(
            settings.clone(),
            None,
            &std::collections::BTreeSet::new(),
            base_catalog.clone(),
            1,
        )
        .unwrap();
    assert!(vanilla.active_mods.is_empty());
    drop(vanilla);
    drop(lease);

    // Explicit selection locks fox into the created world.
    let selected: std::collections::BTreeSet<String> = ["fox".to_owned()].into_iter().collect();
    let (modded, lease) = library
        .create(
            sc_world::world_browser::Settings {
                name: "Modded".into(),
                ..settings
            },
            None,
            &selected,
            base_catalog.clone(),
            2,
        )
        .unwrap();
    let save_path = modded.storage.save.clone();
    assert_eq!(modded.active_mods.len(), 1);
    assert_eq!(modded.active_mods[0].manifest.id, "fox");

    // client_only mod mounts when enabled and is skipped when disabled.
    let (host, io, resume, local_mods) =
        sc_server::server::start_local_with_lock(modded, None, lease, &Default::default())
            .unwrap();
    let (_, welcome_on) = Client::connect_local(host, io, None, resume, local_mods).unwrap();
    assert!(welcome_on.mods.iter().any(|m| m.id == "ui_pack"));
    drop(welcome_on);

    let (modded, lease) = library.load(&save_path, base_catalog.clone()).unwrap();
    let disabled: std::collections::BTreeSet<String> =
        ["ui_pack".to_owned()].into_iter().collect();
    let (host, io, resume, local_mods) =
        sc_server::server::start_local_with_lock(modded, None, lease, &disabled).unwrap();
    let (_, welcome_off) = Client::connect_local(host, io, None, resume, local_mods).unwrap();
    assert!(!welcome_off.mods.iter().any(|m| m.id == "ui_pack"));
    drop(welcome_off);

    // Deleting mods/fox blocks loading the world, yet properties draft remains readable
    // so the UI can diagnose the missing locked mod.
    std::fs::remove_dir_all(mods_dir.join("fox")).unwrap();
    assert!(library.load(&save_path, base_catalog.clone()).is_err());
    let draft = library.properties(&save_path, &base_catalog).unwrap();
    assert_eq!(draft.mods.len(), 1);
    assert_eq!(draft.mods[0].id, "fox");
    let inv = sc_world::mods::inspect_local_mods(&mods_dir).unwrap();
    assert_eq!(
        sc_world::mods::diagnose_saved_mod(&inv, &draft.mods[0]),
        sc_world::mods::SavedModStatus::Missing
    );
}
