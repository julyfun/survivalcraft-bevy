use super::*;
use sc_world::on_fire;
const TARGET: IVec3 = IVec3::new(4, 65, 4);
fn seed(terrain: &Terrain) -> u32 {
    let mut chunks: Vec<_> = terrain
        .chunks
        .keys()
        .map(|k| (k.to_array(), true))
        .collect();
    chunks.sort_by_key(|(key, _)| *key);
    (0..200_000)
        .find(|&seed| {
            lightning::select(
                &mut sc_core::noise::Random::new(seed),
                1.,
                1.,
                2.,
                DT,
                &chunks,
                |x, z| terrain.top_height(x, z),
            ) == Some(TARGET.as_vec3().to_array())
        })
        .unwrap()
}
fn fixture() -> App {
    let (mut app, _) = crate::simulation::tests::fixture();
    app.world_mut().resource_mut::<Terrain>().edit(TARGET, 15);
    let seed = seed(app.world().resource::<Terrain>());
    let mut weather = sc_world::weather::State::new(seed);
    weather.precipitation = 1.;
    weather.lightning = 1.;
    app.world_mut()
        .resource_mut::<timeflow::WorldTime>()
        .weather = weather;
    app.world_mut().resource_mut::<Storm>().0 = lightning::State::new(71);
    app.world_mut().insert_resource(Frame {
        game_time: 2.,
        age: 2.,
        ..Default::default()
    });
    app.world_mut().resource_mut::<Rules>().seed = 42;
    app
}
fn player(app: &mut App, id: u64, feet: [f32; 3], online: bool) -> Entity {
    let (_, mut actor) = crate::simulation::tests::fixture();
    actor.view.id = id;
    actor.view.position = (Vec3::from_array(feet) + Vec3::Y * sc_world::locomotion::EYE).to_array();
    actor.body = None;
    spawn_player(app.world_mut(), actor, online).unwrap()
}
fn run(app: &mut App, operation: Operation) {
    app.world_mut().insert_resource(operation);
    app.world_mut().run_schedule(StormStep);
    assert!(app.world().resource::<Events>().error.is_none());
}

#[test]
fn manual_lightning_samples_with_replacement_and_keeps_first_highest() {
    let mut samples = Vec::new();
    let target = lightning::select_manual(
        &mut sc_core::noise::Random::new(42),
        Vec3::new(-0.2, 80., 0.5),
        Vec3::new(-0.6, 0.8, 0.),
        |x, z| {
            samples.push((x, z));
            if samples.len() == 1 { 50 } else { 80 }
        },
    );
    assert_eq!(samples.len(), 300);
    assert_eq!(samples[0], (-16, 7));
    assert_eq!(samples[299], (-22, 7));
    assert!(samples.iter().all(|(x, z)| (-28..=-12).contains(x) && (-8..=8).contains(z)));
    assert_eq!(target, [-14., 80., 2.]);
}

#[test]
fn manual_lightning_ignores_weather_and_leaves_but_shares_the_storm_cooldown() {
    let mut app = fixture();
    let entity = player(&mut app, 1, [4.5, 65., 4.5], true);
    app.world_mut().resource_mut::<Terrain>().edit(TARGET - IVec3::Y, 12);
    let mut time = app.world_mut().resource_mut::<timeflow::WorldTime>();
    time.weather = sc_world::weather::State::new(42);
    time.weather.enabled = false;
    let manual = Operation::Manual {
        eye: Vec3::new(0.5, 66., 29.5),
        forward: Vec3::NEG_Z,
    };
    run(&mut app, manual);
    let outcome = app.world().resource::<Events>().outcome.as_ref().unwrap();
    assert_eq!(outcome.view.position, TARGET.as_vec3().to_array());
    assert!(outcome.pressure.is_some());
    assert_eq!(outcome.burns.len(), 1);
    app.world_mut().resource_mut::<Frame>().dt = 1.;
    run(&mut app, Operation::Finish);
    assert!(app.world().resource::<Storm>().0.active.is_none());
    app.world_mut().resource_mut::<Frame>().game_time = 3.;
    run(&mut app, manual);
    assert!(app.world().resource::<Events>().outcome.is_none());
    assert_eq!(app.world().get::<CharacterValues>(entity).unwrap().lightning_strikes, 1);
    app.world_mut().resource_mut::<Frame>().game_time = 3.01;
    run(&mut app, manual);
    assert_eq!(app.world().resource::<Events>().outcome.as_ref().unwrap().view.id, 2);
}

#[test]
fn ecs_storm_outcomes_follow_original_rng_broad_phase_statistics_and_exact_burn_tests() {
    let mut app = fixture();
    let first = player(&mut app, 1, [4.5, 65., 4.5], true);
    let second = player(&mut app, 2, [4.5, 63., 4.5], true);
    let third = player(&mut app, 3, [7.9, 65., 7.9], true);
    let offline = player(&mut app, 4, [4.5, 65., 4.5], false);
    let bodies = [
        lightning::Body {
            id: 2,
            position: [4.5, 65., 4.5],
            fire: true,
            player: true,
        },
        lightning::Body {
            id: 4,
            position: [4.5, 63., 4.5],
            fire: true,
            player: true,
        },
        lightning::Body {
            id: 6,
            position: [7.9, 65., 7.9],
            fire: true,
            player: true,
        },
    ];
    let listeners =
        [first, second, third].map(|e| app.world().get::<PlayerProjection>(e).unwrap().0.position);
    let mut reference = lightning::State::new(71);
    let expected = reference
        .make(lightning::Context {
            time: 2.,
            target: TARGET.as_vec3().to_array(),
            manual: false,
            listener_distance: lightning::listener_distance(TARGET.as_vec3().to_array(), listeners),
            bodies: &bodies,
            leaves: false,
            value: 15,
        })
        .unwrap();
    run(&mut app, Operation::Sample);
    let actual = app.world().resource::<Events>().outcome.as_ref().unwrap();
    assert_eq!(actual.view, expected.view);
    assert_eq!(actual.burns, expected.burns);
    assert_eq!(actual.stats, expected.stats);
    assert_eq!(actual.pressure, expected.pressure);
    assert!(actual.debris);
    assert_eq!(
        app.world().resource::<Storm>().0.random.state(),
        reference.random.state()
    );
    assert!(
        app.world()
            .get::<ignition::BodyFire>(first)
            .unwrap()
            .0
            .duration
            >= 12.
    );
    assert!(app.world().get::<ignition::BodyFire>(second).is_none());
    assert!(app.world().get::<ignition::BodyFire>(third).is_none());
    for e in [first, second, third] {
        assert_eq!(
            app.world()
                .get::<CharacterValues>(e)
                .unwrap()
                .lightning_strikes,
            1
        );
    }
    assert_eq!(
        app.world()
            .get::<CharacterValues>(offline)
            .unwrap()
            .lightning_strikes,
        0
    );
    let (actor, _) = take_player(app.world_mut(), 1).unwrap();
    assert_eq!(actor.view.lightning_strikes, 1);
}

#[test]
fn ecs_storm_leaf_cover_suppresses_pressure_and_static_mode_keeps_visual_only_outcomes() {
    for (leaves, living) in [(true, true), (false, false)] {
        let mut app = fixture();
        let entity = player(&mut app, 1, [4.5, 65., 4.5], true);
        if leaves {
            app.world_mut()
                .resource_mut::<Terrain>()
                .edit(TARGET + IVec3::X, 12);
        }
        app.world_mut().resource_mut::<Storm>().0.living = living;
        run(&mut app, Operation::Sample);
        let outcome = app.world().resource::<Events>().outcome.as_ref().unwrap();
        assert_eq!(outcome.pressure, None);
        assert_eq!(outcome.debris, living);
        assert_eq!(!outcome.burns.is_empty(), living);
        assert_eq!(
            app.world().get::<ignition::BodyFire>(entity).is_some(),
            living
        );
        assert_eq!(
            app.world()
                .get::<CharacterValues>(entity)
                .unwrap()
                .lightning_strikes,
            u64::from(living)
        );
    }
}

#[test]
fn ecs_storms_keep_first_attacker_and_stronger_saved_fire_without_activating_offline_players() {
    let mut app = fixture();
    let entity = player(&mut app, 1, [4.5, 65., 4.5], true);
    let mut fire = on_fire::State::new(17);
    fire.set(Some(88), 20.);
    let random = fire.random.state();
    app.world_mut()
        .resource_mut::<ignition::Saved>()
        .states
        .insert(2, fire);
    app.world_mut()
        .resource_mut::<ignition::Saved>()
        .states
        .insert(18, on_fire::State::load_duration(19, 7.));
    run(&mut app, Operation::Sample);
    let fire = &app.world().get::<ignition::BodyFire>(entity).unwrap().0;
    assert_eq!(fire.duration, 20.);
    assert_eq!(fire.attacker, Some(88));
    assert_eq!(fire.random.state(), random);
    assert!(
        !app.world()
            .resource::<ignition::Saved>()
            .states
            .contains_key(&2)
    );
    assert_eq!(
        app.world().resource::<ignition::Saved>().states[&18].duration,
        7.
    );
}

#[test]
fn ecs_storms_still_sample_weather_and_prepare_bodies_when_an_active_flash_rejects_a_new_strike() {
    let mut app = fixture();
    let entity = player(&mut app, 1, [4.5, 65., 4.5], true);
    app.world_mut().resource_mut::<Storm>().0.active = Some(lightning::View {
        id: 1,
        position: [0., 65., 0.],
        brightness: 1.,
        started: 1.5,
        visual_seed: 0,
        pitch: None,
    });
    let weather = app
        .world()
        .resource::<timeflow::WorldTime>()
        .weather
        .random
        .state();
    let storm = app.world().resource::<Storm>().0.random.state();
    run(&mut app, Operation::Sample);
    assert!(app.world().resource::<Events>().prepared);
    assert!(app.world().resource::<Events>().outcome.is_none());
    assert_ne!(
        app.world()
            .resource::<timeflow::WorldTime>()
            .weather
            .random
            .state(),
        weather
    );
    assert_eq!(app.world().resource::<Storm>().0.random.state(), storm);
    assert!(app.world().get::<BodyPending>(entity).is_none());
    assert_eq!(
        app.world()
            .get::<CharacterValues>(entity)
            .unwrap()
            .lightning_strikes,
        0
    );
}

#[test]
fn ecs_storms_require_full_rain_and_the_simulation_cadence_without_generating_chunks_or_bodies() {
    for full_rain in [false, true] {
        let mut app = fixture();
        let entity = player(&mut app, 1, [4.5, 65., 4.5], true);
        if full_rain {
            app.world_mut().resource_mut::<Frame>().game_time = 2.1;
        } else {
            app.world_mut()
                .resource_mut::<timeflow::WorldTime>()
                .weather
                .precipitation = 0.99;
        }
        let random = app
            .world()
            .resource::<timeflow::WorldTime>()
            .weather
            .random
            .state();
        let count = app.world().resource::<Terrain>().chunks.len();
        run(&mut app, Operation::Sample);
        assert!(app.world().resource::<Events>().outcome.is_none());
        assert!(!app.world().resource::<Events>().prepared);
        assert_eq!(
            app.world()
                .resource::<timeflow::WorldTime>()
                .weather
                .random
                .state(),
            random
        );
        assert_eq!(app.world().resource::<Terrain>().chunks.len(), count);
        assert!(app.world().get::<BodyPending>(entity).is_some());
    }
}

#[test]
fn ecs_storms_outer_frame_decay_preserves_the_pre_decay_replication_view_and_rng() {
    let mut app = fixture();
    let mut reference = lightning::State::new(71);
    reference.active = Some(lightning::View {
        id: 1,
        position: [0., 65., 0.],
        brightness: 1.,
        started: 1.5,
        visual_seed: 42,
        pitch: Some(0.1),
    });
    app.world_mut().resource_mut::<Storm>().0 = reference.clone();
    let weather = app
        .world()
        .resource::<timeflow::WorldTime>()
        .weather
        .random
        .state();
    reference.synchronize_view();
    run(&mut app, Operation::Synchronize);
    assert_eq!(app.world().resource::<Storm>().0.shown, reference.shown);
    reference.finish_frame(2., DT);
    run(&mut app, Operation::Finish);
    let actual = &app.world().resource::<Storm>().0;
    assert_eq!(actual.active, reference.active);
    assert_eq!(actual.shown, reference.shown);
    assert_eq!(actual.random.state(), reference.random.state());
    assert_eq!(
        app.world()
            .resource::<timeflow::WorldTime>()
            .weather
            .random
            .state(),
        weather
    );
}

#[test]
fn ecs_storms_invalid_clock_does_not_consume_rng_prepare_bodies_or_mutate_statistics() {
    let mut app = fixture();
    let entity = player(&mut app, 1, [4.5, 65., 4.5], true);
    let weather = app
        .world()
        .resource::<timeflow::WorldTime>()
        .weather
        .random
        .state();
    let storm = app.world().resource::<Storm>().0.random.state();
    app.world_mut().resource_mut::<Frame>().dt = f32::NAN;
    app.world_mut().run_schedule(StormStep);
    assert!(app.world().resource::<Events>().error.is_some());
    assert!(app.world().get::<BodyPending>(entity).is_some());
    assert_eq!(
        app.world()
            .get::<CharacterValues>(entity)
            .unwrap()
            .lightning_strikes,
        0
    );
    assert_eq!(app.world().resource::<Storm>().0.random.state(), storm);
    assert_eq!(
        app.world()
            .resource::<timeflow::WorldTime>()
            .weather
            .random
            .state(),
        weather
    );
}

#[test]
fn storms_adapter_moves_actual_entities_and_keeps_storage_and_offline_fire_records() {
    let mut app = fixture();
    let terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let catalog = app.world_mut().remove_resource::<Catalog>().unwrap();
    let weather = app
        .world_mut()
        .resource_mut::<timeflow::WorldTime>()
        .weather
        .clone();
    let (_, mut actor) = crate::simulation::tests::fixture();
    actor.view.position = [4.5, 65. + sc_world::locomotion::EYE, 4.5];
    actor.body = None;
    let pointer = actor.view.inventory.slots.as_ptr();
    let chunk = std::ptr::from_ref(terrain.chunks.get(&IVec2::ZERO).unwrap());
    let mut authority = AuthorityWorld::new().unwrap();
    authority.set_terrain(terrain);
    authority.set_catalog(catalog);
    authority.time_mut().weather = weather;
    *authority.storm_mut() = lightning::State::new(71);
    let mut saved = ignition::Saved::default();
    saved
        .states
        .insert(18, on_fire::State::load_duration(19, 7.));
    authority.restore_body_fire(saved);
    let output = authority
        .storms(
            Context {
                frame: Frame {
                    game_time: 2.,
                    age: 2.,
                    ..Default::default()
                },
                rules: Rules {
                    seed: 42,
                    ..Default::default()
                },
            },
            Batch {
                operation: Operation::Sample,
                players: (BTreeMap::from([(1, actor)])).into(),
                creatures: Vec::new().into(),
            },
        )
        .unwrap();
    assert!(output.events.error.is_none());
    assert!(output.events.outcome.is_some());
    assert!(output.players[&1].body.is_some());
    assert_eq!(output.players[&1].view.lightning_strikes, 1);
    assert_eq!(output.players[&1].view.inventory.slots.as_ptr(), pointer);
    assert_eq!(
        std::ptr::from_ref(authority.terrain().chunks.get(&IVec2::ZERO).unwrap()),
        chunk
    );
    assert!(output.saved.states[&2].duration >= 12.);
    assert_eq!(output.saved.states[&18].duration, 7.);
    assert!(authority.world.resource::<Identities>().players.is_empty());
    assert_eq!(
        authority.world.resource::<ignition::Saved>().states.len(),
        1
    );
}
