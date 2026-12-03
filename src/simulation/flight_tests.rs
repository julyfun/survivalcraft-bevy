use super::*;

fn authority() -> AuthorityWorld {
    let mut app = App::new();
    configure(&mut app);
    super::super::munitions::configure(&mut app);
    app.insert_resource(Terrain::new(42, true))
        .insert_resource(kernel::Profiles::load().unwrap());
    AuthorityWorld {
        world: std::mem::take(app.world_mut()),
    }
}
fn projectile(id: u64) -> kernel::Projectile {
    kernel::Projectile::create(
        id,
        explosions::Debris {
            value: 9,
            position: [0.5, 66., 0.5],
            velocity: [0.; 3],
            angular: [0.; 3],
            incendiary: false,
            stop: 0,
            trail: None,
        },
        0.,
        None,
        false,
    )
}
fn ack(mut call: Call) -> Resume {
    let feedback = match call.action {
        Action::Ready(_) | Action::CanBurn(_) => Feedback::Bool(true),
        Action::BodyRay { .. } => Feedback::Body(None),
        Action::HitAs { .. } => Feedback::Bool(false),
        _ => Feedback::Done,
    };
    Resume {
        ticket: call.ticket,
        projectile: call.projectile.take(),
        feedback,
    }
}
#[test]
fn ecs_flight_rejects_bad_clock_and_callback_replies_without_restarting_the_frame() {
    let mut authority = authority();
    let mut state = kernel::State::new(83);
    state.items.push(projectile(7));
    let before = state.items.clone();
    let random = state.random.state();
    authority
        .restore_projectiles(state, 8, BTreeSet::new())
        .unwrap();
    for (time, dt) in [(f64::NAN, 0.03), (1., f32::INFINITY), (1., -0.03)] {
        assert!(authority.flight_begin(time, dt).is_err());
        assert_eq!(authority.projectile_snapshot().items, before);
        assert_eq!(authority.projectile_random().state(), random);
    }
    authority.flight_begin(1., 0.03).unwrap();
    let identities = authority.world.resource::<Runtime>().order.clone();
    assert!(authority.flight_begin(1., 0.03).is_err());
    let mut terrain = Terrain::new(42, true);
    let Some(call) = authority.flight_step(&mut terrain, None).unwrap() else {
        panic!("Expected readiness hook")
    };
    assert!(matches!(call.action, Action::Ready(_)));
    assert!(authority.flight_step(&mut terrain, None).is_err());
    assert!(
        authority
            .flight_step(
                &mut terrain,
                Some(Resume {
                    ticket: call.ticket.wrapping_add(1),
                    projectile: None,
                    feedback: Feedback::Bool(false)
                })
            )
            .is_err()
    );
    assert!(
        authority
            .flight_step(
                &mut terrain,
                Some(Resume {
                    ticket: call.ticket,
                    projectile: None,
                    feedback: Feedback::Done
                })
            )
            .is_err()
    );
    assert_eq!(authority.world.resource::<Runtime>().order, identities);
    assert!(
        authority
            .flight_step(
                &mut terrain,
                Some(Resume {
                    ticket: call.ticket,
                    projectile: None,
                    feedback: Feedback::Bool(false)
                })
            )
            .unwrap()
            .is_none()
    );
    assert!(
        identities
            .iter()
            .all(|&e| authority.world.entities().contains(e))
    );
    authority.flight_finish().unwrap();
    assert_eq!(authority.projectile_count(), 1);
    assert!(authority.projectiles().next().unwrap().no_chunk);
    assert_eq!(authority.projectile_random().state(), random);
    assert!(
        identities
            .iter()
            .all(|&e| authority.world.entities().contains(e))
    );
    assert!(authority.flight_step(&mut terrain, None).is_err());
}
#[test]
fn ecs_projectile_retirement_follows_all_live_bodies_in_original_order() {
    let mut authority = authority();
    let mut state = kernel::State::new(42);
    let mut first = projectile(1);
    first.removed = true;
    first.trail = Some(kernel::Trail {
        size: 1.,
        duration: 2.,
        position: first.position,
        offset: [0.; 3],
        stopped: false,
    });
    let mut second = projectile(2);
    second.trail = first.trail.clone();
    let mut third = projectile(3);
    third.removed = true;
    state.items = vec![first, second, third];
    authority
        .restore_projectiles(state, 4, BTreeSet::new())
        .unwrap();
    authority.flight_begin(1., 0.03).unwrap();
    let identities = authority.world.resource::<Runtime>().order.clone();
    let mut terrain = Terrain::new(42, true);
    let mut resume = None;
    let mut events = Vec::new();
    while let Some(call) = authority.flight_step(&mut terrain, resume.take()).unwrap() {
        match &call.action {
            Action::Effect(Effect::Trail { id, stopped }) => {
                events.push(format!("trail-{id}-{stopped}"))
            }
            Action::Effect(Effect::Removed { id }) => events.push(format!("removed-{id}")),
            _ => {}
        }
        assert!(
            identities
                .iter()
                .all(|&e| authority.world.entities().contains(e)),
            "Retirement must stay deferred until callbacks finish"
        );
        resume = Some(ack(call));
    }
    assert_eq!(
        events,
        vec!["trail-2-false", "trail-1-true", "removed-1", "removed-3"]
    );
    authority.flight_finish().unwrap();
    assert_eq!(
        authority.projectiles().map(|p| p.id).collect::<Vec<_>>(),
        vec![2]
    );
}
#[test]
fn ecs_mutable_projectile_hooks_return_to_the_same_entity_before_continuing() {
    let mut authority = authority();
    let mut terrain = Terrain::new(42, true);
    let mut chunk = crate::terrain::Chunk::empty();
    chunk.set(0, 64, 0, 1);
    terrain.chunks.insert(IVec2::ZERO, chunk);
    terrain.collidable[1] = true;
    let mut state = kernel::State::new(42);
    let mut p = projectile(7);
    p.position = [0.5, 65.01, 0.5];
    p.velocity = [0., -20., 0.];
    state.items.push(p);
    authority
        .restore_projectiles(state, 8, BTreeSet::new())
        .unwrap();
    authority.flight_begin(1., 0.03).unwrap();
    let entity = authority.world.resource::<Runtime>().order[0];
    let mut resume = None;
    let mut hits = 0;
    while let Some(mut call) = authority.flight_step(&mut terrain, resume.take()).unwrap() {
        assert!(authority.world.entities().contains(entity));
        if matches!(call.action, Action::HitAs { .. } | Action::HitBy(_)) {
            assert!(authority.world.get::<ProjectileBody>(entity).is_none());
            assert!(call.projectile.is_some());
            call.projectile.as_mut().unwrap().state.angular = [1., 2., 3.];
            hits += 1;
        } else {
            assert!(authority.world.get::<ProjectileBody>(entity).is_some());
        }
        resume = Some(ack(call));
    }
    assert_eq!(hits, 2);
    authority.flight_finish().unwrap();
    assert_eq!(authority.projectile_count(), 1);
}

#[test]
fn resident_projectile_identity_is_shared_by_bomb_polling_and_hundreds_of_physics_frames() {
    let mut authority = authority();
    let mut terrain = Terrain::new(42, true);
    terrain
        .chunks
        .insert(IVec2::ZERO, crate::terrain::Chunk::empty());
    let id = authority
        .add_projectile(
            &terrain,
            explosions::Debris {
                value: 9,
                position: [0.5, 240., 0.5],
                velocity: [0.; 3],
                angular: [1., 2., 3.],
                incendiary: false,
                stop: 0,
                trail: None,
            },
            0.,
            None,
        )
        .unwrap();
    let identities = authority.world.resource::<Registry>().order.clone();
    let random = authority.projectile_random().state();
    for frame in 0..180 {
        let time = f64::from(frame) / 30.;
        authority
            .poll_projectile_bombs(Some(super::super::munitions::Clock {
                time,
                elapsed: time,
                dt: DT,
            }))
            .unwrap();
        authority.flight_begin(time, DT).unwrap();
        let mut resume = None;
        while let Some(call) = authority.flight_step(&mut terrain, resume.take()).unwrap() {
            resume = Some(ack(call));
        }
        authority.flight_finish().unwrap();
        assert_eq!(authority.world.resource::<Registry>().order, identities);
        assert_eq!(authority.projectile_count(), 1);
        assert_eq!(authority.projectiles().next().unwrap().id, id);
        assert_eq!(authority.projectile_next(), id + 1);
        assert_eq!(authority.projectile_random().state(), random);
    }
    assert!(
        identities
            .iter()
            .all(|&e| authority.world.get::<ProjectileBody>(e).is_some())
    );
    assert!(authority.projectiles().next().unwrap().position[1] < 240.);
}
#[test]
fn resident_bomb_expires_on_the_same_entity_and_retires_once_in_source_phase_order() {
    let mut authority = authority();
    let mut terrain = Terrain::new(42, true);
    let id = authority
        .add_projectile(
            &terrain,
            explosions::Debris {
                value: 201,
                position: [0.5, 200., 0.5],
                velocity: [0.; 3],
                angular: [0.; 3],
                incendiary: false,
                stop: 0,
                trail: None,
            },
            0.,
            None,
        )
        .unwrap();
    let entity = authority.world.resource::<Registry>().order[0];
    assert!(
        authority
            .world
            .resource::<super::super::weapons::Launcher>()
            .bombs
            .contains(&id)
    );
    assert_eq!(authority.projectiles().next().unwrap().stop, 2);
    let expired = authority
        .poll_projectile_bombs(Some(super::super::munitions::Clock {
            elapsed: 5.1,
            time: 6.,
            dt: DT,
        }))
        .unwrap();
    assert_eq!(expired.len(), 1);
    assert_eq!(expired[0].value, 201);
    assert!(
        authority
            .world
            .get::<ProjectileBody>(entity)
            .unwrap()
            .state
            .removed
    );
    authority.flight_begin(5.1, DT).unwrap();
    let mut resume = None;
    let mut events = Vec::new();
    while let Some(call) = authority.flight_step(&mut terrain, resume.take()).unwrap() {
        assert!(authority.world.entities().contains(entity));
        match &call.action {
            Action::Effect(Effect::Trail { id, stopped: true }) => {
                events.push(format!("stop-{id}"))
            }
            Action::Effect(Effect::Removed { id }) => {
                events.push(format!("remove-{id}"));
                assert!(
                    !authority
                        .world
                        .resource::<super::super::weapons::Launcher>()
                        .bombs
                        .contains(id)
                );
            }
            _ => panic!("An already expired bomb must not integrate another frame"),
        }
        resume = Some(ack(call));
    }
    assert_eq!(events, vec![format!("stop-{id}"), format!("remove-{id}")]);
    authority.flight_finish().unwrap();
    assert!(!authority.has_projectiles());
    assert!(!authority.world.entities().contains(entity));
}
#[test]
fn resident_projectile_restore_rejects_corruption_without_replacing_existing_entities() {
    let mut authority = authority();
    let terrain = Terrain::new(42, true);
    authority
        .add_projectile(
            &terrain,
            explosions::Debris {
                value: 9,
                position: [0.5, 200., 0.5],
                velocity: [0.; 3],
                angular: [0.; 3],
                incendiary: false,
                stop: 0,
                trail: None,
            },
            0.,
            None,
        )
        .unwrap();
    let order = authority.world.resource::<Registry>().order.clone();
    let before = authority.projectile_snapshot();
    let mut corrupt = kernel::State::new(17);
    corrupt.items = vec![projectile(7), projectile(7)];
    assert!(
        authority
            .restore_projectiles(corrupt, 8, BTreeSet::new())
            .is_err()
    );
    assert_eq!(authority.world.resource::<Registry>().order, order);
    assert_eq!(authority.projectile_snapshot().items, before.items);
    assert_eq!(authority.projectile_random().state(), before.random.state());
    assert_eq!(authority.projectile_next(), 2);
}
#[test]
fn real_core_keeps_projectiles_out_of_legacy_vectors_and_projects_compatible_save_records() {
    use crate::authority::{Config, Core};
    let directory = tempfile::tempdir().unwrap();
    let catalog = Catalog {
        blocks: Default::default(),
        recipes: Vec::new(),
        bodies: crate::body_parity::reference_profiles().clone(),
    };
    let config = Config {
        natural_spawning: false,
        seed: 42,
        flat: true,
        survival: true,
        save: directory.path().join("world.json"),
        legacy: None,
        source: None,
    };
    let mut core = Core::open(config.clone(), catalog.clone()).unwrap();
    core.world.ensure(IVec2::ZERO);
    let id = core
        .simulation
        .add_projectile(
            &core.world,
            explosions::Debris {
                value: 228,
                position: [0.5, 200., 0.5],
                velocity: [0.; 3],
                angular: [0.; 3],
                incendiary: false,
                stop: 0,
                trail: None,
            },
            0.,
            Some(14),
        )
        .unwrap();
    let order = core.simulation.world.resource::<Registry>().order.clone();
    for _ in 0..12 {
        core.update_blasts();
        assert_eq!(core.simulation.world.resource::<Registry>().order, order);
        assert!(core.blast.imported_projectiles.items.is_empty());
        assert!(core.blast.imported_bomb_registered.is_empty());
        assert_eq!(core.blast.imported_next_projectile, 1);
    }
    let saved = core.simulation.saved_projectiles();
    let random = core.simulation.projectile_random().state();
    core.save().unwrap();
    let json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&config.save).unwrap()).unwrap();
    assert_eq!(json["blast"]["state"]["next_projectile"], id + 1);
    assert!(json["blast"]["state"].get("imported_projectiles").is_none());
    assert!(
        json["blast"]["state"]["projectiles"]["items"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let loaded = Core::open(config, catalog).unwrap();
    assert_eq!(loaded.simulation.saved_projectiles(), saved);
    assert_eq!(loaded.simulation.projectile_random().state(), random);
    assert_eq!(loaded.simulation.projectile_next(), id + 1);
    assert!(loaded.blast.imported_projectiles.items.is_empty());
    let p = loaded.simulation.projectiles().next().unwrap();
    assert_eq!(p.id, id);
    assert_eq!(p.owner, None);
    assert_eq!(p.stop, 2);
    assert!(p.trail.is_some());
}
