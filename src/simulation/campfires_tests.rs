use super::*;
use serde_json::Value;
const CELL: IVec3 = IVec3::new(4, 65, 4);

fn fixture(data: u32) -> App {
    let (mut app, _) = crate::simulation::tests::fixture();
    app.world_mut()
        .resource_mut::<Terrain>()
        .edit(CELL, 209 | (data << 14));
    app.world_mut().resource_mut::<items::Campfire>().0 = Some(State::new(42));
    app
}
fn run(app: &mut App, operation: Operation) -> bool {
    app.world_mut().resource_mut::<Requests>().0.push(operation);
    app.world_mut().run_schedule(CampfireStep);
    assert!(app.world().resource::<Events>().error.is_none());
    app.world().resource::<Events>().results[0]
}
fn state(app: &App) -> &State {
    app.world()
        .resource::<items::Campfire>()
        .0
        .as_ref()
        .unwrap()
}
fn explosion_values(app: &App) -> Value {
    serde_json::to_value(
        app.world()
            .resource::<Events>()
            .effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::Explosion(request) => Some(request),
                _ => None,
            })
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

fn reference_explosions(row: &Value) -> Value {
    // The original replay is centered at (0, 65, 0); this arena uses CELL.
    let mut explosions = row["explosions"].clone();
    for request in explosions.as_array_mut().unwrap() {
        let cell = request["cell"].as_array_mut().unwrap();
        cell[0] = (cell[0].as_i64().unwrap() + i64::from(CELL.x)).into();
        cell[2] = (cell[2].as_i64().unwrap() + i64::from(CELL.z)).into();
    }
    explosions
}

#[test]
fn ecs_campfire_fuels_match_all_original_outcomes_values_random_states_and_explosions() {
    let reference: Value = serde_json::from_str(include_str!(
        "../../tests/fixtures/campfire24/reference.json"
    ))
    .unwrap();
    let mut app = fixture(3);
    for row in reference["fuels"].as_array().unwrap() {
        app.world_mut()
            .resource_mut::<Terrain>()
            .edit(CELL, 209 | (3 << 14));
        app.world_mut().resource_mut::<items::SpreadState>().0 = Default::default();
        app.world_mut().resource_mut::<items::Campfire>().0 = Some(State::new(42));
        let value = row["value"].as_u64().unwrap() as u32;
        assert_eq!(
            run(
                &mut app,
                Operation::Fuel {
                    cell: CELL,
                    value,
                    count: 1
                }
            ),
            row["result"].as_bool().unwrap(),
            "fuel {value}"
        );
        assert_eq!(
            app.world().resource::<Terrain>().value(CELL),
            row["next"].as_u64().unwrap() as u32
        );
        assert_eq!(
            state(&app).random.state(),
            row["random"].as_u64().unwrap(),
            "fuel {value}"
        );
        assert_eq!(
            explosion_values(&app),
            reference_explosions(row),
            "fuel {value}"
        );
    }
}

#[test]
fn ecs_campfire_impact_batches_match_original_full_partial_coolant_and_explosive_cases() {
    let reference: Value =
        serde_json::from_str(include_str!("../../tests/fixtures/campfire24/impacts.json")).unwrap();
    let mut app = fixture(3);
    for row in reference["cases"].as_array().unwrap() {
        let data = row["data"].as_u64().unwrap() as u32;
        app.world_mut()
            .resource_mut::<Terrain>()
            .edit(CELL, 209 | (data << 14));
        app.world_mut().resource_mut::<items::SpreadState>().0 = Default::default();
        let mut initial = State::new(42);
        initial.generated(CELL, 209 | (data << 14));
        app.world_mut().resource_mut::<items::Campfire>().0 = Some(initial);
        let removed = if row["removed_before"].as_bool().unwrap() {
            true
        } else {
            run(
                &mut app,
                Operation::Fuel {
                    cell: CELL,
                    value: row["value"].as_u64().unwrap() as u32,
                    count: if row["kind"] == "Pickable" {
                        row["count"].as_i64().unwrap() as i32
                    } else {
                        1
                    },
                },
            )
        };
        assert_eq!(removed, row["removed_after"].as_bool().unwrap(), "{row}");
        assert_eq!(
            app.world().resource::<Terrain>().value(CELL),
            row["next"].as_u64().unwrap() as u32,
            "{row}"
        );
        assert_eq!(
            state(&app).random.state(),
            row["random"].as_u64().unwrap(),
            "{row}"
        );
        if !row["removed_before"].as_bool().unwrap() {
            assert_eq!(explosion_values(&app), reference_explosions(row), "{row}");
        }
    }
}

#[test]
fn ecs_campfire_decay_uses_simulation_time_and_volume_uses_the_outer_tick_clock() {
    let mut app = fixture(3);
    let (_, mut actor) = crate::simulation::tests::fixture();
    actor.view.position = [4., 65., 14.];
    let mut offline = actor.clone();
    offline.view.id = 2;
    offline.view.position = CELL.as_vec3().to_array();
    let player = spawn_player(app.world_mut(), actor, true).unwrap();
    spawn_player(app.world_mut(), offline, false).unwrap();
    app.world_mut().insert_resource(Frame {
        age: 0.2,
        dt: 0.01,
        tick: 15,
        ..Default::default()
    });
    run(&mut app, Operation::Update);
    assert_eq!(state(&app).index, 0);
    assert_eq!(state(&app).volume, 2. / 18.);
    app.world_mut()
        .get_mut::<PlayerProjection>(player)
        .unwrap()
        .0
        .position = [4., 66., 4.];
    app.world_mut()
        .resource_mut::<items::Campfire>()
        .0
        .as_mut()
        .unwrap()
        .index = 5;
    app.world_mut().insert_resource(Frame {
        age: 30.,
        dt: DT,
        tick: 18,
        ..Default::default()
    });
    run(&mut app, Operation::Update);
    assert_eq!(state(&app).index, 6);
    assert_eq!(
        app.world().resource::<Terrain>().value(CELL),
        209 | (2 << 14)
    );
    assert_eq!(state(&app).volume, 2. / 18.);
    app.world_mut().insert_resource(Frame {
        age: 30.1,
        dt: 0.01,
        tick: 30,
        ..Default::default()
    });
    run(&mut app, Operation::Update);
    assert_eq!(state(&app).volume, 1.);
    assert_eq!(state(&app).index, 6);
}

#[test]
fn ecs_campfire_support_reactions_destroy_the_chain_and_discard_extinguishes_only_removed_chunks() {
    let mut app = fixture(3);
    app.world_mut()
        .resource_mut::<Terrain>()
        .edit(CELL + IVec3::Y, 209 | (3 << 14));
    app.world_mut()
        .resource_mut::<items::Campfire>()
        .0
        .as_mut()
        .unwrap()
        .generated(CELL, 209 | (3 << 14));
    app.world_mut()
        .resource_mut::<items::Campfire>()
        .0
        .as_mut()
        .unwrap()
        .generated(CELL + IVec3::Y, 209 | (3 << 14));
    app.world_mut()
        .resource_mut::<Terrain>()
        .edit(CELL - IVec3::Y, 0);
    app.world_mut()
        .resource_mut::<items::Campfire>()
        .0
        .as_mut()
        .unwrap()
        .changed(CELL - IVec3::Y, 0);
    run(&mut app, Operation::Modified);
    assert_eq!(app.world().resource::<Terrain>().get(CELL), 0);
    assert_eq!(app.world().resource::<Terrain>().get(CELL + IVec3::Y), 0);
    assert_eq!(state(&app).cells().count(), 0);
    assert!(app.world().resource::<Events>().flush);
    let mut app = fixture(3);
    let other = IVec3::new(20, 65, 4);
    app.world_mut()
        .resource_mut::<Terrain>()
        .edit(other, 209 | (3 << 14));
    run(&mut app, Operation::Update);
    run(
        &mut app,
        Operation::Discard {
            retained: BTreeSet::from([[0, 0]]),
        },
    );
    assert_eq!(
        app.world().resource::<Terrain>().value(CELL),
        209 | (3 << 14)
    );
    assert_eq!(app.world().resource::<Terrain>().value(other), 209);
    assert_eq!(
        state(&app).cells().copied().collect::<Vec<_>>(),
        vec![CELL.to_array()]
    );
    assert!(app.world().resource::<Events>().effects.is_empty());
    assert_eq!(app.world().resource::<Chunks>().0, BTreeSet::from([[0, 0]]));
}

#[test]
fn ecs_campfire_adapter_retains_state_and_releases_temporary_listeners() {
    let mut app = fixture(3);
    let (_, mut actor) = crate::simulation::tests::fixture();
    actor.body = None;
    let inventory = actor.view.inventory.slots.as_ptr();
    let mut terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let address = std::ptr::from_ref(terrain.chunks.get(&IVec2::ZERO).unwrap());
    let mut catalog = app.world_mut().remove_resource::<Catalog>().unwrap();
    let mut authority = AuthorityWorld::new().unwrap();
    authority.restore_campfires(Some(State::new(42)));
    let output = authority
        .campfires(
            Context {
                terrain: &mut terrain,
                catalog: &mut catalog,
                rules: Rules::default(),
                frame: Frame {
                    age: 1.,
                    tick: 30,
                    ..Default::default()
                },
            },
            Batch {
                operation: Operation::Update,
                players: (BTreeMap::from([(1, actor)])).into(),
            },
        )
        .unwrap();
    assert!(output.events.error.is_none());
    assert!(!output.events.flush);
    assert_eq!(output.players[&1].view.inventory.slots.as_ptr(), inventory);
    assert!(output.players[&1].body.is_none());
    assert_eq!(
        std::ptr::from_ref(terrain.chunks.get(&IVec2::ZERO).unwrap()),
        address
    );
    assert_eq!(
        authority
            .campfire_state()
            .as_ref()
            .unwrap()
            .cells()
            .copied()
            .collect::<Vec<_>>(),
        vec![CELL.to_array()]
    );
    assert_eq!(authority.campfire_chunks().len(), terrain.chunks.len());
    assert!(authority.world.resource::<items::Campfire>().0.is_some());
    assert!(authority.world.resource::<Identities>().players.is_empty());
}

#[test]
fn native_campfire_publication_does_not_echo_its_own_changed_callbacks() {
    let mut app = fixture(3);
    let terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let catalog = app.world_mut().remove_resource::<Catalog>().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let mut core = crate::authority::Core::open(
        crate::authority::Config {
            save: directory.path().join("world.json"),
            seed: 42,
            flat: true,
            survival: true,
            natural_spawning: false,
            legacy: None,
            source: None,
        },
        catalog.clone(),
    )
    .unwrap();
    core.world = terrain;
    let mut initial = State::new(42);
    initial.index = 5;
    initial.generated(CELL, 209 | (3 << 14));
    core.simulation.restore_campfires(Some(initial.clone()));
    core.simulation.time_mut().elapsed = 30.;
    core.tick = 18;
    core.sim_dt = DT;
    let mut expected_app = fixture(3);
    let mut expected_terrain = expected_app
        .world_mut()
        .remove_resource::<Terrain>()
        .unwrap();
    let mut expected_spread = crate::spread::Spread::default();
    let mut requests = Vec::new();
    let mut effects = Vec::new();
    let mut world = crate::campfire::PickableWorld {
        terrain: &mut expected_terrain,
        spread: &mut expected_spread,
        catalog: &catalog,
        requests: &mut requests,
        effects: &mut effects,
    };
    initial.update(&mut world, 30., DT, 18. / crate::protocol::HZ, DT);
    initial.process_modified(&crate::campfire::Profiles::load().unwrap(), &mut world);
    core.update_campfires().unwrap();
    assert!(core.simulation_error.is_none());
    assert_eq!(
        serde_json::to_value(core.simulation.campfire_state().as_ref().unwrap()).unwrap(),
        serde_json::to_value(&initial).unwrap()
    );
    core.campfires_modified();
    assert_eq!(
        serde_json::to_value(core.simulation.campfire_state().as_ref().unwrap()).unwrap(),
        serde_json::to_value(initial).unwrap()
    );
    assert!(!core.simulation.spread_state().has_emissions());
}

#[test]
fn campfire_profiles_are_shared_validated_and_can_override_support_rules() {
    let a = crate::campfire::Profiles::load().unwrap();
    let b = crate::campfire::Profiles::load().unwrap();
    assert!(std::ptr::eq(a.get(209), b.get(209 | (3 << 14))));
    assert!(crate::campfire::Profiles::from_json("{}").is_err());
    assert!(crate::campfire::Profiles::from_json("[]").is_err());
    let mut data: Value = serde_json::from_str(include_str!("../data/campfire24.json")).unwrap();
    data[2]["transparent"] = true.into();
    let mut app = fixture(3);
    app.world_mut()
        .insert_resource(crate::campfire::Profiles::from_json(&data.to_string()).unwrap());
    app.world_mut()
        .resource_mut::<items::Campfire>()
        .0
        .as_mut()
        .unwrap()
        .changed(CELL - IVec3::Y, 2);
    run(&mut app, Operation::Modified);
    assert_eq!(app.world().resource::<Terrain>().get(CELL), 0);
}

#[test]
fn invalid_campfire_clock_preserves_the_owned_state_without_consuming_randomness() {
    let mut app = fixture(3);
    let before = serde_json::to_value(state(&app)).unwrap();
    app.world_mut().resource_mut::<Frame>().age = f64::NAN;
    app.world_mut()
        .resource_mut::<Requests>()
        .0
        .push(Operation::Fuel {
            cell: CELL,
            value: 9,
            count: 1,
        });
    app.world_mut().run_schedule(CampfireStep);
    assert!(app.world().resource::<Events>().error.is_some());
    assert_eq!(serde_json::to_value(state(&app)).unwrap(), before);
    assert_eq!(
        app.world().resource::<Terrain>().value(CELL),
        209 | (3 << 14)
    );
    assert!(app.world().resource::<Events>().effects.is_empty());
}

#[test]
fn resident_fire_and_campfires_share_real_pickup_fuel_native_ticks_and_save_state() {
    let directory = tempfile::tempdir().unwrap();
    let config = crate::authority::Config {
        save: directory.path().join("resident-fire.server.json"),
        seed: 42,
        flat: true,
        survival: true,
        natural_spawning: false,
        legacy: None,
        source: None,
    };
    let catalog = || Catalog::load(std::path::Path::new("assets")).unwrap();
    let mut core = crate::authority::Core::open(config.clone(), catalog()).unwrap();
    core.simulation.time_mut().weather.enabled = false;
    core.simulation.time_mut().elapsed = 4.99;
    core.spawn = [2.5, 90. + crate::locomotion::EYE, 2.5];
    for x in -2..=8 {
        for z in -2..=8 {
            core.edit(IVec3::new(x, 89, z), 3);
        }
    }
    let fire = IVec3::new(4, 90, 4);
    let camp = IVec3::new(0, 90, 0);
    core.edit(camp, 209 | (3 << 14));
    core.edit(fire, 9);
    core.ignite_terrain(fire, 0.425);
    core.simulation
        .terrain_fire_mut()
        .state
        .as_mut()
        .unwrap()
        .burn
        .push((fire.to_array(), 0.));
    let (player, _) = core.join("Fire observer".into(), None).unwrap();
    // The source supplies four shared pitches first. A second, distant listener
    // needs its own RNG only after those pitches have been exhausted.
    core.spawn = [36.5, 90. + crate::locomotion::EYE, 2.5];
    core.edit(IVec3::new(36, 89, 2), 3);
    let (observer, _) = core.join("Distant fire observer".into(), None).unwrap();
    for z in 4..10 {
        let point = IVec3::new(36, 90, z);
        core.edit(point - IVec3::Y, 3);
        core.edit(point, 9);
        core.simulation
            .terrain_fire_mut()
            .state
            .as_mut()
            .unwrap()
            .burn
            .push((point.to_array(), 0.));
    }
    let item =
        core.simulation
            .add_pickable(22, 1, [0.5, 91.2, 0.5], Some([0., -2., 0.]), None, 4.99);
    let fire_address = std::ptr::from_ref(core.simulation.terrain_fire());
    let camp_address = std::ptr::from_ref(core.simulation.world.resource::<items::Campfire>());
    for _ in 0..180 {
        for player in [player, observer] {
            let sequence = core.player(player).unwrap().view.acknowledged + 1;
            core.command(
                player,
                sequence,
                core.tick,
                crate::protocol::Intent::Input(Input {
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
        assert_eq!(
            std::ptr::from_ref(core.simulation.terrain_fire()),
            fire_address
        );
        assert_eq!(
            std::ptr::from_ref(core.simulation.world.resource::<items::Campfire>()),
            camp_address
        );
        assert!(core.simulation.terrain_fire().state.is_some());
        assert!(core.simulation.campfire_state().is_some());
        assert!(!core.simulation.fire_publishing());
        assert!(!core.simulation.campfire_publishing());
        assert!(core.blast.imported_fire.is_none());
        assert!(core.blast.imported_campfire.is_none());
        assert!(core.blast.imported_fires.is_empty());
        assert!(core.blast.imported_fire_audio_random.is_empty());
    }
    assert!(
        core.simulation.pickable_entity(item).is_none(),
        "Fuel must be consumed through actual falling-item integration"
    );
    assert_eq!(core.world.value(camp) >> 14, 7);
    assert_ne!(
        core.world.get(fire),
        9,
        "The queued real fire must burn the wood"
    );
    assert!(
        !core.simulation.terrain_fire().audio_random.is_empty(),
        "Actual burn sound must advance the resident listener RNG"
    );
    assert_eq!(
        core.simulation
            .campfire_state()
            .as_ref()
            .unwrap()
            .cells()
            .copied()
            .collect::<Vec<_>>(),
        vec![camp.to_array()]
    );
    let camp_state = serde_json::to_value(core.simulation.campfire_state()).unwrap();
    let fire_state = serde_json::to_value(&core.simulation.terrain_fire().state).unwrap();
    let audio = serde_json::to_value(&core.simulation.terrain_fire().audio_random).unwrap();
    core.save().unwrap();
    let restored = crate::authority::Core::open(config, catalog()).unwrap();
    assert_eq!(
        serde_json::to_value(restored.simulation.campfire_state()).unwrap(),
        camp_state
    );
    assert_eq!(
        serde_json::to_value(&restored.simulation.terrain_fire().state).unwrap(),
        fire_state
    );
    assert_eq!(
        serde_json::to_value(&restored.simulation.terrain_fire().audio_random).unwrap(),
        audio
    );
    let before = serde_json::to_value(core.simulation.campfire_state()).unwrap();
    core.sim_dt = f32::NAN;
    assert!(core.update_campfires().is_err());
    assert!(!core.simulation.campfire_publishing());
    assert_eq!(
        serde_json::to_value(core.simulation.campfire_state()).unwrap(),
        before
    );
    let before = serde_json::to_value(&core.simulation.terrain_fire().state).unwrap();
    assert!(core.update_fire().is_err());
    assert!(!core.simulation.fire_publishing());
    assert_eq!(
        serde_json::to_value(&core.simulation.terrain_fire().state).unwrap(),
        before
    );
}
