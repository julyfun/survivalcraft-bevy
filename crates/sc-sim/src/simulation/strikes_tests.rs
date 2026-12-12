use super::*;
use crate::simulation::tests::{fixture, model_creature};

fn request(target: BodyId, source: BodyId, power: f32) -> Request {
    Request {
        target,
        source: Some(Source {
            id: source,
            mass: 75.,
            name: "Player".into(),
            verbs: vec!["killed".into()],
        }),
        power,
        direction: Vec3::NEG_Z,
        melee: true,
        experience: true,
    }
}
fn run(app: &mut App, request: Request) -> Report {
    app.world_mut().resource_mut::<Requests>().0.push(request);
    app.world_mut().run_schedule(StrikeStep);
    app.world_mut()
        .resource_mut::<Events>()
        .results
        .pop()
        .unwrap()
        .unwrap()
        .unwrap()
}

#[test]
fn ecs_strikes_match_scalar_damage_impulse_death_cause_and_experience_random() {
    let (mut app, _) = fixture();
    let mut creature = model_creature(7, "Cow_Brown", [3., 65., 0.5]);
    creature.view.health = 0.05;
    creature.body.as_mut().unwrap().total_impulse = [0.1, 0.2, 0.3];
    let entity = spawn_creature(app.world_mut(), creature).unwrap();
    let resilience = app
        .world()
        .resource::<sc_world::health::Profiles>()
        .get("Cow_Brown")
        .attack;
    let mass = app
        .world()
        .get::<PhysicalBody>(entity)
        .unwrap()
        .body
        .profile
        .mass;
    let mut shared = kernel::Shared::new(42);
    shared.random = sc_core::noise::Random::new(100);
    shared.particles = sc_core::noise::Random::new(123);
    app.world_mut().resource_mut::<State>().0 = Some(shared.clone());
    app.world_mut().resource_mut::<Rules>().seed = 42;
    app.world_mut().resource_mut::<Frame>().tick = 55;
    let mut expected = kernel::Target {
        health: 0.05,
        invulnerable: false,
        resilience,
        mass,
        impulse: Vec3::new(0.1, 0.2, 0.3),
        stun: 0.,
        cause: None,
    };
    let verbs = vec!["killed".into()];
    let power = resilience * 0.1;
    let outcome = kernel::attack(
        &mut shared.random,
        &mut expected,
        &kernel::Strike {
            power,
            melee: true,
            direction: Vec3::NEG_Z,
            attacker: Some(kernel::Attacker {
                mass: 75.,
                name: "Player",
                verbs: &verbs,
            }),
            friendly_disabled: false,
        },
    );
    let mut xp_random = sc_core::noise::Random::new(42 ^ 15 ^ 55 ^ 0x44454144);
    let velocities = kernel::experience(&mut xp_random, resilience);
    let mut projection = app
        .world_mut()
        .get_mut::<CreatureProjection>(entity)
        .unwrap();
    projection.0.position = [999.; 3];
    let report = run(
        &mut app,
        request(BodyId::Creature(7), BodyId::Player(2), power),
    );
    assert!(!report.blocked);
    assert_eq!(report.outcome.damage, outcome.damage);
    assert_eq!(report.outcome.knockback, outcome.knockback);
    assert_eq!(report.outcome.body_pitch, outcome.body_pitch);
    assert!(report.outcome.killed && report.outcome.attacked);
    assert_eq!(report.position, [3., 65., 0.5]);
    assert_eq!(report.experience, velocities);
    let life = app.world().get::<Life>(entity).unwrap();
    assert_eq!(life.health, expected.health);
    assert_eq!(life.state.as_ref().unwrap().last, 0.05);
    assert_eq!(
        life.state.as_ref().unwrap().cause,
        expected.cause.as_deref().unwrap()
    );
    assert_eq!(
        life.state
            .as_ref()
            .unwrap()
            .drop_random
            .as_ref()
            .unwrap()
            .state(),
        xp_random.state()
    );
    let actual = &app.world().get::<PhysicalBody>(entity).unwrap().body;
    assert_eq!(actual.total_impulse, expected.impulse.to_array());
    assert_eq!(actual.stun_time, expected.stun);
    let actual_random = app.world().resource::<State>().0.as_ref().unwrap();
    assert_eq!(actual_random.random.state(), shared.random.state());
    assert_eq!(actual_random.particles.state(), shared.particles.state());
    let second = run(
        &mut app,
        request(BodyId::Creature(7), BodyId::Player(2), power),
    );
    assert!(!second.outcome.killed);
    assert!(second.experience.is_empty());
    assert_eq!(
        app.world()
            .get::<Life>(entity)
            .unwrap()
            .state
            .as_ref()
            .unwrap()
            .drop_random
            .as_ref()
            .unwrap()
            .state(),
        xp_random.state()
    );
}

#[test]
fn ecs_strikes_player_action_phase_keeps_original_creature_model_timing() {
    let (mut app, _) = fixture();
    let mut creature = model_creature(7, "Cow_Brown", [3., 65., 0.5]);
    creature.view.health = 0.05;
    let entity = spawn_creature(app.world_mut(), creature).unwrap();
    let resilience = app
        .world()
        .resource::<sc_world::health::Profiles>()
        .get("Cow_Brown")
        .attack;
    let mut hit = request(BodyId::Creature(7), BodyId::Player(2), resilience * 2.);
    hit.experience = false;
    app.world_mut().resource_mut::<Requests>().0.push(hit);
    app.world_mut().run_schedule(AuthorityStep);
    assert_eq!(app.world().get::<Life>(entity).unwrap().health, 0.);
    let model = app
        .world()
        .get::<CreatureModel>(entity)
        .unwrap()
        .0
        .as_ref()
        .unwrap();
    assert_eq!(
        model.view.death, 0.,
        "Player hits must follow this frame's model update"
    );
    assert_eq!(
        crate::simulation::entities::creature_snapshot(app.world(), entity)
            .unwrap()
            .view
            .health,
        0.
    );
    let mut frame = app.world_mut().resource_mut::<Frame>();
    frame.age += f64::from(frame.dt);
    frame.game_time += f64::from(frame.dt);
    frame.tick += 1;
    app.world_mut().run_schedule(AuthorityStep);
    assert!(
        app.world()
            .get::<CreatureModel>(entity)
            .unwrap()
            .0
            .as_ref()
            .unwrap()
            .view
            .death
            > 0.
    );
}

#[test]
fn ecs_strikes_disabled_pvp_leaves_armor_sleep_life_and_random_untouched() {
    for global in [false, true] {
        let (mut app, mut actor) = fixture();
        let mut sleep = sc_world::sleep::State::default();
        sleep.sleep(10., true, &mut actor.sleep_statistics);
        actor.sleep = Some(sleep);
        actor.fatigue = Some(sc_world::sleep::Fatigue::new(0.5));
        let clothing = serde_json::to_value(&actor.clothing).unwrap();
        let life = serde_json::to_value(&actor.life).unwrap();
        let entity = spawn_player(app.world_mut(), actor, true).unwrap();
        let mut shared = kernel::Shared::new(42);
        shared.friendly_fire = global;
        app.world_mut().resource_mut::<State>().0 = Some(shared.clone());
        app.world_mut().resource_mut::<Policy>().friendly_fire = !global;
        let report = run(&mut app, request(BodyId::Player(1), BodyId::Player(2), 20.));
        assert!(report.blocked);
        assert_eq!(report.health, 1.);
        assert_eq!(report.outcome.damage, 0.);
        assert!(!report.outcome.killed && !report.outcome.attacked);
        assert!(report.clothing.is_none() && report.experience.is_empty());
        assert_eq!(
            serde_json::to_value(&app.world().get::<Equipment>(entity).unwrap().clothing).unwrap(),
            clothing
        );
        assert_eq!(
            serde_json::to_value(&app.world().get::<Life>(entity).unwrap().state).unwrap(),
            life
        );
        assert!(
            app.world()
                .get::<Conditions>(entity)
                .unwrap()
                .sleep
                .as_ref()
                .unwrap()
                .sleeping()
        );
        assert!(
            app.world()
                .get::<Conditions>(entity)
                .unwrap()
                .fatigue
                .as_ref()
                .unwrap()
                .last_attack
                .is_none()
        );
        let after = app.world().resource::<State>().0.as_ref().unwrap();
        assert_eq!(
            serde_json::to_value(after).unwrap(),
            serde_json::to_value(shared).unwrap()
        );
    }
}

#[test]
fn ecs_strikes_share_armor_arithmetic_and_only_wake_vulnerable_players() {
    for survival in [true, false] {
        let (mut app, mut actor) = fixture();
        let mut clothing = sc_world::clothing::State::new(42);
        for slot in 0..4 {
            let garment = sc_world::clothing::garments()
                .iter()
                .find(|g| g.slot == slot && g.armor > 0.)
                .unwrap();
            clothing.set(slot, vec![203 | (garment.index << 14)]);
        }
        assert!(clothing.valid());
        actor.clothing = Some(clothing);
        actor.metabolism = None;
        actor.fatigue = Some(sc_world::sleep::Fatigue::new(0.5));
        let mut sleep = sc_world::sleep::State::default();
        sleep.sleep(10., true, &mut actor.sleep_statistics);
        actor.sleep = Some(sleep);
        let entity = spawn_player(app.world_mut(), actor, true).unwrap();
        app.world_mut().resource_mut::<Rules>().survival = survival;
        app.world_mut().resource_mut::<Frame>().game_time = 50.;
        let mut equipment = app.world().get::<Equipment>(entity).unwrap().clone();
        let (remaining, effects) = equipment.clothing.as_mut().unwrap().armor(8., !survival);
        equipment.clothes = equipment.clothing.as_ref().unwrap().into();
        let factor = app
            .world()
            .get::<Conditions>(entity)
            .unwrap()
            .level_factors(
                app.world().get::<CharacterValues>(entity).unwrap(),
                &equipment,
                app.world().get::<Metabolism>(entity).unwrap(),
                2,
            )
            .resilience;
        let resilience = app
            .world()
            .resource::<sc_world::health::Profiles>()
            .get("Player")
            .attack;
        let mut expected = kernel::Target {
            health: 1.,
            invulnerable: !survival,
            resilience,
            mass: 75.,
            impulse: Vec3::ZERO,
            stun: 0.,
            cause: None,
        };
        let mut shared = kernel::Shared::new(42);
        let verbs = vec!["killed".into()];
        let expected_outcome = kernel::attack(
            &mut shared.random,
            &mut expected,
            &kernel::Strike {
                power: remaining / factor,
                melee: true,
                direction: Vec3::NEG_Z,
                attacker: Some(kernel::Attacker {
                    mass: 75.,
                    name: "Player",
                    verbs: &verbs,
                }),
                friendly_disabled: false,
            },
        );
        app.world_mut().resource_mut::<Rules>().seed = 42;
        let report = run(
            &mut app,
            request(BodyId::Player(1), BodyId::Creature(7), 8.),
        );
        assert_eq!(report.outcome.damage, expected_outcome.damage);
        assert_eq!(report.health, expected.health);
        assert_eq!(report.clothing.unwrap().effects, effects);
        let actual_equipment = app.world().get::<Equipment>(entity).unwrap();
        assert_eq!(
            serde_json::to_value(&actual_equipment.clothing).unwrap(),
            serde_json::to_value(&equipment.clothing).unwrap()
        );
        assert_eq!(actual_equipment.clothes, equipment.clothes);
        let physical = app.world().get::<PhysicalBody>(entity).unwrap();
        assert_eq!(physical.body.total_impulse, expected.impulse.to_array());
        assert_eq!(physical.body.stun_time, expected.stun);
        let conditions = app.world().get::<Conditions>(entity).unwrap();
        assert_eq!(conditions.sleep.as_ref().unwrap().sleeping(), !survival);
        assert_eq!(
            conditions.fatigue.as_ref().unwrap().last_attack,
            survival.then_some(50.)
        );
        assert_eq!(
            app.world()
                .resource::<State>()
                .0
                .as_ref()
                .unwrap()
                .random
                .state(),
            shared.random.state()
        );
    }
}

#[test]
fn ecs_strikes_reject_invalid_sources_before_mutation_and_ignore_departed_targets() {
    let (mut app, actor) = fixture();
    let entity = spawn_player(app.world_mut(), actor, true).unwrap();
    let mut bad = request(BodyId::Player(1), BodyId::Creature(7), 1.);
    bad.source.as_mut().unwrap().verbs.clear();
    app.world_mut().resource_mut::<Requests>().0 =
        vec![bad, request(BodyId::Player(1), BodyId::Creature(7), 10.)];
    app.world_mut().run_schedule(StrikeStep);
    assert_eq!(app.world().resource::<Events>().results.len(), 1);
    assert!(app.world().resource::<Events>().results[0].is_err());
    assert_eq!(app.world().get::<Life>(entity).unwrap().health, 1.);
    assert!(app.world().resource::<State>().0.is_none());
    app.world_mut().resource_mut::<Requests>().0.push(request(
        BodyId::Creature(999),
        BodyId::Player(2),
        1.,
    ));
    app.world_mut().run_schedule(StrikeStep);
    assert!(
        app.world().resource::<Events>().results[0]
            .as_ref()
            .unwrap()
            .is_none()
    );
    assert!(app.world().resource::<State>().0.is_none());
}

#[test]
fn ecs_strike_adapter_preserves_inventory_ownership_and_uninitialized_targets() {
    let (mut app, mut actor) = fixture();
    actor.view.inventory.add_slot(3, 2, 17);
    actor.view.personal_crafting.slots[0] = sc_world::inventory::Slot { value: 2, count: 3 };
    let inventory = actor.view.inventory.slots.as_ptr();
    let crafting = actor.view.personal_crafting.slots.as_ptr();
    actor.personal_spawn = Some([7., 80., 9.]);
    let token = actor.token.clone();
    let mut world = AuthorityWorld::new().unwrap();
    for tick in 1..=3 {
        let output = world
            .strike(
                Rules::default(),
                Frame {
                    tick,
                    ..Default::default()
                },
                Batch {
                    requests: vec![request(BodyId::Player(1), BodyId::Creature(7), 0.1)],
                    policy: Policy::default(),
                    players: (BTreeMap::from([(1, actor)])).into(),
                    creatures: Vec::new().into(),
                },
            )
            .unwrap();
        assert!(output.events.results[0].as_ref().unwrap().is_some());
        actor = output.players.into_values().next().unwrap();
        assert!(world.combat_state().is_some());
        assert_eq!(actor.view.inventory.slots.as_ptr(), inventory);
        assert_eq!(actor.view.personal_crafting.slots.as_ptr(), crafting);
        assert_eq!(actor.view.inventory.slot(3).count, 17);
        assert_eq!(actor.personal_spawn, Some([7., 80., 9.]));
        assert_eq!(actor.token, token);
        assert!(world.world.resource::<Identities>().players.is_empty());
    }
    let shared_before = serde_json::to_value(world.combat_state()).unwrap();
    actor.body = None;
    let mut creature = model_creature(7, "Cow_Brown", [3., 65., 0.5]);
    creature.body = None;
    let output = world
        .strike(
            Rules::default(),
            Frame::default(),
            Batch {
                requests: vec![
                    request(BodyId::Player(1), BodyId::Creature(7), 100.),
                    request(BodyId::Creature(7), BodyId::Player(1), 100.),
                ],
                policy: Policy::default(),
                players: (BTreeMap::from([(1, actor)])).into(),
                creatures: vec![creature].into(),
            },
        )
        .unwrap();
    assert!(output.players[&1].body.is_none());
    assert!(output.creatures[0].body.is_none());
    assert_eq!(
        serde_json::to_value(world.combat_state()).unwrap(),
        shared_before
    );
    assert!(
        output
            .events
            .results
            .iter()
            .all(|r| r.as_ref().unwrap().is_none())
    );
    // The fixture still owns its terrain/catalog; damage doesn't move either.
    assert!(app.world_mut().remove_resource::<Terrain>().is_some());
}

#[test]
fn combat_catalog_reports_invalid_metadata_and_shares_validated_data() {
    let json = include_str!("../../../../data/combat24.json");
    let first = kernel::Profiles::load().unwrap();
    let second = kernel::Profiles::load().unwrap();
    assert!(std::ptr::eq(first.data(), second.data()));
    assert!(kernel::Profiles::from_json("{").is_err());
    for change in [0, 1, 2, 3, 4] {
        let mut bad: serde_json::Value = serde_json::from_str(json).unwrap();
        match change {
            0 => bad["blocks"] = serde_json::json!([]),
            1 => bad["blocks"][0]["power"] = serde_json::json!([]),
            2 => bad["blocks"][1]["id"] = 0.into(),
            3 => {
                bad["profiles"].as_object_mut().unwrap().remove("Player");
            }
            _ => bad["profiles"]["Player"]["verbs"] = serde_json::json!([]),
        }
        assert!(kernel::Profiles::from_json(&bad.to_string()).is_err());
    }
    assert!(kernel::Profiles::load().is_ok());
}

#[test]
fn resident_combat_streams_match_scalar_hits_and_particles_across_actor_melee_and_actual_reload() {
    let (mut app, _) = fixture();
    let directory = tempfile::tempdir().unwrap();
    let mut core = crate::authority::Core::open(
        crate::authority::Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival: true,
            save: directory.path().join("resident-combat.server.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    *core.simulation.terrain_mut() = app.world_mut().remove_resource::<Terrain>().unwrap();
    let (player, _) = core.join("Observer".into(), None).unwrap();
    let mut actor = core.player(player).unwrap().saved();
    let body = sc_world::locomotion::Body {
        position: [0.5, 65., 0.5],
        ..Default::default()
    };
    actor.view.position = body.eye_with_yaw(0.).to_array();
    actor.body = Some(body);
    core.put_player(actor.view.id, actor);
    let cow = core
        .spawn_creature("Cow_Brown", Vec3::new(4.5, 65., 4.5), 0., 2.)
        .unwrap();
    let mut expected = kernel::Shared::new(42);
    expected.random = sc_core::noise::Random::new(100);
    expected.particles = sc_core::noise::Random::new(123);
    expected.friendly_fire = false;
    *core.simulation.combat_state_mut() = Some(expected.clone());
    let mut address = std::ptr::from_ref(core.simulation.combat_state().as_ref().unwrap());
    let verbs = vec!["killed".to_owned()];
    let resilience = core
        .simulation
        .world
        .resource::<sc_world::health::Profiles>()
        .get("Cow_Brown")
        .attack;
    for tick in 1..=180 {
        core.simulation.set_tick(tick);
        core.simulation.time_mut().elapsed = tick as f64 * f64::from(DT);
        core.simulation.time_mut().calendar.game_time = tick as f64 * f64::from(DT);
        core.initialize_blast_bodies();
        let creature = core.creatures().find(|c| c.view.id == cow).unwrap();
        let body = creature.body.as_ref().unwrap();
        let mut target = kernel::Target {
            health: creature.view.health,
            invulnerable: false,
            resilience,
            mass: body.profile.mass,
            impulse: Vec3::from_array(body.total_impulse),
            stun: body.stun_time,
            cause: None,
        };
        let source = (tick % 2 == 0).then_some(kernel::Attacker {
            mass: 70.,
            name: "Player",
            verbs: &verbs,
        });
        let expected_hit = kernel::attack(
            &mut expected.random,
            &mut target,
            &kernel::Strike {
                power: 0.03,
                melee: tick % 3 == 0,
                direction: Vec3::NEG_Z,
                attacker: source,
                friendly_disabled: false,
            },
        );
        let frame = core.simulation.phase_frame();
        let rules = core.tick_rules();
        core.simulation.world.insert_resource(frame);
        core.simulation.world.insert_resource(rules);
        let mut report = apply(
            &mut core.simulation.world,
            Request {
                target: BodyId::Creature(cow),
                source: (tick % 2 == 0).then(|| Source {
                    id: BodyId::Player(player),
                    mass: 70.,
                    name: "Player".into(),
                    verbs: verbs.clone(),
                }),
                power: 0.03,
                direction: Vec3::NEG_Z,
                melee: tick % 3 == 0,
                experience: false,
            },
        )
        .unwrap()
        .unwrap();
        publish_report(&mut core.simulation.world, &mut report).unwrap();
        assert_eq!(report.outcome.damage, expected_hit.damage);
        assert_eq!(report.outcome.knockback, expected_hit.knockback);
        assert_eq!(report.health, target.health);
        assert!(!report.blocked);
        let position = Vec3::from_array(report.position);
        let time = core.simulation.time().calendar.game_time;
        let text = format!("hit {tick}");
        let emission = sc_world::hit_values::Emission::new(
            position,
            Vec3::Y,
            text.clone(),
            time,
            &mut expected.particles,
        );
        core.simulation.outbox_mut().clear();
        publish_hit_value(&mut core.simulation.world, 42, position, Vec3::Y, text).unwrap();
        let [(_, sc_world::protocol::ServerMessage::HitValue(actual))] =
            core.simulation.outbox().as_slice()
        else {
            panic!("Expected one owner-visible hit value");
        };
        assert_eq!(
            serde_json::to_value(actual).unwrap(),
            serde_json::to_value(emission).unwrap()
        );
        // A command phase with no accepted swing must retain both streams.
        let output = core
            .simulation
            .melee(
                Rules {
                    seed: 42,
                    ..Default::default()
                },
                Frame {
                    tick,
                    game_time: time,
                    ..Default::default()
                },
                melee::Batch {
                    requests: Vec::new(),
                    players: players::Input::Residents,
                    creatures: residents::CreatureInput::Residents,
                    policy: Policy::default(),
                },
            )
            .unwrap();
        assert!(output.events.results.is_empty());
        core.update_actors().unwrap();
        assert_eq!(
            serde_json::to_value(core.simulation.combat_state()).unwrap(),
            serde_json::to_value(&expected).unwrap()
        );
        assert_eq!(
            std::ptr::from_ref(core.simulation.combat_state().as_ref().unwrap()),
            address
        );
        assert!(
            core.simulation_error.is_none(),
            "{:?}",
            core.simulation_error
        );
        if tick == 90 {
            core.save().unwrap();
            let saved: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&core.storage.save).unwrap()).unwrap();
            assert_eq!(saved["combat"], serde_json::to_value(&expected).unwrap());
            let mut loaded = crate::authority::Core::open(
                core.launch_config(),
                core.simulation.catalog().clone(),
            )
            .unwrap();
            assert_eq!(
                serde_json::to_value(loaded.simulation.combat_state()).unwrap(),
                saved["combat"]
            );
            loaded
                .simulation
                .restore_connections(core.simulation.connected())
                .unwrap();
            core = loaded;
            address = std::ptr::from_ref(core.simulation.combat_state().as_ref().unwrap());
        }
    }
}
