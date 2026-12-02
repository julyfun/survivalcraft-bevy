use super::*;
use crate::{
    authority::{Actor, Config, Core, Creature},
    locomotion::Body,
    protocol::CreatureView,
};

fn fixture() -> (App, Actor) {
    let directory = tempfile::tempdir().unwrap();
    let catalog = Catalog {
        blocks: Default::default(),
        recipes: Vec::new(),
        bodies: crate::body_parity::reference_profiles().clone(),
    };
    let core = Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival: true,
            save: directory.path().join("world.json"),
            legacy: None,
            source: None,
        },
        catalog.clone(),
    )
    .unwrap();
    let mut actor = core.new_actor(1, "Player".into()).unwrap();
    actor.view.position = [0.5, 65. + crate::locomotion::EYE, 0.5];
    actor.view.yaw = 0.;
    actor.view.pitch = 0.;
    actor.body = Some(Body::from_eye(Vec3::from_array(actor.view.position)));
    let mut terrain = Terrain::new(42, true);
    // An isolated floor: no generated plants, weather, or external files.
    for x in -1..=1 {
        for z in -1..=1 {
            let mut chunk = crate::terrain::Chunk::empty();
            for cx in 0..16 {
                for cz in 0..16 {
                    chunk.set(cx, 64, cz, 2);
                }
            }
            terrain.chunks.insert(IVec2::new(x, z), chunk);
        }
    }
    let mut app = App::new();
    app.add_plugins(AuthorityPlugin)
        .insert_resource(crate::health::Profiles::load().unwrap())
        .insert_resource(terrain)
        .insert_resource(catalog);
    (app, actor)
}

fn step(app: &mut App) {
    let mut frame = app.world_mut().resource_mut::<Frame>();
    frame.tick += 1;
    frame.age += f64::from(frame.dt);
    frame.game_time += f64::from(frame.dt);
    app.world_mut().run_schedule(AuthorityStep);
}

fn send(app: &mut App, sequence: u64, input: Input) {
    app.world_mut()
        .resource_mut::<InputQueue>()
        .0
        .push(InputCommand {
            player: 1,
            sequence,
            input,
        });
}

#[test]
fn ecs_save_roundtrip_keeps_stable_ids_inventory_and_resident_state() {
    let (mut app, mut actor) = fixture();
    actor.view.inventory.add_slot(3, 2, 17);
    actor.view.personal_crafting.slots[0] = crate::inventory::Slot { value: 2, count: 3 };
    actor.personal_spawn = Some([6., 70., 8.]);
    actor.sleep_statistics.went = 4;
    actor.view.food = 0.4;
    let expected = serde_json::to_value(&actor).unwrap();
    let entity = entities::spawn_player(app.world_mut(), actor, true).unwrap();
    let snapshot = entities::actor_snapshot(app.world(), entity).unwrap();
    assert_eq!(expected, serde_json::to_value(&snapshot).unwrap());
    let bytes = serde_json::to_vec(&snapshot).unwrap();
    let restored: Actor = serde_json::from_slice(&bytes).unwrap();
    let (mut other, _) = fixture();
    other.world_mut().spawn_empty();
    let new_entity = entities::spawn_player(other.world_mut(), restored, false).unwrap();
    assert_ne!(entity, new_entity);
    assert_eq!(
        expected,
        serde_json::to_value(entities::actor_snapshot(other.world(), new_entity).unwrap()).unwrap()
    );
    assert!(entities::spawn_player(other.world_mut(), snapshot.clone(), false).is_err());
    let removed = entities::remove_player(other.world_mut(), 1).unwrap();
    assert_eq!(removed.token, snapshot.token);
    assert!(other.world().get_entity(new_entity).is_err());
    assert!(
        other
            .world()
            .resource::<entities::Identities>()
            .players
            .is_empty()
    );
}

#[test]
fn ecs_creature_coordinates_are_feet_and_survive_save_roundtrip() {
    let (mut app, _) = fixture();
    let creature = Creature {
        constant_spawn: true,
        udder: None,
        navigation: None,
        model_state: None,
        loot: None,
        life: None,
        home: [2., 3.],
        body: None,
        view: CreatureView {
            pose: None,
            id: 71,
            model: "Cow".into(),
            position: [2., 65., 3.],
            yaw: 0.,
            phase: 0.,
            speed: 0.,
            health: 1.,
        },
    };
    let entity = entities::spawn_creature(app.world_mut(), creature).unwrap();
    let saved = entities::creature_snapshot(app.world(), entity).unwrap();
    assert_eq!(saved.body.as_ref().unwrap().position, [2., 65., 3.]);
    assert_eq!(saved.view.position, [2., 65., 3.]);
    assert!(saved.constant_spawn);
    assert_eq!(saved.home, [2., 3.]);
}

#[test]
fn ecs_input_rejects_invalid_values_and_preserves_edges_until_consumed() {
    let (mut app, actor) = fixture();
    let entity = entities::spawn_player(app.world_mut(), actor, true).unwrap();
    send(
        &mut app,
        1,
        Input {
            active: true,
            axes: [f32::NAN, 0., 0.],
            ..Default::default()
        },
    );
    step(&mut app);
    assert!(app.world().resource::<InputResults>().0[0].2.is_err());
    assert_eq!(
        app.world().get::<Controller>(entity).unwrap().acknowledged,
        0
    );
    send(
        &mut app,
        2,
        Input {
            active: true,
            toggle_flight: true,
            ..Default::default()
        },
    );
    step(&mut app);
    assert!(app.world().resource::<InputResults>().0[0].2.is_err());
    send(
        &mut app,
        3,
        Input {
            active: true,
            jump: true,
            yaw: -1.,
            ..Default::default()
        },
    );
    send(
        &mut app,
        4,
        Input {
            active: true,
            yaw: -1.,
            ..Default::default()
        },
    );
    step(&mut app);
    let motor = app.world().get::<MotorControl>(entity).unwrap();
    assert!(motor.0.jump);
    let controller = app.world().get::<Controller>(entity).unwrap();
    assert!(!controller.input.jump);
    assert_eq!(controller.acknowledged, 4);
    assert!((0. ..std::f32::consts::TAU).contains(&controller.input.yaw));
    send(
        &mut app,
        3,
        Input {
            active: true,
            ..Default::default()
        },
    );
    step(&mut app);
    assert!(app.world().resource::<InputResults>().0[0].2.is_err());
    assert!(!app.world().get::<MotorControl>(entity).unwrap().0.jump);
}

#[test]
fn ecs_projection_cannot_overwrite_authoritative_health_or_inventory() {
    let (mut app, actor) = fixture();
    let entity = entities::spawn_player(app.world_mut(), actor, true).unwrap();
    app.world_mut().get_mut::<Life>(entity).unwrap().health = 0.3;
    app.world_mut()
        .get_mut::<entities::Equipment>(entity)
        .unwrap()
        .inventory
        .add_slot(0, 2, 7);
    let mut projection = app
        .world_mut()
        .get_mut::<entities::PlayerProjection>(entity)
        .unwrap();
    projection.0.health = 999.;
    projection.0.inventory = Default::default();
    step(&mut app);
    let view = &app
        .world()
        .get::<entities::PlayerProjection>(entity)
        .unwrap()
        .0;
    assert_eq!(view.health, app.world().get::<Life>(entity).unwrap().health);
    assert!(view.health < 0.31); // The health system may regenerate a small amount.
    assert_eq!(view.inventory.slot(0).count, 7);
}

#[test]
fn ecs_player_jumps_onto_one_metre_step_and_settles() {
    let (mut app, actor) = fixture();
    let entity = entities::spawn_player(app.world_mut(), actor, true).unwrap();
    for x in -1..=1 {
        for z in -5..=-2 {
            app.world_mut()
                .resource_mut::<Terrain>()
                .edit(IVec3::new(x, 65, z), 2);
        }
    }
    // First establish standing, then move+jump toward the one metre platform.
    send(
        &mut app,
        1,
        Input {
            active: true,
            ..Default::default()
        },
    );
    for _ in 0..3 {
        step(&mut app);
    }
    let mut peak: f32 = 65.;
    for tick in 0..35 {
        send(
            &mut app,
            tick + 2,
            Input {
                active: true,
                axes: [0., 0., -1.],
                jump: tick == 2,
                ..Default::default()
            },
        );
        step(&mut app);
        peak = peak.max(
            app.world()
                .get::<PhysicalBody>(entity)
                .unwrap()
                .body
                .position[1],
        );
    }
    let body = &app.world().get::<PhysicalBody>(entity).unwrap().body;
    assert!(peak >= 66., "jump peak {peak}");
    assert!(
        body.position[2] < -1.,
        "did not reach platform: {:?}",
        body.position
    );
    assert!(
        (body.position[1] - 66.).abs() < 0.05,
        "did not land on platform: {:?}",
        body.position
    );
}

#[test]
fn ecs_collision_is_independent_of_entity_insertion_order() {
    fn run(reverse: bool) -> BTreeMap<BodyId, ([f32; 3], [f32; 3])> {
        let (mut app, actor) = fixture();
        let mut actors = Vec::new();
        for id in 1..=3 {
            let mut a = actor.clone();
            a.view.id = id;
            a.view.position = [id as f32 * 0.51, 65. + crate::locomotion::EYE, 0.5];
            a.body = Some(Body::from_eye(Vec3::from_array(a.view.position)));
            a.input = Input {
                active: true,
                axes: [if id == 1 { 1. } else { -1. }, 0., 0.],
                ..Default::default()
            };
            actors.push(a);
        }
        if reverse {
            actors.reverse();
        }
        for a in actors {
            entities::spawn_player(app.world_mut(), a, true).unwrap();
        }
        for _ in 0..10 {
            step(&mut app);
        }
        let mut query = app.world_mut().query::<(&Identity, &PhysicalBody)>();
        query
            .iter(app.world())
            .map(|(id, b)| (id.id, (b.body.position, b.body.velocity)))
            .collect()
    }
    assert_eq!(run(false), run(true));
}

#[test]
fn ecs_offline_players_do_not_move_or_block_connected_players() {
    let (mut app, actor) = fixture();
    let entity = entities::spawn_player(app.world_mut(), actor, false).unwrap();
    let before = app
        .world()
        .get::<PhysicalBody>(entity)
        .unwrap()
        .body
        .position;
    send(
        &mut app,
        1,
        Input {
            active: true,
            axes: [1., 0., 0.],
            ..Default::default()
        },
    );
    step(&mut app);
    assert!(app.world().resource::<InputResults>().0[0].2.is_err());
    assert_eq!(
        before,
        app.world()
            .get::<PhysicalBody>(entity)
            .unwrap()
            .body
            .position
    );
    assert!(
        app.world()
            .resource::<SpatialIndex>()
            .0
            .all_ids()
            .is_empty()
    );
}

#[test]
fn ecs_legacy_drive_moves_containers_without_copying_and_reuses_the_world() {
    let (mut app, mut actor) = fixture();
    actor.view.inventory.add_slot(3, 2, 17);
    actor.view.personal_crafting.slots[0] = crate::inventory::Slot { value: 2, count: 3 };
    actor.input = Input {
        active: true,
        axes: [1., 0., 0.],
        ..Default::default()
    };
    actor.personal_spawn = Some([4., 70., 9.]);
    actor.sleep_statistics.went = 9;
    let inventory = actor.view.inventory.slots.as_ptr();
    let crafting = actor.view.personal_crafting.slots.as_ptr();
    let token = actor.token.clone();
    let position = actor.view.position;
    let mut authority = AuthorityWorld::new().unwrap();
    let mut terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let mut catalog = app.world_mut().remove_resource::<Catalog>().unwrap();
    for tick in 1..=6 {
        let driven = authority
            .drive_players(
                &mut terrain,
                &mut catalog,
                Rules::default(),
                Frame {
                    tick,
                    ..Default::default()
                },
                BTreeMap::from([(1, actor)]),
            )
            .unwrap();
        actor = driven.players.into_values().next().unwrap();
        assert_eq!(actor.view.inventory.slots.as_ptr(), inventory);
        assert_eq!(actor.view.personal_crafting.slots.as_ptr(), crafting);
        assert_eq!(actor.view.inventory.slot(3).count, 17);
        assert_eq!(actor.sleep_statistics.went, 9);
        assert_eq!(actor.personal_spawn, Some([4., 70., 9.]));
        assert_eq!(actor.token, token);
        assert_eq!(
            actor.view.position, position,
            "Drive must not publish a Body pose early"
        );
        assert!(actor.body.as_ref().unwrap().velocity[0] > 0.);
        assert!(
            authority
                .world
                .resource::<entities::Identities>()
                .players
                .is_empty()
        );
        assert_eq!(
            authority
                .world
                .query::<&Identity>()
                .iter(&authority.world)
                .count(),
            0
        );
    }
}

#[test]
fn ecs_incomplete_entity_is_reported_before_a_bundle_is_removed() {
    let (mut app, actor) = fixture();
    let entity = entities::spawn_player(app.world_mut(), actor, true).unwrap();
    app.world_mut().entity_mut(entity).remove::<Controller>();
    let Err(error) = entities::take_player(app.world_mut(), 1) else {
        panic!("Incomplete player was accepted");
    };
    assert!(error.contains("incomplete"));
    assert!(app.world().get::<PhysicalBody>(entity).is_some());
    assert_eq!(
        app.world().resource::<entities::Identities>().players[&1],
        entity
    );
}

#[test]
fn ecs_player_and_creature_drive_keep_both_footfall_streams() {
    let (mut app, mut actor) = fixture();
    actor.body.as_mut().unwrap().motion.collision[1] = 4.;
    entities::spawn_player(app.world_mut(), actor, true).unwrap();
    let creature = Creature {
        constant_spawn: false,
        udder: None,
        navigation: None,
        model_state: None,
        loot: None,
        life: None,
        home: [4., 0.],
        body: Some(Body {
            position: [4., 65., 0.],
            motion: crate::locomotion_state::State {
                collision: [0., 4., 0.],
                ..Default::default()
            },
            ..Default::default()
        }),
        view: CreatureView {
            pose: None,
            id: 71,
            model: "Fixture".into(),
            position: [4., 65., 0.],
            yaw: 0.,
            phase: 0.,
            speed: 0.,
            health: 1.,
        },
    };
    let entity = entities::spawn_creature(app.world_mut(), creature).unwrap();
    step(&mut app);
    let events = &app.world().resource::<BodyEvents>().footfalls;
    assert!(
        events
            .iter()
            .any(|(id, footfall)| *id == BodyId::Player(1) && footfall.loudness == 2.)
    );
    assert!(
        events
            .iter()
            .any(|(id, footfall)| *id == BodyId::Creature(71) && footfall.loudness == 2.)
    );
    let physical = app.world().get::<PhysicalBody>(entity).unwrap();
    let behavior = app
        .world()
        .get::<entities::CreatureBehavior>(entity)
        .unwrap();
    assert_eq!(physical.body.position, behavior.view.position);
}

#[test]
fn ecs_authority_fault_stops_runtime_and_preserves_the_previous_save() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let (app, _) = fixture();
    let directory = tempfile::tempdir().unwrap();
    let mut core = Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival: true,
            save: directory.path().join("world.json"),
            legacy: None,
            source: None,
        },
        app.world().resource::<Catalog>().clone(),
    )
    .unwrap();
    core.save().unwrap();
    let before = std::fs::read(&core.config.save).unwrap();
    core.elapsed += 120.;
    core.simulation_error = Some("Player components are incomplete".into());
    assert!(core.save().is_err());
    let stop = Arc::new(AtomicBool::new(false));
    let mut runtime = crate::server::Runtime::new(core, None, stop.clone(), None).unwrap();
    let tick = runtime.core.tick;
    runtime.cycle();
    assert_eq!(runtime.core.tick, tick);
    assert!(stop.load(Ordering::Acquire));
    assert!(runtime.error.as_ref().unwrap().contains("incomplete"));
    assert_eq!(before, std::fs::read(&runtime.core.config.save).unwrap());
}

#[test]
fn ecs_injury_uses_one_life_component_for_players_and_creatures() {
    let (mut app, actor) = fixture();
    let player = entities::spawn_player(app.world_mut(), actor, true).unwrap();
    let creature = Creature {
        constant_spawn: false,
        udder: None,
        navigation: None,
        model_state: None,
        loot: None,
        life: None,
        home: [4., 0.],
        body: None,
        view: CreatureView {
            pose: None,
            id: 8,
            model: "Cow".into(),
            position: [4., 65., 0.],
            yaw: 0.,
            phase: 0.,
            speed: 0.,
            health: 1.,
        },
    };
    let animal = entities::spawn_creature(app.world_mut(), creature).unwrap();
    app.world_mut().resource_mut::<Rules>().survival = false;
    for target in [BodyId::Player(1), BodyId::Creature(8)] {
        app.world_mut()
            .resource_mut::<life::Injuries>()
            .0
            .push(life::Injury {
                target,
                amount: 0.4,
                ignore: false,
                cause: "test".into(),
            });
    }
    app.world_mut().run_schedule(life::InjuryStep);
    assert_eq!(app.world().get::<Life>(player).unwrap().health, 1.);
    assert_eq!(app.world().get::<Life>(animal).unwrap().health, 0.6);
    app.world_mut()
        .resource_mut::<life::Injuries>()
        .0
        .push(life::Injury {
            target: BodyId::Player(1),
            amount: 0.4,
            ignore: true,
            cause: "forced".into(),
        });
    app.world_mut().run_schedule(life::InjuryStep);
    assert_eq!(app.world().get::<Life>(player).unwrap().health, 0.6);
    assert_eq!(
        entities::actor_snapshot(app.world(), player)
            .unwrap()
            .view
            .health,
        0.6
    );
    assert_eq!(
        entities::creature_snapshot(app.world(), animal)
            .unwrap()
            .view
            .health,
        0.6
    );
}

#[test]
fn ecs_death_transaction_runs_once_for_an_offline_player_and_drops_owned_items() {
    let (mut app, mut actor) = fixture();
    actor.view.level = 15.;
    actor.view.health = 0.;
    actor.body = None;
    actor.view.inventory.add_slot(0, 2, 17);
    actor.view.personal_crafting.slots[0] = crate::inventory::Slot { value: 3, count: 2 };
    let entity = entities::spawn_player(app.world_mut(), actor, false).unwrap();
    app.world_mut().resource_mut::<Frame>().tick = 60;
    app.world_mut().run_schedule(life::PendingDeathsStep);
    let snapshot = entities::actor_snapshot(app.world(), entity).unwrap();
    assert_eq!(snapshot.view.level, 7.);
    assert_eq!(snapshot.life.as_ref().unwrap().death_tick, Some(60));
    assert_eq!(snapshot.view.inventory.slot(0).count, 0);
    assert_eq!(snapshot.view.personal_crafting.slots[0].count, 0);
    let events = &app.world().resource::<life::Events>().players;
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, life::PlayerEffect::Death(BodyId::Player(1))))
            .count(),
        1
    );
    assert!(events.iter().any(|e| matches!(
        e,
        life::PlayerEffect::Drop {
            value: 2,
            count: 17,
            ..
        }
    )));
    assert!(events.iter().any(|e| matches!(
        e,
        life::PlayerEffect::Drop {
            value: 3,
            count: 2,
            ..
        }
    )));
    app.world_mut().run_schedule(life::PendingDeathsStep);
    assert!(app.world().resource::<life::Events>().players.is_empty());
    assert_eq!(
        app.world().get::<CharacterValues>(entity).unwrap().level,
        7.
    );
}

#[test]
fn ecs_damage_before_first_body_frame_keeps_the_legacy_initialization_boundary() {
    let (mut app, mut actor) = fixture();
    actor.body = None;
    let mut authority = AuthorityWorld::new().unwrap();
    let mut terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let mut catalog = app.world_mut().remove_resource::<Catalog>().unwrap();
    let output = authority
        .life(
            &mut terrain,
            &mut catalog,
            Rules::default(),
            Frame::default(),
            life::Batch {
                pass: life::Pass::Injury(life::Injury {
                    target: BodyId::Player(1),
                    amount: 0.2,
                    ignore: false,
                    cause: "test".into(),
                }),
                players: BTreeMap::from([(1, actor)]),
                creatures: Vec::new(),
                burning: BTreeSet::new(),
            },
        )
        .unwrap();
    let actor = &output.players[&1];
    assert!(actor.body.is_none());
    assert_eq!(actor.view.health, 0.8);
    assert_eq!(actor.life.as_ref().unwrap().last, 1.);
}
