use super::*;

const BOW: u32 = 191 | ((15 | 16) << 14);
const CROSSBOW: u32 = 200 | ((15 | (6 << 4)) << 14);

fn fixture(value: u32) -> (App, crate::authority::Actor) {
    let (mut app, mut actor) = super::super::tests::fixture();
    actor.view.level = 20.;
    actor.view.inventory.slots.fill(Default::default());
    actor.view.inventory.creative = false;
    assert!(actor.view.inventory.add_slot(0, value, 1));
    actor.input.active = true;
    actor.weapon.binding = Some((0, value));
    actor.weapon.direction = Vec3::NEG_Z;
    actor.weapon.state.start = Some(0.);
    app.world_mut().insert_resource(Frame {
        game_time: 3.,
        age: 10.,
        ..Default::default()
    });
    app.world_mut().insert_resource(Randoms {
        weapons: [Random::new(11), Random::new(12), Random::new(13)],
        throwing: None,
    });
    (app, actor)
}

fn run(app: &mut App, operation: Operation) -> bool {
    app.world_mut().resource_mut::<Requests>().0.push(Request {
        player: 1,
        operation,
    });
    app.world_mut().run_schedule(WeaponStep);
    app.world().resource::<Events>().results[0]
        .1
        .as_ref()
        .copied()
        .unwrap()
}

fn projectiles(app: &mut App) -> Vec<Projectile> {
    let world = app.world_mut();
    let mut query = world.query::<&ProjectileBody>();
    let mut entries: Vec<_> = query.iter(world).collect();
    entries.sort_by_key(|p| p.order);
    entries.into_iter().map(|p| p.state.clone()).collect()
}

fn weapon_oracle(
    app: &App,
    actor: &crate::authority::Actor,
) -> (weapon_aim::Output, Random, Vec<weapon_aim::Shot>) {
    let body = actor.body.as_ref().unwrap();
    let context = weapon_aim::Context {
        time: 3.,
        dt: DT,
        value: actor.weapon.binding.unwrap().1,
        phase: Phase::Completed,
        eye: body.eye_with_yaw(actor.view.yaw),
        right: Vec3::X,
        up: Vec3::Y,
        direction: Vec3::NEG_Z,
        velocity: Vec3::from_array(body.velocity),
        crouch: body.crouch,
        immersion: body.immersion_factor,
        strength: actor.level_factors(2).strength,
    };
    let mut state = actor.weapon.state.clone();
    let mut random = Random::new(match context.value & 1023 {
        191 => 11,
        200 => 12,
        _ => 13,
    });
    let mut shots = Vec::new();
    let out = state.step(&mut random, &context, |mut shot| {
        let Some(position) = weapon_aim::launch_position(
            shot.position,
            shot.velocity,
            app.world()
                .resource::<sc_world::projectiles::Profiles>()
                .tip(shot.value),
            Some(body.bounds()),
            |a, b| sc_world::raycast::segment(app.world().resource::<Terrain>(), a, b).is_some(),
        ) else {
            return false;
        };
        shot.position = position;
        shots.push(shot);
        true
    });
    (out, random, shots)
}

#[test]
fn ecs_bow_release_preserves_kernel_projectile_ammo_wear_and_random_stream() {
    let (mut app, mut actor) = fixture(BOW);
    actor.body.as_mut().unwrap().velocity = [1., 0., 2.];
    let (expected, random, shots) = weapon_oracle(&app, &actor);
    assert_eq!(shots.len(), 1);
    let id = spawn_player(app.world_mut(), actor, true).unwrap();
    assert!(run(&mut app, Operation::Update));
    let actual = projectiles(&mut app);
    assert_eq!(actual.len(), 1);
    assert_eq!(actual[0].position, shots[0].position.to_array());
    assert_eq!(actual[0].velocity, shots[0].velocity.to_array());
    assert_eq!(actual[0].angular, shots[0].angular.to_array());
    assert_eq!(actual[0].value, shots[0].value);
    assert_eq!(actual[0].id, 1);
    assert_eq!(actual[0].owner, Some(2));
    assert_eq!(actual[0].creation_time, 10.);
    assert!(!actual[0].removed);
    assert!(!actual[0].water);
    let inventory = &app.world().get::<Equipment>(id).unwrap().inventory;
    assert_eq!(inventory.slot(0).count, 1);
    assert_eq!(
        inventory.slot(0).value,
        sc_world::item_damage::damage(expected.value, expected.wear.unwrap())
    );
    let actions = app.world().get::<Actions>(id).unwrap();
    assert_eq!(actions.ranged.as_ref().unwrap().attacks, 1);
    assert!(actions.weapon.binding.is_none());
    assert!(actions.weapon.view.is_none());
    assert!(!actions.weapon.blocked);
    assert_eq!(actions.weapon.last_action, 3.);
    assert_eq!(
        app.world().resource::<Randoms>().weapons[0].state(),
        random.state()
    );
    assert_eq!(
        app.world().resource::<Randoms>().weapons[1].state(),
        Random::new(12).state()
    );
    assert!(app.world().resource::<Events>().save_requested);
}

#[test]
fn ecs_obstructed_muzzle_retains_arrow_and_id_but_preserves_draw_wear_and_rng() {
    let (mut app, actor) = fixture(BOW);
    app.world_mut()
        .resource_mut::<Terrain>()
        .edit(IVec3::new(0, 66, 0), 3);
    let (expected, random, shots) = weapon_oracle(&app, &actor);
    assert!(shots.is_empty());
    let id = spawn_player(app.world_mut(), actor, true).unwrap();
    assert!(run(&mut app, Operation::Update));
    assert!(projectiles(&mut app).is_empty());
    assert_eq!(app.world().resource::<Launcher>().next, 1);
    assert_eq!(
        app.world()
            .get::<Equipment>(id)
            .unwrap()
            .inventory
            .slot(0)
            .value,
        sc_world::item_damage::damage(expected.value, expected.wear.unwrap())
    );
    assert_eq!((expected.value >> 18) & 15, 1);
    assert!(app.world().get::<Actions>(id).unwrap().ranged.is_none());
    assert!(app.world().resource::<Events>().effects.is_empty());
    assert_eq!(
        app.world().resource::<Randoms>().weapons[0].state(),
        random.state()
    );
}

#[test]
fn ecs_shotgun_creates_eight_owned_pellets_then_ordered_sound_noise_smoke() {
    let (mut app, actor) = fixture(212 | ((3 | 4 | (2 << 3)) << 14));
    let (expected, random, expected_shots) = weapon_oracle(&app, &actor);
    let id = spawn_player(app.world_mut(), actor, true).unwrap();
    assert!(run(&mut app, Operation::Update));
    let shots = projectiles(&mut app);
    assert_eq!(shots.len(), 8);
    for (i, shot) in shots.iter().enumerate() {
        assert_eq!(shot.velocity, expected_shots[i].velocity.to_array());
        assert_eq!(shot.id, i as u64 + 1);
        assert_eq!(shot.value, 214 | (2 << 14));
        assert_eq!(shot.owner, Some(2));
        assert_eq!(shot.stop, 1);
    }
    assert_eq!(app.world().resource::<Launcher>().next, 9);
    assert_eq!(
        app.world()
            .get::<Actions>(id)
            .unwrap()
            .ranged
            .as_ref()
            .unwrap()
            .attacks,
        8
    );
    assert_eq!(
        app.world()
            .get::<PhysicalBody>(id)
            .unwrap()
            .body
            .total_impulse,
        expected.impulse.to_array()
    );
    assert_eq!(
        app.world().resource::<Randoms>().weapons[2].state(),
        random.state()
    );
    let value = app
        .world()
        .get::<Equipment>(id)
        .unwrap()
        .inventory
        .slot(0)
        .value;
    assert_eq!((value >> 14) & 7, 0);
    assert_eq!(sc_world::item_damage::get(value), 1);
    let effects = &app.world().resource::<Events>().effects;
    assert_eq!(effects.len(), 4);
    assert!(matches!(&effects[0], Effect::Sound { cue, .. } if cue.name == "Audio/MusketFire"));
    assert!(matches!(&effects[1], Effect::Sound { cue, .. } if cue.name == "Audio/HammerRelease"));
    assert!(matches!(effects[2], Effect::Noise { .. }));
    assert!(matches!(effects[3], Effect::Smoke { .. }));
}

#[test]
fn ecs_aim_cancellation_reads_canonical_health_and_controller_not_projection() {
    for reason in 0..7 {
        let (mut app, mut actor) = fixture(BOW);
        actor.input.aim = true;
        let id = spawn_player(app.world_mut(), actor, true).unwrap();
        match reason {
            0 => {
                app.world_mut()
                    .get_mut::<Controller>(id)
                    .unwrap()
                    .input
                    .active = false
            }
            1 => {
                app.world_mut()
                    .get_mut::<Controller>(id)
                    .unwrap()
                    .input
                    .cancel_aim = true
            }
            2 => app.world_mut().get_mut::<Life>(id).unwrap().health = 0.,
            3 => {
                app.world_mut().resource_mut::<Frame>().tick = sc_world::protocol::INPUT_HOLD_TICKS + 1
            }
            4 => app.world_mut().get_mut::<Actions>(id).unwrap().open_bench = Some([1, 65, 1]),
            5 => {
                app.world_mut()
                    .get_mut::<Actions>(id)
                    .unwrap()
                    .inspecting_stats = true
            }
            _ => {
                app.world_mut().get_mut::<Conditions>(id).unwrap().sleep =
                    Some(sc_world::sleep::State::default());
                app.world_mut()
                    .get_mut::<Conditions>(id)
                    .unwrap()
                    .sleep
                    .as_mut()
                    .unwrap()
                    .factor = 1.;
            }
        }
        assert!(!run(&mut app, Operation::Update), "reason {reason}");
        let actions = app.world().get::<Actions>(id).unwrap();
        assert!(actions.weapon.binding.is_none());
        assert!(actions.weapon.blocked);
        assert!(projectiles(&mut app).is_empty());
        let value = app
            .world()
            .get::<Equipment>(id)
            .unwrap()
            .inventory
            .slot(0)
            .value;
        assert_eq!((value >> 14) & 15, 0);
        assert_eq!((value >> 18) & 15, 1);
    }
}

#[test]
fn ecs_short_crossbow_click_fires_once_and_obeys_survival_cooldown() {
    let (mut app, mut actor) = fixture(CROSSBOW);
    actor.weapon = Default::default();
    actor.input.aim_started = true;
    let id = spawn_player(app.world_mut(), actor, true).unwrap();
    assert!(run(&mut app, Operation::Update));
    assert_eq!(projectiles(&mut app).len(), 1);
    assert_eq!(projectiles(&mut app)[0].value, 192 | (5 << 14));
    let actions = app.world().get::<Actions>(id).unwrap();
    assert!(actions.weapon.view.is_none());
    assert!(actions.weapon.binding.is_none());
    assert_eq!(actions.weapon.last_action, 3.);
    app.world_mut().resource_mut::<Frame>().game_time = 3.5;
    assert!(!run(&mut app, Operation::Update));
    assert_eq!(projectiles(&mut app).len(), 1);
    assert_eq!(
        app.world()
            .get::<Actions>(id)
            .unwrap()
            .ranged
            .as_ref()
            .unwrap()
            .attacks,
        1
    );
}

#[test]
fn ecs_throwing_uses_injected_profiles_lazy_rng_and_once_only_bomb_registration() {
    let (mut app, mut actor) = fixture(201);
    actor.weapon = Default::default();
    actor.input.aim = true;
    assert!(actor.view.inventory.add_slot(0, 201, 1));
    app.world_mut().insert_resource(
        sc_world::throwable::Profiles::from_json("{\"201\":{\"speed\":100,\"spear\":false}}").unwrap(),
    );
    let id = spawn_player(app.world_mut(), actor, true).unwrap();
    assert!(run(&mut app, Operation::Update));
    assert!(app.world().resource::<Randoms>().throwing.is_none());
    assert!(!app.world().resource::<Events>().save_requested);
    assert!(
        app.world()
            .get::<Actions>(id)
            .unwrap()
            .weapon
            .view
            .is_some()
    );
    let old = Projectile::create(
        99,
        sc_world::explosions::Debris {
            value: 201,
            position: [4., 65., 2.],
            velocity: [0.; 3],
            angular: [0.; 3],
            stop: 0,
            incendiary: false,
            trail: None,
        },
        1.,
        None,
        false,
    );
    app.world_mut().resource_mut::<Launcher>().pending.push(old);
    app.world_mut().resource_mut::<Launcher>().next = 100;
    app.world_mut().get_mut::<Controller>(id).unwrap().input.aim = false;
    app.world_mut().resource_mut::<Frame>().game_time = 4.;
    app.world_mut().resource_mut::<Frame>().age = 4.;
    assert!(run(&mut app, Operation::Update));
    let shots = projectiles(&mut app);
    assert_eq!(shots.len(), 1);
    let shot = &shots[0];
    assert_eq!(shot.id, 100);
    assert_eq!(shot.stop, 2);
    let speed = Vec3::from_array(shot.velocity).length();
    assert!((100. ..=200.).contains(&speed), "{speed}");
    assert_eq!(shot.trail.as_ref().unwrap().position, shot.position);
    assert_eq!(shot.trail.as_ref().unwrap().offset, [0., 0.25, 0.1]);
    assert!(!sc_world::bomb::expired(shot, 9.));
    assert!(sc_world::bomb::expired(shot, 9.01));
    assert!(app.world().resource::<Launcher>().bombs.contains(&99));
    assert!(app.world().resource::<Launcher>().bombs.contains(&100));
    assert_ne!(
        app.world()
            .resource::<Randoms>()
            .throwing
            .as_ref()
            .unwrap()
            .state(),
        Random::new(42 ^ 0x54485257).state()
    );
    assert_eq!(
        app.world()
            .get::<Equipment>(id)
            .unwrap()
            .inventory
            .slot(0)
            .count,
        1
    );
    app.world_mut().resource_mut::<Launcher>().pending[0]
        .trail
        .as_mut()
        .unwrap()
        .stopped = true;
    app.world_mut().resource_mut::<Frame>().game_time = 6.;
    app.world_mut()
        .get_mut::<Controller>(id)
        .unwrap()
        .input
        .aim_started = true;
    assert!(run(&mut app, Operation::Update));
    assert!(
        app.world().resource::<Launcher>().pending[0]
            .trail
            .as_ref()
            .unwrap()
            .stopped
    );
    assert_eq!(projectiles(&mut app).len(), 2);
    assert_eq!(
        app.world()
            .get::<Equipment>(id)
            .unwrap()
            .inventory
            .slot(0)
            .count,
        0
    );
}

#[test]
fn ecs_weapon_adapter_moves_inventory_and_terrain_and_releases_temporary_entities() {
    let (mut app, actor) = fixture(BOW);
    let (_, expected_random, _) = weapon_oracle(&app, &actor);
    let inventory = actor.view.inventory.slots.as_ptr();
    let terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let terrain_address = std::ptr::from_ref(terrain.chunks.get(&IVec2::ZERO).unwrap());
    let mut authority = AuthorityWorld::new().unwrap();
    authority.set_terrain(terrain);
    authority
        .world
        .insert_resource(app.world_mut().remove_resource::<Randoms>().unwrap());
    let random_address = std::ptr::from_ref(authority.weapon_randoms());
    let out = authority
        .weapons(
            Rules::default(),
            Frame {
                game_time: 3.,
                age: 10.,
                ..Default::default()
            },
            Batch {
                players: (BTreeMap::from([(1, actor)])).into(),
                requests: vec![Request {
                    player: 1,
                    operation: Operation::Update,
                }],
            },
        )
        .unwrap();
    assert_eq!(
        std::ptr::from_ref(authority.weapon_randoms()),
        random_address
    );
    assert_eq!(
        authority.weapon_randoms().weapons[0].state(),
        expected_random.state()
    );
    assert_eq!(out.players[&1].view.inventory.slots.as_ptr(), inventory);
    assert_eq!(
        std::ptr::from_ref(authority.terrain().chunks.get(&IVec2::ZERO).unwrap()),
        terrain_address
    );
    assert_eq!(authority.projectile_count(), 1);
    assert_eq!(out.players[&1].ranged.as_ref().unwrap().attacks, 1);
    assert!(authority.world.resource::<Identities>().players.is_empty());
    let mut query = authority.world.query::<&ProjectileBody>();
    assert_eq!(query.iter(&authority.world).count(), 1);
}

#[test]
fn ecs_weapon_level_gate_blocks_without_consuming_ammo_randomness_or_identity() {
    let (mut app, mut actor) = fixture(CROSSBOW);
    actor.weapon = Default::default();
    actor.view.level = 0.;
    actor.input.aim = true;
    let id = spawn_player(app.world_mut(), actor, true).unwrap();
    assert!(run(&mut app, Operation::Update));
    assert!(projectiles(&mut app).is_empty());
    assert_eq!(app.world().resource::<Launcher>().next, 1);
    assert_eq!(
        app.world()
            .get::<Equipment>(id)
            .unwrap()
            .inventory
            .slot(0)
            .value,
        CROSSBOW
    );
    assert!(app.world().get::<Actions>(id).unwrap().weapon.blocked);
    assert!(matches!(
        &app.world().resource::<Events>().effects[0],
        Effect::Notice {
            notice: weapon_aim::Notice::RequiresLevel { item: CROSSBOW, .. },
            ..
        }
    ));
    assert_eq!(
        app.world().resource::<Randoms>().weapons[1].state(),
        Random::new(12).state()
    );
}

#[test]
fn ecs_pending_body_does_not_launch_damage_or_advance_rng_during_release() {
    let (mut app, mut actor) = fixture(BOW);
    actor.body = None;
    let terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let mut authority = AuthorityWorld::new().unwrap();
    authority.set_terrain(terrain);
    authority
        .world
        .insert_resource(app.world_mut().remove_resource::<Randoms>().unwrap());
    let out = authority
        .weapons(
            Rules::default(),
            Frame {
                game_time: 3.,
                ..Default::default()
            },
            Batch {
                players: (BTreeMap::from([(1, actor)])).into(),
                requests: vec![Request {
                    player: 1,
                    operation: Operation::Update,
                }],
            },
        )
        .unwrap();
    assert!(out.players[&1].body.is_none());
    assert_eq!(out.players[&1].view.inventory.slot(0).value, BOW);
    assert!(!authority.has_projectiles());
    assert_eq!(authority.projectile_next(), 1);
    assert_eq!(
        authority.weapon_randoms().weapons[0].state(),
        Random::new(11).state()
    );
    assert!(out.players[&1].weapon.binding.is_none());
}

#[test]
fn ecs_authority_schedule_keeps_projectiles_and_player_identity_between_ticks() {
    let (mut app, actor) = fixture(BOW);
    let id = spawn_player(app.world_mut(), actor, true).unwrap();
    app.world_mut()
        .resource_mut::<Launcher>()
        .pending
        .push(Projectile::create(
            99,
            sc_world::explosions::Debris {
                value: 201,
                position: [4., 65., 2.],
                velocity: [0.; 3],
                angular: [0.; 3],
                stop: 0,
                incendiary: false,
                trail: None,
            },
            1.,
            None,
            false,
        ));
    app.world_mut().resource_mut::<Launcher>().next = 100;
    app.world_mut().resource_mut::<Requests>().0.push(Request {
        player: 1,
        operation: Operation::Update,
    });
    app.world_mut().run_schedule(AuthorityStep);
    let shots = projectiles(&mut app);
    assert_eq!(
        shots.iter().map(|p| p.id).collect::<Vec<_>>(),
        vec![99, 100]
    );
    assert_eq!(shots[0].stop, 2);
    assert!(app.world().resource::<Launcher>().pending.is_empty());
    assert_eq!(app.world().resource::<Identities>().players[&1], id);
    app.world_mut().resource_mut::<Requests>().0.push(Request {
        player: 1,
        operation: Operation::Update,
    });
    app.world_mut().run_schedule(AuthorityStep);
    assert_eq!(projectiles(&mut app), shots);
    assert_eq!(app.world().resource::<Identities>().players[&1], id);
    assert_eq!(
        app.world()
            .get::<Actions>(id)
            .unwrap()
            .ranged
            .as_ref()
            .unwrap()
            .attacks,
        1
    );
}

#[test]
fn weapon_catalogs_validate_bad_data_and_share_cached_metadata() {
    let a = sc_world::projectiles::Profiles::load().unwrap();
    let b = sc_world::projectiles::Profiles::load().unwrap();
    assert!(std::ptr::eq(a.get(192), b.get(192)));
    assert!(sc_world::projectiles::Profiles::from_json("{}").is_err());
    assert!(sc_world::projectiles::Profiles::from_json("{\"items\":[]}").is_err());
    assert!(
        sc_world::throwable::Profiles::from_json("{\"201\":{\"speed\":-1,\"spear\":false}}").is_err()
    );
    assert!(
        sc_world::throwable::Profiles::from_json("{\"1024\":{\"speed\":10,\"spear\":false}}").is_err()
    );
    assert!(sc_world::throwable::Profiles::load().unwrap().supported(201));
}

#[test]
fn current_save_restores_throw_stream_and_retains_original_weapon_session_seeding() {
    let directory = tempfile::tempdir().unwrap();
    let catalog = Catalog::load(std::path::Path::new("assets")).unwrap();
    let config = crate::authority::Config {
        seed: 42,
        flat: true,
        survival: true,
        natural_spawning: false,
        save: directory.path().join("weapon-streams.server.json"),
        source: None,
    };
    let mut core = crate::authority::Core::open(config.clone(), catalog.clone()).unwrap();
    let initial: [u64; 3] =
        std::array::from_fn(|i| Random::new(42 ^ (0x57455000 + i as u32)).state());
    let mut reference = Random::new(42 ^ 0x54485257);
    let expected_angular = sc_world::throwable::angular(&mut reference);
    fn draw(mut streams: ResMut<Randoms>) -> Vec3 {
        for stream in &mut streams.weapons {
            stream.unit();
        }
        sc_world::throwable::angular(
            streams
                .throwing
                .get_or_insert_with(|| Random::new(42 ^ 0x54485257)),
        )
    }
    assert_eq!(
        core.simulation.world.run_system_cached(draw).unwrap(),
        expected_angular
    );
    assert_ne!(
        std::array::from_fn::<_, 3, _>(|i| core.simulation.weapon_randoms().weapons[i].state()),
        initial
    );
    core.save().unwrap();
    let stored: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&config.save).unwrap()).unwrap();
    assert_eq!(
        stored["blast"]["state"]["throw_random"],
        serde_json::to_value(&reference).unwrap()
    );
    assert!(
        stored["blast"]["state"]
            .get("imported_throw_random")
            .is_none()
    );
    let loaded = crate::authority::Core::open(config, catalog).unwrap();
    assert_eq!(
        std::array::from_fn::<_, 3, _>(|i| loaded.simulation.weapon_randoms().weapons[i].state()),
        initial
    );
    assert_eq!(
        loaded
            .simulation
            .weapon_randoms()
            .throwing
            .as_ref()
            .unwrap()
            .state(),
        reference.state()
    );
    let address = std::ptr::from_ref(loaded.simulation.weapon_randoms());
    for _ in 0..2 {
        loaded.save().unwrap();
        assert_eq!(
            std::ptr::from_ref(loaded.simulation.weapon_randoms()),
            address
        );
        assert_eq!(
            loaded
                .simulation
                .weapon_randoms()
                .throwing
                .as_ref()
                .unwrap()
                .state(),
            reference.state()
        );
    }
}

#[test]
fn infinite_ammo_keeps_load_but_requires_a_fresh_draw_or_hammer() {
    for (item, reset) in [(BOW, 15), (212 | (15 << 14), 4)] {
        let (mut app, actor) = fixture(item);
        let entity = spawn_player(app.world_mut(), actor, true).unwrap();
        app.world_mut().entity_mut(entity).insert((villagers::InfiniteAmmo, villagers::UnbreakableTools));
        assert!(run(&mut app, Operation::Update));
        let shots = projectiles(&mut app);
        assert_eq!(shots.len(), 1);
        assert_eq!(shots[0].stop, 1);
        let held = app.world().get::<Equipment>(entity).unwrap().inventory.slot(0);
        assert_eq!(held.value, item & !(reset << 14));
    }
}
