use super::*;

fn authority() -> AuthorityWorld {
    let mut app = App::new();
    configure(&mut app);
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
    for (time, dt) in [(f64::NAN, 0.03), (1., f32::INFINITY), (1., -0.03)] {
        assert!(authority.flight_begin(&mut state, time, dt).is_err());
        assert_eq!(state.items, before);
        assert_eq!(state.random.state(), random);
    }
    authority.flight_begin(&mut state, 1., 0.03).unwrap();
    let identities = authority.world.resource::<Runtime>().order.clone();
    assert!(authority.flight_begin(&mut state, 1., 0.03).is_err());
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
    authority.flight_finish(&mut state).unwrap();
    assert_eq!(state.items.len(), 1);
    assert!(state.items[0].no_chunk);
    assert_eq!(state.random.state(), random);
    assert!(
        identities
            .iter()
            .all(|&e| !authority.world.entities().contains(e))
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
    authority.flight_begin(&mut state, 1., 0.03).unwrap();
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
    authority.flight_finish(&mut state).unwrap();
    assert_eq!(
        state.items.iter().map(|p| p.id).collect::<Vec<_>>(),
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
    authority.flight_begin(&mut state, 1., 0.03).unwrap();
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
    authority.flight_finish(&mut state).unwrap();
    assert_eq!(state.items.len(), 1);
}
