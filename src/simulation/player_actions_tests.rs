use super::*;
use crate::{inventory::Slot, noise::Random};

const BOW: u32 = 191 | ((15 | 16) << 14);
fn fixture(value: u32) -> (AuthorityWorld, Terrain, Actor) {
    let (mut app, mut actor) = crate::simulation::tests::fixture();
    actor.view.level = 20.;
    actor.view.inventory.slots.fill(Slot::default());
    assert!(actor.view.inventory.add_slot(0, value, 1));
    actor.input.active = true;
    let terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    (AuthorityWorld::new().unwrap(), terrain, actor)
}
fn randoms() -> weapons::Randoms {
    weapons::Randoms {
        weapons: [Random::new(11), Random::new(12), Random::new(13)],
        throwing: None,
    }
}

#[test]
fn ordinary_interaction_retains_inventory_storage_and_consumes_only_the_source_input_edges() {
    let mut catalog = Catalog::load(std::path::Path::new("assets")).unwrap();
    for survival in [true, false] {
        let (mut world, mut terrain, mut actor) = fixture(9);
        actor.input.dig = true;
        actor.input.jump = true;
        actor.input.use_item = true;
        let slots = actor.view.inventory.slots.as_ptr();
        world
            .begin_player_action(
                Frame::default(),
                Rules {
                    survival,
                    ..Default::default()
                },
                (actor).into(),
                randoms(),
            )
            .unwrap();
        let entity = world.world.resource::<Runtime>().entity.unwrap();
        let call = world
            .player_action_step(&mut terrain, &mut catalog, None)
            .unwrap()
            .unwrap();
        assert!(matches!(call.operation, Operation::Interact));
        assert!(world.player(call.player).unwrap().input.dig);
        assert_eq!(
            world
                .player(call.player)
                .unwrap()
                .view
                .inventory
                .slots
                .as_ptr(),
            slots
        );
        assert!(world.world.get_entity(entity).is_ok());
        assert!(world.world.get::<Equipment>(entity).is_some());
        assert_eq!(world.world.resource::<Identities>().players[&1], entity);
        let resume = call
            .reply
            .respond(Ok((call.player, Feedback::Interacted(false))), call.randoms);
        assert!(
            world
                .player_action_step(&mut terrain, &mut catalog, Some(resume))
                .unwrap()
                .is_none()
        );
        assert_eq!(world.world.resource::<Identities>().players[&1], entity);
        let output = world.finish_player_action().unwrap();
        let actor = output.actor.unwrap();
        assert!(output.error.is_none());
        assert_eq!(actor.view.inventory.slots.as_ptr(), slots);
        assert!(!actor.input.jump && !actor.input.use_item);
        assert_eq!(actor.input.dig, survival);
    }
}

#[test]
fn priority_use_requests_suppress_dig_and_preserve_nested_system_and_rng_changes_on_the_same_entity()
 {
    let mut catalog = Catalog::load(std::path::Path::new("assets")).unwrap();
    let (mut world, mut terrain, mut actor) = fixture(BOW);
    actor.input.use_item = true;
    actor.input.dig = true;
    let slots = actor.view.inventory.slots.as_ptr();
    world
        .begin_player_action(
            Frame {
                game_time: 1.,
                ..Default::default()
            },
            Rules::default(),
            (actor).into(),
            randoms(),
        )
        .unwrap();
    let entity = world.world.resource::<Runtime>().entity.unwrap();
    let call = world
        .player_action_step(&mut terrain, &mut catalog, None)
        .unwrap()
        .unwrap();
    assert!(matches!(call.operation, Operation::Interact));
    assert!(!world.player(call.player).unwrap().input.dig);
    let output = world
        .inventory_changes(
            Rules::default(),
            Frame::default(),
            inventories::Batch {
                players: players::Input::active([1]),
                stores: vec![],
                requests: vec![inventories::Request {
                    player: 1,
                    operation: inventories::Operation::Inspect,
                }],
            },
            &mut catalog,
        )
        .unwrap();
    assert_eq!(output.events.0, [Ok(false)]);
    assert_eq!(world.player(1).unwrap().entity, entity);
    let player = call.player;
    let mut randoms = call.randoms;
    randoms.weapons[0].unit();
    let expected = randoms.weapons[0].state();
    let resume = call
        .reply
        .respond(Ok((player, Feedback::Interacted(true))), randoms);
    let mut next = world
        .player_action_step(&mut terrain, &mut catalog, Some(resume))
        .unwrap();
    while let Some(call) = next {
        assert!(
            matches!(call.operation, Operation::Effects(_)),
            "used priority interaction ran again"
        );
        next = world
            .player_action_step(
                &mut terrain,
                &mut catalog,
                Some(
                    call.reply
                        .respond(Ok((call.player, Feedback::EffectsPublished)), call.randoms),
                ),
            )
            .unwrap();
    }
    assert_eq!(world.world.resource::<Identities>().players[&1], entity);
    let output = world.finish_player_action().unwrap();
    assert_eq!(output.randoms.weapons[0].state(), expected);
    let actor = output.actor.unwrap();
    assert!(actor.inspecting_stats && actor.input.dig);
    assert_eq!(actor.view.inventory.slots.as_ptr(), slots);
}

#[test]
fn bow_release_runs_the_existing_weapon_system_without_replacing_the_action_entity() {
    let mut catalog = Catalog::load(std::path::Path::new("assets")).unwrap();
    let (mut world, mut terrain, mut actor) = fixture(BOW);
    actor.weapon.binding = Some((0, BOW));
    actor.weapon.direction = Vec3::NEG_Z;
    actor.weapon.state.start = Some(0.);
    world
        .begin_player_action(
            Frame {
                age: 10.,
                game_time: 3.,
                ..Default::default()
            },
            Rules::default(),
            (actor).into(),
            randoms(),
        )
        .unwrap();
    let entity = world.world.resource::<Runtime>().entity.unwrap();
    let mut resume = None;
    let mut effects = 0;
    while let Some(call) = world
        .player_action_step(&mut terrain, &mut catalog, resume.take())
        .unwrap()
    {
        let Operation::Effects(ref entries) = call.operation else {
            panic!("completed aiming fell through to interaction")
        };
        effects += entries.len();
        assert!(world.world.get_entity(entity).is_ok());
        resume = Some(
            call.reply
                .respond(Ok((call.player, Feedback::EffectsPublished)), call.randoms),
        );
    }
    assert!(effects > 0);
    assert_eq!(world.world.resource::<Identities>().players[&1], entity);
    assert_eq!(world.projectile_count(), 1);
    assert_eq!(world.projectiles().next().unwrap().creation_time, 10.);
    assert!(world.finish_player_action().unwrap().save_requested);
}

#[test]
fn invalid_callback_identity_type_and_ticket_cannot_replace_a_pending_player_request() {
    let mut catalog = Catalog::load(std::path::Path::new("assets")).unwrap();
    let (mut world, mut terrain, actor) = fixture(9);
    world
        .begin_player_action(
            Frame::default(),
            Rules::default(),
            (actor).into(),
            randoms(),
        )
        .unwrap();
    let call = world
        .player_action_step(&mut terrain, &mut catalog, None)
        .unwrap()
        .unwrap();
    let ticket = call.reply.0;
    let wrong_player = 99;
    for (ticket, actor, feedback) in [
        (ticket, wrong_player, Feedback::Interacted(false)),
        (ticket, call.player, Feedback::EffectsPublished),
        (ticket, call.player, Feedback::MiningPublished),
        (ticket + 1, call.player, Feedback::Interacted(false)),
    ] {
        assert!(
            world
                .player_action_step(
                    &mut terrain,
                    &mut catalog,
                    Some(Resume {
                        ticket,
                        outcome: Ok((actor, feedback)),
                        randoms: randoms()
                    })
                )
                .is_err()
        );
    }
    assert!(world.finish_player_action().is_err());
    let resume = call
        .reply
        .respond(Ok((call.player, Feedback::Interacted(false))), call.randoms);
    assert!(
        world
            .player_action_step(&mut terrain, &mut catalog, Some(resume))
            .unwrap()
            .is_none()
    );
    assert!(world.finish_player_action().unwrap().actor.is_some());
}

#[test]
fn weapon_effect_boundary_allows_another_players_real_cancellation_without_losing_shared_streams() {
    let mut catalog = Catalog::load(std::path::Path::new("assets")).unwrap();
    let (mut world, mut terrain, mut actor) = fixture(BOW);
    actor.weapon.binding = Some((0, BOW));
    actor.weapon.direction = Vec3::NEG_Z;
    actor.weapon.state.start = Some(0.);
    let mut other = actor.clone();
    other.view.id = 2;
    world.return_player(other, true).unwrap();
    let other_entity = world.player(2).unwrap().entity;
    world
        .begin_player_action(
            Frame {
                age: 10.,
                game_time: 3.,
                ..Default::default()
            },
            Rules::default(),
            (actor).into(),
            randoms(),
        )
        .unwrap();
    let entity = world.world.resource::<Runtime>().entity.unwrap();
    let call = world
        .player_action_step(&mut terrain, &mut catalog, None)
        .unwrap()
        .unwrap();
    assert!(matches!(call.operation, Operation::Effects(_)));
    assert_eq!(world.player(2).unwrap().entity, other_entity);
    assert_eq!(world.player(1).unwrap().entity, entity);
    let output = world
        .weapons(
            Rules::default(),
            Frame {
                age: 99.,
                game_time: 25.,
                ..Default::default()
            },
            weapons::Batch {
                players: players::Input::active([2]),
                requests: vec![weapons::Request {
                    player: 2,
                    operation: weapons::Operation::Cancel,
                }],
                randoms: call.randoms,
            },
            &mut terrain,
        )
        .unwrap();
    assert_eq!(output.events.results.len(), 1);
    assert_eq!(output.events.results[0], (2, Ok(false)));
    assert!(world.player(2).unwrap().weapon.binding.is_none());
    assert_eq!(world.player(2).unwrap().entity, other_entity);
    assert_eq!(world.player(1).unwrap().entity, entity);
    let expected: [u64; 3] = std::array::from_fn(|index| output.randoms.weapons[index].state());
    let resume = call.reply.respond(
        Ok((call.player, Feedback::EffectsPublished)),
        output.randoms,
    );
    assert!(
        world
            .player_action_step(&mut terrain, &mut catalog, Some(resume))
            .unwrap()
            .is_none()
    );
    assert_eq!(world.world.resource::<Identities>().players[&1], entity);
    assert_eq!(world.world.resource::<Frame>().game_time, 3.);
    let output = world.finish_player_action().unwrap();
    assert_eq!(
        std::array::from_fn::<_, 3, _>(|index| output.randoms.weapons[index].state()),
        expected
    );
    assert_eq!(world.projectile_count(), 1);
    assert!(output.error.is_none());
}

#[test]
fn mining_runs_between_native_validation_and_publication_on_the_action_entity() {
    let mut catalog = Catalog::load(std::path::Path::new("assets")).unwrap();
    let (mut world, mut terrain, mut actor) = fixture(9);
    actor.input.dig = true;
    let inventory = actor.view.inventory.slots.as_ptr();
    let cell = IVec3::new(0, 65, 0);
    terrain.edit(cell, 2);
    world
        .begin_player_action(
            Frame {
                tick: 90,
                game_time: 3.,
                ..Default::default()
            },
            Rules {
                survival: false,
                ..Default::default()
            },
            (actor).into(),
            randoms(),
        )
        .unwrap();
    let entity = world.world.resource::<Runtime>().entity.unwrap();
    let call = world
        .player_action_step(&mut terrain, &mut catalog, None)
        .unwrap()
        .unwrap();
    assert!(matches!(call.operation, Operation::Interact));
    let hit = crate::terrain::RayHit {
        cell,
        adjacent: cell + IVec3::Z,
        face: 0,
        box_index: 0,
        point: cell.as_vec3() + Vec3::splat(0.5),
        distance: 1.,
    };
    let resume = call
        .reply
        .respond(Ok((call.player, Feedback::Mine(hit))), call.randoms);
    let call = world
        .player_action_step(&mut terrain, &mut catalog, Some(resume))
        .unwrap()
        .unwrap();
    assert!(matches!(
        call.operation,
        Operation::MiningEffect(mining::Effect::Break {
            value: 2,
            replacement: 0,
            ..
        })
    ));
    assert_eq!(world.player(call.player).unwrap().weapon.last_action, 3.);
    assert!(world.player(call.player).unwrap().miner.cell.is_none());
    assert_eq!(
        world
            .player(call.player)
            .unwrap()
            .view
            .inventory
            .slots
            .as_ptr(),
        inventory
    );
    assert_eq!(terrain.value(cell), 2); // Publication has not run yet.
    assert!(world.world.get_entity(entity).is_ok());
    assert!(world.world.get::<Equipment>(entity).is_some());
    assert!(
        world
            .player_action_step(
                &mut terrain,
                &mut catalog,
                Some(Resume {
                    ticket: call.reply.0,
                    outcome: Ok((call.player, Feedback::Interacted(false))),
                    randoms: randoms()
                }),
            )
            .is_err()
    );
    let resume = call
        .reply
        .respond(Ok((call.player, Feedback::MiningPublished)), call.randoms);
    assert!(
        world
            .player_action_step(&mut terrain, &mut catalog, Some(resume))
            .unwrap()
            .is_none()
    );
    assert_eq!(world.world.resource::<Identities>().players[&1], entity);
    let output = world.finish_player_action().unwrap();
    assert!(output.error.is_none());
    let actor = output.actor.unwrap();
    assert_eq!(actor.view.inventory.slots.as_ptr(), inventory);
    assert!(!actor.input.dig);
}

#[test]
fn priority_placement_finishes_before_weapon_selection_and_rejected_placement_can_still_aim() {
    for allowed in [false, true] {
        let mut catalog = Catalog::load(std::path::Path::new("assets")).unwrap();
        catalog.blocks.get_mut(&191).unwrap().placeable = allowed;
        let (mut world, mut terrain, mut actor) = fixture(BOW);
        actor.input.use_item = true;
        actor.input.dig = true;
        actor.input.aim = true;
        actor.input.aim_started = true;
        let inventory = actor.view.inventory.slots.as_ptr();
        world
            .begin_player_action(
                Frame {
                    game_time: 3.,
                    age: 3.,
                    ..Default::default()
                },
                Rules::default(),
                (actor).into(),
                randoms(),
            )
            .unwrap();
        let entity = world.world.resource::<Runtime>().entity.unwrap();
        let call = world
            .player_action_step(&mut terrain, &mut catalog, None)
            .unwrap()
            .unwrap();
        assert!(matches!(call.operation, Operation::Interact));
        assert!(!world.player(call.player).unwrap().input.dig);
        let cell = IVec3::new(5, 65, 5);
        let request = placement::Request {
            hit: crate::terrain::RayHit {
                cell,
                adjacent: cell + IVec3::Z,
                face: 0,
                box_index: 0,
                point: cell.as_vec3() + Vec3::splat(0.5),
                distance: 1.,
            },
            direction: Vec3::NEG_Z,
            item: BOW,
            peers: Vec::new(),
        };
        let mut resume = Some(
            call.reply
                .respond(Ok((call.player, Feedback::Place(request))), call.randoms),
        );
        let mut placed = 0;
        while let Some(call) = world
            .player_action_step(&mut terrain, &mut catalog, resume.take())
            .unwrap()
        {
            let feedback = match call.operation {
                Operation::PlacementEffect(effect) => {
                    assert!(allowed);
                    assert_eq!(effect.value, BOW);
                    assert!(!world.player(call.player).unwrap().input.dig);
                    assert_eq!(
                        world.player(call.player).unwrap().view.inventory.slots[0].count,
                        0
                    );
                    assert!(
                        world
                            .player_action_step(
                                &mut terrain,
                                &mut catalog,
                                Some(Resume {
                                    ticket: call.reply.0,
                                    outcome: Ok((call.player, Feedback::MiningPublished)),
                                    randoms: randoms(),
                                })
                            )
                            .is_err()
                    );
                    placed += 1;
                    Feedback::PlacementPublished
                }
                Operation::Effects(_) => Feedback::EffectsPublished,
                _ => panic!("placement repeated interaction or entered mining"),
            };
            resume = Some(
                call.reply
                    .respond(Ok((call.player, feedback)), call.randoms),
            );
        }
        assert_eq!(placed, usize::from(allowed));
        assert_eq!(world.world.resource::<Identities>().players[&1], entity);
        let output = world.finish_player_action().unwrap();
        assert!(output.error.is_none());
        let actor = output.actor.unwrap();
        assert_eq!(actor.view.inventory.slots.as_ptr(), inventory);
        assert_eq!(actor.view.inventory.slots[0].count, u32::from(!allowed));
        assert_eq!(actor.weapon.binding.is_some(), !allowed);
        assert!(actor.input.dig);
    }
}
