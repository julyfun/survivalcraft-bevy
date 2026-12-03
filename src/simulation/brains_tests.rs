use super::*;
use crate::animal_eating::Food as _;
fn fixture() -> (App, crate::authority::Actor) {
    let (mut app, actor) = crate::simulation::tests::fixture();
    app.world_mut()
        .insert_resource(Catalog::load(std::path::Path::new("assets")).unwrap());
    app.world_mut().insert_resource(Policy {
        enabled: true,
        sky: 1.,
    });
    app.world_mut().resource_mut::<Rules>().seed = 42;
    app.world_mut().insert_resource(Frame {
        tick: 60,
        game_time: 2.,
        age: 2.,
        ..Default::default()
    });
    (app, actor)
}
fn creature(app: &mut App, id: u64, name: &str, position: Vec3) -> Entity {
    let profile = app.world().resource::<Catalog>().bodies[name];
    let (mut c, _) = CreatureBundle::born(CreatureBirth {
        id,
        template: name,
        position,
        yaw: 0.,
        duration: 2.,
        seed: 42,
        age: 0.,
        profile,
    })
    .into_legacy()
    .unwrap();
    c.body.as_mut().unwrap().standing = Some(2);
    spawn_creature(app.world_mut(), c).unwrap()
}
fn point(app: &mut App, value: u32, count: u32, at: Vec3) -> (Entity, u64) {
    let state = app.world_mut().resource_mut::<items::Pool>().0.create(
        value,
        count,
        at.to_array(),
        Some([0.; 3]),
        None,
        0.,
    );
    let id = state.id;
    let order = app
        .world_mut()
        .query::<&items::DroppedItem>()
        .iter(app.world())
        .count();
    (
        app.world_mut()
            .spawn(items::DroppedItem { state, order })
            .id(),
        id,
    )
}
fn run(app: &mut App) {
    app.world_mut().run_schedule(BrainStep);
    assert!(
        app.world().resource::<Events>().error.is_none(),
        "{:?}",
        app.world().resource::<Events>().error
    );
}

#[test]
fn ecs_brains_keep_resident_entities_and_initialize_aliases_and_loaded_motion_only_once() {
    let (mut app, _) = fixture();
    let bird = creature(&mut app, 9, "Duck", Vec3::new(3.5, 65., 3.5));
    let cow = creature(&mut app, 2, "Cow", Vec3::new(0.5, 65., 0.5));
    run(&mut app);
    assert_eq!(app.world().get::<Identity>(cow).unwrap().name, "Cow_Brown");
    assert_eq!(
        app.world().get::<CreatureIdentity>(cow).unwrap().model,
        "Cow_Brown"
    );
    assert_eq!(
        app.world().get::<CreatureProjection>(cow).unwrap().0.model,
        "Cow_Brown"
    );
    assert!(app.world().resource::<Events>().save);
    assert_eq!(
        (
            app.world().get::<CreatureOrder>(cow).unwrap().0,
            app.world().get::<CreatureOrder>(bird).unwrap().0
        ),
        (0, 1)
    );
    let before = app
        .world()
        .get::<CreatureBehavior>(cow)
        .unwrap()
        .navigation
        .as_ref()
        .unwrap()
        .motion_random
        .state();
    app.world_mut().resource_mut::<Frame>().game_time += f64::from(DT);
    run(&mut app);
    assert_eq!(app.world().resource::<Identities>().creatures[&2], cow);
    assert_eq!(app.world().resource::<Identities>().creatures[&9], bird);
    assert_eq!(
        app.world()
            .get::<CreatureBehavior>(cow)
            .unwrap()
            .navigation
            .as_ref()
            .unwrap()
            .motion_random
            .state(),
        before
    );
    assert!(
        app.world()
            .get::<CreatureBehavior>(bird)
            .unwrap()
            .navigation
            .as_ref()
            .unwrap()
            .fly
            .is_some()
    );
}

#[test]
fn ecs_brain_geometry_matches_native_read_models_for_players_quadrupeds_birds_and_fish() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = crate::authority::Core::open(
        crate::authority::Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival: true,
            save: dir.path().join("frames.json"),
            legacy: None,
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    let (mut app, mut actor) = fixture();
    actor.view.yaw = 0.4;
    actor.view.health = 0.35;
    actor.body.as_mut().unwrap().velocity = [1., 2., 3.];
    let player = spawn_player(app.world_mut(), actor.clone(), false).unwrap();
    core.players.insert(1, actor);
    let first = body_frame(app.world(), BodyId::Player(1)).unwrap();
    let expected = core.actor_chase_frame(&core.players[&1]).unwrap();
    assert_eq!(first.added, expected.added);
    assert!(!first.added);
    assert_eq!(
        first.eye.to_array().map(f32::to_bits),
        expected.eye.to_array().map(f32::to_bits)
    );
    assert_eq!(first.health, 0.35);
    assert_eq!(first.velocity, expected.velocity);
    app.world_mut()
        .get_mut::<PlayerProjection>(player)
        .unwrap()
        .0
        .health = 999.;
    assert_eq!(
        body_frame(app.world(), BodyId::Player(1)).unwrap().health,
        0.35
    );
    for (id, name) in [(2, "Cow_Brown"), (3, "Duck"), (4, "Bass_Freshwater")] {
        let entity = creature(&mut app, id, name, Vec3::new(2.5, 65., 3.5));
        app.world_mut()
            .get_mut::<CreatureBehavior>(entity)
            .unwrap()
            .navigation
            .as_mut()
            .unwrap()
            .rotation = Rotation::yaw(0.6);
        let legacy = creature_snapshot(app.world(), entity).unwrap();
        let expected = core.creature_chase_frame(&legacy).unwrap();
        let actual = body_frame(app.world(), BodyId::Creature(id)).unwrap();
        assert_eq!(
            actual.eye.to_array().map(f32::to_bits),
            expected.eye.to_array().map(f32::to_bits),
            "{name}"
        );
        assert_eq!(actual.min, expected.min);
        assert_eq!(actual.max, expected.max);
        assert_eq!(actual.rotation.0, expected.rotation.0);
        assert_eq!(actual.category, expected.category);
        assert_eq!(actual.hash, expected.hash);
        assert_eq!(actual.standing, expected.standing);
    }
}

#[test]
fn ecs_food_access_visits_new_births_but_preserves_the_original_frame_frozen_lookup_index() {
    let (mut app, _) = fixture();
    let (first, id) = point(&mut app, 174, 2, Vec3::ZERO);
    let index = HashMap::from([(id, first)]);
    let (born, born_id) = point(&mut app, 174, 1, Vec3::X);
    let mut food = Food {
        world: app.world_mut(),
        index: &index,
        order: &[first, born],
    };
    let mut seen = Vec::new();
    food.visit(|p| seen.push(p.id));
    assert_eq!(seen, [id, born_id]);
    assert!(food.get(born_id).is_none());
    food.get_mut(id).unwrap().count = 1;
    assert_eq!(
        app.world()
            .get::<items::DroppedItem>(first)
            .unwrap()
            .state
            .count,
        1
    );
}

#[test]
fn ecs_eating_updates_the_real_dropped_component_with_the_original_scalar_rng_sequence() {
    let (mut app, _) = fixture();
    let cow = creature(&mut app, 1, "Cow_Brown", Vec3::new(0.5, 65., 0.5));
    let frame = body_frame(app.world(), BodyId::Creature(1)).unwrap();
    let at = Vec3::new(frame.eye.x, frame.position.y, frame.eye.z);
    let (drop, id) = point(&mut app, 174, 2, at);
    let mut eater = animal_eating::State::new(73);
    eater.phase = animal_eating::Phase::Eat;
    eater.importance = 10.;
    eater.current = Some(id);
    eater.eat_time = 0.001;
    let mut reference = eater.clone();
    let mut all = [app
        .world()
        .get::<items::DroppedItem>(drop)
        .unwrap()
        .state
        .clone()];
    let index = HashMap::from([(id, 0)]);
    reference.update(
        &mut crate::creature_path::DirectPath::default(),
        &mut animal_eating::Items {
            all: &mut all,
            index: &index,
        },
        &animal_eating::data().profiles["Cow_Brown"],
        &animal_eating::Context {
            position: frame.position,
            eye: frame.eye,
            time: 2.,
            dt: DT,
            active: true,
            periodic: false,
        },
    );
    app.world_mut()
        .get_mut::<CreatureBehavior>(cow)
        .unwrap()
        .navigation
        .as_mut()
        .unwrap()
        .eating = Some(eater);
    run(&mut app);
    assert_eq!(
        app.world().get::<items::DroppedItem>(drop).unwrap().state,
        all[0]
    );
    let eater = app
        .world()
        .get::<CreatureBehavior>(cow)
        .unwrap()
        .navigation
        .as_ref()
        .unwrap()
        .eating
        .as_ref()
        .unwrap();
    assert_eq!(eater.random.state(), reference.random.state());
    assert_eq!(eater.satiation, reference.satiation);
    assert_eq!(eater.feed, reference.feed);
    assert!(app.world().resource::<Events>().save);
    assert!(app.world().resource::<items::Pool>().0.items.is_empty());
}

#[test]
fn ecs_npc_hit_uses_the_shared_target_components_and_wakes_the_real_player() {
    let (mut app, mut actor) = fixture();
    actor.clothing = Some(crate::clothing::State::new(9));
    let mut sleep = crate::sleep::State::default();
    sleep.sleep(0., true, &mut actor.sleep_statistics);
    actor.sleep = Some(sleep);
    actor.fatigue = Some(crate::sleep::Fatigue::new(0.5));
    actor.view.position = [0.5, 65. + crate::locomotion::EYE, 0.5];
    actor.body = Some(crate::locomotion::Body::from_eye(Vec3::from_array(
        actor.view.position,
    )));
    let player = spawn_player(app.world_mut(), actor, true).unwrap();
    let wolf = creature(&mut app, 900, "Wolf_Gray", Vec3::new(0.5, 65., 1.5));
    let target = body_frame(app.world(), BodyId::Player(1)).unwrap();
    let mut chase = creature_chase::State::new(7);
    chase.attack(&target, 20., 30., true);
    app.world_mut()
        .get_mut::<CreatureBehavior>(wolf)
        .unwrap()
        .navigation
        .as_mut()
        .unwrap()
        .chase = Some(chase);
    app.world_mut()
        .get_mut::<CreatureModel>(wolf)
        .unwrap()
        .0
        .as_mut()
        .unwrap()
        .hit = true;
    app.world_mut()
        .resource_mut::<strikes::Requests>()
        .0
        .push(strikes::Request {
            target: BodyId::Creature(900),
            source: None,
            power: 1000.,
            direction: Vec3::X,
            melee: false,
            experience: false,
        });
    app.world_mut()
        .resource_mut::<strikes::Events>()
        .results
        .push(Ok(None));
    app.world_mut()
        .resource_mut::<reactions::Requests>()
        .0
        .push(reactions::Operation::Food(Vec::new()));
    run(&mut app);
    assert!(app.world().get::<Life>(player).unwrap().health < 1.);
    assert!(
        app.world()
            .get::<PhysicalBody>(player)
            .unwrap()
            .body
            .total_impulse
            .iter()
            .any(|v| *v != 0.)
    );
    assert!(
        app.world()
            .get::<CreatureBehavior>(wolf)
            .unwrap()
            .navigation
            .as_ref()
            .unwrap()
            .combat
            .is_some()
    );
    assert!(app.world().resource::<strikes::State>().0.is_some());
    assert!(
        !app.world()
            .get::<Conditions>(player)
            .unwrap()
            .sleep
            .as_ref()
            .unwrap()
            .sleeping()
    );
    assert_eq!(
        app.world()
            .get::<Conditions>(player)
            .unwrap()
            .fatigue
            .as_ref()
            .unwrap()
            .last_attack,
        Some(2.)
    );
    assert!(app.world().resource::<Events>().save);
    assert_eq!(app.world().get::<Life>(wolf).unwrap().health, 1.);
    assert_eq!(app.world().resource::<strikes::Requests>().0.len(), 1);
    assert_eq!(app.world().resource::<strikes::Events>().results.len(), 1);
    assert_eq!(app.world().resource::<reactions::Requests>().0.len(), 1);
}

#[test]
fn immediate_death_side_preserves_queued_model_work_and_prior_events() {
    let (mut app, _) = fixture();
    let cow = creature(&mut app, 1, "Cow_Brown", Vec3::new(0.5, 65., 0.5));
    app.world_mut()
        .resource_mut::<models::DeathSides>()
        .0
        .push((1, Vec3::NEG_X * 10.));
    app.world_mut()
        .resource_mut::<models::Events>()
        .footsteps
        .push(models::Footstep::Canter {
            pitch: 0.,
            position: [0.; 3],
        });
    models::apply_death_side(app.world_mut(), 1, Vec3::X * 10.).unwrap();
    assert_eq!(
        app.world()
            .get::<CreatureModel>(cow)
            .unwrap()
            .0
            .as_ref()
            .unwrap()
            .view
            .death_side,
        1.
    );
    assert_eq!(app.world().resource::<models::DeathSides>().0.len(), 1);
    assert_eq!(app.world().resource::<models::Events>().footsteps.len(), 1);
}

#[test]
fn ecs_brain_policy_and_invalid_clock_do_not_initialize_or_reseed_residents() {
    for invalid in [false, true] {
        let (mut app, _) = fixture();
        let cow = creature(&mut app, 1, "Cow_Brown", Vec3::new(0.5, 65., 0.5));
        let before = serde_json::to_value(
            app.world()
                .get::<CreatureBehavior>(cow)
                .unwrap()
                .navigation
                .as_ref()
                .unwrap(),
        )
        .unwrap();
        if invalid {
            app.world_mut().resource_mut::<Frame>().dt = f32::NAN;
        } else {
            app.world_mut().resource_mut::<Policy>().enabled = false;
        }
        app.world_mut().run_schedule(BrainStep);
        assert_eq!(app.world().resource::<Events>().error.is_some(), invalid);
        assert_eq!(
            serde_json::to_value(
                app.world()
                    .get::<CreatureBehavior>(cow)
                    .unwrap()
                    .navigation
                    .as_ref()
                    .unwrap()
            )
            .unwrap(),
            before
        );
        assert_eq!(app.world().resource::<Paths>().0.completed, 0);
    }
}

#[test]
fn actor_adapter_moves_actual_records_offline_players_items_and_dense_resource_storage() {
    let (mut app, actor) = fixture();
    let inventory = actor.view.inventory.slots.as_ptr();
    creature(&mut app, 9, "Duck", Vec3::new(3.5, 65., 3.5));
    creature(&mut app, 2, "Cow_Brown", Vec3::new(0.5, 65., 0.5));
    let (bird, _) = take_creature(app.world_mut(), 9).unwrap();
    let (cow, _) = take_creature(app.world_mut(), 2).unwrap();
    let mut terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let mut catalog = app.world_mut().remove_resource::<Catalog>().unwrap();
    let chunk = std::ptr::from_ref(terrain.chunks.get(&IVec2::ZERO).unwrap());
    let mut lighting = crate::lighting::State::default();
    let mut spatial = crate::body_space::BodySpace::default();
    let mut paths = crate::pathfinding::Scheduler::default();
    let mut pickables = crate::pickables::Pickables::new(42);
    pickables.add(2, 3, [5., 65., 5.], Some([0.; 3]), None, 0.);
    let mut authority = AuthorityWorld::new().unwrap();
    authority.restore_pickables(pickables).unwrap();
    let retained = authority.pickable_entity(1);
    let out = authority
        .actors(
            actors::Context {
                terrain: &mut terrain,
                catalog: &mut catalog,
                lighting: &mut lighting,
                spatial: &mut spatial,
                fluids: &mut Fluids::default(),
                paths: &mut paths,
                frame: Frame {
                    game_time: 2.,
                    age: 2.,
                    ..Default::default()
                },
                rules: Rules {
                    seed: 42,
                    ..Default::default()
                },
                sky: 1.,
            },
            actors::Batch {
                players: BTreeMap::from([(1, actor)]),
                connected: BTreeSet::new(),
                creatures: vec![bird, cow],
                shared: None,
                audio: None,
                friendly_fire: true,
            },
        )
        .unwrap();
    assert!(out.events.error.is_none());
    assert_eq!(
        out.creatures.iter().map(|c| c.view.id).collect::<Vec<_>>(),
        [2, 9]
    );
    assert_eq!(out.players[&1].view.inventory.slots.as_ptr(), inventory);
    assert_eq!(
        std::ptr::from_ref(terrain.chunks.get(&IVec2::ZERO).unwrap()),
        chunk
    );
    assert_eq!(
        (
            authority.pickable_count(),
            authority.pickables().next().unwrap().count
        ),
        (1, 3)
    );
    assert!(authority.world.resource::<Identities>().players.is_empty());
    assert!(
        authority
            .world
            .resource::<Identities>()
            .creatures
            .is_empty()
    );
    assert_eq!(authority.pickable_entity(1), retained);
}
