use super::*;
use crate::authority::{Config, Core};
use sc_world::protocol::Intent;

fn removed(
    mut bodies: RemovedComponents<PhysicalBody>,
    mut lives: RemovedComponents<Life>,
    mut brains: RemovedComponents<CreatureBehavior>,
    mut models: RemovedComponents<CreatureModel>,
    mut fires: RemovedComponents<ignition::BodyFire>,
) -> Vec<Entity> {
    bodies
        .read()
        .chain(lives.read())
        .chain(brains.read())
        .chain(models.read())
        .chain(fires.read())
        .collect()
}

#[test]
fn course_edit_preserves_creature_order_components_and_pending_body() {
    let mut authority = AuthorityWorld::new().unwrap();
    let mut creature = CreatureBundle::born(CreatureBirth {
        id: 5,
        template: "Cow_Brown",
        position: Vec3::splat(3.),
        yaw: 0.,
        duration: 0.,
        seed: 42,
        age: 0.,
        profile: Default::default(),
    })
    .into_record()
    .unwrap()
    .0;
    creature.body = None;
    let entity = authority.add_creature(creature).unwrap();
    let world = &mut authority.world;
    world.get_mut::<CreatureOrder>(entity).unwrap().0 = 11;
    world.get_mut::<MotorControl>(entity).unwrap().0.yaw = 0.75;
    world.get_mut::<IntegrationResult>(entity).unwrap().initial = [1., 2., 3.];
    world.run_system_cached(removed).unwrap();

    let invalid = authority.configure_creature(5, |creature| {
        creature.view.id = 6;
        creature.view.yaw = 0.25;
    });
    assert!(invalid.is_err());
    assert_eq!(authority.creature(5).unwrap().view.yaw, 0.);
    assert!(authority.creature(6).is_none());
    authority
        .configure_creature(5, |creature| creature.view.yaw = 1.)
        .unwrap();
    let creature = authority.creature(5).unwrap();
    assert_eq!(creature.entity, entity);
    assert_eq!(creature.view.yaw, 1.);
    assert!(creature.body.is_none());

    let world = &mut authority.world;
    assert_eq!(world.get::<CreatureOrder>(entity).unwrap().0, 11);
    assert_eq!(world.get::<MotorControl>(entity).unwrap().0.yaw, 0.75);
    assert_eq!(
        world.get::<IntegrationResult>(entity).unwrap().initial,
        [1., 2., 3.]
    );
    assert!(world.run_system_cached(removed).unwrap().is_empty());
}

#[test]
fn native_ticks_keep_resident_creature_entities_and_components_until_real_death_and_despawn() {
    let directory = tempfile::tempdir().unwrap();
    let (mut app, _) = crate::simulation::tests::fixture();
    let mut core = Core::open(
        Config {
            seed: 42,
            flat: true,
            survival: true,
            natural_spawning: false,
            save: directory.path().join("resident-creatures.server.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    *core.simulation.terrain_mut() = app.world_mut().remove_resource::<Terrain>().unwrap();
    for x in -16..32 {
        for z in -16..32 {
            core.simulation.terrain_mut().edit(IVec3::new(x, 64, z), 2);
        }
    }
    let (first, _) = core.join("First".into(), None).unwrap();
    let (second, _) = core.join("Second".into(), None).unwrap();
    for (id, position) in [(first, [0.5, 65., 0.5]), (second, [2.5, 65., 0.5])] {
        let mut actor = core.player(id).unwrap().saved();
        let body = Body {
            position,
            ..Default::default()
        };
        actor.view.position = body.eye_with_yaw(0.).to_array();
        actor.body = Some(body);
        core.put_player(actor.view.id, actor);
    }
    let cow = core
        .spawn_creature("Cow_Brown", Vec3::new(6.5, 65., 6.5), 0., 2.)
        .unwrap();
    core.spawn_creature("Duck", Vec3::new(3.5, 65., 8.5), 0., 2.)
        .unwrap();
    core.spawn_creature("Ostrich", Vec3::new(10.5, 65., 8.5), 0., 2.)
        .unwrap();
    let player_entities: Vec<_> = core
        .players()
        .map(|p| (p.view.id, p.entity, p.view.inventory.slots.as_ptr()))
        .collect();
    let weapon_stream_address = std::ptr::from_ref(core.simulation.weapon_randoms());
    let weapon_streams: [u64; 3] =
        std::array::from_fn(|i| sc_core::noise::Random::new(42 ^ (0x57455000 + i as u32)).state());
    let mut entities: BTreeMap<_, _> = core.creatures().map(|c| (c.view.id, c.entity)).collect();
    let cow_entity = entities[&cow];
    core.simulation.world.run_system_cached(removed).unwrap();
    let mut dead_removals = 0;
    let mut despawned = false;
    let corpse = core
        .simulation
        .world
        .resource::<sc_world::health::Profiles>()
        .get("Cow_Brown")
        .corpse;
    assert!(corpse > 0.);
    let final_tick = 120 + (f64::from(corpse + 3.) / f64::from(DT)).ceil() as u64;
    for tick in 1..=final_tick {
        if tick == 80 {
            let id = core
                .spawn_creature("Cow_Brown", Vec3::new(-3.5, 65., 8.5), 0., 2.)
                .unwrap();
            entities.insert(id, core.simulation.creature(id).unwrap().entity);
        }
        if tick == 120 {
            core.injure_body(BodyId::Creature(cow), 1., true, "Resident lifecycle test");
        }
        for id in [first, second] {
            core.command(
                id,
                tick,
                core.tick(),
                Intent::Input(Input {
                    active: true,
                    ..Default::default()
                }),
            )
            .unwrap();
        }
        core.step();
        assert!(
            core.simulation_error.is_none(),
            "tick {tick}: {:?}",
            core.simulation_error
        );
        assert_eq!(
            std::ptr::from_ref(core.simulation.weapon_randoms()),
            weapon_stream_address
        );
        assert_eq!(
            std::array::from_fn::<_, 3, _>(|i| core.simulation.weapon_randoms().weapons[i].state()),
            weapon_streams
        );
        for &(id, entity, inventory) in &player_entities {
            let player = core.player(id).unwrap();
            assert_eq!(player.entity, entity, "player {id} was recreated at {tick}");
            assert_eq!(player.view.inventory.slots.as_ptr(), inventory);
        }
        for (&id, &entity) in &entities {
            if let Some(creature) = core.simulation.creature(id) {
                assert_eq!(
                    creature.entity, entity,
                    "resident {id} was recreated at {tick}"
                );
                assert!(core.simulation.world.get::<PhysicalBody>(entity).is_some());
                assert!(
                    core.simulation
                        .world
                        .get::<CreatureBehavior>(entity)
                        .is_some()
                );
                assert!(core.simulation.world.get::<CreatureModel>(entity).is_some());
                assert!(core.simulation.world.get::<Life>(entity).is_some());
            } else {
                assert_eq!(id, cow);
                assert!(tick > 120);
                despawned = true;
            }
        }
        for entity in core.simulation.world.run_system_cached(removed).unwrap() {
            assert!(
                !player_entities
                    .iter()
                    .any(|(_, original, _)| *original == entity),
                "A live player lost its components during tick {tick}"
            );
            if entities.values().any(|original| *original == entity) {
                assert_eq!(
                    entity, cow_entity,
                    "A live creature lost its components at {tick}"
                );
                assert!(tick > 120);
                dead_removals += 1;
            }
        }
        assert!(core.simulation.body_space().valid());
    }
    assert!(despawned);
    assert_eq!(
        dead_removals, 5,
        "Only final corpse removal may remove the five resident components"
    );
    assert_eq!(core.simulation.creature_count(), 3);
    core.save().unwrap();
    let before = core.simulation.saved_creatures();
    let loaded = Core::open(core.launch_config(), core.simulation.catalog().clone()).unwrap();
    assert_eq!(
        loaded.creatures().map(|c| c.view.id).collect::<Vec<_>>(),
        before.iter().map(|c| c.view.id).collect::<Vec<_>>()
    );
    assert_eq!(
        serde_json::to_value(loaded.simulation.body_space()).unwrap(),
        serde_json::to_value(core.simulation.body_space()).unwrap()
    );
    assert_eq!(
        loaded.simulation.next_creature(),
        core.simulation.next_creature()
    );
}

#[test]
fn resident_import_validation_is_atomic_and_isolated_scenes_cannot_replace_live_creatures() {
    let mut authority = AuthorityWorld::new().unwrap();
    let mut creature = crate::simulation::tests::model_creature(7, "Cow_Brown", [1.5, 65., 1.5]);
    creature.body = None;
    authority.restore_creatures(vec![creature.clone()]).unwrap();
    let entity = authority.creature(7).unwrap().entity;
    let before = serde_json::to_value(authority.saved_creatures()).unwrap();
    assert!(
        authority
            .restore_creatures(vec![creature.clone(), creature])
            .is_err()
    );
    assert_eq!(authority.creature(7).unwrap().entity, entity);
    assert_eq!(
        serde_json::to_value(authority.saved_creatures()).unwrap(),
        before
    );
    assert!(
        authority
            .enter_creatures(CreatureInput::Scene(Vec::new()), true)
            .is_err()
    );
    assert_eq!(authority.creature(7).unwrap().entity, entity);
    assert!(authority.creature(7).unwrap().body.is_none());
    assert_eq!(
        serde_json::to_value(authority.saved_creatures()).unwrap(),
        before
    );
}

#[test]
fn isolated_cold_scenes_export_body_pending_and_transaction_results_without_leaving_residents() {
    let (mut app, _) = crate::simulation::tests::fixture();
    let terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let catalog = app.world_mut().remove_resource::<Catalog>().unwrap();
    let mut authority = AuthorityWorld::new().unwrap();
    authority.set_terrain(terrain);
    authority.set_catalog(catalog);
    let mut creature = crate::simulation::tests::model_creature(7, "Cow_Brown", [1.5, 65., 1.5]);
    creature.body = None;
    let fire = authority
        .ignition(
            ignition::Context {
                frame: Frame::default(),
                rules: Rules::default(),
            },
            ignition::Batch {
                operation: ignition::Operation::Set {
                    target: BodyId::Creature(7),
                    attacker: None,
                    duration: 3.,
                },
                players: (BTreeMap::new()).into(),
                creatures: vec![creature.clone()].into(),
            },
        )
        .unwrap();
    assert!(fire.events.error.is_none());
    assert!(fire.creatures[0].body.is_none());
    assert_eq!(fire.saved.states.values().next().unwrap().duration, 3.);
    assert_eq!(authority.creature_count(), 0);
    let life = authority
        .life(
            Rules::default(),
            Frame::default(),
            life::Batch {
                pass: life::Pass::Injury(life::Injury {
                    target: BodyId::Creature(7),
                    amount: 0.25,
                    ignore: true,
                    cause: "Cold scene".into(),
                }),
                players: (BTreeMap::new()).into(),
                creatures: vec![creature.clone()].into(),
            },
        )
        .unwrap();
    assert!(life.events.error.is_none());
    assert_eq!(life.creatures[0].view.health, 0.75);
    assert!(life.creatures[0].body.is_none());
    assert_eq!(authority.creature_count(), 0);
    let melee = authority
        .melee(
            Rules::default(),
            Frame::default(),
            melee::Batch {
                requests: Vec::new(),
                players: (BTreeMap::new()).into(),
                creatures: vec![creature.clone()].into(),
                policy: strikes::Policy::default(),
            },
        )
        .unwrap();
    assert!(melee.events.results.is_empty());
    assert_eq!(
        serde_json::to_value(&melee.creatures[0]).unwrap(),
        serde_json::to_value(&creature).unwrap()
    );
    assert_eq!(authority.creature_count(), 0);
    let storm = authority
        .storms(
            storms::Context {
                frame: Frame::default(),
                rules: Rules::default(),
            },
            storms::Batch {
                operation: storms::Operation::Finish,
                players: (BTreeMap::new()).into(),
                creatures: vec![creature.clone()].into(),
            },
        )
        .unwrap();
    assert!(storm.events.error.is_none());
    assert_eq!(
        serde_json::to_value(&storm.creatures[0]).unwrap(),
        serde_json::to_value(&creature).unwrap()
    );
    assert_eq!(authority.creature_count(), 0);
}

#[test]
fn snapshot_culls_distant_creatures() {
    let directory = tempfile::tempdir().unwrap();
    let mut core = Core::open(
        Config {
            seed: 42,
            flat: true,
            survival: false,
            natural_spawning: false,
            save: directory.path().join("snapshot-cull.server.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    let (player, _) = core.join("Scout".into(), None).unwrap();
    let center = Vec3::from_array(core.player(player).unwrap().view.position);
    let nearby = core
        .spawn_creature("Cow_Brown", center + Vec3::new(128., 0., 0.), 0., 2.)
        .unwrap();
    core.spawn_creature("Cow_Brown", center + Vec3::new(129., 0., 0.), 0., 2.)
        .unwrap();
    let sc_world::protocol::ServerMessage::Snapshot { creatures, .. } = core.snapshot(player)
    else {
        panic!("Expected player snapshot");
    };
    assert_eq!(
        creatures.iter().map(|c| c.id).collect::<Vec<_>>(),
        vec![nearby]
    );
}
