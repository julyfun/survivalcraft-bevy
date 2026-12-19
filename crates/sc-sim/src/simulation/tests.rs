use super::*;
use crate::authority::{Actor, Config, Core, Creature};
use sc_world::{
    locomotion::Body,
    protocol::CreatureView,
};

pub(super) const TEST_IN_HAND: sc_world::catalog::InHand = sc_world::catalog::InHand {
    scale: 0.3,
    offset: [0., 0.12, 0.],
    rotation: [0., 0., 45.],
};

pub(super) fn wood_recipe(catalog: &mut Catalog, level: f32) {
    catalog.blocks.insert(
        9,
        sc_world::catalog::Block {
            name: "Wood".into(),
            drop_id: 9,
            crafting: "wood".into(),
            tile: 0,
            collidable: true,
            friction: 1.,
            no_smooth_rise: false,
            fluid_blocker: true,
            drop_count: 1.,
            experience_count: 0.,
            required_tool: 0,
            tool_level: 0,
            ray_flags: 0,
            placeable: true,
            dig: 2,
            resilience: 1.,
            power: [1.; 3],
            in_hand: TEST_IN_HAND,
        },
    );
    catalog.recipes.push(sc_world::catalog::Recipe {
        identity: Some(0),
        pattern: vec![vec!["wood".into()]],
        result: 21,
        count: 4,
        remains: Some((90, 1)),
        level,
        ..Default::default()
    });
}

pub(super) fn fixture() -> (App, Actor) {
    let directory = tempfile::tempdir().unwrap();
    let catalog = Catalog {
        blocks: Default::default(),
        recipes: Vec::new(),
        bodies: sc_world::body_profile::reference_profiles().unwrap().clone(),
        database: None,
    };
    let core = Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival: true,
            save: directory.path().join("world.json"),
            source: None,
        },
        catalog.clone(),
    )
    .unwrap();
    let mut actor = core.new_actor(1, "Player".into()).unwrap();
    actor.view.position = [0.5, 65. + sc_world::locomotion::EYE, 0.5];
    actor.view.yaw = 0.;
    actor.view.pitch = 0.;
    actor.body = Some(Body::from_eye(Vec3::from_array(actor.view.position)));
    let mut terrain = Terrain::new(42, true);
    // An isolated floor: no generated plants, weather, or external files.
    for x in -1..=1 {
        for z in -1..=1 {
            let mut chunk = sc_world::terrain::Chunk::empty();
            for cx in 0..16 {
                for cz in 0..16 {
                    chunk.set(cx, 64, cz, 2);
                }
            }
            terrain.chunks.insert(IVec2::new(x, z), chunk);
        }
    }
    let mut app = AuthorityWorld::app_with_catalog(catalog).unwrap();
    app.insert_resource(terrain);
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
    let tick = app.world().resource::<Frame>().tick;
    app.world_mut()
        .resource_mut::<controls::Queue>()
        .0
        .push(controls::Command {
            player: 1,
            sequence,
            tick,
            intent: sc_world::protocol::Intent::Input(input),
        });
}

#[test]
fn ecs_save_roundtrip_keeps_stable_ids_inventory_and_resident_state() {
    let (mut app, mut actor) = fixture();
    actor.view.inventory.add_slot(3, 2, 17);
    actor.view.personal_crafting.slots[0] = sc_world::inventory::Slot { value: 2, count: 3 };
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
    assert!(app.world().resource::<controls::Results>().0[0].2.is_err());
    assert_eq!(
        app.world().get::<Controller>(entity).unwrap().acknowledged,
        1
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
    assert!(app.world().resource::<controls::Results>().0[0].2.is_err());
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
    assert!(app.world().resource::<controls::Results>().0[0].2.is_err());
    assert!(!app.world().get::<MotorControl>(entity).unwrap().0.jump);
}

#[test]
fn ecs_creative_flight_jumps_only_when_taking_off_from_ground() {
    let (mut app, actor) = fixture();
    let rules = app.world_mut().resource_mut::<Rules>().into_inner();
    rules.survival = false;
    rules.mode = sc_world::world_rules::Mode::Creative as u8;
    let entity = entities::spawn_player(app.world_mut(), actor, true).unwrap();
    step(&mut app);
    let body = &app.world().get::<PhysicalBody>(entity).unwrap().body;
    assert!(body.standing.is_some());
    let grounded_y = body.position[1];

    for sequence in 1..=3 {
        send(
            &mut app,
            sequence,
            Input {
                active: true,
                toggle_flight: true,
                ..Default::default()
            },
        );
        step(&mut app);
        let body = &app.world().get::<PhysicalBody>(entity).unwrap().body;
        assert_eq!(
            app.world().get::<CharacterValues>(entity).unwrap().flying,
            sequence != 2
        );
        assert!(body.position[1] > grounded_y);
        if sequence == 1 {
            assert!((body.velocity[1] - 4.5).abs() < 0.1);
        } else {
            assert!(body.velocity[1] < 4.2);
        }
    }
}

#[test]
fn ecs_keyboard_flight_follows_view_pitch_in_both_directions() {
    let (mut app, mut actor) = fixture();
    let rules = app.world_mut().resource_mut::<Rules>().into_inner();
    rules.survival = false;
    rules.mode = sc_world::world_rules::Mode::Creative as u8;
    actor.view.flying = true;
    let entity = entities::spawn_player(app.world_mut(), actor, true).unwrap();
    let cases = [-0.04_f32, 0., 0.4]
        .into_iter()
        .flat_map(|pitch| [-1., 1.].map(|z| (pitch, z)));
    for (index, (pitch, z)) in cases.enumerate() {
        let body = &mut app
            .world_mut()
            .get_mut::<PhysicalBody>(entity)
            .unwrap()
            .body;
        body.position = [0.5, 75., 0.5];
        body.velocity = [0.; 3];
        send(
            &mut app,
            index as u64 + 1,
            Input {
                active: true,
                axes: [0., 0., z],
                pitch,
                ..Default::default()
            },
        );
        step(&mut app);
        let body = &app.world().get::<PhysicalBody>(entity).unwrap().body;
        let direction = Vec3::from_array(body.velocity).normalize_or_zero();
        let expected = Vec3::new(0., pitch.sin(), -pitch.cos()) * -z;
        assert!(
            direction.abs_diff_eq(expected, 0.001),
            "pitch {pitch}, z {z}: {direction:?}"
        );
    }
}

#[test]
fn ecs_network_and_save_views_read_canonical_health_and_inventory() {
    let (mut app, actor) = fixture();
    let entity = entities::spawn_player(app.world_mut(), actor, true).unwrap();
    app.world_mut().get_mut::<Life>(entity).unwrap().health = 0.3;
    app.world_mut()
        .get_mut::<entities::Equipment>(entity)
        .unwrap()
        .inventory
        .add_slot(0, 2, 7);
    let player = players::read(app.world(), 1).unwrap();
    let owner = player.network_view(0, true);
    let observer = player.network_view(0, false);
    assert_eq!(owner.health, 0.3);
    assert_eq!(observer.health, 0.3);
    assert_eq!(owner.inventory.slot(0).count, 7);
    assert_eq!(observer.inventory.slot(0).count, 0);
    assert_eq!(player.saved().view.inventory, owner.inventory);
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
            a.view.position = [id as f32 * 0.51, 65. + sc_world::locomotion::EYE, 0.5];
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
    assert!(app.world().resource::<controls::Results>().0[0].2.is_err());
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
fn ecs_motion_moves_containers_without_copying_and_reuses_the_world() {
    let (mut app, mut actor) = fixture();
    actor.view.inventory.add_slot(3, 2, 17);
    actor.view.personal_crafting.slots[0] = sc_world::inventory::Slot { value: 2, count: 3 };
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
    let terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    authority.set_terrain(terrain);
    let catalog = app.world_mut().remove_resource::<Catalog>().unwrap();
    authority.set_catalog(catalog);
    let mut fluids = Fluids::default();
    for tick in 1..=6 {
        let driven = authority
            .motion(
                motion::Environment {
                    fluids: &mut fluids,
                },
                Rules::default(),
                Frame {
                    tick,
                    ..Default::default()
                },
                motion::Batch {
                    players: BTreeMap::from([(1, actor)]),
                },
            )
            .unwrap();
        actor = driven.players.into_values().next().unwrap();
        assert_eq!(actor.view.inventory.slots.as_ptr(), inventory);
        assert_eq!(actor.view.personal_crafting.slots.as_ptr(), crafting);
        assert_eq!(actor.view.inventory.slot(3).count, 17);
        assert_eq!(actor.sleep_statistics.went, 9);
        assert_eq!(actor.personal_spawn, Some([4., 70., 9.]));
        assert_eq!(actor.token, token);
        assert!(actor.view.position[0] > position[0]);
        assert_eq!(
            actor.view.position,
            actor
                .body
                .as_ref()
                .unwrap()
                .eye_with_yaw(actor.view.yaw)
                .to_array(),
            "Motion publishes the final integrated body pose"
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
fn ecs_motion_matches_scalar_body_and_preserves_pre_integration_sounds() {
    let (mut app, mut actor) = fixture();
    actor.clothing = None;
    actor.metabolism = None;
    actor.vitals.wetness = 0.7;
    actor.input = Input {
        active: true,
        axes: [1., 0., 0.],
        ..Default::default()
    };
    let body = actor.body.as_mut().unwrap();
    body.standing = Some(2);
    body.motion.collision[1] = 4.;
    body.velocity = [3., 0., 0.];
    let source_position = body.position;
    let listener_position = actor.view.position;
    let mut expected = actor.body.clone().unwrap();
    let terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let catalog = app.world_mut().remove_resource::<Catalog>().unwrap();
    let frame = Frame {
        tick: 1,
        age: 10.,
        game_time: 10.,
        ..Default::default()
    };
    let control = Control {
        axes: actor.input.axes,
        speed_factor: actor.level_factors(2).speed,
        fluid_phase: 0.001,
        game_time: frame.game_time,
        ..Default::default()
    };
    expected.profile = catalog.bodies["Player"];
    expected.drive(&terrain, &control, frame.dt);
    assert!(!expected.motion.footfalls.is_empty());
    expected.integrate(
        &terrain,
        &control,
        frame.dt,
        &mut [],
        &mut Fluids::default(),
        frame.age,
    );
    let mut simulation = AuthorityWorld::new().unwrap();
    simulation.set_terrain(terrain);
    simulation.set_catalog(catalog);
    let mut fluids = Fluids::default();
    let output = simulation
        .motion(
            motion::Environment {
                fluids: &mut fluids,
            },
            Rules::default(),
            frame,
            motion::Batch {
                players: BTreeMap::from([(1, actor)]),
            },
        )
        .unwrap();
    let actual = output.players[&1].body.as_ref().unwrap();
    assert_eq!(
        serde_json::to_value(actual).unwrap(),
        serde_json::to_value(expected).unwrap()
    );
    assert!(actual.position[0] > source_position[0]);
    let sound = &output.events.footsteps[0];
    assert_eq!(sound.position.to_array(), source_position);
    assert_eq!(sound.wetness, Some(0.7));
    assert_eq!(sound.loudness, 2.);
    assert_eq!(sound.material, sc_world::material_audio::material(2));
    assert_eq!(
        output.events.listeners,
        vec![(1, Vec3::from_array(listener_position))]
    );
}

#[test]
fn ecs_motion_retains_the_same_entities_across_locomotion_and_collision() {
    #[derive(Component)]
    struct Stamp;
    #[derive(Resource, Default)]
    struct Observed(Vec<(BodyId, Entity)>);
    fn observe(mut seen: ResMut<Observed>, bodies: Query<(Entity, &Identity), With<Stamp>>) {
        seen.0 = bodies.iter().map(|(entity, id)| (id.id, entity)).collect();
    }
    let (mut app, mut actor) = fixture();
    actor.input = Input {
        active: true,
        axes: [1., 0., 0.],
        ..Default::default()
    };
    let player = entities::spawn_player(app.world_mut(), actor, true).unwrap();
    let creature =
        entities::spawn_creature(app.world_mut(), model_creature(7, "Cow", [3., 65., 0.5]))
            .unwrap();
    app.world_mut().entity_mut(player).insert(Stamp);
    app.world_mut().entity_mut(creature).insert(Stamp);
    app.init_resource::<Observed>().add_systems(
        motion::MotionStep,
        observe.after(drive_creatures).before(integrate_bodies),
    );
    // Match the normal authority's body preparation before the movement phase.
    app.world_mut()
        .resource_mut::<SpatialIndex>()
        .0
        .update(BodyId::Player(1), Vec3::new(0.5, 65., 0.5));
    app.world_mut()
        .resource_mut::<SpatialIndex>()
        .0
        .update(BodyId::Creature(7), Vec3::new(3., 65., 0.5));
    app.world_mut().run_schedule(motion::MotionStep);
    let ids = app.world().resource::<entities::Identities>();
    assert_eq!(ids.players[&1], player);
    assert_eq!(ids.creatures[&7], creature);
    let mut observed = app.world().resource::<Observed>().0.clone();
    observed.sort_by_key(|(id, _)| *id);
    assert_eq!(
        observed,
        vec![(BodyId::Player(1), player), (BodyId::Creature(7), creature)]
    );
    for entity in [player, creature] {
        assert!(app.world().get::<Stamp>(entity).is_some());
        let physical = app.world().get::<PhysicalBody>(entity).unwrap();
        assert!(physical.body.valid());
        assert!(app.world().get::<IntegrationResult>(entity).is_some());
    }
}

#[test]
fn ecs_contacts_use_canonical_bird_health_heading_and_species() {
    let (mut app, actor) = fixture();
    entities::spawn_player(app.world_mut(), actor, true).unwrap();
    let bird = entities::spawn_creature(
        app.world_mut(),
        model_creature(7, "Seagull", [3., 65., 0.5]),
    )
    .unwrap();
    let wolf = entities::spawn_creature(
        app.world_mut(),
        model_creature(8, "Wolf_Gray", [4., 65., 0.5]),
    )
    .unwrap();
    app.world_mut().get_mut::<Life>(bird).unwrap().health = 0.2;
    app.world_mut()
        .get_mut::<entities::CreatureFacing>(bird)
        .unwrap()
        .0 = 0.7;
    app.world_mut().resource_mut::<motion::Events>().contacts = vec![
        (BodyId::Player(1), BodyId::Creature(7)),
        (BodyId::Creature(8), BodyId::Player(1)),
    ];
    app.world_mut().run_system_cached(contacts::react).unwrap();
    let navigation = app
        .world()
        .get::<entities::CreatureBehavior>(bird)
        .unwrap()
        .navigation
        .as_ref()
        .unwrap();
    let escape = navigation.fly_escape.as_ref().unwrap();
    assert_eq!(escape.phase, sc_world::creature_escape::FlyPhase::Danger);
    assert_eq!(escape.importance, 300.);
    assert_eq!(
        navigation.rotation.0,
        sc_world::creature_motion::Rotation::yaw(0.7).0
    );
    assert_eq!(app.world().get::<Life>(bird).unwrap().health, 0.2);
    assert!(
        app.world()
            .get::<entities::CreatureBehavior>(wolf)
            .unwrap()
            .navigation
            .is_none(),
        "A non-flying contact must not initialize an absent brain"
    );
}

#[test]
fn ecs_contacts_preserve_target_order_jump_and_random_consumption_in_peaceful_mode() {
    for (mode, first) in [(2, 2), (2, 1), (0, 2)] {
        let (mut app, actor) = fixture();
        let mut second = actor.clone();
        second.view.id = 2;
        second.body.as_mut().unwrap().standing_body = Some(BodyId::Creature(7));
        entities::spawn_player(app.world_mut(), actor, true).unwrap();
        entities::spawn_player(app.world_mut(), second, true).unwrap();
        let mut creature = model_creature(7, "Wolf_Gray", [3., 65., 0.5]);
        let mut navigation = sc_world::creature_navigation::State::new(12, 34, 0.);
        navigation.chase = Some(sc_world::creature_chase::State::new(1234));
        creature.navigation = Some(navigation);
        let entity = entities::spawn_creature(app.world_mut(), creature).unwrap();
        app.world_mut().resource_mut::<Rules>().mode = mode;
        let other = if first == 1 { 2 } else { 1 };
        app.world_mut().resource_mut::<motion::Events>().contacts = vec![
            (BodyId::Player(first), BodyId::Creature(7)),
            (BodyId::Creature(7), BodyId::Player(other)),
            (BodyId::Player(first), BodyId::Creature(7)),
            // Delayed contacts can refer to entities that have since departed.
            (BodyId::Creature(99), BodyId::Player(1)),
            (BodyId::Creature(7), BodyId::Player(99)),
        ];
        app.world_mut().run_system_cached(contacts::react).unwrap();
        let navigation = app
            .world()
            .get::<entities::CreatureBehavior>(entity)
            .unwrap()
            .navigation
            .as_ref()
            .unwrap();
        let chase = navigation.chase.as_ref().unwrap();
        assert_eq!(chase.target, (mode > 1).then_some(BodyId::Player(first)));
        assert_eq!(
            navigation.collision_jump,
            if mode > 1 && first == 2 { 1. } else { 0. }
        );
        let mut expected_random = sc_core::noise::Random::new(1234);
        for _ in 0..if mode > 1 { 1 } else { 3 } {
            expected_random.unit();
        }
        assert_eq!(chase.random.state(), expected_random.state());
        if mode > 1 {
            assert_eq!(
                (chase.range, chase.remaining, chase.importance),
                (7., 7., 200.)
            );
        }
    }
}

#[test]
fn ecs_contact_catalog_reports_bad_data_without_poisoning_the_shared_defaults() {
    let chase = include_str!("../../../../data/chase24.json");
    let escape = include_str!("../../../../data/escape24.json");
    let combat = include_str!("../../../../data/combat24.json");
    assert!(contacts::Profiles::from_sources("{", escape, combat).is_err());
    assert!(contacts::Profiles::from_sources(chase, "{", combat).is_err());
    let mut bad_chase: serde_json::Value = serde_json::from_str(chase).unwrap();
    bad_chase["Wolf_Gray"]["touch"] = (-1.).into();
    assert!(
        contacts::Profiles::from_sources(&bad_chase.to_string(), escape, combat)
            .err()
            .unwrap()
            .contains("Wolf_Gray.touch")
    );
    let mut bad_escape: serde_json::Value = serde_json::from_str(escape).unwrap();
    bad_escape["profiles"]["Seagull"]["category"] = 3.into();
    assert!(contacts::Profiles::from_sources(chase, &bad_escape.to_string(), combat).is_err());
    let mut bad_combat: serde_json::Value = serde_json::from_str(combat).unwrap();
    bad_combat["profiles"]
        .as_object_mut()
        .unwrap()
        .remove("Player");
    assert!(contacts::Profiles::from_sources(chase, escape, &bad_combat.to_string()).is_err());
    assert!(contacts::Profiles::load().is_ok());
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
            motion: sc_world::locomotion_state::State {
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
    let projection = app
        .world()
        .get::<entities::CreatureProjection>(entity)
        .unwrap();
    assert_eq!(physical.body.position, projection.0.position);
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
    actor.view.personal_crafting.slots[0] = sc_world::inventory::Slot { value: 3, count: 2 };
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
    let terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    authority.set_terrain(terrain);
    let catalog = app.world_mut().remove_resource::<Catalog>().unwrap();
    authority.set_catalog(catalog);
    authority
        .restore_players(BTreeMap::from([(1, actor)]))
        .unwrap();
    authority
        .injure_resident(
            life::Injury {
                target: BodyId::Player(1),
                amount: 0.2,
                ignore: false,
                cause: "test".into(),
            },
            true,
        )
        .unwrap();
    let actor = authority.player(1).unwrap();
    assert!(actor.body.is_none());
    assert_eq!(actor.view.health, 0.8);
    assert_eq!(actor.life.as_ref().unwrap().last, 1.);
}

#[test]
fn ecs_dropped_items_collect_into_stable_player_order_and_remove_on_the_next_step() {
    let (mut app, actor) = fixture();
    let mut second = actor.clone();
    second.view.id = 2;
    let player2 = entities::spawn_player(app.world_mut(), second, true).unwrap();
    let player1 = entities::spawn_player(app.world_mut(), actor, true).unwrap();
    let mut pool = sc_world::pickables::Pickables::new(42);
    let id = pool.add(2, 7, [0.5, 65.75, 0.5], Some([0.; 3]), None, 0.);
    let state = pool.items.remove(0);
    let item = app
        .world_mut()
        .spawn(items::DroppedItem { state, order: 0 })
        .id();
    app.world_mut().resource_mut::<items::Pool>().0 = pool;
    app.world_mut().resource_mut::<Frame>().age = 1.;
    app.world_mut().run_schedule(items::PickupStep);
    assert_eq!(
        app.world()
            .get::<entities::Equipment>(player1)
            .unwrap()
            .inventory
            .slot(0)
            .count,
        7
    );
    assert_eq!(
        app.world()
            .get::<entities::Equipment>(player2)
            .unwrap()
            .inventory
            .slot(0)
            .count,
        0
    );
    assert!(
        app.world()
            .get::<items::DroppedItem>(item)
            .unwrap()
            .state
            .removed
    );
    assert!(
        app.world()
            .resource::<items::Pool>()
            .0
            .events
            .iter()
            .all(|e| !matches!(e, sc_world::pickables::Event::Removed(_)))
    );
    app.world_mut().run_schedule(items::PickupStep);
    assert!(app.world().get_entity(item).is_err());
    assert!(
        app.world()
            .resource::<items::Pool>()
            .0
            .events
            .iter()
            .any(|e| matches!(e, sc_world::pickables::Event::Removed(removed) if *removed == id))
    );
}

#[test]
fn ecs_point_body_matches_bulk_reference_with_entry_removals_and_population_lifetimes() {
    let (mut app, _) = fixture();
    let mut original = sc_world::pickables::Pickables::new(7);
    for i in 0..82 {
        original.add(
            2,
            1,
            [3.5, 65.75, 3.5],
            Some([0.; 3]),
            None,
            if i == 0 { 0. } else { 30. },
        );
    }
    original.items[0].removed = true;
    original.items[1].removed = true;
    let mut expected = original.clone();
    let mut expected_world = Terrain::new(42, true);
    for x in -1..=1 {
        for z in -1..=1 {
            expected_world.ensure(IVec2::new(x, z));
        }
    }
    // Use the same isolated floor as the ECS fixture, with all objects stationary
    // in loaded air. Population crosses 80 as pre-removed entries are visited.
    for chunk in expected_world.chunks.values_mut() {
        *chunk = sc_world::terrain::Chunk::empty();
    }
    for chunk in app
        .world_mut()
        .resource_mut::<Terrain>()
        .chunks
        .values_mut()
    {
        *chunk = sc_world::terrain::Chunk::empty();
    }
    for (order, state) in original.items.drain(..).enumerate() {
        app.world_mut().spawn(items::DroppedItem { state, order });
    }
    app.world_mut().resource_mut::<items::Pool>().0 = original;
    app.world_mut().resource_mut::<Frame>().age = 100.;
    let mut fluids = sc_world::fluids::Fluids::default();
    for _ in 0..2 {
        expected.update(
            &mut expected_world,
            &mut fluids,
            &mut [],
            100.,
            sc_world::protocol::DT,
        );
        app.world_mut().run_schedule(items::PickupStep);
        let mut query = app.world_mut().query::<&items::DroppedItem>();
        let mut actual: Vec<_> = query
            .iter(app.world())
            .map(|item| (item.order, item.state.clone()))
            .collect();
        actual.sort_by_key(|(order, _)| *order);
        assert_eq!(
            actual.into_iter().map(|(_, item)| item).collect::<Vec<_>>(),
            expected.items
        );
        assert_eq!(
            app.world().resource::<items::Pool>().0.random_state(),
            expected.random_state()
        );
    }
}

#[test]
fn ecs_corpse_loot_is_created_before_entity_removal_and_is_not_replayed() {
    let (mut app, _) = fixture();
    app.world_mut().resource_mut::<Rules>().seed = 42;
    let creature = Creature {
        constant_spawn: false,
        udder: None,
        navigation: None,
        model_state: None,
        loot: None,
        life: Some(sc_world::health::State {
            death_time: Some(0.),
            last: 0.,
            ..Default::default()
        }),
        home: [4., 0.],
        body: Some(Body {
            position: [4., 65., 0.],
            ..Default::default()
        }),
        view: CreatureView {
            pose: None,
            id: 8,
            model: "Cow_Brown".into(),
            position: [4., 65., 0.],
            yaw: 0.,
            phase: 0.,
            speed: 0.,
            health: 0.,
        },
    };
    let entity = entities::spawn_creature(app.world_mut(), creature).unwrap();
    app.world_mut().resource_mut::<Frame>().age = 1000.;
    app.world_mut().run_schedule(life::LifeStep);
    let events = app.world().resource::<life::Events>();
    assert!(!events.loot.is_empty());
    assert!(app.world().get_entity(entity).is_ok());
    assert!(
        app.world()
            .get::<entities::CreatureBehavior>(entity)
            .unwrap()
            .loot
            .as_ref()
            .unwrap()
            .dropped
    );
    app.world_mut().run_schedule(life::LifeStep);
    assert!(app.world().resource::<life::Events>().loot.is_empty());
    app.world_mut().resource_mut::<Frame>().age = 1003.;
    app.world_mut().run_schedule(life::LifeStep);
    assert!(app.world().resource::<life::Events>().remove.contains(&8));
}

#[test]
fn ecs_complete_step_materializes_death_drops_and_removes_only_the_expired_corpse() {
    let (mut app, mut actor) = fixture();
    actor.view.health = 0.;
    actor.view.inventory.add_slot(0, 2, 7);
    let player = entities::spawn_player(app.world_mut(), actor, false).unwrap();
    app.world_mut().resource_mut::<Rules>().seed = 42;
    let creature = Creature {
        constant_spawn: false,
        udder: None,
        navigation: None,
        model_state: None,
        loot: None,
        life: Some(sc_world::health::State {
            death_time: Some(0.),
            last: 0.,
            ..Default::default()
        }),
        home: [4., 0.],
        body: Some(Body {
            position: [4., 65., 0.],
            ..Default::default()
        }),
        view: CreatureView {
            pose: None,
            id: 8,
            model: "Cow_Brown".into(),
            position: [4., 65., 0.],
            yaw: 0.,
            phase: 0.,
            speed: 0.,
            health: 0.,
        },
    };
    let corpse = entities::spawn_creature(app.world_mut(), creature).unwrap();
    app.world_mut().resource_mut::<Frame>().age = 1000.;
    app.world_mut().run_schedule(AuthorityStep);
    assert!(app.world().get_entity(corpse).is_ok());
    let mut query = app.world_mut().query::<&items::DroppedItem>();
    let first = query.iter(app.world()).count();
    assert!(
        first > 1,
        "both player inventory and animal loot must become entities"
    );
    assert!(
        query
            .iter(app.world())
            .any(|i| i.state.value == 2 && i.state.count == 7)
    );
    app.world_mut().resource_mut::<Frame>().age = 1003.;
    app.world_mut().run_schedule(AuthorityStep);
    assert!(app.world().get_entity(corpse).is_err());
    assert!(
        !app.world()
            .resource::<entities::Identities>()
            .creatures
            .contains_key(&8)
    );
    assert!(app.world().get_entity(player).is_ok());
    assert_eq!(
        query.iter(app.world()).count(),
        first,
        "death effects must not replay"
    );
}

#[test]
fn ecs_metabolism_obeys_world_mechanics_and_stops_dead_players_breathing() {
    let (mut app, mut actor) = fixture();
    actor.view.food = 0.1;
    let entity = entities::spawn_player(app.world_mut(), actor, true).unwrap();
    app.world_mut().resource_mut::<Rules>().mechanics = false;
    app.world_mut().run_schedule(physiology::MetabolismStep);
    assert_eq!(
        app.world().get::<CharacterValues>(entity).unwrap().food,
        0.9
    );
    assert!(app.world().get::<Metabolism>(entity).unwrap().0.is_some());
    app.world_mut().get_mut::<Life>(entity).unwrap().health = 0.;
    app.world_mut()
        .get_mut::<CharacterValues>(entity)
        .unwrap()
        .food = 0.2;
    app.world_mut()
        .get_mut::<Metabolism>(entity)
        .unwrap()
        .0
        .as_mut()
        .unwrap()
        .breath
        .playing = true;
    app.world_mut().run_schedule(physiology::MetabolismStep);
    assert!(
        !app.world()
            .get::<Metabolism>(entity)
            .unwrap()
            .0
            .as_ref()
            .unwrap()
            .breath
            .playing
    );
    assert_eq!(
        app.world().get::<CharacterValues>(entity).unwrap().food,
        0.2
    );
}

#[test]
fn ecs_gear_rejects_stale_slots_then_transfers_and_preserves_armor_random_state() {
    use physiology::{Operation, Request, Requests, Transfer};
    let (mut app, mut actor) = fixture();
    let clothing = sc_world::clothing::State::starter(1);
    let slot = clothing
        .layers
        .iter()
        .position(|layer| !layer.is_empty())
        .unwrap();
    let source = clothing.slot(slot);
    actor.view.clothes = (&clothing).into();
    actor.clothing = Some(clothing);
    let entity = entities::spawn_player(app.world_mut(), actor, true).unwrap();
    let enqueue = |app: &mut App, target| {
        app.world_mut().resource_mut::<Requests>().0.push(Request {
            player: 1,
            operation: Operation::Transfer(Transfer {
                from: sc_world::clothing::FIRST + slot,
                to: 0,
                source,
                target,
                single: true,
                split: false,
            }),
        })
    };
    enqueue(&mut app, sc_world::inventory::Slot { value: 2, count: 1 });
    app.world_mut().run_schedule(physiology::GearStep);
    assert!(app.world().resource::<physiology::Events>().results[0].is_err());
    assert_eq!(
        app.world()
            .get::<entities::Equipment>(entity)
            .unwrap()
            .clothing
            .as_ref()
            .unwrap()
            .slot(slot),
        source
    );
    assert_eq!(
        app.world()
            .get::<entities::Equipment>(entity)
            .unwrap()
            .inventory
            .slot(0)
            .count,
        0
    );
    enqueue(&mut app, Default::default());
    app.world_mut().run_schedule(physiology::GearStep);
    assert!(app.world().resource::<physiology::Events>().results[0].is_ok());
    assert_eq!(
        app.world()
            .get::<entities::Equipment>(entity)
            .unwrap()
            .inventory
            .slot(0)
            .value,
        source.value
    );
    let before = app
        .world()
        .get::<entities::Equipment>(entity)
        .unwrap()
        .clothing
        .as_ref()
        .unwrap()
        .random
        .state();
    app.world_mut().resource_mut::<Requests>().0.push(Request {
        player: 1,
        operation: Operation::Armor(10.),
    });
    app.world_mut().run_schedule(physiology::GearStep);
    let events = app.world().resource::<physiology::Events>();
    let power = events.results[0].as_ref().unwrap();
    assert!((0. ..=10.).contains(power));
    let random = app
        .world()
        .get::<entities::Equipment>(entity)
        .unwrap()
        .clothing
        .as_ref()
        .unwrap()
        .random
        .state();
    assert_ne!(random, before);
}

#[test]
fn altitude_scales_stamina_exertion_in_sc25() {
    use sc_world::balance::Preset;
    let (mut app, mut actor) = fixture();
    actor.metabolism = Some(sc_world::metabolism::State::new(actor.view.food, 42, 0.8));
    let entity = entities::spawn_player(app.world_mut(), actor, true).unwrap();
    let dt = app.world().resource::<Frame>().dt;
    for (preset, altitude, jump, multiplier) in [
        (Preset::Sc24, 255., 1., 1.),
        (Preset::Sc25, 128., 1., 1.),
        (Preset::Sc25, 191.5, 1., 2.25),
        (Preset::Sc25, 300., 1., 3.5),
        (Preset::Sc25, 255., 0., 3.5),
    ] {
        app.insert_resource(preset);
        let world = app.world_mut();
        world.get_mut::<PhysicalBody>(entity).unwrap().body.position[1] = altitude;
        let mut metabolism = world.get_mut::<Metabolism>(entity).unwrap();
        let state = metabolism.0.as_mut().unwrap();
        state.stamina = 0.5;
        state.last_jump = jump;
        world.run_schedule(physiology::MetabolismStep);
        let state = world.get::<Metabolism>(entity).unwrap().0.as_ref().unwrap();
        let speed = state.factors.unwrap().speed.max(0.75);
        let expected = 0.5 + 0.07 * dt - 0.025 * jump * multiplier / speed;
        assert!((state.stamina - expected).abs() < 1e-6);
    }
}

#[test]
fn ecs_metabolism_ignores_uninitialized_body_immersion_until_preparation() {
    let (mut app, mut actor) = fixture();
    actor.body = None;
    actor.metabolism = Some(sc_world::metabolism::State::new(actor.view.food, 42, 0.8));
    actor.metabolism.as_mut().unwrap().stamina = 0.1;
    let entity = entities::spawn_player(app.world_mut(), actor, true).unwrap();
    {
        let mut body = app.world_mut().get_mut::<PhysicalBody>(entity).unwrap();
        body.body.immersion_depth = 3.;
        body.body.immersion_factor = 1.;
    }
    app.world_mut().run_schedule(physiology::MetabolismStep);
    assert!(
        app.world()
            .get::<Metabolism>(entity)
            .unwrap()
            .0
            .as_ref()
            .unwrap()
            .breath
            .playing
    );
    app.world_mut()
        .entity_mut(entity)
        .remove::<entities::BodyPending>();
    app.world_mut().run_schedule(physiology::MetabolismStep);
    assert!(
        !app.world()
            .get::<Metabolism>(entity)
            .unwrap()
            .0
            .as_ref()
            .unwrap()
            .breath
            .playing
    );
}

#[test]
fn ecs_feeding_validates_observed_slots_and_consumes_food_once() {
    use sc_world::inventory::Slot;
    use physiology::{Operation, Request, Requests, Transfer};
    let (mut app, mut actor) = fixture();
    actor.view.food = 0.3;
    actor.view.inventory = sc_world::inventory::Inventory::default();
    actor.view.inventory.add_slot(0, 131, 3);
    let source = actor.view.inventory.slot(0);
    let target = actor.clothing.as_ref().unwrap().slot(0);
    let entity = entities::spawn_player(app.world_mut(), actor, true).unwrap();
    let request = |target| Request {
        player: 1,
        operation: Operation::Transfer(Transfer {
            from: 0,
            to: sc_world::clothing::FIRST,
            source,
            target,
            single: false,
            split: false,
        }),
    };
    app.world_mut()
        .resource_mut::<Requests>()
        .0
        .push(request(Slot { value: 2, count: 1 }));
    app.world_mut().run_schedule(physiology::GearStep);
    assert!(app.world().resource::<physiology::Events>().results[0].is_err());
    assert_eq!(
        app.world().get::<CharacterValues>(entity).unwrap().food,
        0.3
    );
    assert!(app.world().get::<Metabolism>(entity).unwrap().0.is_none());
    assert_eq!(
        app.world()
            .get::<entities::Equipment>(entity)
            .unwrap()
            .inventory
            .slot(0),
        source
    );
    app.world_mut()
        .resource_mut::<Requests>()
        .0
        .push(request(target));
    app.world_mut().run_schedule(physiology::GearStep);
    let events = app.world().resource::<physiology::Events>();
    assert!(events.results[0].is_ok());
    assert_eq!(events.disease.len(), 2);
    assert!(matches!(
        events.disease[0],
        disease::Effect::Sound {
            directory: "Audio/Creatures/HumanEat",
            minimum: 2.,
            ..
        }
    ));
    assert_eq!(
        app.world().get::<CharacterValues>(entity).unwrap().food,
        0.3 + 0.15
    );
    assert_eq!(
        app.world()
            .get::<Conditions>(entity)
            .unwrap()
            .food_statistics
            .eaten,
        1
    );
    assert_eq!(
        app.world()
            .get::<entities::Equipment>(entity)
            .unwrap()
            .inventory
            .slot(0)
            .count,
        2
    );
    let random = app
        .world()
        .get::<Metabolism>(entity)
        .unwrap()
        .0
        .as_ref()
        .unwrap()
        .random
        .state();
    app.world_mut()
        .resource_mut::<Requests>()
        .0
        .push(request(target));
    app.world_mut().run_schedule(physiology::GearStep);
    assert!(app.world().resource::<physiology::Events>().results[0].is_err());
    assert_eq!(
        app.world()
            .get::<Metabolism>(entity)
            .unwrap()
            .0
            .as_ref()
            .unwrap()
            .random
            .state(),
        random
    );
    assert!(
        app.world()
            .resource::<physiology::Events>()
            .disease
            .is_empty()
    );
}

#[test]
fn ecs_bucket_feeding_keeps_stacks_and_returns_the_empty_bucket() {
    use physiology::{Operation, Request, Requests, Transfer};
    let (mut app, mut actor) = fixture();
    actor.view.food = 0.3;
    actor.view.inventory = sc_world::inventory::Inventory::default();
    // Survival buckets do not stack. The creative inventory supplies the real
    // whole-stack case covered by the original widget processing rules.
    actor.view.inventory.creative = true;
    assert!(actor.view.inventory.add_slot(0, 110, 1));
    let stack = actor.view.inventory.slot(0).count;
    let target = actor.clothing.as_ref().unwrap().slot(0);
    let entity = entities::spawn_player(app.world_mut(), actor, true).unwrap();
    let request = |count| Request {
        player: 1,
        operation: Operation::Transfer(Transfer {
            from: 0,
            to: sc_world::clothing::FIRST,
            source: sc_world::inventory::Slot { value: 110, count },
            target,
            single: false,
            split: false,
        }),
    };
    app.world_mut()
        .resource_mut::<Requests>()
        .0
        .push(request(stack));
    app.world_mut().run_schedule(physiology::GearStep);
    assert!(app.world().resource::<physiology::Events>().results[0].is_ok());
    assert_eq!(
        app.world()
            .get::<entities::Equipment>(entity)
            .unwrap()
            .inventory
            .slot(0)
            .count,
        stack
    );
    assert_eq!(
        app.world().get::<CharacterValues>(entity).unwrap().food,
        0.3
    );
    assert!(
        app.world()
            .resource::<physiology::Events>()
            .disease
            .is_empty()
    );
    assert_eq!(
        app.world()
            .get::<Conditions>(entity)
            .unwrap()
            .food_statistics
            .eaten,
        0
    );
    {
        let mut equipment = app
            .world_mut()
            .get_mut::<entities::Equipment>(entity)
            .unwrap();
        equipment.inventory.creative = false;
        equipment.inventory.slots[0] = sc_world::inventory::Slot {
            value: 110,
            count: 1,
        };
    }
    app.world_mut()
        .resource_mut::<Requests>()
        .0
        .push(request(1));
    app.world_mut().run_schedule(physiology::GearStep);
    assert!(app.world().resource::<physiology::Events>().results[0].is_ok());
    assert_eq!(
        app.world()
            .get::<entities::Equipment>(entity)
            .unwrap()
            .inventory
            .slot(0),
        sc_world::inventory::Slot {
            value: 90,
            count: 1
        }
    );
    assert_eq!(
        app.world().get::<CharacterValues>(entity).unwrap().food,
        0.3 + 0.15
    );
    assert_eq!(
        app.world()
            .get::<Conditions>(entity)
            .unwrap()
            .food_statistics
            .eaten,
        1
    );
}

#[test]
fn ecs_sickness_delayed_injury_precedes_nausea_and_offline_players_are_untouched() {
    let (mut app, mut actor) = fixture();
    actor.view.health = 0.15;
    actor.sickness = Some(sc_world::sickness::State {
        duration: 10.,
        pending: vec![sc_world::sickness::Pending {
            at: 3.,
            injury: Some(0.1),
        }],
        ..Default::default()
    });
    let mut resident = actor.clone();
    resident.view.id = 2;
    let offline = entities::spawn_player(app.world_mut(), resident, false).unwrap();
    let entity = entities::spawn_player(app.world_mut(), actor, true).unwrap();
    {
        let mut frame = app.world_mut().resource_mut::<Frame>();
        frame.game_time = 3.;
        frame.dt = 0.1;
    }
    app.world_mut().run_schedule(physiology::SicknessStep);
    let snapshot = entities::actor_snapshot(app.world(), entity).unwrap();
    assert_eq!(snapshot.view.health, 0.15 - 0.1);
    let state = snapshot.sickness.as_ref().unwrap();
    assert_eq!(state.last_nausea, Some(3.));
    assert!(
        state.pending.is_empty(),
        "nausea must observe the already reduced health"
    );
    assert_eq!(snapshot.food_statistics.puked, 1);
    assert_eq!(state.puke.as_ref().unwrap().duration, 0.1);
    assert_eq!(
        snapshot.view.sickness.as_ref().unwrap().look_order,
        state.look_order
    );
    assert_eq!(app.world().get::<Life>(offline).unwrap().health, 0.15);
    assert_eq!(
        app.world()
            .get::<Conditions>(offline)
            .unwrap()
            .sickness
            .as_ref()
            .unwrap()
            .pending
            .len(),
        1
    );
    let events = &app.world().resource::<physiology::Events>().disease;
    assert_eq!(
        events
            .iter()
            .filter(|effect| matches!(effect, disease::Effect::Sound { .. }))
            .count(),
        2
    );
    assert!(matches!(
        events.last(),
        Some(disease::Effect::Noise { player: 1, .. })
    ));
}

#[test]
fn ecs_full_schedule_retains_disease_events_and_shared_voice_cooldown() {
    let (mut app, mut actor) = fixture();
    actor.sickness = Some(sc_world::sickness::State {
        duration: 900.,
        ..Default::default()
    });
    let entity = entities::spawn_player(app.world_mut(), actor, true).unwrap();
    {
        let mut frame = app.world_mut().resource_mut::<Frame>();
        frame.game_time = 3.;
        frame.age = 3.;
        frame.dt = 0.1;
    }
    app.world_mut().run_schedule(AuthorityStep);
    assert!(
        app.world()
            .resource::<physiology::Events>()
            .disease
            .iter()
            .any(|effect| matches!(effect, disease::Effect::Noise { player: 1, .. }))
    );
    let first_random = app
        .world()
        .get::<Conditions>(entity)
        .unwrap()
        .vital_sounds
        .as_ref()
        .unwrap()
        .1
        .state();
    // The existing health pain and sickness moan use the same voice timer/RNG.
    app.world_mut().get_mut::<Life>(entity).unwrap().health -= 0.1;
    app.world_mut().run_schedule(life::LifeStep);
    assert_eq!(
        app.world()
            .get::<Conditions>(entity)
            .unwrap()
            .vital_sounds
            .as_ref()
            .unwrap()
            .1
            .state(),
        first_random
    );
    app.world_mut().resource_mut::<Rules>().mechanics = false;
    app.world_mut().run_schedule(physiology::SicknessStep);
    assert_eq!(
        app.world()
            .get::<Conditions>(entity)
            .unwrap()
            .sickness
            .as_ref()
            .unwrap()
            .duration,
        0.
    );
}

#[test]
fn ecs_sleep_request_checks_shelter_and_strict_wake_delay_then_handles_attacks() {
    let (mut app, mut actor) = fixture();
    actor.body.as_mut().unwrap().standing = Some(2);
    actor.fatigue = Some(sc_world::sleep::Fatigue::new(0.5));
    let entity = entities::spawn_player(app.world_mut(), actor, true).unwrap();
    let request = |command| rest::Request { player: 1, command };
    app.world_mut().resource_mut::<Frame>().age = 100.;
    app.world_mut()
        .resource_mut::<rest::Requests>()
        .0
        .push(request(rest::Command::Sleep));
    app.world_mut().run_schedule(physiology::RestRequestStep);
    assert!(matches!(
        &app.world().resource::<physiology::Events>().notices[0].1,
        sc_world::protocol::ServerMessage::SleepNotice {
            reason: sc_world::sleep::Notice::Shelter,
            ..
        }
    ));
    assert!(!app.world().resource::<physiology::Events>().save_requested);
    for x in -1..=1 {
        for z in -1..=1 {
            let point = IVec3::new(x, 68, z);
            app.world_mut()
                .resource_mut::<Terrain>()
                .chunks
                .get_mut(&sc_world::terrain::key(point))
                .unwrap()
                .set_value(x & 15, 68, z & 15, 2);
        }
    }
    app.world_mut()
        .resource_mut::<rest::Requests>()
        .0
        .push(request(rest::Command::Sleep));
    app.world_mut().run_schedule(physiology::RestRequestStep);
    assert!(app.world().resource::<physiology::Events>().results[0].is_ok());
    assert_eq!(
        app.world()
            .get::<Conditions>(entity)
            .unwrap()
            .sleep
            .as_ref()
            .unwrap()
            .start,
        Some(100.)
    );
    app.world_mut().resource_mut::<Frame>().age = 110.;
    app.world_mut()
        .resource_mut::<rest::Requests>()
        .0
        .push(request(rest::Command::Wake));
    app.world_mut().run_schedule(physiology::RestRequestStep);
    assert!(app.world().resource::<physiology::Events>().results[0].is_err());
    app.world_mut().resource_mut::<Frame>().age = 110.01;
    app.world_mut().resource_mut::<Frame>().game_time = 300.;
    app.world_mut()
        .resource_mut::<rest::Requests>()
        .0
        .push(request(rest::Command::Wake));
    app.world_mut().run_schedule(physiology::RestRequestStep);
    let conditions = app.world().get::<Conditions>(entity).unwrap();
    assert!(!conditions.sleep.as_ref().unwrap().sleeping());
    assert_eq!(conditions.personal_spawn, Some([0.5, 65.1, 0.5]));
    assert_eq!(conditions.sleep.as_ref().unwrap().pending[0].at, 302.);
    app.world_mut()
        .resource_mut::<rest::Requests>()
        .0
        .push(request(rest::Command::Sleep));
    app.world_mut().run_schedule(physiology::RestRequestStep);
    app.world_mut()
        .resource_mut::<strikes::Requests>()
        .0
        .push(strikes::Request {
            target: BodyId::Player(1),
            source: Some(strikes::Source {
                id: BodyId::Creature(7),
                mass: 75.,
                name: "Wolf".into(),
                verbs: vec!["killed".into()],
            }),
            power: 0.1,
            direction: Vec3::X,
            melee: true,
            experience: false,
        });
    app.world_mut().run_schedule(strikes::StrikeStep);
    let conditions = app.world().get::<Conditions>(entity).unwrap();
    assert!(!conditions.sleep.as_ref().unwrap().sleeping());
    assert_eq!(conditions.fatigue.as_ref().unwrap().last_attack, Some(300.));
    assert!(
        app.world().resource::<strikes::Events>().results[0]
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap()
            .save_requested
    );
    assert!(app.world().get::<Life>(entity).unwrap().health < 1.);
}

#[test]
fn ecs_sleep_fade_uses_presented_frame_time_and_leaves_offline_residents_unchanged() {
    let (mut app, mut actor) = fixture();
    let mut sleep = sc_world::sleep::State::default();
    sleep.sleep(100., true, &mut actor.sleep_statistics);
    sleep.factor = 0.25;
    actor.sleep = Some(sleep);
    actor.fatigue = Some(sc_world::sleep::Fatigue::new(0.5));
    let mut resident = actor.clone();
    resident.view.id = 2;
    let offline = entities::spawn_player(app.world_mut(), resident, false).unwrap();
    let entity = entities::spawn_player(app.world_mut(), actor, true).unwrap();
    {
        let mut frame = app.world_mut().resource_mut::<Frame>();
        frame.age = 101.;
        frame.game_time = 10000.;
        frame.dt = 0.05;
    }
    app.world_mut().resource_mut::<rest::Clock>().fade_dt = 1. / 60.;
    app.world_mut().run_schedule(physiology::SleepStep);
    let conditions = app.world().get::<Conditions>(entity).unwrap();
    assert_eq!(conditions.sleep.as_ref().unwrap().factor, 0.25 + 0.33 / 60.);
    assert_eq!(conditions.sleep_statistics.slept, f64::from(0.05f32));
    assert_eq!(
        app.world()
            .get::<Conditions>(offline)
            .unwrap()
            .sleep
            .as_ref()
            .unwrap()
            .factor,
        0.25
    );
}

#[test]
fn ecs_fatigue_exhaustion_shares_metabolic_random_and_closes_player_panels() {
    let (mut app, mut actor) = fixture();
    actor.fatigue = Some(sc_world::sleep::Fatigue::new(0.));
    actor.open_bench = Some([1, 65, 1]);
    actor.crossbow_drag = Some(3);
    actor.inspecting_stats = true;
    actor.metabolism = Some(sc_world::metabolism::State::new(
        actor.view.food,
        42,
        actor.clothing.as_ref().unwrap().density,
    ));
    let random = actor.metabolism.as_ref().unwrap().random.state();
    let entity = entities::spawn_player(app.world_mut(), actor, true).unwrap();
    app.world_mut().run_schedule(physiology::FatigueStep);
    let conditions = app.world().get::<Conditions>(entity).unwrap();
    assert!(conditions.sleep.as_ref().unwrap().sleeping());
    assert!(!conditions.sleep.as_ref().unwrap().manual);
    assert_eq!(conditions.sleep_statistics.went, 1);
    assert_ne!(
        app.world()
            .get::<Metabolism>(entity)
            .unwrap()
            .0
            .as_ref()
            .unwrap()
            .random
            .state(),
        random
    );
    let actions = app.world().get::<entities::Actions>(entity).unwrap();
    assert!(
        actions.open_bench.is_none()
            && actions.crossbow_drag.is_none()
            && !actions.inspecting_stats
    );
    assert!(app.world().resource::<physiology::Events>().save_requested);
}

#[test]
fn ecs_wetness_uses_prepared_body_and_notices_use_network_time_during_sleep_acceleration() {
    let (mut app, mut actor) = fixture();
    actor.body = None;
    let entity = entities::spawn_player(app.world_mut(), actor, true).unwrap();
    {
        let mut body = app.world_mut().get_mut::<PhysicalBody>(entity).unwrap();
        body.body.immersion_factor = 1.;
        body.body.immersion_fluid = Some(18);
    }
    {
        let mut frame = app.world_mut().resource_mut::<Frame>();
        frame.game_time = 10000.;
        frame.dt = 0.1;
    }
    app.world_mut().run_schedule(physiology::VitalsStep);
    assert_eq!(
        app.world()
            .get::<Conditions>(entity)
            .unwrap()
            .vitals
            .wetness,
        0.
    );
    app.world_mut()
        .entity_mut(entity)
        .remove::<entities::BodyPending>();
    app.world_mut().run_schedule(physiology::VitalsStep);
    assert!(
        app.world()
            .get::<Conditions>(entity)
            .unwrap()
            .vitals
            .wetness
            > 0.5
    );
    {
        let mut conditions = app.world_mut().get_mut::<Conditions>(entity).unwrap();
        conditions.vitals.wetness = 1.;
        conditions.vitals.pending = vec![sc_world::vitals::Pending { at: 2., kind: 0 }];
    }
    app.world_mut().run_schedule(physiology::VitalNoticesStep);
    assert!(
        app.world()
            .resource::<physiology::Events>()
            .notices
            .is_empty()
    );
    app.world_mut().resource_mut::<Frame>().tick = 60;
    app.world_mut().run_schedule(physiology::VitalNoticesStep);
    assert_eq!(
        app.world().resource::<physiology::Events>().notices.len(),
        1
    );
    assert!(
        app.world()
            .get::<Conditions>(entity)
            .unwrap()
            .vitals
            .pending
            .is_empty()
    );
    app.world_mut().run_schedule(physiology::VitalNoticesStep);
    assert!(
        app.world()
            .resource::<physiology::Events>()
            .notices
            .is_empty()
    );
}

#[test]
fn ecs_bed_profiles_validate_at_load_instead_of_panicking_during_sleep_requests() {
    assert!(rest::Beds::from_json("[]").is_err());
    assert!(rest::Beds::from_json("[NaN]").is_err());
    let values = vec![-1.; 1024];
    assert!(rest::Beds::from_json(&serde_json::to_string(&values).unwrap()).is_err());
    assert!(rest::Beds::load().unwrap().suitability(2) > 0.);
}

#[test]
fn ecs_conditions_keep_owned_inventory_and_cold_body_across_all_five_stages() {
    let (mut app, mut actor) = fixture();
    actor.body = None;
    actor.sleep = None;
    actor.fatigue = Some(sc_world::sleep::Fatigue::new(0.));
    actor.view.food = 0.5;
    let slots = actor.view.inventory.slots.as_ptr();
    let terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let mut authority = AuthorityWorld::new().unwrap();
    authority.set_terrain(terrain);
    let output = authority
        .player_update(
            Rules::default(),
            Frame::default(),
            physiology::Pass::Conditions,
            (BTreeMap::from([(1, actor)])).into(),
            physiology::Context {
                sleep_clock: Some(rest::Clock::default()),
            },
        )
        .unwrap();
    assert_eq!(output.events.len(), 5);
    assert!(output.events.iter().all(|events| events.error.is_none()));
    assert!(!output.events[0].save_requested);
    assert!(
        output.events[1].save_requested,
        "fatigue-induced sleep retains its own delivery stage"
    );
    assert!(!output.events[2].save_requested);
    assert!(output.events[1].disease.iter().any(|effect| matches!(
        effect,
        disease::Effect::Sound {
            directory: "Audio/Creatures/MaleMoan",
            ..
        }
    )));
    let actor = &output.players[&1];
    assert_eq!(actor.view.inventory.slots.as_ptr(), slots);
    assert!(actor.body.is_none());
    assert!(actor.metabolism.is_some());
    assert!(actor.sleep.as_ref().unwrap().sleeping());
    assert!(actor.view.sleep.as_ref().unwrap().sleeping);
    assert!(
        authority
            .world
            .resource::<entities::Identities>()
            .players
            .is_empty()
    );
}

#[test]
fn ecs_conditions_stop_after_a_fault_and_restore_owned_state_before_reporting_it() {
    let (mut app, mut actor) = fixture();
    actor.body = None;
    actor.clothing = None;
    actor.sleep = None;
    actor.metabolism = None;
    actor.fatigue = None;
    let slots = actor.view.inventory.slots.as_ptr();
    let terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let mut authority = AuthorityWorld::new().unwrap();
    authority.set_terrain(terrain);
    let output = authority
        .player_update(
            Rules::default(),
            Frame::default(),
            physiology::Pass::Conditions,
            (BTreeMap::from([(1, actor)])).into(),
            physiology::Context {
                sleep_clock: Some(rest::Clock::default()),
            },
        )
        .unwrap();
    assert_eq!(output.events.len(), 1);
    assert_eq!(
        output.events[0].error.as_deref(),
        Some("Player clothing is missing")
    );
    let actor = &output.players[&1];
    assert_eq!(actor.view.inventory.slots.as_ptr(), slots);
    assert!(actor.sleep.is_none() && actor.fatigue.is_none() && actor.metabolism.is_none());
    assert!(actor.body.is_none());
    assert!(
        authority
            .world
            .resource::<entities::Identities>()
            .players
            .is_empty()
    );
}

pub(super) fn model_creature(id: u64, template: &str, position: [f32; 3]) -> Creature {
    Creature {
        constant_spawn: false,
        udder: None,
        navigation: None,
        model_state: None,
        loot: None,
        life: None,
        home: [position[0], position[2]],
        body: Some(Body {
            position,
            standing: Some(2),
            velocity: [0., 0., -2.],
            ..Default::default()
        }),
        view: CreatureView {
            id,
            model: template.into(),
            position,
            yaw: 0.,
            phase: 0.,
            speed: 0.,
            health: 1.,
            pose: None,
        },
    }
}

#[test]
fn ecs_rig_update_matches_scalar_pose_and_preserves_saved_footstep_order() {
    let (mut app, _) = fixture();
    let terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let mut authority = AuthorityWorld::new().unwrap();
    authority.set_terrain(terrain);
    let profile = &authority.model_profiles().quadrupeds.profiles["Cow"];
    let mut state = sc_world::creature_model::State::new(42, 8.);
    state.footsteps = 0.99;
    let mut expected = state.clone();
    let first = model_creature(99, "Cow", [0.5, 65., 0.5]);
    let walk_speed = first.body.as_ref().unwrap().profile.walk;
    assert!(expected.update(
        profile,
        &sc_world::quadruped::Context {
            dt: 0.1,
            time: 10.,
            speed: 2.,
            walk_speed,
            slip: None,
            standing: true,
            immersion: 0.,
            feed: false,
            attack: false,
            health: 1.,
            change: 0.,
            despawn: None,
            look: [0.; 2],
        },
        profile.neck.unwrap(),
        10.
    ));
    let mut creatures = vec![first, model_creature(1, "Cow", [2.5, 65., 0.5])];
    for creature in &mut creatures {
        creature.model_state = Some(state.clone());
    }
    let output = authority
        .creature_models(
            Rules::default(),
            Frame {
                age: 10.,
                game_time: 10.,
                dt: 0.1,
                ..Default::default()
            },
            models::Pass::All,
            creatures.into(),
        )
        .unwrap();
    assert!(output.events.error.is_none());
    assert_eq!(
        output
            .creatures
            .iter()
            .map(|creature| creature.view.id)
            .collect::<Vec<_>>(),
        vec![99, 1]
    );
    assert_eq!(output.events.footsteps.len(), 2);
    for (index, footstep) in output.events.footsteps.iter().enumerate() {
        let models::Footstep::Step { position, .. } = footstep else {
            panic!("Unexpected canter")
        };
        assert_eq!(*position, [0.5 + 2. * index as f32, 65., 0.5]);
        let model = output.creatures[index].model_state.as_ref().unwrap();
        assert_eq!(model.view, expected.view);
        assert_eq!(model.random.state(), expected.random.state());
    }
}

#[test]
fn ecs_creature_snapshot_combines_pose_with_canonical_health_heading_and_template() {
    let (mut app, _) = fixture();
    let mut creature = model_creature(3, "Cow", [0.5, 65., 0.5]);
    creature.view.health = 0.;
    creature.body.as_mut().unwrap().velocity = [0.; 3];
    let entity = entities::spawn_creature(app.world_mut(), creature).unwrap();
    step(&mut app);
    let snapshot = entities::creature_snapshot(app.world(), entity)
        .unwrap()
        .view;
    assert_eq!(snapshot.id, 3);
    assert_eq!(snapshot.model, "Cow");
    assert_eq!(snapshot.health, 0.);
    assert_eq!(
        snapshot.yaw,
        app.world()
            .get::<entities::CreatureFacing>(entity)
            .unwrap()
            .0
    );
    assert!(snapshot.pose.as_ref().unwrap().death > 0.);
    assert_eq!(app.world().get::<Life>(entity).unwrap().health, 0.);
}

#[test]
fn ecs_models_keep_cold_creatures_uninitialized_but_fade_unanimated_spawns() {
    let (mut app, _) = fixture();
    let terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let mut authority = AuthorityWorld::new().unwrap();
    authority.set_terrain(terrain);
    let mut cow = model_creature(2, "Cow", [0.5, 65., 0.5]);
    cow.body = None;
    let mut unanimated = model_creature(1, "Unanimated test resident", [2.5, 65., 0.5]);
    unanimated.body = None;
    let mut state = sc_world::creature_model::State::new(42, 0.);
    state.spawn_duration = 0.25;
    unanimated.model_state = Some(state);
    let output = authority
        .creature_models(
            Rules::default(),
            Frame {
                age: 0.125,
                ..Default::default()
            },
            models::Pass::All,
            vec![cow, unanimated].into(),
        )
        .unwrap();
    assert!(output.creatures[0].model_state.is_none());
    assert!(
        output
            .creatures
            .iter()
            .all(|creature| creature.body.is_none())
    );
    assert_eq!(output.creatures[1].view.pose.as_ref().unwrap().opacity, 0.5);
    assert!(output.events.footsteps.is_empty());
}

#[test]
fn ecs_death_side_request_preserves_its_choice_once_the_body_is_falling() {
    let (mut app, _) = fixture();
    let terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let mut authority = AuthorityWorld::new().unwrap();
    authority.set_terrain(terrain);
    let creature = model_creature(3, "Cow", [0.5, 65., 0.5]);
    let output = authority
        .creature_models(
            Rules::default(),
            Frame::default(),
            models::Pass::DeathSide {
                creature: 3,
                attacker: Vec3::new(5., 65., 0.5),
            },
            vec![creature].into(),
        )
        .unwrap();
    let mut creature = output.creatures.into_iter().next().unwrap();
    assert_eq!(creature.model_state.as_ref().unwrap().view.death_side, 1.);
    creature.model_state.as_mut().unwrap().view.death = 0.1;
    let output = authority
        .creature_models(
            Rules::default(),
            Frame::default(),
            models::Pass::DeathSide {
                creature: 3,
                attacker: Vec3::new(-5., 65., 0.5),
            },
            vec![creature].into(),
        )
        .unwrap();
    assert_eq!(
        output.creatures[0]
            .model_state
            .as_ref()
            .unwrap()
            .view
            .death_side,
        1.
    );
    assert!(output.events.footsteps.is_empty());
}

#[test]
fn ecs_missing_death_side_target_reports_an_error_without_running_a_model_update() {
    let (mut app, _) = fixture();
    let terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let mut authority = AuthorityWorld::new().unwrap();
    authority.set_terrain(terrain);
    let creature = model_creature(3, "Cow", [0.5, 65., 0.5]);
    let output = authority
        .creature_models(
            Rules::default(),
            Frame::default(),
            models::Pass::DeathSide {
                creature: 99,
                attacker: Vec3::ZERO,
            },
            vec![creature].into(),
        )
        .unwrap();
    assert!(output.events.error.is_some());
    assert!(output.creatures[0].model_state.is_none());
    assert!(output.events.footsteps.is_empty());
    app.world_mut()
        .insert_resource(authority.world.remove_resource::<Terrain>().unwrap());
    let entity = entities::spawn_creature(
        app.world_mut(),
        output.creatures.into_iter().next().unwrap(),
    )
    .unwrap();
    app.world_mut()
        .resource_mut::<models::DeathSides>()
        .0
        .push((99, Vec3::ZERO));
    app.world_mut().run_schedule(models::ModelsStep);
    assert!(app.world().resource::<models::Events>().error.is_some());
    assert!(
        app.world()
            .get::<entities::CreatureModel>(entity)
            .unwrap()
            .0
            .is_none()
    );
}

#[test]
fn model_catalog_errors_are_reported_and_cached_profiles_are_shared() {
    assert!(sc_world::bird_profile::from_xml("<Database>", "{}").is_err());
    assert!(sc_world::fish_profile::from_xml("<Database>").is_err());
    let xml = sc_world::body_profile::reference_xml().unwrap();
    assert!(sc_world::bird_profile::from_xml(xml, "{}").is_err());
    assert!(
        sc_world::fish_profile::from_xml(
            &xml.replace("SwimAnimationSpeed", "MissingSwimAnimationSpeed")
        )
        .is_err()
    );
    let sizes = BTreeMap::from([("BoxSize".into(), "1,NaN,2".into())]);
    assert!(sc_world::bird_profile::size(&sizes).is_err());
    assert!(std::sync::Arc::ptr_eq(
        &sc_world::bird_profile::profiles().unwrap(),
        &sc_world::bird_profile::profiles().unwrap()
    ));
    assert!(std::sync::Arc::ptr_eq(
        &sc_world::fish_profile::profiles().unwrap(),
        &sc_world::fish_profile::profiles().unwrap()
    ));
    let pose = sc_world::creature_model::View::default();
    for name in ["Leg0", "Leg5", "LegUnknown"] {
        assert_eq!(pose.delta(name, 1.), bevy::math::Mat4::IDENTITY);
    }
}
