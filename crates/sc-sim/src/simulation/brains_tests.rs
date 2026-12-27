use super::*;
use sc_world::animal_eating::Food as _;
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
    let defs = &app.world().resource::<Catalog>().creatures;
    let profile = defs.bodies[name];
    let (mut c, _) = CreatureBundle::born(CreatureBirth {
        defs,
        id,
        template: name,
        position,
        yaw: 0.,
        duration: 2.,
        seed: 42,
        age: 0.,
        profile,
    })
    .into_record()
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
fn whistle_calls_the_nearest_saddled_group_and_drives_cattle_away() {
    use sc_world::herding::Signal;
    let (mut app, actor) = fixture();
    let position = Vec3::from_array(actor.body.as_ref().unwrap().position);
    spawn_player(app.world_mut(), actor, true).unwrap();
    let mut add = |id, name, distance: f32| {
        let at = position + Vec3::X * distance;
        let entity = creature(&mut app, id, name, at);
        app.world_mut()
            .resource_mut::<SpatialIndex>()
            .0
            .update(BodyId::Creature(id), at);
        entity
    };
    let close = add(2, "Horse_Bay_Saddled", 4.);
    let horse = add(3, "Horse_Bay_Saddled", 9.);
    let donkey = add(4, "Donkey_Saddled", 12.);
    let far = add(5, "Camel_Saddled", 13.);
    let wild = add(6, "Horse_Bay", 6.);
    let cow = add(7, "Cow_Brown", 8.);
    let events = reactions::apply(
        app.world_mut(),
        reactions::Operation::Whistle {
            player: 1,
            position,
        },
    );
    assert!(events.error.is_none());
    let navigation = |app: &App, entity| {
        app.world()
            .get::<CreatureBehavior>(entity)
            .unwrap()
            .navigation
            .clone()
            .unwrap()
    };
    for entity in [close, far, wild] {
        assert!(navigation(&app, entity).signal.is_none());
    }
    for entity in [horse, donkey] {
        assert!(matches!(
            navigation(&app, entity).signal,
            Some(Signal::Summon { player: 1, .. })
        ));
    }
    app.world_mut().resource_mut::<Frame>().game_time += 0.5;
    run(&mut app);
    let path = |entity| navigation(&app, entity).behavior.unwrap().path;
    assert_eq!(path(horse).max_positions, 2000);
    assert_eq!(path(donkey).target.range, 3.75);
    assert!(path(horse).target.point.unwrap().distance(position) < 3.);
    assert!(path(cow).target.point.unwrap().x > position.x + 8.);
    app.world_mut().resource_mut::<Frame>().game_time += 31.;
    run(&mut app);
    assert!(navigation(&app, horse).signal.is_none());
}

#[test]
fn ecs_brains_keep_resident_entities_and_initialize_aliases_and_loaded_motion_only_once() {
    let (mut app, _) = fixture();
    let bird = creature(&mut app, 9, "Duck", Vec3::new(3.5, 65., 3.5));
    let cow = creature(&mut app, 2, "Cow_Brown", Vec3::new(0.5, 65., 0.5));
    run(&mut app);
    assert_eq!(app.world().get::<Identity>(cow).unwrap().name, "Cow_Brown");
    assert_eq!(
        app.world().get::<CreatureIdentity>(cow).unwrap().model,
        "Cow_Brown"
    );
    assert_eq!(
        creature_snapshot(app.world(), cow).unwrap().view.model,
        "Cow_Brown"
    );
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
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    let (mut app, mut actor) = fixture();
    actor.view.yaw = 0.4;
    actor.view.health = 0.35;
    actor.body.as_mut().unwrap().velocity = [1., 2., 3.];
    spawn_player(app.world_mut(), actor.clone(), false).unwrap();
    core.put_player(1, actor);
    let first = body_frame(app.world(), BodyId::Player(1)).unwrap();
    let expected = core
        .actor_chase_frame(&core.player(1).unwrap().saved())
        .unwrap();
    assert_eq!(first.added, expected.added);
    assert!(!first.added);
    assert_eq!(
        first.eye.to_array().map(f32::to_bits),
        expected.eye.to_array().map(f32::to_bits)
    );
    assert_eq!(first.health, 0.35);
    assert_eq!(first.velocity, expected.velocity);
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
        &mut sc_world::creature_path::DirectPath::default(),
        &mut animal_eating::Items {
            all: &mut all,
            index: &index,
        },
        &app.world().resource::<Catalog>().creatures.animal_food["Cow_Brown"],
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
    actor.clothing = Some(sc_world::clothing::State::new(9));
    let mut sleep = sc_world::sleep::State::default();
    sleep.sleep(0., true, &mut actor.sleep_statistics);
    actor.sleep = Some(sleep);
    actor.fatigue = Some(sc_world::sleep::Fatigue::new(0.5));
    actor.view.position = [0.5, 65. + sc_world::locomotion::EYE, 0.5];
    actor.body = Some(sc_world::locomotion::Body::from_eye(Vec3::from_array(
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
    let terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let catalog = app.world_mut().remove_resource::<Catalog>().unwrap();
    let chunk = std::ptr::from_ref(terrain.chunks.get(&IVec2::ZERO).unwrap());
    let mut pickables = sc_world::pickables::Pickables::new(42);
    pickables.add(2, 3, [5., 65., 5.], Some([0.; 3]), None, 0.);
    let mut authority = AuthorityWorld::new().unwrap();
    authority.set_terrain(terrain);
    authority.set_catalog(catalog);
    authority.restore_pickables(pickables).unwrap();
    let retained = authority.pickable_entity(1);
    let out = authority
        .actors(
            actors::Context {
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
                players: (BTreeMap::from([(1, actor)])).into(),
                connected: BTreeSet::new(),
                creatures: vec![bird, cow].into(),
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
        std::ptr::from_ref(authority.terrain().chunks.get(&IVec2::ZERO).unwrap()),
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

#[test]
fn mod_brain_wins_over_walk_drives_edge_triggered_move_and_melee_attack() {
    use sc_mod_api::{BodyId as ApiBodyId, BrainComponent, BrainContext, Pilot};
    use std::sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    };

    struct TestBrain {
        calls: Arc<AtomicU32>,
        seen_food: Arc<AtomicU32>,
        seen_attacker: Arc<AtomicU32>,
        target: ApiBodyId,
        dest: [f32; 3],
    }
    impl BrainComponent for TestBrain {
        fn update(&mut self, ctx: &BrainContext<'_>, pilot: &mut Pilot) -> f32 {
            self.calls.fetch_add(1, Ordering::Relaxed);
            if ctx.nearby.iter().any(|b| b.player && b.holding_food) {
                self.seen_food.fetch_add(1, Ordering::Relaxed);
            }
            if ctx.last_attacker.is_some() {
                self.seen_attacker.fetch_add(1, Ordering::Relaxed);
            }
            assert!(ctx.world.is_collidable(0, 64, 0));
            if ctx.active {
                pilot.move_to(self.dest, 1.0, 0.5, 64);
                pilot.look_at(self.dest);
                pilot.attack(self.target);
            }
            500.
        }
    }

    let (mut app, mut actor) = fixture();
    // Slot 0 holds bread (block 177 has nutrition > 0).
    let food_id = (1u32..300)
        .find(|&id| sc_world::food::properties(id).is_some_and(|p| p.nutrition > 0.))
        .expect("expected a vanilla food item");
    actor.view.selected = 0;
    actor.view.inventory.slots[0] = sc_world::inventory::Slot {
        value: food_id,
        count: 1,
    };
    actor.view.position = [1.5, 65., 0.5];
    actor.body = Some(sc_world::locomotion::Body {
        position: [1.5, 65., 0.5],
        ..Default::default()
    });
    spawn_player(app.world_mut(), actor, true).unwrap();

    let calls = Arc::new(AtomicU32::new(0));
    let seen_food = Arc::new(AtomicU32::new(0));
    let seen_attacker = Arc::new(AtomicU32::new(0));
    let target_id = 77u64;
    app.world_mut()
        .resource_mut::<BrainRegistry>()
        .register("Wolf_Gray", "test_mod", {
            let calls = calls.clone();
            let seen_food = seen_food.clone();
            let seen_attacker = seen_attacker.clone();
            move |_| {
                Box::new(TestBrain {
                    calls: calls.clone(),
                    seen_food: seen_food.clone(),
                    seen_attacker: seen_attacker.clone(),
                    target: ApiBodyId::Creature(target_id),
                    dest: [0.5, 65., -1.5],
                })
            }
        })
        .unwrap();

    let wolf = creature(&mut app, 10, "Wolf_Gray", Vec3::new(0.5, 65., 0.5));
    let prey = creature(&mut app, target_id, "Cow_Brown", Vec3::new(0.5, 65., -0.5));
    // Force wolf to face -Z (toward prey) and enable hit_moment.
    app.world_mut().get_mut::<CreatureFacing>(wolf).unwrap().0 = 0.;
    app.world_mut()
        .get_mut::<CreatureModel>(wolf)
        .unwrap()
        .0
        .get_or_insert_with(|| sc_world::creature_model::State::new(1, 0.))
        .hit = true;

    // Tick 1: update called exactly once, returns importance 500 for next tick.
    run(&mut app);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert_eq!(seen_food.load(Ordering::Relaxed), 1);
    assert_eq!(
        app.world()
            .get::<ModBrains>(wolf)
            .unwrap()
            .slots[0]
            .importance,
        500.
    );
    assert!(
        !app.world()
            .get::<CreatureBehavior>(wolf)
            .unwrap()
            .navigation
            .as_ref()
            .unwrap()
            .attack_order
    );

    // Tick 2: Mod(0) beats Walk (importance folded into `other`), sets path, triggers melee hit.
    app.world_mut().resource_mut::<Frame>().game_time += f64::from(DT);
    app.world_mut()
        .get_mut::<CreatureModel>(wolf)
        .unwrap()
        .0
        .as_mut()
        .unwrap()
        .hit = true;
    run(&mut app);
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    let nav = app
        .world()
        .get::<CreatureBehavior>(wolf)
        .unwrap()
        .navigation
        .as_ref()
        .unwrap();
    assert!(nav.attack_order, "expected Mod(0) pilot.attack to set attack_order");
    assert_eq!(
        nav.behavior.as_ref().unwrap().path.target.point,
        Some(Vec3::new(0.5, 65., -1.5))
    );
    assert!(!nav.behavior.as_ref().unwrap().walk.active);
    assert!(!nav.behavior.as_ref().unwrap().walk.running);
    assert!(
        app.world().get::<Life>(prey).unwrap().health < 1.,
        "expected Mod(0) melee hit to damage prey"
    );

    // Tick 3: Edge-triggered move_to does NOT reset DirectPath.changed to true when order is unchanged.
    app.world_mut()
        .get_mut::<CreatureBehavior>(wolf)
        .unwrap()
        .navigation
        .as_mut()
        .unwrap()
        .behavior
        .as_mut()
        .unwrap()
        .path
        .changed = false;
    app.world_mut()
        .get_mut::<CreatureBehavior>(wolf)
        .unwrap()
        .navigation
        .as_mut()
        .unwrap()
        .behavior
        .as_mut()
        .unwrap()
        .path
        .next = 999.;
    let _ = reactions::apply(
        app.world_mut(),
        reactions::Operation::Attacked {
            creature: 10,
            attacker: BodyId::Player(1),
            position: Vec3::new(1.5, 65., 0.5),
            frame: None,
        },
    );
    app.world_mut().resource_mut::<Frame>().game_time += f64::from(DT);
    run(&mut app);
    assert_eq!(calls.load(Ordering::Relaxed), 3);
    assert_eq!(seen_attacker.load(Ordering::Relaxed), 1);
    assert!(
        !app.world()
            .get::<CreatureBehavior>(wolf)
            .unwrap()
            .navigation
            .as_ref()
            .unwrap()
            .behavior
            .as_ref()
            .unwrap()
            .path
            .changed,
        "unchanged move_to must be edge-triggered"
    );
    assert!(
        !app.world()
            .get::<CreatureBehavior>(wolf)
            .unwrap()
            .navigation
            .as_ref()
            .unwrap()
            .behavior
            .as_ref()
            .unwrap()
            .walk
            .active,
        "Walk must remain suppressed while Mod(0) is active"
    );
}

#[test]
fn batching_calls_once_per_frame_and_decimates_idle_creatures() {
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    };

    struct RecordingBatch {
        calls: AtomicUsize,
        dts: Mutex<Vec<(u64, u64, f32)>>,
        removed: Mutex<Vec<u64>>,
    }
    impl mod_brains::BrainBatch for RecordingBatch {
        fn mod_id(&self) -> &str {
            "rec"
        }
        fn update_batch(
            &self,
            _world: &dyn sc_mod_api::BrainWorld,
            inputs: &[sc_mod_api::BrainInput],
            removed: &[u64],
        ) -> Vec<sc_mod_api::BrainTickOutput> {
            let call = self.calls.fetch_add(1, Ordering::Relaxed) as u64;
            let mut dts = self.dts.lock().unwrap();
            let mut rem = self.removed.lock().unwrap();
            rem.extend_from_slice(removed);
            inputs
                .iter()
                .map(|input| {
                    dts.push((call, input.id, input.dt));
                    sc_mod_api::BrainTickOutput {
                        id: input.id,
                        importance: 0.,
                        pilot: sc_mod_api::Pilot::default(),
                    }
                })
                .collect()
        }
    }

    let (mut app, _) = fixture();
    let batch = Arc::new(RecordingBatch {
        calls: AtomicUsize::new(0),
        dts: Mutex::new(Vec::new()),
        removed: Mutex::new(Vec::new()),
    });
    app.world_mut()
        .resource_mut::<BrainRegistry>()
        .register_batch("Wolf_Gray", batch.clone())
        .unwrap();
    let ids = [1u64, 2, 3, 4];
    let mut entities = Vec::new();
    for (idx, id) in ids.into_iter().enumerate() {
        let pos = Vec3::new(idx as f32 * 150. + 0.5, 65., 0.5);
        entities.push(creature(&mut app, id, "Wolf_Gray", pos));
    }

    app.world_mut().resource_mut::<Frame>().tick = 0;
    run(&mut app);
    assert_eq!(batch.calls.load(Ordering::Relaxed), 1);
    assert_eq!(batch.dts.lock().unwrap().len(), 4);

    for tick in 1..=8u64 {
        let mut frame = app.world_mut().resource_mut::<Frame>();
        frame.tick = tick;
        frame.game_time += f64::from(DT);
        run(&mut app);
    }
    assert_eq!(batch.calls.load(Ordering::Relaxed), 9);
    assert!(
        batch.removed.lock().unwrap().is_empty(),
        "decimated live creatures must never be reported as removed"
    );
    let entries = batch.dts.lock().unwrap().clone();
    assert_eq!(entries.len(), 12);
    for id in ids {
        let creature_dts: Vec<f32> = entries
            .iter()
            .filter(|(_, cid, _)| *cid == id)
            .map(|(_, _, d)| *d)
            .collect();
        assert_eq!(creature_dts.len(), 3, "creature {id} dts: {creature_dts:?}");
        assert!((creature_dts[0] - DT).abs() < 1e-5);
        assert!((creature_dts[1] - DT * id as f32).abs() < 1e-4);
        assert!((creature_dts[2] - DT * 4.).abs() < 1e-4);
    }

    // Despawning all creatures must still flush their IDs even with empty live `inputs`.
    for e in entities {
        app.world_mut().despawn(e);
    }
    app.world_mut().resource_mut::<Identities>().creatures.clear();
    app.world_mut().resource_mut::<Frame>().tick = 9;
    app.world_mut().resource_mut::<Frame>().game_time += f64::from(DT);
    run(&mut app);
    let mut flushed = batch.removed.lock().unwrap().clone();
    flushed.sort_unstable();
    assert_eq!(flushed, vec![1, 2, 3, 4]);
}

#[test]
fn mod_nearby_excludes_dead_and_prioritizes_threats_over_closer_prey() {
    use sc_mod_api::{BrainComponent, BrainContext, Pilot};
    use std::sync::{Arc, Mutex};

    struct CaptureNearby(Arc<Mutex<Vec<sc_mod_api::BodyId>>>);
    impl BrainComponent for CaptureNearby {
        fn update(&mut self, ctx: &BrainContext<'_>, _pilot: &mut Pilot) -> f32 {
            *self.0.lock().unwrap() = ctx.nearby.iter().map(|b| b.id).collect();
            0.
        }
    }

    let (mut app, mut actor) = fixture();
    actor.view.position = [10.5, 65., 0.5];
    actor.body = Some(sc_world::locomotion::Body {
        position: [10.5, 65., 0.5],
        ..Default::default()
    });
    spawn_player(app.world_mut(), actor, true).unwrap();

    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen_clone = seen.clone();
    app.world_mut()
        .resource_mut::<BrainRegistry>()
        .register("Wolf_Gray", "nearby_test", move |_| {
            Box::new(CaptureNearby(seen_clone.clone()))
        })
        .unwrap();

    let _me = creature(&mut app, 1, "Wolf_Gray", Vec3::new(0.5, 65., 0.5));
    // Give Wolf_Gray a nonzero flee_mask matching Bear_Grizzly so Tier 1 threat ranking is exercised.
    let bear_cat = app
        .world()
        .resource::<Catalog>()
        .creatures
        .escape["Bear_Brown"]
        .category;
    assert_ne!(bear_cat, 0);
    app.world_mut()
        .resource_mut::<Catalog>()
        .creatures
        .fear
        .entry("Wolf_Gray".to_owned())
        .or_insert_with(|| sc_world::creature_fear::Profile {
            run: false,
            herd: String::new(),
            herd_range: 0.,
            pain: String::new(),
            pain_minimum: 0.,
            attack: String::new(),
            attack_minimum: 0.,
            flee_mask: 0,
        })
        .flee_mask = bear_cat;
    // 20 closer neutral cows plus 1 further bear threat and 1 further player.
    for i in 0..20u64 {
        creature(
            &mut app,
            100 + i,
            "Cow_Brown",
            Vec3::new(0.5 + (i % 5) as f32 * 0.4, 65., 1.5 + (i / 5) as f32 * 0.4),
        );
    }
    let _threat = creature(&mut app, 77, "Bear_Brown", Vec3::new(9.5, 65., 0.5));
    let corpse = creature(&mut app, 50, "Cow_Brown", Vec3::new(0.6, 65., 0.6));
    app.world_mut().get_mut::<Life>(corpse).unwrap().health = 0.;

    run(&mut app);
    let ids = seen.lock().unwrap().clone();
    assert_eq!(ids.len(), super::MAX_NEARBY_BODIES);
    assert!(
        !ids.contains(&sc_mod_api::BodyId::Creature(50)),
        "dead bodies must not occupy nearby cap slots"
    );
    assert_eq!(
        ids.first(),
        Some(&sc_mod_api::BodyId::Player(1)),
        "player must rank ahead of threats and closer cows: {ids:?}"
    );
    assert_eq!(
        ids.get(1),
        Some(&sc_mod_api::BodyId::Creature(77)),
        "flee_mask threat must rank ahead of closer neutral cows: {ids:?}"
    );
}
