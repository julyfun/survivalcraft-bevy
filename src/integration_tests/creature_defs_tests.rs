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
    let world_cred = sc_server::server_connection::world_credentials(dir.path(), core.world_id);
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
fn mod_package_save_lock_and_confirmed_remote_transfer_roundtrip() {
    crate::plugins::register();
    let init_json = r#"{"min_api":1,"encoding":"bin-v1","brains":[]}"#;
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
    let fox_dir = host_dir.path().join("mods/fox");
    let write = |rel: &str, bytes: &[u8]| {
        let p = fox_dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    };
    write(
        "mod.toml",
        b"id = \"fox\"\nversion = \"1.0.0\"\nkind = \"server_client\"\nmin_api = 1\n",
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
        flat: true,
        survival: true,
        save: save_path,
        source: None,
    };

    // Create, verify active mod loaded, and persist.
    let core = Core::open(cfg.clone(), base_catalog.clone()).unwrap();
    assert_eq!(core.active_mods.len(), 1);
    assert!(
        core.simulation
            .catalog()
            .creatures
            .bodies
            .contains_key("fox:Fox")
    );
    let content_hash = core.active_mods[0].content_hash.clone();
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
    let (client, welcome) = Client::remote_with_options(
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
    assert_eq!(welcome.mods.len(), 1);
    assert_eq!(welcome.mods[0].id, "fox");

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

fn ensure_fox_wasm() -> std::path::PathBuf {
    let wasm = Path::new("target/fox_mod/wasm32-unknown-unknown/release/fox_mod.wasm");
    let status = std::process::Command::new(env!("CARGO"))
        .args([
            "build",
            "--manifest-path",
            "examples/fox_mod/Cargo.toml",
            "--target",
            "wasm32-unknown-unknown",
            "--release",
            "--target-dir",
            "target/fox_mod",
        ])
        .status()
        .unwrap();
    assert!(status.success(), "building fox_mod.wasm failed");
    wasm.to_path_buf()
}

#[test]
fn fox_wasm_mod_spawn_hunt_flee_climb_and_curiosity() {
    crate::plugins::register();
    let wasm = ensure_fox_wasm();
    let dir = tempfile::tempdir().unwrap();
    let fox_dir = dir.path().join("mods/fox");
    copy_dir_all(Path::new("examples/fox_mod/package"), &fox_dir);
    std::fs::copy(&wasm, fox_dir.join("server.wasm")).unwrap();

    let base_catalog = Catalog::load(Path::new("assets")).unwrap();
    let save_path = dir.path().join("Worlds/FoxWorld/world.server.json");
    std::fs::create_dir_all(save_path.parent().unwrap()).unwrap();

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
    core.configure_player(pid, |actor| {
        let sel = actor.view.selected as usize;
        actor.view.inventory.slots[sel].value = 88;
        actor.view.inventory.slots[sel].count = 4;
    });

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

    // 3. Flee -> ClimbTree -> Rest scene (offset +320, 0).
    let tx = px + 320;
    let tz = pz;
    {
        let terrain = core.simulation.terrain_mut();
        for cx in -1..=1 {
            for cz in -1..=1 {
                terrain.ensure(sc_world::terrain::key(IVec3::new(tx, py, tz)) + IVec2::new(cx, cz));
            }
        }
        for y in py..=(py + 5) {
            terrain.edit(IVec3::new(tx, y, tz), 9);
        }
        for x in (tx - 2)..=(tx + 2) {
            for z in (tz - 2)..=(tz + 2) {
                if (x, z) != (tx, tz) {
                    terrain.edit(IVec3::new(x, py + 5, z), 12);
                }
            }
        }
    }
    let fox_flee = core
        .simulation
        .spawn_creature_from_template(42, "fox:Fox", Vec3::new((tx + 2) as f32 + 0.5, py as f32, (tz + 2) as f32 + 0.5), 0., 0.)
        .unwrap();
    core.simulation
        .spawn_creature_from_template(42, "Wolf_Gray", Vec3::new((tx + 5) as f32 + 0.5, py as f32, (tz + 5) as f32 + 0.5), 0., 0.)
        .unwrap();

    let mut seq = 1u64;
    let mut max_flee_y = py as f32;
    let mut saw_climb_pitch = false;
    let mut min_curious_dist = f32::MAX;
    let mut min_hunt_dist = start_hare_dist;
    let mut hare_damaged = false;

    for tick in 0..360usize {
        if tick.is_multiple_of(15) {
            let _ = core.command(
                pid,
                seq,
                core.tick(),
                sc_world::protocol::Intent::Input(sc_world::protocol::Input {
                    active: true,
                    ..Default::default()
                }),
            );
            seq += 1;
        }
        core.step();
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
        if let Some(f) = core.simulation.creature(fox_flee) {
            max_flee_y = max_flee_y.max(f.view.position[1]);
            if f.view
                .pose
                .as_ref()
                .is_some_and(|pose| pose.pitch.abs() > 0.2)
            {
                saw_climb_pitch = true;
            }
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
        max_flee_y >= (py + 4) as f32,
        "fleeing fox should climb oak tree >= +4 blocks (max_y={max_flee_y}, base={py})"
    );
    assert!(
        saw_climb_pitch,
        "fleeing fox should report nonzero climb pitch while ascending"
    );
}

#[test]
fn library_selected_mods_draft_diagnosis_and_client_only_filter() {
    crate::plugins::register();
    let dir = tempfile::tempdir().unwrap();
    let mods_dir = dir.path().join("mods");
    let init_json = r#"{"min_api":1,"encoding":"bin-v1","brains":[]}"#;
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
        b"id = \"fox\"\nversion = \"1.0.0\"\nkind = \"server_client\"\nmin_api = 1\n",
    );
    write(
        "fox/creatures.json",
        br#"[{"name":"fox:Fox","parent":"Wolf_Gray","tables":{"navigation":{"climb":true}}}]"#,
    );
    write("fox/server.wasm", &valid_wasm);
    write(
        "ui_pack/mod.toml",
        b"id = \"ui_pack\"\nversion = \"1.0.0\"\nkind = \"client_only\"\nmin_api = 1\n",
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
    let (_, welcome_on) =
        Client::local_locked_with_options(modded, None, lease, None, None, &Default::default())
            .unwrap();
    assert!(welcome_on.mods.iter().any(|m| m.id == "ui_pack"));
    drop(welcome_on);

    let (modded, lease) = library.load(&save_path, base_catalog.clone()).unwrap();
    let disabled: std::collections::BTreeSet<String> =
        ["ui_pack".to_owned()].into_iter().collect();
    let (_, welcome_off) =
        Client::local_locked_with_options(modded, None, lease, None, None, &disabled).unwrap();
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
