use super::*;
fn authority() -> AuthorityWorld {
    let mut app = App::new();
    configure(&mut app);
    app.insert_resource(Terrain::new(42, true));
    AuthorityWorld {
        world: std::mem::take(app.world_mut()),
    }
}
fn ack(mut call: Call) -> Resume {
    let feedback = match call.action {
        Action::Drops(_) => Feedback::Drops(Vec::new()),
        _ => Feedback::Done,
    };
    Resume {
        ticket: call.ticket,
        feedback,
        dynamics: call.dynamics.take(),
    }
}
#[test]
fn ecs_explosion_guards_preserve_job_and_callback_enqueues_are_deferred_until_batch_end() {
    let mut authority = authority();
    let mut terrain = Terrain::new(42, true);
    let mut state = kernel::State::new(83);
    state.queued.push(BlastRequest {
        cell: [0, 65, 0],
        pressure: 60.,
        incendiary: false,
        silent: false,
    });
    authority.restore_explosions(state).unwrap();
    assert!(
        authority
            .explosion_begin(&mut Dynamics::default(), Vec3::splat(f32::NAN))
            .is_err()
    );
    assert_eq!(authority.explosion_state().queued.len(), 1);
    authority
        .explosion_begin(&mut Dynamics::default(), Vec3::ZERO)
        .unwrap();
    let entity = authority.world.resource::<Runtime>().job.unwrap();
    let call = authority
        .explosion_step(&mut terrain, None)
        .unwrap()
        .unwrap();
    assert!(matches!(call.action, Action::Change(_, 0)));
    assert!(authority.explosion_step(&mut terrain, None).is_err());
    assert!(authority.explosion_finish().is_err());
    assert!(
        authority
            .explosion_begin(&mut Dynamics::default(), Vec3::ZERO)
            .is_err()
    );
    assert!(authority.restore_explosions(kernel::State::new(1)).is_err());
    assert_eq!(authority.world.resource::<Runtime>().job, Some(entity));
    let deferred = BlastRequest {
        cell: [90, 65, 0],
        pressure: 70.,
        incendiary: false,
        silent: true,
    };
    authority.queue_explosion(deferred.clone(), &mut Dynamics::default());
    let mut resume = Some(ack(call));
    while let Some(call) = authority
        .explosion_step(&mut terrain, resume.take())
        .unwrap()
    {
        assert!(authority.world.entities().contains(entity));
        resume = Some(ack(call));
    }
    let output = authority.explosion_finish().unwrap().unwrap();
    assert_eq!(output.processed.len(), 1);
    assert_eq!(output.processed[0].cell, [0, 65, 0]);
    assert_eq!(authority.explosion_state().queued, vec![deferred]);
    assert!(!authority.world.entities().contains(entity));
    assert!(authority.has_explosions());
}
#[test]
fn ecs_explosion_empty_batches_do_not_allocate_jobs_or_consume_rng() {
    let mut authority = authority();
    let mut terrain = Terrain::new(42, true);
    let random = authority.explosion_state().random.state();
    authority
        .explosion_begin(&mut Dynamics::default(), Vec3::ZERO)
        .unwrap();
    assert!(authority.world.resource::<Runtime>().job.is_none());
    assert!(
        authority
            .explosion_step(&mut terrain, None)
            .unwrap()
            .is_none()
    );
    assert!(authority.explosion_finish().unwrap().is_none());
    assert_eq!(authority.explosion_state().random.state(), random);
    assert!(!authority.has_explosions());
}

#[test]
fn ecs_empty_explosion_keeps_caller_owned_dynamics_and_rejects_invalid_saved_pressure() {
    let mut authority = authority();
    let mut terrain = Terrain::new(42, true);
    let mut dynamics = Dynamics {
        projectiles: vec![kernel::Debris {
            value: 9,
            position: [0., 65., 0.],
            velocity: [1., 2., 3.],
            angular: [0.; 3],
            stop: 0,
            incendiary: false,
            trail: None,
        }],
        ..Default::default()
    };
    let before = dynamics.clone();
    authority
        .explosion_begin(&mut dynamics, Vec3::ZERO)
        .unwrap();
    assert_eq!(dynamics, before);
    assert!(
        authority
            .explosion_step(&mut terrain, None)
            .unwrap()
            .is_none()
    );
    assert!(authority.explosion_finish().unwrap().is_none());
    for pressure in [0., -1., f32::NAN] {
        let mut corrupt = kernel::State::new(42);
        corrupt.queued.push(BlastRequest {
            cell: [0, 65, 0],
            pressure,
            incendiary: false,
            silent: false,
        });
        assert!(authority.restore_explosions(corrupt).is_err());
        assert!(!authority.has_explosions());
    }
}
