use super::*;
fn fixture() -> App {
    let (mut app, _) = crate::simulation::tests::fixture();
    app.world_mut()
        .insert_resource(Catalog::load(std::path::Path::new("assets")).unwrap());
    let keys: Vec<_> = app
        .world()
        .resource::<Terrain>()
        .chunks
        .keys()
        .copied()
        .collect();
    let mut light = sc_world::lighting::State {
        last_sky: Some(15),
        ..Default::default()
    };
    for key in keys {
        light.ensure(key.to_array());
        let chunk = light.chunks.get_mut(&key.to_array()).unwrap();
        chunk.phase = sc_world::lighting::Phase::Ready;
        chunk.light.fill(15);
        chunk.shafts.fill(sc_world::lighting::Shaft {
            top: 64,
            ..Default::default()
        });
        app.world_mut()
            .resource_mut::<Terrain>()
            .chunks
            .get_mut(&key)
            .unwrap()
            .climate
            .fill((10, 10));
    }
    app.world_mut()
        .resource_mut::<Terrain>()
        .light_dirty
        .clear();
    app.world_mut().insert_resource(LogicalLight(light));
    app.world_mut().insert_resource(Policy {
        enabled: true,
        living: false,
        ..Default::default()
    });
    app.world_mut().insert_resource(Frame {
        game_time: 1.,
        age: 100.,
        ..Default::default()
    });
    app.world_mut().resource_mut::<Rules>().seed = 42;
    let mut state = original::State::new(42);
    state.next = [f64::INFINITY; 4];
    app.world_mut().resource_mut::<Population>().0 = Some(state);
    app
}
fn player(app: &mut App, id: u64, position: [f32; 3], online: bool) -> Entity {
    let (_, mut actor) = crate::simulation::tests::fixture();
    actor.view.id = id;
    actor.view.position =
        (Vec3::from_array(position) + Vec3::Y * sc_world::locomotion::EYE).to_array();
    actor.body = Some(sc_world::locomotion::Body::from_eye(Vec3::from_array(
        actor.view.position,
    )));
    spawn_player(app.world_mut(), actor, online).unwrap()
}
fn creature(app: &mut App, id: u64, name: &str, position: [f32; 3], constant: bool) -> Entity {
    let defs = &app.world().resource::<Catalog>().creatures;
    let profile = defs.bodies[name];
    let mut bundle = CreatureBundle::born(CreatureBirth {
        defs,
        id,
        template: name,
        position: Vec3::from_array(position),
        yaw: 0.,
        duration: 2.,
        seed: 42,
        age: 0.,
        profile,
    });
    bundle.creature.constant_spawn = constant;
    let (legacy, _) = bundle.into_record().unwrap();
    spawn_creature(app.world_mut(), legacy).unwrap()
}
fn stored(app: &mut App, descriptors: Vec<original::Descriptor>) {
    let mut state = app.world_mut().resource_mut::<Population>();
    let state = state.0.as_mut().unwrap();
    state.next[2] = 1.;
    state.chunks.insert(
        [0, 0],
        original::Chunk {
            spawned: false,
            visited: Some(100.),
            stored: descriptors,
        },
    );
}
fn descriptor(name: &str, constant: bool) -> original::Descriptor {
    original::Descriptor {
        template: name.into(),
        position: [4.5, 65., 4.5],
        constant,
    }
}
fn run(app: &mut App) {
    app.world_mut().run_schedule(PopulationStep);
    assert!(app.world().resource::<Events>().error.is_none());
}

#[test]
fn riding_save_keeps_occupied_mount_out_of_distant_population_storage() {
    let mut app = fixture();
    let rider = player(&mut app, 1, [0.5, 65., 0.5], false);
    for id in [1, 2] {
        creature(&mut app, id, "Horse_Bay", [70.5, 65., 0.5], false);
    }
    let world = app.world_mut();
    world
        .run_system_cached_with(riding::restore, vec![(rider, 1)])
        .unwrap();
    world.resource_mut::<Population>().0.as_mut().unwrap().next[3] = 1.;
    run(&mut app);
    assert_eq!(app.world().resource::<Events>().fading, [2]);
    let population = app.world().resource::<Population>().0.as_ref().unwrap();
    assert_eq!(population.chunks[&[4, 0]].stored.len(), 1);
}

#[test]
fn ecs_population_recreates_real_entities_and_reserves_legacy_ids_before_the_same_frame_fade() {
    let mut app = fixture();
    player(&mut app, 1, [0.5, 65., 0.5], true);
    let old = creature(&mut app, 900, "Cow_Brown", [70.5, 65., 0.5], false);
    app.world_mut()
        .get_mut::<CreatureProjection>(old)
        .unwrap()
        .0
        .position = [0.5, 65., 0.5];
    stored(
        &mut app,
        vec![
            descriptor("Cow_Brown", true),
            descriptor("Cow_Brown", false),
        ],
    );
    app.world_mut()
        .resource_mut::<Population>()
        .0
        .as_mut()
        .unwrap()
        .next[3] = 1.;
    let mut random = app
        .world()
        .resource::<Population>()
        .0
        .as_ref()
        .unwrap()
        .respawn_random
        .clone();
    let yaws = [
        random.unit() * std::f32::consts::TAU,
        random.unit() * std::f32::consts::TAU,
    ];
    run(&mut app);
    assert_eq!(app.world().resource::<Events>().born, [901, 902]);
    assert_eq!(app.world().resource::<Events>().fading, [900]);
    assert!(app.world().resource::<Events>().save);
    assert_eq!(
        app.world()
            .get::<Life>(old)
            .unwrap()
            .state
            .as_ref()
            .unwrap()
            .despawn_time,
        Some(100.)
    );
    assert_eq!(app.world().resource::<Allocation>().next, Some(903));
    assert_eq!(
        app.world()
            .resource::<Population>()
            .0
            .as_ref()
            .unwrap()
            .respawn_random
            .state(),
        random.state()
    );
    assert!(
        app.world()
            .resource::<Population>()
            .0
            .as_ref()
            .unwrap()
            .chunks[&[0, 0]]
            .stored
            .is_empty()
    );
    for ((id, yaw), constant) in [901, 902].into_iter().zip(yaws).zip([true, false]) {
        let entity = app.world().resource::<Identities>().creatures[&id];
        assert_eq!(
            app.world()
                .get::<PhysicalBody>(entity)
                .unwrap()
                .body
                .position,
            [4.5, 65., 4.5]
        );
        assert_eq!(
            app.world()
                .get::<CreatureFacing>(entity)
                .unwrap()
                .0
                .to_bits(),
            yaw.to_bits()
        );
        assert_eq!(
            app.world()
                .get::<CreatureIdentity>(entity)
                .unwrap()
                .constant_spawn,
            constant
        );
        assert!(
            app.world()
                .get::<CreatureBehavior>(entity)
                .unwrap()
                .navigation
                .is_some()
        );
        let model = app
            .world()
            .get::<CreatureModel>(entity)
            .unwrap()
            .0
            .as_ref()
            .unwrap();
        assert_eq!((model.spawn_time, model.spawn_duration), (100., 2.));
        assert!(app.world().get::<BodyPending>(entity).is_none());
        assert!(
            app.world()
                .resource::<SpatialIndex>()
                .0
                .nearby(Vec3::new(4.5, 65., 4.5))
                .contains(&BodyId::Creature(id))
        );
    }
}

#[test]
fn ecs_population_fade_uses_exact_horizontal_distance_canonical_bodies_and_only_online_cameras() {
    let mut app = fixture();
    player(&mut app, 1, [0.5, 65., 0.5], true);
    player(&mut app, 2, [60.500004, 65., 0.5], false);
    let near = creature(&mut app, 1, "Cow_Brown", [60.5, 165., 0.5], false);
    let far = creature(&mut app, 2, "Cow_Brown", [60.500004, 65., 0.5], false);
    let fading = creature(&mut app, 3, "Cow_Brown", [80., 65., 0.5], false);
    app.world_mut().get_mut::<Life>(fading).unwrap().state = Some(sc_world::health::State {
        despawn_time: Some(42.),
        ..Default::default()
    });
    let cold = creature(&mut app, 4, "Cow_Brown", [80., 65., 0.5], false);
    app.world_mut().entity_mut(cold).insert(BodyPending);
    let boat = creature(&mut app, 5, "Boat", [80., 65., 0.5], false);
    app.world_mut()
        .resource_mut::<Population>()
        .0
        .as_mut()
        .unwrap()
        .next[3] = 1.;
    run(&mut app);
    assert_eq!(app.world().resource::<Events>().fading, [2]);
    assert!(app.world().get::<Life>(near).unwrap().state.is_none());
    assert_eq!(
        app.world()
            .get::<Life>(far)
            .unwrap()
            .state
            .as_ref()
            .unwrap()
            .despawn_time,
        Some(100.)
    );
    assert_eq!(
        app.world()
            .get::<Life>(fading)
            .unwrap()
            .state
            .as_ref()
            .unwrap()
            .despawn_time,
        Some(42.)
    );
    assert!(app.world().get::<Life>(cold).unwrap().state.is_none());
    assert!(app.world().get::<Life>(boat).unwrap().state.is_none());
    assert!(
        app.world_mut()
            .query::<&DespawnAt>()
            .iter(app.world())
            .next()
            .is_none()
    );
}

#[test]
fn ecs_population_waits_for_the_current_sky_and_neighbor_terrain_lighting_epoch() {
    for variant in 0..3 {
        let mut app = fixture();
        player(&mut app, 1, [0.5, 65., 0.5], true);
        stored(&mut app, vec![descriptor("Cow_Brown", false)]);
        match variant {
            0 => app.world_mut().resource_mut::<LogicalLight>().0.last_sky = Some(14),
            1 => {
                app.world_mut()
                    .resource_mut::<LogicalLight>()
                    .0
                    .chunks
                    .get_mut(&[0, 0])
                    .unwrap()
                    .phase = sc_world::lighting::Phase::Propagate
            }
            _ => {
                app.world_mut()
                    .resource_mut::<Terrain>()
                    .light_dirty
                    .insert(IVec2::new(1, 1), 0..sc_core::WORLD_HEIGHT);
            }
        }
        let random = app
            .world()
            .resource::<Population>()
            .0
            .as_ref()
            .unwrap()
            .respawn_random
            .state();
        run(&mut app);
        assert!(app.world().resource::<Events>().born.is_empty());
        let state = app.world().resource::<Population>().0.as_ref().unwrap();
        assert_eq!(state.chunks[&[0, 0]].stored.len(), 1);
        assert!(!state.chunks[&[0, 0]].spawned);
        assert_eq!(state.respawn_random.state(), random);
    }
}

#[test]
fn ecs_population_duplicate_cameras_keep_source_chunk_events_without_duplicate_recreation() {
    let mut app = fixture();
    player(&mut app, 8, [0.5, 65., 0.5], true);
    player(&mut app, 2, [0.5, 65., 0.5], true);
    stored(&mut app, vec![descriptor("Cow_Brown", false)]);
    run(&mut app);
    assert_eq!(app.world().resource::<Events>().born.len(), 1);
    let state = app.world().resource::<Population>().0.as_ref().unwrap();
    assert_eq!(state.spawn_chunks.len(), 18);
    assert_eq!(state.new_chunks.len(), 9);
    for key in &state.new_chunks {
        assert_eq!(state.spawn_chunks.iter().filter(|k| *k == key).count(), 2);
    }
}

#[test]
fn ecs_population_exhausted_allocator_consumes_yaw_only_for_valid_templates_and_drops_failed_restores()
 {
    let mut app = fixture();
    player(&mut app, 1, [0.5, 65., 0.5], true);
    stored(
        &mut app,
        vec![
            descriptor("Unknown mod animal", false),
            descriptor("Cow_Brown", false),
            descriptor("Cow_Brown", true),
        ],
    );
    app.world_mut().resource_mut::<Allocation>().next = Some(u64::MAX / 2);
    let mut random = app
        .world()
        .resource::<Population>()
        .0
        .as_ref()
        .unwrap()
        .respawn_random
        .clone();
    random.unit();
    random.unit();
    run(&mut app);
    let state = app.world().resource::<Population>().0.as_ref().unwrap();
    assert_eq!(state.respawn_random.state(), random.state());
    assert!(state.chunks[&[0, 0]].stored.is_empty());
    assert!(app.world().resource::<Events>().born.is_empty());
    assert_eq!(
        app.world().resource::<Allocation>().next,
        Some(u64::MAX / 2)
    );
}

#[test]
fn ecs_population_caps_include_online_player_bodies_and_ignore_poisoned_creature_views() {
    let mut app = fixture();
    player(&mut app, 1, [0.5, 65., 0.5], true);
    player(&mut app, 2, [0.5, 65., 0.5], true);
    let resident = creature(&mut app, 1, "Cow_Brown", [0.5, 65., 0.5], false);
    app.world_mut()
        .get_mut::<CreatureProjection>(resident)
        .unwrap()
        .0
        .position = [400., 65., 400.];
    app.world_mut().resource_mut::<Policy>().living = true;
    app.world_mut().resource_mut::<Frame>().game_time = 3.;
    app.world_mut()
        .resource_mut::<Population>()
        .0
        .as_mut()
        .unwrap()
        .new_chunks = vec![[0, 0]];
    let random = app
        .world()
        .resource::<Population>()
        .0
        .as_ref()
        .unwrap()
        .random
        .state();
    run(&mut app);
    assert!(app.world().resource::<Events>().born.is_empty());
    assert_eq!(
        app.world()
            .resource::<Population>()
            .0
            .as_ref()
            .unwrap()
            .random
            .state(),
        random
    );
    assert!(
        app.world()
            .resource::<Population>()
            .0
            .as_ref()
            .unwrap()
            .new_chunks
            .is_empty()
    );
}

#[test]
fn ecs_population_disabled_initial_delay_and_invalid_clock_leave_entities_rng_and_allocator_untouched()
 {
    for variant in 0..3 {
        let mut app = fixture();
        creature(&mut app, 700, "Cow_Brown", [70., 65., 0.], false);
        match variant {
            0 => app.world_mut().resource_mut::<Policy>().enabled = false,
            1 => {
                app.world_mut().resource_mut::<Population>().0 = None;
                app.world_mut().resource_mut::<Frame>().game_time = 0.999;
            }
            _ => app.world_mut().resource_mut::<Frame>().dt = f32::NAN,
        }
        app.world_mut().run_schedule(PopulationStep);
        assert_eq!(
            app.world().resource::<Events>().error.is_some(),
            variant == 2
        );
        assert_eq!(app.world().resource::<Allocation>().next, None);
        assert_eq!(app.world().resource::<Identities>().creatures.len(), 1);
        assert!(app.world().resource::<Events>().born.is_empty());
        assert!(app.world().resource::<Events>().fading.is_empty());
    }
}

#[test]
fn population_adapter_moves_actual_residents_and_preserves_order_cold_bodies_and_resource_storage()
{
    let mut app = fixture();
    player(&mut app, 1, [0.5, 65., 0.5], true);
    let cold = creature(&mut app, 8, "Cow_Brown", [100., 65., 0.5], false);
    app.world_mut().entity_mut(cold).insert(BodyPending);
    creature(&mut app, 2, "Cow_Brown", [1.5, 65., 1.5], false);
    let (mut cold, _) = take_creature(app.world_mut(), 8).unwrap();
    cold.body = None;
    let (second, _) = take_creature(app.world_mut(), 2).unwrap();
    let (actor, _) = take_player(app.world_mut(), 1).unwrap();
    let inventory = actor.view.inventory.slots.as_ptr();
    stored(&mut app, vec![descriptor("Cow_Brown", true)]);
    let terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let catalog = app.world_mut().remove_resource::<Catalog>().unwrap();
    let light = app.world_mut().remove_resource::<LogicalLight>().unwrap();
    let chunk = std::ptr::from_ref(terrain.chunks.get(&IVec2::ZERO).unwrap());
    let light_chunk = light.0.chunks[&[0, 0]].shafts.as_ptr();
    let state = app.world_mut().resource_mut::<Population>().0.take();
    let mut authority = AuthorityWorld::new().unwrap();
    authority.set_terrain(terrain);
    authority.world.insert_resource(light);
    authority.set_catalog(catalog);
    *authority.population_state_mut() = state;
    let mut output = authority
        .population(
            Context {
                frame: Frame {
                    game_time: 1.,
                    age: 100.,
                    ..Default::default()
                },
                rules: Rules {
                    seed: 42,
                    ..Default::default()
                },
                policy: Policy {
                    enabled: true,
                    living: false,
                    ..Default::default()
                },
            },
            Batch {
                players: (BTreeMap::from([(1, actor)])).into(),
                creatures: vec![cold, second].into(),
            },
        )
        .unwrap();
    assert!(output.events.error.is_none());
    assert_eq!(
        output
            .creatures
            .iter()
            .map(|c| c.view.id)
            .collect::<Vec<_>>(),
        [8, 2, 9]
    );
    assert!(output.creatures[0].body.is_none());
    assert!(output.creatures[2].constant_spawn);
    assert_eq!(output.players[&1].view.inventory.slots.as_ptr(), inventory);
    assert_eq!(
        std::ptr::from_ref(authority.terrain().chunks.get(&IVec2::ZERO).unwrap()),
        chunk
    );
    assert_eq!(
        authority.lighting().chunks[&[0, 0]].shafts.as_ptr(),
        light_chunk
    );
    assert_eq!(authority.next_creature(), Some(10));
    assert!(
        authority
            .world
            .resource::<Identities>()
            .creatures
            .is_empty()
    );
    assert!(authority.world.resource::<Identities>().players.is_empty());
    assert!(authority.world.resource::<Population>().0.is_some());
    let population_address = std::ptr::from_ref(authority.population_state().as_ref().unwrap());
    let allocation_address = std::ptr::from_ref(authority.world.resource::<Allocation>());
    let first_random = authority
        .population_state()
        .as_ref()
        .unwrap()
        .respawn_random
        .state();
    for tick in 2..=90 {
        let time = 1. + tick as f64 * f64::from(DT);
        if tick == 45 {
            // Another birth path can allocate from this same counter between phases.
            authority.set_next_creature(Some(1000));
        }
        if tick == 90 {
            let population = authority.population_state_mut();
            let state = population.into_inner().as_mut().unwrap();
            state
                .chunks
                .get_mut(&[0, 0])
                .unwrap()
                .stored
                .push(descriptor("Cow_Brown", true));
            state.next[2] = time;
        }
        output = authority
            .population(
                Context {
                    frame: Frame {
                        tick,
                        game_time: time,
                        age: 100. + time,
                        ..Default::default()
                    },
                    rules: Rules {
                        seed: 42,
                        ..Default::default()
                    },
                    policy: Policy {
                        enabled: true,
                        living: false,
                        ..Default::default()
                    },
                },
                Batch {
                    players: (output.players).into(),
                    creatures: output.creatures.into(),
                },
            )
            .unwrap();
        assert!(output.events.error.is_none());
        assert_eq!(
            std::ptr::from_ref(authority.population_state().as_ref().unwrap()),
            population_address
        );
        assert_eq!(
            std::ptr::from_ref(authority.world.resource::<Allocation>()),
            allocation_address
        );
        assert_eq!(output.players[&1].view.inventory.slots.as_ptr(), inventory);
        if tick < 90 {
            assert_eq!(
                authority
                    .population_state()
                    .as_ref()
                    .unwrap()
                    .respawn_random
                    .state(),
                first_random
            );
            assert_eq!(
                authority.next_creature(),
                Some(if tick < 45 { 10 } else { 1000 })
            );
        } else {
            assert_eq!(output.events.born, vec![1000]);
            assert_eq!(authority.next_creature(), Some(1001));
            assert_ne!(
                authority
                    .population_state()
                    .as_ref()
                    .unwrap()
                    .respawn_random
                    .state(),
                first_random
            );
        }
    }
}

#[test]
fn ecs_population_replays_original_shared_queue_shuffles_density_and_same_frame_births() {
    let source: serde_json::Value = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../../../tests/fixtures/population-update24/reference.json.gz")[..],
    ))
    .unwrap();
    let mut cases = 0;
    let mut births = 0;
    for row in source["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["input"]["queues"] == true)
    {
        let mut app = fixture();
        let habitat: rules::Habitat = serde_json::from_value(row["habitat"].clone()).unwrap();
        assert_eq!(
            (habitat.y, habitat.top, habitat.under, habitat.light),
            (65, 64, 8, 15)
        );
        assert!(row["cameras"].as_array().unwrap().is_empty());
        // The source scene has a constant inland shore distance. This flat
        // terrain stays above every shore threshold for all sampled species.
        for x in -64..64 {
            let actual = rules::Habitat {
                shore: app.world().resource::<Terrain>().shore_distance(x, x),
                ..habitat
            };
            for kind in 0..58 {
                assert_eq!(rules::weight(kind, actual), rules::weight(kind, habitat));
            }
        }
        let mut lighting = sc_world::lighting::State {
            last_sky: Some(15),
            ..Default::default()
        };
        for x in -3..=3 {
            for z in -3..=3 {
                let key = IVec2::new(x, z);
                let mut chunk = sc_world::terrain::Chunk::empty();
                chunk
                    .climate
                    .fill((habitat.temperature as u8, habitat.humidity as u8));
                for cx in 0..16 {
                    for cz in 0..16 {
                        for y in 0..65 {
                            chunk.set(cx, y, cz, 8);
                        }
                    }
                }
                app.world_mut()
                    .resource_mut::<Terrain>()
                    .chunks
                    .insert(key, chunk);
                lighting.ensure(key.to_array());
                let light = lighting.chunks.get_mut(&key.to_array()).unwrap();
                light.phase = sc_world::lighting::Phase::Ready;
                light.light.fill(15);
                light.shafts.fill(sc_world::lighting::Shaft {
                    top: 64,
                    ..Default::default()
                });
            }
        }
        app.world_mut().insert_resource(LogicalLight(lighting));
        let input = &row["input"];
        app.world_mut().insert_resource(Frame {
            game_time: input["time"].as_f64().unwrap(),
            dt: input["dt"].as_f64().unwrap() as f32,
            age: 100.,
            tick: 1,
        });
        app.world_mut().insert_resource(Policy {
            enabled: true,
            season: input["season"].as_u64().unwrap() as u8,
            living: input["living"].as_bool().unwrap(),
            ..Default::default()
        });
        let state = app.world_mut().resource_mut::<Population>();
        let state = state.into_inner().0.as_mut().unwrap();
        state.random = Random::new(input["seed"].as_u64().unwrap() as u32);
        state.new_chunks = vec![[0, 0], [1, 0]];
        state.spawn_chunks = vec![[0, 0], [1, 0], [0, 0]];
        run(&mut app);
        let state = app.world().resource::<Population>().0.as_ref().unwrap();
        assert_eq!(
            state.random.state(),
            row["after"].as_u64().unwrap(),
            "input {input}"
        );
        assert_eq!(
            state.new_chunks,
            serde_json::from_value::<Vec<[i32; 2]>>(row["new"].clone()).unwrap()
        );
        assert_eq!(
            state.spawn_chunks,
            serde_json::from_value::<Vec<[i32; 2]>>(row["spawn"].clone()).unwrap()
        );
        let expected = row["added"].as_array().unwrap();
        let ids = &app.world().resource::<Events>().born;
        assert_eq!(ids.len(), expected.len(), "input {input}");
        for (&id, expected) in ids.iter().zip(expected) {
            let entity = app.world().resource::<Identities>().creatures[&id];
            let kind = app.world().get::<CreatureIdentity>(entity).unwrap();
            let position = app
                .world()
                .get::<PhysicalBody>(entity)
                .unwrap()
                .body
                .position;
            assert_eq!(kind.model, expected["template"].as_str().unwrap());
            assert_eq!(kind.constant_spawn, expected["constant"].as_bool().unwrap());
            assert_eq!(
                position.map(f32::to_bits),
                serde_json::from_value::<[f32; 3]>(expected["position"].clone())
                    .unwrap()
                    .map(f32::to_bits)
            );
        }
        cases += 1;
        births += ids.len();
    }
    assert_eq!((cases, births), (6, 10));
}

fn wolf_fixture() -> (App, u64) {
    let mut app = fixture();
    let wolf = 1;
    creature(&mut app, wolf, "Wolf_Gray", [0.5, 65., 0.5], true);
    let mut time = app.world_mut().resource_mut::<timeflow::WorldTime>();
    time.calendar.offset = 4.;
    time.calendar.mode = 2;
    assert_eq!(time.calendar.view(time.elapsed).moon, 0);
    (app, wolf)
}

#[test]
fn shapeshifting_does_not_replace_dead_or_despawning_residents() {
    let (mut app, id) = wolf_fixture();
    let world = app.world_mut();
    let entity = world.resource::<Identities>().creatures[&id];
    world.resource_mut::<Frame>().dt = 15.;
    update_shapeshifters(world, true).unwrap();
    world.resource_mut::<Frame>().age += 3.;
    world.get_mut::<Life>(entity).unwrap().health = 0.;
    update_shapeshifters(world, true).unwrap();
    let mut life = world.get_mut::<Life>(entity).unwrap();
    life.health = 1.;
    life.state.get_or_insert_default().despawn_time = Some(103.);
    update_shapeshifters(world, true).unwrap();
    assert_eq!(world.resource::<Identities>().creatures[&id], entity);
}

#[test]
fn shapeshifter_waits_only_on_eligible_nights_then_preserves_current_body_and_health() {
    let (mut app, id) = wolf_fixture();
    let world = app.world_mut();
    let entity = world.resource::<Identities>().creatures[&id];
    let remaining = |w: &World| match *w.get::<Shapeshifter>(entity).unwrap() {
        Shapeshifter::Waiting(t) => t,
        _ => panic!("unexpected transformation"),
    };
    let wait = remaining(world);
    assert!((3.0..=15.0).contains(&wait));
    world.resource_mut::<Frame>().dt = 1.;
    update_shapeshifters(world, false).unwrap();
    assert_eq!(remaining(world), wait);
    update_shapeshifters(world, true).unwrap();
    assert_eq!(remaining(world), wait - 1.);
    world.resource_mut::<timeflow::WorldTime>().calendar.offset += 1.;
    update_shapeshifters(world, true).unwrap();
    assert_eq!(remaining(world), wait - 1.);
    world.resource_mut::<timeflow::WorldTime>().calendar.offset -= 1.;
    world.resource_mut::<Frame>().dt = wait - 1.;
    update_shapeshifters(world, true).unwrap();
    world.resource_mut::<Frame>().age += 2.99;
    update_shapeshifters(world, true).unwrap();
    assert_eq!(
        world.get::<CreatureIdentity>(entity).unwrap().model,
        "Wolf_Gray"
    );
    world.get_mut::<Life>(entity).unwrap().health = 0.4;
    let mut physical = world.get_mut::<PhysicalBody>(entity).unwrap();
    physical.body.position = [2., 65., 1.];
    physical.body.velocity = [1., 0., 2.];
    world.resource_mut::<Frame>().age = 103.;
    update_shapeshifters(world, true).unwrap();
    let entity = world.resource::<Identities>().creatures[&id];
    assert_eq!(
        world.get::<CreatureIdentity>(entity).unwrap().model,
        "Werewolf"
    );
    assert_eq!(world.get::<Life>(entity).unwrap().health, 0.4);
    let body = &world.get::<PhysicalBody>(entity).unwrap().body;
    assert_eq!(body.position, [2., 65., 1.]);
    assert_eq!(body.velocity, [1., 0., 2.]);
    assert_eq!(
        world
            .get::<CreatureModel>(entity)
            .unwrap()
            .0
            .as_ref()
            .unwrap()
            .spawn_duration,
        0.5
    );
    world.resource_mut::<timeflow::WorldTime>().calendar.mode = 1;
    world.resource_mut::<Frame>().dt = 1.;
    let Shapeshifter::Waiting(before) = *world.get::<Shapeshifter>(entity).unwrap() else {
        panic!()
    };
    update_shapeshifters(world, true).unwrap();
    assert!(
        matches!(world.get::<Shapeshifter>(entity), Some(Shapeshifter::Waiting(t)) if *t == before - 2.)
    );
}

#[test]
fn disabling_supernatural_cancels_forward_shift_and_forces_night_reversion() {
    let (mut app, id) = wolf_fixture();
    let world = app.world_mut();
    world.resource_mut::<Frame>().dt = 15.;
    update_shapeshifters(world, true).unwrap();
    world.resource_mut::<Frame>().age += 3.;
    update_shapeshifters(world, false).unwrap();
    let entity = world.resource::<Identities>().creatures[&id];
    assert_eq!(
        world.get::<CreatureIdentity>(entity).unwrap().model,
        "Wolf_Gray"
    );
    update_shapeshifters(world, true).unwrap();
    world.resource_mut::<Frame>().age += 3.;
    update_shapeshifters(world, true).unwrap();
    let entity = world.resource::<Identities>().creatures[&id];
    assert_eq!(
        world.get::<CreatureIdentity>(entity).unwrap().model,
        "Werewolf"
    );
    world.resource_mut::<Frame>().dt = DT;
    update_shapeshifters(world, false).unwrap();
    world.resource_mut::<Frame>().age += 3.;
    update_shapeshifters(world, false).unwrap();
    let entity = world.resource::<Identities>().creatures[&id];
    assert_eq!(
        world.get::<CreatureIdentity>(entity).unwrap().model,
        "Wolf_Gray"
    );
}
