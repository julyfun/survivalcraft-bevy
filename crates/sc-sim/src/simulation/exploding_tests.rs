use super::*;
fn authority() -> AuthorityWorld {
    let mut app = App::new();
    configure(&mut app);
    app.init_resource::<kernel::Propagation>()
        .insert_resource(Terrain::new(42, true));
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
fn ecs_blast_admission_shakes_connected_residents_without_activating_offline_players() {
    let (mut app, mut player) = crate::simulation::tests::fixture();
    player.body = None;
    let mut offline = player.clone();
    offline.view.id = 2;
    let mut authority = AuthorityWorld {
        world: std::mem::take(app.world_mut()),
    };
    authority
        .restore_players(BTreeMap::from([(1, player), (2, offline)]))
        .unwrap();
    authority.set_player_connected(1, true).unwrap();
    let entity = authority.player(1).unwrap().entity;
    let cold = authority.player(2).unwrap().entity;
    let mut expected = kernel::State::new(0);
    let position = authority
        .world
        .get::<PhysicalBody>(entity)
        .unwrap()
        .body
        .position;
    let mut bodies = Dynamics {
        bodies: vec![kernel::BlastBody {
            position,
            bounds_min: position,
            bounds_max: position,
            mass: 1.,
            impulse: [0.; 3],
            shaking: 0.,
            health: Some(1.),
            invulnerable: false,
            hitpoints: None,
            fire: None,
        }],
        ..Default::default()
    };
    let first = BlastRequest {
        cell: [0, 65, 0],
        pressure: 60.,
        incendiary: false,
        silent: true,
    };
    let second = BlastRequest {
        cell: [6, 65, 0],
        pressure: 90.,
        incendiary: true,
        silent: false,
    };
    expected.add(first.clone(), &mut bodies);
    expected.add(second.clone(), &mut bodies);

    authority.admit_blast(first, Some(true)).unwrap();
    authority.defer_blast(sc_world::furnace::ExplosionRequest {
        cell: second.cell,
        pressure: second.pressure,
        incendiary: second.incendiary,
    });
    assert!(authority.admit_deferred_blasts(Some(true)).unwrap());
    assert!(!authority.admit_deferred_blasts(Some(true)).unwrap());
    assert_eq!(authority.explosion_state().queued, expected.queued);
    assert_eq!(authority.player(1).unwrap().entity, entity);
    assert_eq!(
        authority
            .player(1)
            .unwrap()
            .body
            .as_ref()
            .unwrap()
            .shaking
            .to_bits(),
        bodies.bodies[0].shaking.to_bits()
    );
    assert_eq!(authority.player(1).unwrap().view.health, 1.);
    assert!(authority.player(1).unwrap().life.is_some());
    assert_eq!(authority.player(2).unwrap().entity, cold);
    assert!(authority.player(2).unwrap().body.is_none());
    assert!(authority.player(2).unwrap().life.is_none());
}

#[test]
fn ecs_explosion_guards_preserve_job_and_callback_enqueues_are_deferred_until_batch_end() {
    let mut authority = authority();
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
    let call = authority.explosion_step(None).unwrap().unwrap();
    assert!(matches!(call.action, Action::Change(_, 0)));
    assert!(authority.explosion_step(None).is_err());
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
    while let Some(call) = authority.explosion_step(resume.take()).unwrap() {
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
    let random = authority.explosion_state().random.state();
    authority
        .explosion_begin(&mut Dynamics::default(), Vec3::ZERO)
        .unwrap();
    assert!(authority.world.resource::<Runtime>().job.is_none());
    assert!(authority.explosion_step(None).unwrap().is_none());
    assert!(authority.explosion_finish().unwrap().is_none());
    assert_eq!(authority.explosion_state().random.state(), random);
    assert!(!authority.has_explosions());
}

#[test]
fn ecs_empty_explosion_keeps_caller_owned_dynamics_and_rejects_invalid_saved_pressure() {
    let mut authority = authority();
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
    assert!(authority.explosion_step(None).unwrap().is_none());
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
