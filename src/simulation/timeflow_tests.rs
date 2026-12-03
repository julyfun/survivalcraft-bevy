use super::*;
fn fixture() -> App {
    crate::simulation::tests::fixture().0
}
fn player(app: &mut App, id: u64, active: bool, factor: f32, health: f32, online: bool) -> Entity {
    let (_, mut actor) = crate::simulation::tests::fixture();
    actor.view.id = id;
    actor.view.health = health;
    actor.input.active = active;
    actor.sleep = Some(crate::sleep::State {
        factor,
        ..Default::default()
    });
    spawn_player(app.world_mut(), actor, online).unwrap()
}
fn run(app: &mut App, operation: Operation) {
    app.world_mut().resource_mut::<Requests>().0.push(operation);
    app.world_mut().run_schedule(TimeStep);
    assert!(app.world().resource::<Events>().error.is_none());
}

#[test]
fn ecs_time_network_ticks_continue_when_all_players_pause_without_advancing_the_world() {
    let mut app = fixture();
    player(&mut app, 1, false, 0., 1., true);
    player(&mut app, 2, true, 0., 1., false);
    let random = app.world().resource::<WorldTime>().weather.random.state();
    for tick in 1..=20 {
        run(&mut app, Operation::Tick);
        run(&mut app, Operation::Activity);
        assert!(!app.world().resource::<Events>().active);
        assert_eq!(app.world().resource::<Frame>().tick, tick);
    }
    let state = app.world().resource::<WorldTime>();
    assert_eq!(state.elapsed, 0.);
    assert_eq!(state.calendar.game_time, 0.);
    assert_eq!(state.weather.random.state(), random);
}

#[test]
fn ecs_time_activity_and_aim_expiration_use_fresh_online_controllers_in_stable_order() {
    let mut app = fixture();
    for id in [4, 2] {
        let entity = player(&mut app, id, true, 0., 1., true);
        app.world_mut()
            .get_mut::<Controller>(entity)
            .unwrap()
            .last_input = 144;
        app.world_mut()
            .get_mut::<Actions>(entity)
            .unwrap()
            .weapon
            .binding = Some((0, 189));
    }
    app.world_mut().resource_mut::<Frame>().tick = 158;
    run(&mut app, Operation::Tick);
    assert!(app.world().resource::<Events>().expired.is_empty());
    run(&mut app, Operation::Activity);
    assert!(app.world().resource::<Events>().active);
    run(&mut app, Operation::Tick);
    assert_eq!(app.world().resource::<Events>().expired, vec![2, 4]);
    run(&mut app, Operation::Activity);
    assert!(!app.world().resource::<Events>().active);
}

#[test]
fn ecs_time_sleep_acceleration_requires_all_living_online_players_and_rechecks_after_waking() {
    let mut app = fixture();
    let first = player(&mut app, 1, true, 1., 1., true);
    let second = player(&mut app, 2, false, 0., 1., true);
    player(&mut app, 3, true, 0., 1., false);
    run(&mut app, Operation::Next { completed: 0 });
    assert_eq!(app.world().resource::<WorldTime>().policy.updates, 1);
    app.world_mut().get_mut::<Life>(second).unwrap().health = 0.;
    run(&mut app, Operation::Next { completed: 0 });
    assert_eq!(app.world().resource::<Frame>().dt, DT);
    assert_eq!(app.world().resource::<WorldTime>().policy.updates, 20);
    assert_eq!(
        update_budget(&app.world().resource::<WorldTime>().policy),
        40
    );
    run(&mut app, Operation::Next { completed: 1 });
    assert_eq!(app.world().resource::<Frame>().dt, 0.05);
    app.world_mut()
        .get_mut::<Conditions>(first)
        .unwrap()
        .sleep
        .as_mut()
        .unwrap()
        .factor = 0.;
    run(&mut app, Operation::Next { completed: 2 });
    assert!(app.world().resource::<Events>().simulate);
    assert_eq!(app.world().resource::<Frame>().dt, 0.05); // Original policy changes dt one update later.
    assert_eq!(app.world().resource::<WorldTime>().policy.updates, 1);
    run(&mut app, Operation::Next { completed: 3 });
    assert!(!app.world().resource::<Events>().simulate);
    run(&mut app, Operation::Next { completed: 0 });
    assert_eq!(app.world().resource::<Frame>().dt, DT);
}

#[test]
fn ecs_time_climate_preserves_the_lightning_rng_boundary_and_session_clocks() {
    let mut app = fixture();
    let mut calendar = crate::calendar::State::default();
    let mut weather = crate::weather::State::new(71);
    app.world_mut().resource_mut::<WorldTime>().weather = weather.clone();
    app.world_mut().resource_mut::<Frame>().dt = 0.2;
    let mut elapsed = 0.;
    for tick in 0..400 {
        elapsed += f64::from(0.2f32);
        calendar.advance(0.2);
        let view = calendar.view(elapsed);
        weather.update_precipitation(elapsed, 0.2, view.season);
        run(&mut app, Operation::PrepareEnvironment);
        assert_eq!(
            app.world().resource::<Events>().environment.as_ref(),
            Some(&view)
        );
        // Natural strike selection consumes this same stream before fog scheduling.
        if tick % 3 == 0 {
            assert_eq!(
                app.world_mut()
                    .resource_mut::<WorldTime>()
                    .weather
                    .random
                    .integer(),
                weather.random.integer()
            );
        }
        weather.update_fog(elapsed, 0.2, view.season);
        run(
            &mut app,
            Operation::FinishEnvironment {
                season: view.season,
            },
        );
        let state = app.world().resource::<WorldTime>();
        assert_eq!(
            serde_json::to_value(&state.weather).unwrap(),
            serde_json::to_value(&weather).unwrap()
        );
        assert_eq!(state.weather.view(), weather.view());
        assert_eq!(state.elapsed, elapsed);
        assert_eq!(state.calendar.game_time, calendar.game_time);
        assert_eq!(
            app.world().resource::<Frame>().game_time,
            calendar.game_time
        );
    }
}

#[test]
fn ecs_time_period_changes_preserve_cached_season_boundaries_and_do_not_advance_weather() {
    let mut app = fixture();
    // Original starts stay cached until load.
    let mut reference = crate::calendar::State {
        year: 0.75,
        ..Default::default()
    };
    app.world_mut().resource_mut::<WorldTime>().calendar = reference.clone();
    app.world_mut().resource_mut::<WorldTime>().elapsed = 450.;
    let random = app.world().resource::<WorldTime>().weather.random.state();
    for _ in 0..16 {
        let expected = reference.next_period(450.);
        run(&mut app, Operation::CyclePeriod);
        assert_eq!(app.world().resource::<Events>().period, Some(expected));
        let state = app.world().resource::<WorldTime>();
        assert_eq!(state.calendar.view(450.), reference.view(450.));
        assert_eq!(state.weather.random.state(), random);
        assert_eq!(state.calendar.game_time, 0.);
    }
}

#[test]
fn ecs_time_invalid_clocks_preserve_weather_rng_calendar_and_queued_operations() {
    let mut app = fixture();
    app.world_mut().resource_mut::<WorldTime>().elapsed = f64::NAN;
    let calendar = serde_json::to_value(&app.world().resource::<WorldTime>().calendar).unwrap();
    let weather = serde_json::to_value(&app.world().resource::<WorldTime>().weather).unwrap();
    app.world_mut()
        .resource_mut::<Requests>()
        .0
        .push(Operation::PrepareEnvironment);
    app.world_mut().run_schedule(TimeStep);
    assert!(app.world().resource::<Events>().error.is_some());
    assert_eq!(app.world().resource::<Requests>().0.len(), 1);
    assert_eq!(
        serde_json::to_value(&app.world().resource::<WorldTime>().calendar).unwrap(),
        calendar
    );
    assert_eq!(
        serde_json::to_value(&app.world().resource::<WorldTime>().weather).unwrap(),
        weather
    );
}

#[test]
fn ecs_time_tick_exhaustion_does_not_wrap_or_advance_world_time() {
    let mut app = fixture();
    app.world_mut().resource_mut::<Frame>().tick = u64::MAX;
    app.world_mut()
        .resource_mut::<Requests>()
        .0
        .push(Operation::Tick);
    app.world_mut().run_schedule(TimeStep);
    assert!(app.world().resource::<Events>().error.is_some());
    assert_eq!(app.world().resource::<Frame>().tick, u64::MAX);
    assert_eq!(app.world().resource::<WorldTime>().elapsed, 0.);
}

#[test]
fn time_adapter_moves_actual_players_without_initializing_bodies_or_replacing_inventory() {
    let (_, mut actor) = crate::simulation::tests::fixture();
    actor.body = None;
    actor.input.active = true;
    let inventory = actor.view.inventory.slots.as_ptr();
    let mut authority = AuthorityWorld::new().unwrap();
    let output = authority
        .timeflow(Batch {
            frame: Frame::default(),
            operation: Operation::Activity,
            players: BTreeMap::from([(1, actor)]),
        })
        .unwrap();
    assert!(output.events.active);
    assert!(output.events.error.is_none());
    assert!(output.players[&1].body.is_none());
    assert_eq!(output.players[&1].view.inventory.slots.as_ptr(), inventory);
    assert!(authority.world.resource::<Identities>().players.is_empty());
}

#[test]
fn climate_and_storm_resources_survive_interleaved_authority_phases() {
    let mut authority = AuthorityWorld::new().unwrap();
    authority.time_mut().elapsed = 450.;
    authority.time_mut().calendar.game_time = 2.;
    authority.time_mut().policy.factor = 1.5;
    authority.time_mut().weather = crate::weather::State::new(71);
    authority.time_mut().weather.manual_precipitation_start(0.);
    authority.time_mut().weather.manual_fog_start(0.);
    authority.storm_mut().living = false;
    authority
        .storm_mut()
        .make(crate::lightning::Context {
            time: 2.,
            target: [0., 65., 0.],
            manual: false,
            listener_distance: 1.,
            bodies: &[],
            leaves: true,
            value: 0,
        })
        .unwrap();
    let time_address = std::ptr::from_ref(authority.time());
    let storm_address = std::ptr::from_ref(authority.storm());
    let mut calendar = authority.time().calendar.clone();
    let mut weather = authority.time().weather.clone();
    let mut storm = authority.storm().clone();
    let mut elapsed = authority.time().elapsed;
    let mut terrain = Terrain::new(0, true);
    let mut catalog = crate::simulation::tests::fixture()
        .0
        .world_mut()
        .remove_resource::<Catalog>()
        .unwrap();
    let mut spatial = crate::body_space::BodySpace::default();
    let mut frame = Frame {
        dt: 0.2,
        ..Default::default()
    };
    for tick in 1..=180 {
        let output = authority
            .timeflow(Batch {
                frame,
                operation: Operation::Tick,
                players: BTreeMap::new(),
            })
            .unwrap();
        assert!(output.events.error.is_none());
        assert_eq!(output.frame.tick, tick);
        frame = output.frame;
        elapsed += f64::from(frame.dt);
        calendar.advance(frame.dt);
        let environment = calendar.view(elapsed);
        weather.update_precipitation(elapsed, frame.dt, environment.season);
        let output = authority
            .timeflow(Batch {
                frame,
                operation: Operation::PrepareEnvironment,
                players: BTreeMap::new(),
            })
            .unwrap();
        assert_eq!(output.events.environment.as_ref(), Some(&environment));
        frame = output.frame;

        // The shared stream can be consumed between precipitation and fog.
        assert_eq!(
            authority.time_mut().weather.random.integer(),
            weather.random.integer()
        );
        storm.finish_frame(frame.game_time, frame.dt);
        let output = authority
            .storms(
                storms::Context {
                    terrain: &mut terrain,
                    catalog: &mut catalog,
                    spatial: &mut spatial,
                    rules: Rules::default(),
                    frame: Frame { ..frame },
                },
                storms::Batch {
                    operation: storms::Operation::Finish,
                    saved: ignition::Saved::default(),
                    players: BTreeMap::new(),
                    creatures: Vec::new(),
                },
            )
            .unwrap();
        assert!(output.events.error.is_none());
        weather.update_fog(elapsed, frame.dt, environment.season);
        let output = authority
            .timeflow(Batch {
                frame,
                operation: Operation::FinishEnvironment {
                    season: environment.season,
                },
                players: BTreeMap::new(),
            })
            .unwrap();
        assert!(output.events.error.is_none());
        frame = output.frame;
        assert_eq!(std::ptr::from_ref(authority.time()), time_address);
        assert_eq!(std::ptr::from_ref(authority.storm()), storm_address);
        assert_eq!(authority.time().elapsed, elapsed);
        assert_eq!(authority.time().calendar.game_time, calendar.game_time);
        assert_eq!(authority.time().policy.factor, 1.5);
        assert_eq!(authority.time().weather.view(), weather.view());
        assert_eq!(
            authority.time().weather.random.state(),
            weather.random.state()
        );
        assert_eq!(authority.storm().shown, storm.shown);
        assert_eq!(authority.storm().active, storm.active);
        assert_eq!(authority.storm().random.state(), storm.random.state());
        assert_eq!(authority.storm().next, storm.next);
        assert_eq!(authority.storm().last, storm.last);
    }
}
