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
    app.world_mut()
        .get_mut::<CharacterValues>(entity)
        .unwrap()
        .health = 0.3;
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
    assert_eq!(view.health, 0.3);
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
