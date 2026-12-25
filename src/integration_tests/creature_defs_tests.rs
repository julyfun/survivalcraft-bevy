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
