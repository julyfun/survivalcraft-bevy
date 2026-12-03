use super::*;

fn feedback(operation: &Operation, active: bool, budget: u32) -> Feedback {
    match operation {
        Operation::AdvanceNetworkTick => Feedback::Expired(vec![2, 9]),
        Operation::Activity => Feedback::Active(active),
        Operation::NextSubstep { completed } => Feedback::Simulate(*completed < budget),
        Operation::PrepareEnvironment => Feedback::Environment(crate::calendar::View {
            season: 2,
            ..Default::default()
        }),
        Operation::PreparePlayers => Feedback::Players(vec![2, 9]),
        _ => Feedback::Done,
    }
}
fn run(
    world: &mut AuthorityWorld,
    active: bool,
    budget: u32,
    fail: Option<usize>,
) -> (Vec<Operation>, Result<(), String>) {
    world.begin_tick().unwrap();
    let mut trace = Vec::new();
    let mut resume = None;
    let result = loop {
        match world.tick_step(resume.take()) {
            Ok(Some(call)) => {
                let index = trace.len();
                trace.push(call.operation.clone());
                resume = Some(call.dispatch(|operation| {
                    if fail == Some(index) {
                        Err("injected boundary failure".into())
                    } else {
                        Ok(feedback(&operation, active, budget))
                    }
                }));
            }
            Ok(None) => break Ok(()),
            Err(error) => break Err(error),
        }
    };
    (trace, result)
}

#[test]
fn paused_tick_still_expires_aim_finishes_deaths_and_updates_derived_lighting() {
    let mut world = AuthorityWorld::new().unwrap();
    let (trace, result) = run(&mut world, false, 10, None);
    result.unwrap();
    assert_eq!(
        trace,
        [
            Operation::InitialBlockUpdates,
            Operation::AdvanceNetworkTick,
            Operation::CancelWeapon(2),
            Operation::CancelWeapon(9),
            Operation::VitalNotices,
            Operation::SynchronizeLightning,
            Operation::PendingDeaths,
            Operation::Activity,
            Operation::Lighting,
        ]
    );
    assert!(!world.world.resource::<Runtime>().active);
}

#[test]
fn sleep_substeps_readmit_time_and_rebuild_player_order_without_advancing_network_ticks() {
    let mut world = AuthorityWorld::new().unwrap();
    let (trace, result) = run(&mut world, true, 2, None);
    result.unwrap();
    assert_eq!(
        trace
            .iter()
            .filter(|op| **op == Operation::AdvanceNetworkTick)
            .count(),
        1
    );
    let steps: Vec<_> = trace
        .iter()
        .filter_map(|op| {
            if let Operation::NextSubstep { completed } = op {
                Some(*completed)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(steps, [0, 1, 2]);
    let players: Vec<_> = trace
        .iter()
        .filter_map(|op| {
            if let Operation::PlayerAction(id) = op {
                Some(*id)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(players, [2, 9, 2, 9]);
    assert_eq!(
        trace
            .iter()
            .filter(|op| **op == Operation::SubstepBlockUpdates)
            .count(),
        2
    );
    assert!(trace.ends_with(&[
        Operation::FinishLightning,
        Operation::DiscardChunks,
        Operation::Lighting
    ]));
    let mut start = 0;
    for _ in 0..2 {
        let mut previous = start;
        // Source dependencies: climate before processing, damage before pickup,
        // AI/movement before player actions, world notifications before readmission.
        for expected in [
            Operation::PrepareEnvironment,
            Operation::Lightning,
            Operation::FinishEnvironment { season: 2 },
            Operation::Furnaces,
            Operation::Explosions,
            Operation::Fire,
            Operation::Health,
            Operation::Fluids,
            Operation::Electricity,
            Operation::Conditions,
            Operation::Pickups,
            Operation::PreparePlayers,
            Operation::Population,
            Operation::Actors,
            Operation::PlayerAction(2),
            Operation::PlayerAction(9),
            Operation::PendingExplosions,
            Operation::FoodAfterSubstep,
            Operation::SubstepBlockUpdates,
        ] {
            previous += trace[previous..]
                .iter()
                .position(|op| *op == expected)
                .unwrap()
                + 1;
        }
        start = previous;
    }
    let environments: Vec<_> = trace
        .iter()
        .filter_map(|op| {
            if let Operation::PublishEnvironment(view) = op {
                Some(view.season)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(environments, [2, 2]);
    // A fresh admission can decide that no substep remains at all.
    let (trace, result) = run(&mut world, true, 0, None);
    result.unwrap();
    assert!(trace.contains(&Operation::NextSubstep { completed: 0 }));
    assert!(!trace.contains(&Operation::PrepareEnvironment));
}

#[test]
fn mismatched_missing_and_wrongly_typed_callbacks_preserve_the_pending_boundary() {
    let mut world = AuthorityWorld::new().unwrap();
    world.begin_tick().unwrap();
    assert!(world.begin_tick().is_err());
    let first = world.tick_step(None).unwrap().unwrap();
    assert!(world.tick_step(None).is_err());
    for (ticket, result) in [
        (first.ticket + 1, Feedback::Done),
        (first.ticket, Feedback::Active(false)),
    ] {
        assert!(
            world
                .tick_step(Some(Resume {
                    ticket,
                    result: Ok(result)
                }))
                .is_err()
        );
    }
    let tick = world
        .tick_step(Some(first.dispatch(|_| Ok(Feedback::Done))))
        .unwrap()
        .unwrap();
    assert_eq!(tick.operation, Operation::AdvanceNetworkTick);
    let ticket = tick.ticket;
    assert!(
        world
            .tick_step(Some(Resume {
                ticket,
                result: Ok(Feedback::Expired(vec![9, 2]))
            }))
            .is_err()
    );
    assert!(
        world
            .tick_step(Some(Resume {
                ticket,
                result: Ok(Feedback::Expired(vec![2, 2]))
            }))
            .is_err()
    );
    let cancel = world
        .tick_step(Some(tick.dispatch(|_| Ok(Feedback::Expired(vec![2, 9])))))
        .unwrap()
        .unwrap();
    assert_eq!(cancel.operation, Operation::CancelWeapon(2));
    assert!(
        world
            .tick_step(Some(cancel.dispatch(|_| Err("stop".into()))))
            .is_err()
    );
    assert!(world.tick_step(None).is_err());
    world.begin_tick().unwrap();
    let new_tick = world.tick_step(None).unwrap().unwrap();
    assert_eq!(new_tick.operation, Operation::InitialBlockUpdates);
    assert!(
        world
            .tick_step(Some(Resume {
                ticket,
                result: Ok(Feedback::Done)
            }))
            .is_err()
    );
    assert!(new_tick.ticket > ticket);
}

#[test]
fn failures_at_every_boundary_stop_later_phases_and_release_transient_tick_state() {
    let mut world = AuthorityWorld::new().unwrap();
    let (reference, result) = run(&mut world, true, 2, None);
    result.unwrap();
    for index in 0..reference.len() {
        let (trace, result) = run(&mut world, true, 2, Some(index));
        assert_eq!(result.unwrap_err(), "injected boundary failure");
        assert_eq!(trace, reference[..=index]);
        let runtime = world.world.resource::<Runtime>();
        assert!(!runtime.active);
        assert!(runtime.next.is_none() && runtime.waiting.is_none());
        assert!(
            runtime.expired.is_empty()
                && runtime.players.is_empty()
                && runtime.environment.is_none()
        );
    }
}
