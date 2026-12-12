use super::*;
use serde_json::Value;
const CELL: IVec3 = IVec3::new(4, 65, 4);

fn fixture() -> App {
    crate::simulation::tests::fixture().0
}
fn run(app: &mut App, operation: Operation) -> bool {
    app.world_mut().resource_mut::<Requests>().0.push(operation);
    app.world_mut().run_schedule(FireStep);
    assert!(app.world().resource::<Events>().error.is_none());
    app.world().resource::<Events>().results[0]
}
fn state(app: &App) -> &State {
    app.world().resource::<Store>().state.as_ref().unwrap()
}

#[test]
fn ecs_fire_replays_all_original_scans_support_notifications_and_random_states() {
    let reference: Value = serde_json::from_reader(flate2::read::GzDecoder::new(
        include_bytes!("../../../../tests/fixtures/fire24/reference.json.gz").as_slice(),
    ))
    .unwrap();
    for case in reference["cases"].as_array().unwrap() {
        let mut app = fixture();
        for chunk in app
            .world_mut()
            .resource_mut::<Terrain>()
            .chunks
            .values_mut()
        {
            *chunk = sc_world::terrain::Chunk::empty();
        }
        app.world_mut().resource_mut::<Store>().state = Some(State::new(42));
        let mut touched = BTreeSet::new();
        for b in case["boxes"].as_array().unwrap() {
            let b: [i32; 7] = serde_json::from_value(b.clone()).unwrap();
            for x in b[0]..=b[3] {
                for y in b[1]..=b[4] {
                    for z in b[2]..=b[5] {
                        let p = IVec3::new(x, y, z);
                        app.world_mut()
                            .resource_mut::<Terrain>()
                            .edit(p, b[6] as u32);
                        touched.insert(p.to_array());
                    }
                }
            }
        }
        let dt = case["dt"].as_f64().unwrap() as f32;
        let mut time = 0.;
        let mut frames = case["frames"].as_array().unwrap().iter().peekable();
        for tick in 0..=case["ticks"].as_u64().unwrap() {
            app.world_mut().insert_resource(Frame {
                age: time,
                dt,
                tick,
                game_time: time,
            });
            for action in case["actions"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|a| a["tick"] == tick)
            {
                let p = IVec3::from_array(serde_json::from_value(action["point"].clone()).unwrap());
                if action["kind"] == "ignite" {
                    run(
                        &mut app,
                        Operation::Ignite {
                            cell: p,
                            expand: action["expand"].as_f64().unwrap() as f32,
                        },
                    );
                } else {
                    let value = action["value"].as_u64().unwrap() as u32;
                    let old = app.world().resource::<Terrain>().value(p);
                    app.world_mut().resource_mut::<Terrain>().edit(p, value);
                    touched.insert(p.to_array());
                    if old != value {
                        run(&mut app, Operation::Changed(p));
                    }
                }
            }
            if tick > 0 {
                time += f64::from(dt);
                app.world_mut().resource_mut::<Frame>().age = time;
                run(&mut app, Operation::Update);
            }
            run(&mut app, Operation::Modified);
            touched.extend(
                app.world_mut()
                    .resource_mut::<items::SpreadState>()
                    .0
                    .take_writes(),
            );
            if frames.peek().is_some_and(|f| f["tick"] == tick) {
                let f = frames.next().unwrap();
                let context = format!("{} tick {tick}", case["name"]);
                let s = state(&app);
                assert_eq!(time, f["time"].as_f64().unwrap(), "{context}");
                assert_eq!(
                    s.cells().cloned().collect::<Vec<_>>(),
                    serde_json::from_value::<Vec<sc_world::fire::Data>>(f["fires"].clone()).unwrap(),
                    "{context}"
                );
                for (actual, key) in [(&s.burn, "burn"), (&s.expand, "expand")] {
                    let expected: Vec<(i32, i32, i32, f32)> =
                        serde_json::from_value(f[key].clone()).unwrap();
                    let expected: Vec<_> = expected
                        .into_iter()
                        .map(|(x, y, z, e)| ([x, y, z], e))
                        .collect();
                    assert_eq!(*actual, expected, "{context} {key}");
                }
                assert_eq!(
                    s.copy,
                    serde_json::from_value::<Vec<[i32; 3]>>(f["copy"].clone()).unwrap(),
                    "{context}"
                );
                assert_eq!(s.index as u64, f["index"].as_u64().unwrap(), "{context}");
                assert_eq!(
                    s.remainder,
                    f["remainder"].as_f64().unwrap() as f32,
                    "{context}"
                );
                assert_eq!(s.last_time, f["last_time"].as_f64().unwrap(), "{context}");
                assert_eq!(
                    s.last_duration,
                    f["last_duration"].as_f64().unwrap() as f32,
                    "{context}"
                );
                assert_eq!(s.random.state(), f["random"].as_u64().unwrap(), "{context}");
                let expected: BTreeMap<_, _> = f["cells"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| {
                        let a: [i32; 4] = serde_json::from_value(v.clone()).unwrap();
                        ([a[0], a[1], a[2]], a[3] as u32)
                    })
                    .collect();
                let actual: BTreeMap<_, _> = touched
                    .iter()
                    .filter_map(|&p| {
                        let v = app
                            .world()
                            .resource::<Terrain>()
                            .value(IVec3::from_array(p));
                        (v != 0).then_some((p, v))
                    })
                    .collect();
                assert_eq!(actual, expected, "{context} terrain");
            }
        }
        assert!(frames.next().is_none());
    }
}

#[test]
fn ecs_fire_preserves_registered_expansion_and_discards_only_unloaded_chunks() {
    let mut app = fixture();
    let other = IVec3::new(20, 65, 4);
    for p in [CELL, other] {
        app.world_mut().resource_mut::<Terrain>().edit(p, 104);
    }
    let mut saved = serde_json::to_value(State::new(42)).unwrap();
    saved["slots"] = serde_json::json!([sc_world::fire::Data {
        point: CELL.to_array(),
        times: [0.; 5],
        expand: 0.425,
    }]);
    app.world_mut().resource_mut::<Store>().state = Some(serde_json::from_value(saved).unwrap());
    run(&mut app, Operation::Update);
    assert_eq!(
        state(&app)
            .cells()
            .find(|f| f.point == CELL.to_array())
            .unwrap()
            .expand,
        0.425
    );
    assert_eq!(
        state(&app)
            .cells()
            .find(|f| f.point == other.to_array())
            .unwrap()
            .expand,
        1.
    );
    app.world_mut()
        .resource_mut::<Terrain>()
        .chunks
        .remove(&IVec2::new(1, 0));
    run(&mut app, Operation::Sync);
    assert_eq!(
        state(&app).cells().map(|f| f.point).collect::<Vec<_>>(),
        vec![CELL.to_array()]
    );
    assert!(!app.world().resource::<Store>().chunks.contains(&[1, 0]));
}

#[test]
fn ecs_fire_burn_audio_has_independent_online_listener_budgets_and_rng() {
    let mut app = fixture();
    let (_, actor) = crate::simulation::tests::fixture();
    for (id, position, online) in [
        (1, [4., 65., 4.], true),
        (2, [36., 65., 4.], true),
        (3, [4., 65., 4.], false),
    ] {
        let mut actor = actor.clone();
        actor.view.id = id;
        actor.view.position = position;
        spawn_player(app.world_mut(), actor, online).unwrap();
    }
    app.world_mut()
        .resource_mut::<Terrain>()
        .ensure(IVec2::new(2, 0));
    let cells: Vec<_> = [4, 36]
        .into_iter()
        .flat_map(|x| (0..6).map(move |z| [x, 65, 4 + z]))
        .collect();
    for age in [5., 10.] {
        app.world_mut().insert_resource(Frame {
            age,
            dt: 0.01,
            ..Default::default()
        });
        for &p in &cells {
            app.world_mut()
                .resource_mut::<Terrain>()
                .edit(IVec3::from_array(p), 9);
        }
        app.world_mut()
            .resource_mut::<Store>()
            .state
            .get_or_insert_with(|| State::new(42))
            .burn = cells.iter().map(|&p| (p, 0.)).collect();
        run(&mut app, Operation::Update);
        let events = app.world().resource::<Events>();
        assert_eq!(
            events.effects.iter().filter(|(id, _)| id.is_none()).count(),
            12
        );
        for id in [1, 2] {
            assert_eq!(
                events
                    .effects
                    .iter()
                    .filter(|(owner, _)| *owner == Some(id))
                    .count(),
                4
            );
            assert_eq!(
                app.world().resource::<Store>().audio_counts[&id],
                ((age / 5.) as u64, 4)
            );
        }
        assert!(
            !app.world()
                .resource::<Store>()
                .audio_counts
                .contains_key(&3)
        );
    }
    let store = app.world().resource::<Store>();
    assert!(!store.audio_random.contains_key(&1));
    assert!(store.audio_random.contains_key(&2));
}

#[test]
fn ecs_fire_profiles_validate_input_and_control_injected_ignition_rules() {
    let profiles = Profiles::load().unwrap();
    assert!(profiles.duration(9) > 0.);
    assert!(Profiles::from_json("{}").is_err());
    assert!(Profiles::from_json("{\"blocks\":[]}").is_err());
    let mut data: Value =
        serde_json::from_str(include_str!("../../../../data/explosion-properties24.json")).unwrap();
    data["blocks"][9]["fire_duration"] = 0.into();
    let mut app = fixture();
    app.world_mut()
        .insert_resource(Profiles::from_json(&data.to_string()).unwrap());
    app.world_mut().resource_mut::<Terrain>().edit(CELL, 9);
    assert!(!run(
        &mut app,
        Operation::Ignite {
            cell: CELL,
            expand: 1.
        }
    ));
    assert_eq!(app.world().resource::<Terrain>().value(CELL + IVec3::Y), 0);
    data["blocks"][9]["fire_duration"] = (-1).into();
    assert!(Profiles::from_json(&data.to_string()).is_err());
}

#[test]
fn ecs_fire_invalid_clock_leaves_requests_and_random_state_untouched() {
    let mut app = fixture();
    app.world_mut().resource_mut::<Store>().state = Some(State::new(42));
    let before = serde_json::to_value(state(&app)).unwrap();
    app.world_mut().resource_mut::<Frame>().age = f64::NAN;
    app.world_mut()
        .resource_mut::<Requests>()
        .0
        .push(Operation::Ignite {
            cell: CELL,
            expand: 1.,
        });
    app.world_mut().run_schedule(FireStep);
    assert!(app.world().resource::<Events>().error.is_some());
    assert_eq!(serde_json::to_value(state(&app)).unwrap(), before);
    assert_eq!(app.world().resource::<Requests>().0.len(), 1);
    assert!(app.world().resource::<Events>().effects.is_empty());
}

#[test]
fn ecs_fire_native_publication_preserves_self_notifications_and_scope_ownership() {
    let mut app = fixture();
    let (_, mut actor) = crate::simulation::tests::fixture();
    actor.body = None;
    let inventory = actor.view.inventory.slots.as_ptr();
    let mut terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    terrain.edit(CELL, 9);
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
    *core.simulation.terrain_mut() = terrain;
    core.simulation
        .restore_players(BTreeMap::from([(1, actor)]))
        .unwrap();
    core.simulation.set_player_connected(1, true).unwrap();
    core.simulation.terrain_fire_mut().state = Some(State::new(42));
    core.ignite_terrain(CELL, 0.425);
    assert!(core.simulation_error.is_none());
    assert!(core.player(1).unwrap().body.is_none());
    assert_eq!(
        core.player(1).unwrap().view.inventory.slots.as_ptr(),
        inventory
    );
    assert_eq!(
        core.simulation
            .terrain_fire()
            .state
            .as_ref()
            .unwrap()
            .cells()
            .count(),
        5
    );
    core.fire_modified();
    let before =
        serde_json::to_value(core.simulation.terrain_fire().state.as_ref().unwrap()).unwrap();
    core.fire_modified();
    assert_eq!(
        serde_json::to_value(core.simulation.terrain_fire().state.as_ref().unwrap()).unwrap(),
        before
    );
    core.update_fire().unwrap();
    assert!(core.simulation_error.is_none());
    assert!(core.player(1).unwrap().body.is_none());
    assert_eq!(
        core.player(1).unwrap().view.inventory.slots.as_ptr(),
        inventory
    );
    assert!(core.simulation.world.resource::<Store>().state.is_some());
    assert_eq!(core.simulation.player_count(), 1);
}
