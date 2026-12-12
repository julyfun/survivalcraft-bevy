use super::*;
use serde_json::Value;

fn fixture() -> (App, Entity) {
    let (mut app, actor) = crate::simulation::tests::fixture();
    let entity = spawn_player(app.world_mut(), actor, true).unwrap();
    (app, entity)
}
fn run(app: &mut App, operation: Operation) {
    app.world_mut().resource_mut::<Requests>().0.push(operation);
    app.world_mut().run_schedule(IgnitionStep);
    assert!(app.world().resource::<Events>().error.is_none());
}

#[derive(serde::Deserialize, Debug, PartialEq)]
struct Sound {
    name: String,
    pitch: f32,
    volume: f32,
    time: f64,
}

#[test]
fn ecs_ignition_replays_original_duration_contacts_crouch_rng_visual_stop_and_extinguishing() {
    let reference: Value = serde_json::from_reader(flate2::read::GzDecoder::new(
        include_bytes!("../../../../tests/fixtures/onfire24/reference.json.gz").as_slice(),
    ))
    .unwrap();
    for case in reference["cases"].as_array().unwrap() {
        let (mut app, mut listener) = crate::simulation::tests::fixture();
        listener.view.id = 999;
        listener.view.position = [17., 73., -11.];
        listener.body = None;
        spawn_player(app.world_mut(), listener, true).unwrap();
        let mut initial = State::new(42);
        let duration = case["initial_duration"].as_f64().unwrap() as f32;
        if duration > 0. {
            initial.set(None, duration);
        }
        let body = sc_world::locomotion::Body {
            position: [0.5, 65., 0.5],
            immersion_factor: case["factor"].as_f64().unwrap() as f32,
            immersion_fluid: match case["fluid"].as_u64().unwrap() {
                0 => None,
                v => Some(v as u16),
            },
            ..Default::default()
        };
        let subject = app
            .world_mut()
            .spawn((
                Identity {
                    id: BodyId::Creature(1),
                    name: "Player".into(),
                    token: String::new(),
                },
                PhysicalBody {
                    body,
                    grounded: false,
                },
                BodyFire(initial),
                CreatureOrder(0),
            ))
            .id();
        if case["added"].as_bool().unwrap() {
            app.world_mut().entity_mut(subject).insert(Simulated);
        }
        for cell in case["cells"].as_array().unwrap() {
            let [x, y, z, v]: [i32; 4] = serde_json::from_value(cell.clone()).unwrap();
            app.world_mut()
                .resource_mut::<Terrain>()
                .edit(IVec3::new(x, y, z), v as u32);
        }
        let dt = case["dt"].as_f64().unwrap() as f32;
        let mut time = 0.;
        let mut sounds = Vec::new();
        for frame in case["frames"].as_array().unwrap() {
            time += f64::from(dt);
            for action in case["actions"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|a| a["tick"] == frame["tick"])
            {
                match action["kind"].as_str().unwrap() {
                    "cell" => {
                        let p = IVec3::from_array(
                            serde_json::from_value(action["point"].clone()).unwrap(),
                        );
                        app.world_mut()
                            .resource_mut::<Terrain>()
                            .edit(p, action["value"].as_u64().unwrap() as u32);
                    }
                    "set" => {
                        app.world_mut().get_mut::<BodyFire>(subject).unwrap().0.set(
                            action["owner"].as_u64(),
                            action["duration"].as_f64().unwrap() as f32,
                        );
                    }
                    "extinguish" => app
                        .world_mut()
                        .get_mut::<BodyFire>(subject)
                        .unwrap()
                        .0
                        .extinguish(),
                    "crouch" => {
                        app.world_mut()
                            .get_mut::<PhysicalBody>(subject)
                            .unwrap()
                            .body
                            .crouch = action["value"].as_f64().unwrap() as f32
                    }
                    "equal_check" => time = app.world().get::<BodyFire>(subject).unwrap().0.next,
                    "reload" => {
                        let duration = app.world().get::<BodyFire>(subject).unwrap().0.duration;
                        app.world_mut().get_mut::<BodyFire>(subject).unwrap().0 =
                            State::load_duration(42, duration);
                    }
                    kind => panic!("Unexpected original action {kind}"),
                }
            }
            app.world_mut().insert_resource(Frame {
                age: time,
                dt,
                ..Default::default()
            });
            app.world_mut().insert_resource(AudioClock { time, dt });
            run(&mut app, Operation::Update);
            let actual = &app.world().get::<BodyFire>(subject).unwrap().0;
            // The fixture stores the combined u64; saves encode two u32 RNG words.
            let mut expected_frame = frame.clone();
            let random = frame["random"].as_u64().unwrap();
            expected_frame["random"] =
                serde_json::json!({"a":random as u32,"b":(random>>32) as u32});
            let expected: State = serde_json::from_value(expected_frame).unwrap();
            let context = format!("{} frame {}", case["name"], frame["tick"]);
            assert_eq!(time, frame["time"].as_f64().unwrap(), "{context}");
            assert_eq!(actual.duration, expected.duration, "{context} duration");
            assert_eq!(actual.touches, expected.touches, "{context} touches");
            assert_eq!(actual.count, expected.count, "{context} count");
            assert_eq!(actual.next, expected.next, "{context} next");
            assert_eq!(
                actual.random.state(),
                expected.random.state(),
                "{context} RNG"
            );
            assert_eq!(
                actual.attacker.unwrap_or(0),
                expected.attacker.unwrap_or(0),
                "{context} attacker"
            );
            assert_eq!(actual.particles, expected.particles, "{context} particles");
            assert_eq!(
                actual.particle_position, expected.particle_position,
                "{context} position"
            );
            assert_eq!(actual.radius, expected.radius, "{context} radius");
            assert_eq!(
                actual.sound_volume, expected.sound_volume,
                "{context} volume"
            );
            for effect in &app.world().resource::<Events>().effects {
                if let sc_world::blast::Effect::Sound { position, .. } = effect {
                    let d = sc_world::explosions::length(
                        Vec3::new(17., 73., -11.) - Vec3::from_array(*position),
                    );
                    let volume = if d > 4. {
                        4. / (4. + 2. * (d - 4.))
                    } else {
                        1.
                    };
                    if volume > 0.005 {
                        sounds.push(Sound {
                            name: "Audio/SizzleLong".into(),
                            pitch: 0.,
                            volume,
                            time: time + f64::from((d / 120.).min(3.)),
                        });
                    }
                }
            }
            assert_eq!(
                sounds,
                serde_json::from_value::<Vec<Sound>>(frame["sounds"].clone()).unwrap(),
                "{context} sounds"
            );
        }
    }
}

#[test]
fn ecs_ignition_keeps_components_on_the_same_entities_and_publishes_health_inputs() {
    let (mut app, entity) = fixture();
    let before = app
        .world()
        .get::<Equipment>(entity)
        .unwrap()
        .inventory
        .slots
        .as_ptr();
    let mut saved = Saved::default();
    saved.states.insert(2, State::load_duration(17, 7.));
    saved.states.insert(4, State::load_duration(19, 11.));
    app.world_mut().insert_resource(saved);
    run(&mut app, Operation::Update);
    assert!(app.world().get::<BodyFire>(entity).is_some());
    assert!(app.world().get::<BodyPending>(entity).is_none());
    assert!(app.world().get::<BodyFire>(entity).unwrap().burning());
    assert!(app.world().get::<BodyFire>(entity).unwrap().0.duration > 0.);
    assert!(!app.world().resource::<Saved>().states.contains_key(&2));
    assert_eq!(app.world().resource::<Saved>().states[&4].duration, 11.);
    for age in [1., 2., 3.] {
        app.world_mut().resource_mut::<Frame>().age = age;
        run(&mut app, Operation::Update);
        assert_eq!(app.world().resource::<Identities>().players[&1], entity);
        assert_eq!(
            app.world()
                .get::<Equipment>(entity)
                .unwrap()
                .inventory
                .slots
                .as_ptr(),
            before
        );
    }
    let pending = &app.world().resource::<Saved>().states;
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[&4].duration, 11.);
}

#[test]
fn ecs_ignition_match_keeps_first_attacker_maximum_duration_and_original_shared_rng() {
    let (mut app, entity) = fixture();
    app.world_mut().resource_mut::<Saved>().matches = Random::new(71);
    let mut expected_random = Random::new(71);
    let mut expected = State::new(1);
    let first = on_fire::use_match(&mut expected_random, &mut expected, Some(8), false);
    run(
        &mut app,
        Operation::Match {
            target: BodyId::Player(1),
            attacker: 4,
        },
    );
    assert_eq!(app.world().resource::<Events>().pitch, Some(first));
    run(
        &mut app,
        Operation::Set {
            target: BodyId::Player(1),
            attacker: Some(15),
            duration: 20.,
        },
    );
    assert_eq!(
        app.world().get::<BodyFire>(entity).unwrap().0.attacker,
        Some(8)
    );
    assert_eq!(app.world().get::<BodyFire>(entity).unwrap().0.duration, 20.);
    on_fire::use_match(&mut expected_random, &mut expected, Some(18), false);
    run(
        &mut app,
        Operation::Match {
            target: BodyId::Player(1),
            attacker: 9,
        },
    );
    assert_eq!(
        app.world().resource::<Saved>().matches.state(),
        expected_random.state()
    );
    assert_eq!(app.world().get::<BodyFire>(entity).unwrap().0.duration, 20.);
    assert_eq!(
        app.world().get::<BodyFire>(entity).unwrap().0.attacker,
        Some(8)
    );
}

#[test]
fn ecs_ignition_extinguishes_in_water_and_defers_particle_stop_one_update() {
    let (mut app, entity) = fixture();
    run(
        &mut app,
        Operation::Set {
            target: BodyId::Player(1),
            attacker: Some(8),
            duration: 10.,
        },
    );
    {
        let mut body = app.world_mut().get_mut::<PhysicalBody>(entity).unwrap();
        body.body.immersion_fluid = Some(18);
        body.body.immersion_factor = 0.50001;
    }
    app.world_mut().get_mut::<BodyFire>(entity).unwrap().0.next = 2.;
    app.world_mut().insert_resource(Frame {
        age: 2.,
        dt: 0.25,
        ..Default::default()
    });
    run(&mut app, Operation::Update);
    let state = &app.world().get::<BodyFire>(entity).unwrap().0;
    assert_eq!(state.duration, 0.);
    assert_eq!(state.attacker, None);
    assert!(state.particles);
    assert_eq!(state.next, 2.);
    assert_eq!(app.world().resource::<Events>().effects.len(), 1);
    assert!(!app.world().get::<BodyFire>(entity).unwrap().burning());
    run(&mut app, Operation::Update);
    assert!(!app.world().get::<BodyFire>(entity).unwrap().0.particles);
    assert!(app.world().resource::<Events>().effects.is_empty());
}

#[test]
fn ecs_ignition_simulation_acceleration_does_not_accelerate_audio_cadence() {
    let (mut app, entity) = fixture();
    run(
        &mut app,
        Operation::Set {
            target: BodyId::Player(1),
            attacker: None,
            duration: 20.,
        },
    );
    app.world_mut()
        .get_mut::<BodyFire>(entity)
        .unwrap()
        .0
        .sound_volume = 0.37;
    app.world_mut().get_mut::<BodyFire>(entity).unwrap().0.next = 1000.;
    app.world_mut().insert_resource(Frame {
        age: 100.,
        dt: 2.,
        ..Default::default()
    });
    app.world_mut()
        .insert_resource(AudioClock { time: 0.2, dt: DT });
    run(&mut app, Operation::Update);
    assert_eq!(app.world().get::<BodyFire>(entity).unwrap().0.duration, 18.);
    assert_eq!(
        app.world().get::<BodyFire>(entity).unwrap().0.sound_volume,
        0.37
    );
    app.world_mut().resource_mut::<AudioClock>().time = 0.5;
    run(&mut app, Operation::Update);
    assert_eq!(
        app.world().get::<BodyFire>(entity).unwrap().0.sound_volume,
        1.
    );
}

#[test]
fn ecs_ignition_capabilities_are_validated_injectable_and_stale_targets_do_not_consume_rng() {
    assert!(Profiles::from_xml("<broken").is_err());
    assert!(Profiles::from_xml("<Database/>").is_err());
    let profiles = Profiles::load().unwrap();
    assert!(profiles.supports("Player"));
    assert!(profiles.supports("Cow"));
    assert!(profiles.supports("Boat"));
    assert_eq!(profiles.attack("Boat"), 1.);
    assert!(profiles.supports("unknown-template"));
    let (mut app, entity) = fixture();
    let xml = sc_world::body_profile::reference_xml()
        .unwrap()
        .replace("Game.ComponentOnFire", "Disabled.OnFire");
    app.world_mut()
        .insert_resource(Profiles::from_xml(&xml).unwrap());
    let rng = app.world().resource::<Saved>().matches.state();
    run(
        &mut app,
        Operation::Match {
            target: BodyId::Player(1),
            attacker: 3,
        },
    );
    assert!(app.world().get::<BodyFire>(entity).is_none());
    assert_eq!(app.world().resource::<Events>().pitch, None);
    run(
        &mut app,
        Operation::Match {
            target: BodyId::Creature(999),
            attacker: 3,
        },
    );
    assert_eq!(app.world().resource::<Saved>().matches.state(), rng);
}

#[test]
fn ecs_ignition_invalid_requests_preserve_saved_state_and_pending_body() {
    let (mut app, entity) = fixture();
    app.world_mut().entity_mut(entity).insert(BodyPending);
    app.world_mut()
        .resource_mut::<Saved>()
        .states
        .insert(2, State::load_duration(17, 8.));
    app.world_mut()
        .resource_mut::<Requests>()
        .0
        .push(Operation::Set {
            target: BodyId::Player(1),
            attacker: None,
            duration: f32::NAN,
        });
    app.world_mut().run_schedule(IgnitionStep);
    assert!(app.world().resource::<Events>().error.is_some());
    assert!(app.world().get::<BodyFire>(entity).is_none());
    assert!(app.world().get::<BodyPending>(entity).is_some());
    assert_eq!(app.world().resource::<Saved>().states[&2].duration, 8.);
    assert_eq!(app.world().resource::<Requests>().0.len(), 1);
}

#[test]
fn ecs_ignition_registers_bodies_in_source_order_across_pending_archetypes() {
    let (mut app, mut actor) = crate::simulation::tests::fixture();
    for (id, order) in [(50, 1), (100, 0)] {
        app.world_mut().spawn((
            Identity {
                id: BodyId::Creature(id),
                name: "Player".into(),
                token: String::new(),
            },
            PhysicalBody {
                body: sc_world::locomotion::Body {
                    position: [0.5, 65., 0.5],
                    ..Default::default()
                },
                grounded: false,
            },
            CreatureOrder(order),
            Simulated,
        ));
    }
    actor.view.id = 2;
    spawn_player(app.world_mut(), actor.clone(), true).unwrap();
    actor.view.id = 1;
    actor.body = None;
    spawn_player(app.world_mut(), actor, true).unwrap();
    run(&mut app, Operation::Update);
    assert_eq!(
        app.world()
            .resource::<SpatialIndex>()
            .0
            .nearby(Vec3::new(0.5, 65., 0.5)),
        vec![
            BodyId::Player(1),
            BodyId::Player(2),
            BodyId::Creature(100),
            BodyId::Creature(50)
        ]
    );
}

#[test]
fn targeted_ignition_keeps_an_offline_player_out_of_periodic_body_updates() {
    let (mut app, mut actor) = crate::simulation::tests::fixture();
    actor.body = None;
    let entity = spawn_player(app.world_mut(), actor, false).unwrap();
    let mut authority = AuthorityWorld {
        world: std::mem::take(app.world_mut()),
    };
    let context = Context {
        frame: Frame::default(),
        rules: Rules::default(),
    };
    let events = authority
        .run_ignition(
            context,
            Operation::Set {
                target: BodyId::Player(1),
                attacker: None,
                duration: 7.,
            },
        )
        .unwrap();
    assert!(events.error.is_none());
    assert!(events.changed);
    assert_eq!(authority.body_fire_duration(BodyId::Player(1)), 7.);
    assert!(authority.world.get::<Simulated>(entity).is_none());
    assert!(authority.world.get::<BodyPending>(entity).is_some());

    let events = authority
        .run_ignition(
            Context {
                frame: Frame {
                    age: 1.,
                    dt: 1.,
                    ..Default::default()
                },
                rules: Rules::default(),
            },
            Operation::Update,
        )
        .unwrap();
    assert!(events.error.is_none());
    assert_eq!(authority.body_fire_duration(BodyId::Player(1)), 7.);
    assert!(authority.world.get::<BodyPending>(entity).is_some());
    assert!(authority.connected().is_empty());
}

#[test]
fn native_ignition_preserves_offline_states_and_initializes_live_body_without_replacing_inventory()
{
    let (mut app, actor) = crate::simulation::tests::fixture();
    let catalog = app.world_mut().remove_resource::<Catalog>().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let mut core = crate::authority::Core::open(
        crate::authority::Config {
            seed: 42,
            flat: true,
            survival: true,
            natural_spawning: false,
            save: directory.path().join("world.json"),
            source: None,
        },
        catalog,
    )
    .unwrap();
    let mut actor = actor;
    actor.body = None;
    let pointer = actor.view.inventory.slots.as_ptr();
    let mut offline = actor.clone();
    offline.view.id = 2;
    core.simulation
        .restore_players(BTreeMap::from([(1, actor), (2, offline)]))
        .unwrap();
    core.simulation.set_player_connected(1, true).unwrap();
    core.simulation.restore_body_fire(Saved {
        states: BTreeMap::from([
            (2, State::load_duration(17, 8.)),
            (4, State::load_duration(19, 11.)),
        ]),
        ..Default::default()
    });
    core.ignite_body(BodyId::Player(1), Some(9), 9.);
    assert!(core.player(1).unwrap().body.is_none());
    assert_eq!(
        core.simulation
            .body_fire(BodyId::Player(1))
            .unwrap()
            .attacker,
        None
    );
    core.update_on_fire().unwrap();
    assert!(core.player(1).unwrap().body.is_some());
    assert!(core.player(2).unwrap().body.is_none());
    assert_eq!(
        core.player(1).unwrap().view.inventory.slots.as_ptr(),
        pointer
    );
    assert_eq!(
        core.simulation.world.resource::<Saved>().states[&4].duration,
        11.
    );
    assert_eq!(core.simulation.player_count(), 2);
    assert_eq!(core.simulation.world.resource::<Saved>().states.len(), 1);
    assert!(core.simulation_error.is_none());
    let states = serde_json::to_value(&core.simulation.saved_body_fire().states).unwrap();
    core.simulation
        .configure_player(1, |actor| {
            actor.body = None;
        })
        .unwrap();
    core.simulation.time_mut().elapsed = f64::NAN;
    assert!(core.update_on_fire().is_err());
    assert!(core.player(1).unwrap().body.is_none());
    assert_eq!(
        serde_json::to_value(&core.simulation.saved_body_fire().states).unwrap(),
        states
    );
}

#[test]
fn resident_fire_and_match_stream_survive_callbacks_and_save_reload() {
    let (mut app, _) = crate::simulation::tests::fixture();
    let catalog = app.world_mut().remove_resource::<Catalog>().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let mut core = crate::authority::Core::open(
        crate::authority::Config {
            seed: 42,
            flat: true,
            survival: true,
            natural_spawning: false,
            save: directory.path().join("fire.server.json"),
            source: None,
        },
        catalog,
    )
    .unwrap();
    let (player, _) = core.join("Burning".into(), None).unwrap();
    let (offline, _) = core.join("Offline".into(), None).unwrap();
    core.disconnect(offline);
    let mut imported = Saved::default();
    imported
        .states
        .insert(player << 1, State::load_duration(17, 8.));
    imported
        .states
        .insert(offline << 1, State::load_duration(19, 11.));
    imported.matches = Random::new(42 ^ 0x4d4154);
    core.simulation.restore_body_fire(imported);
    core.update_on_fire().unwrap();
    let entity = core.player(player).unwrap().entity;
    // Observe removals independently of entity identity: removing/reinserting a
    // component on the same Entity must fail this regression test too.
    fn removed_fires(mut fires: RemovedComponents<BodyFire>) -> Vec<Entity> {
        fires.read().collect()
    }
    core.simulation
        .world
        .run_system_cached(removed_fires)
        .unwrap();
    let mut expected = Random::new(42 ^ 0x4d4154);
    let mut expected_state = core
        .simulation
        .body_fire(BodyId::Player(player))
        .unwrap()
        .clone();
    for _ in 0..8 {
        let pitch = core.match_body(BodyId::Player(player), player).unwrap();
        assert_eq!(
            pitch,
            on_fire::use_match(&mut expected, &mut expected_state, Some(player << 1), false)
        );
        core.synchronize_lightning().unwrap();
        core.finish_lightning_frame().unwrap();
        core.update_on_fire().unwrap();
        assert_eq!(core.player(player).unwrap().entity, entity);
        assert!(core.simulation.world.get::<BodyFire>(entity).is_some());
        assert_eq!(core.simulation.world.resource::<Saved>().states.len(), 1);
        assert!(
            !core
                .simulation
                .world
                .resource::<Saved>()
                .states
                .contains_key(&(player << 1))
        );
        assert_eq!(
            core.simulation.world.resource::<Saved>().states[&(offline << 1)].duration,
            11.
        );
        assert!(
            core.simulation
                .world
                .run_system_cached(removed_fires)
                .unwrap()
                .is_empty()
        );
    }
    assert_eq!(
        core.simulation.world.resource::<Saved>().matches.state(),
        expected.state()
    );
    let before = core.simulation.saved_body_fire();
    core.simulation.time_mut().weather.enabled = false;
    assert!(!core.simulation.spread_state().has_work());
    let distant_chunk = IVec2::new(16, -16);
    core.simulation.terrain_mut().ensure(distant_chunk);
    core.save().unwrap();
    assert!(
        core.simulation
            .world
            .run_system_cached(removed_fires)
            .unwrap()
            .is_empty()
    );
    let document: Value =
        serde_json::from_slice(&std::fs::read(&core.storage.save).unwrap()).unwrap();
    assert!(document["blast"]["state"]["on_fire"].is_object());
    assert!(document["blast"]["state"].get("player_fire").is_none());
    assert_eq!(
        document["blast"]["state"]["match_random"],
        serde_json::to_value(&before.matches).unwrap()
    );
    let mut loaded =
        crate::authority::Core::open(core.launch_config(), core.simulation.catalog().clone())
            .unwrap();
    assert!(
        loaded
            .simulation
            .terrain()
            .chunks
            .contains_key(&distant_chunk)
    );
    let restored = loaded.simulation.saved_body_fire();
    assert_eq!(
        serde_json::to_value(&before.states).unwrap(),
        serde_json::to_value(&restored.states).unwrap()
    );
    assert_eq!(before.matches.state(), restored.matches.state());
    loaded
        .simulation
        .set_player_connected(player, true)
        .unwrap();
    assert_eq!(
        core.match_body(BodyId::Player(player), player),
        loaded.match_body(BodyId::Player(player), player)
    );
    assert_eq!(
        serde_json::to_value(core.simulation.body_fire(BodyId::Player(player))).unwrap(),
        serde_json::to_value(loaded.simulation.body_fire(BodyId::Player(player))).unwrap()
    );
    core.simulation.clear_body_fire(BodyId::Player(player));
    assert!(core.simulation.body_fire(BodyId::Player(player)).is_none());
    assert_eq!(
        core.simulation.body_fire_duration(BodyId::Player(player)),
        0.
    );
    assert_eq!(
        core.simulation.body_fire_duration(BodyId::Player(offline)),
        11.
    );
}
