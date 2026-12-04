use super::*;
use crate::simulation::tests::fixture;

fn queue(app: &mut App, sequence: u64, tick: u64, intent: Intent) {
    app.world_mut().resource_mut::<Queue>().0.push(Command {
        player: 1,
        sequence,
        tick,
        intent,
    });
}
fn run(app: &mut App) -> Vec<(PlayerId, u64, Result<Accepted, String>)> {
    app.world_mut().run_schedule(CommandStep);
    std::mem::take(&mut app.world_mut().resource_mut::<Results>().0)
}

#[test]
fn ecs_admission_consumes_in_order_rejections_but_rejects_gaps_and_duplicate_sequences() {
    let (mut app, mut actor) = fixture();
    actor.view.inventory.visible = 7;
    let entity = spawn_player(app.world_mut(), actor, true).unwrap();
    app.world_mut().resource_mut::<Frame>().tick = 500;
    queue(&mut app, 2, 500, Intent::Save);
    queue(&mut app, 1, 379, Intent::Save);
    queue(&mut app, 1, 500, Intent::Save);
    queue(
        &mut app,
        2,
        500,
        Intent::Input(Input {
            axes: [f32::NAN, 0., 0.],
            ..Default::default()
        }),
    );
    queue(
        &mut app,
        3,
        620,
        Intent::Input(Input {
            active: true,
            yaw: -1.,
            pitch: 5.,
            selected: 9,
            ..Default::default()
        }),
    );
    queue(&mut app, 4, 621, Intent::Save);
    queue(&mut app, 5, 380, Intent::Save);
    let results = run(&mut app);
    for (i, reason) in [
        (0, "Duplicate or out-of-order sequence"),
        (1, "Stale or future tick"),
        (2, "Duplicate or out-of-order sequence"),
        (3, "Invalid input"),
        (5, "Stale or future tick"),
    ] {
        assert_eq!(results[i].2.as_ref().unwrap_err(), reason);
    }
    assert!(matches!(
        results[4].2.as_ref().unwrap().action,
        Action::Input
    ));
    assert!(matches!(
        results[6].2.as_ref().unwrap().action,
        Action::Dispatch(Intent::Save)
    ));
    let controller = app.world().get::<Controller>(entity).unwrap();
    assert_eq!((controller.acknowledged, controller.last_input), (5, 500));
    assert_eq!(
        (controller.input.selected, controller.input.pitch),
        (6, 1.553)
    );
    assert!((0. ..std::f32::consts::TAU).contains(&controller.input.yaw));
    assert_eq!(app.world().get::<CharacterValues>(entity).unwrap().yaw, 0.);
}

#[test]
fn ecs_admission_handles_tick_and_sequence_limits_without_wrapping() {
    let (mut app, actor) = fixture();
    let entity = spawn_player(app.world_mut(), actor, true).unwrap();
    app.world_mut().resource_mut::<Frame>().tick = u64::MAX;
    queue(&mut app, 1, u64::MAX, Intent::Input(Input::default()));
    assert!(run(&mut app)[0].2.is_ok());
    app.world_mut()
        .get_mut::<Controller>(entity)
        .unwrap()
        .acknowledged = u64::MAX;
    queue(&mut app, 0, u64::MAX, Intent::Save);
    assert_eq!(
        run(&mut app)[0].2.as_ref().unwrap_err(),
        "Duplicate or out-of-order sequence"
    );
    assert_eq!(
        app.world().get::<Controller>(entity).unwrap().acknowledged,
        u64::MAX
    );
}

#[test]
fn ecs_admission_dead_and_sleeping_players_keep_the_existing_intent_permissions() {
    for sleeping in [false, true] {
        let (mut app, actor) = fixture();
        let entity = spawn_player(app.world_mut(), actor, true).unwrap();
        if sleeping {
            app.world_mut().get_mut::<Conditions>(entity).unwrap().sleep =
                Some(crate::sleep::State {
                    factor: 0.5,
                    ..Default::default()
                });
        } else {
            app.world_mut().get_mut::<Life>(entity).unwrap().health = 0.;
        }
        let intents = vec![
            Intent::Save,
            Intent::Respawn,
            Intent::CloseCrafting,
            Intent::WakeUp,
            Intent::HotbarSize { slots: 7 },
            Intent::InspectStats,
            Intent::Sleep,
            Intent::Debug(crate::debug_tools::Action::LevelUp),
            Intent::Equip { slot: 0, item: 9 },
        ];
        for (i, intent) in intents.into_iter().enumerate() {
            queue(&mut app, i as u64 + 1, 0, intent);
        }
        let results = run(&mut app);
        let expected = if sleeping {
            vec![true, true, true, true, true, false, false, false, false]
        } else {
            vec![true, true, true, false, false, false, false, false, false]
        };
        assert_eq!(
            results.iter().map(|r| r.2.is_ok()).collect::<Vec<_>>(),
            expected
        );
        assert_eq!(
            app.world().get::<Controller>(entity).unwrap().acknowledged,
            9
        );
    }
}

#[test]
fn ecs_admission_masks_locked_input_and_uses_canonical_health_angles_and_visible_slots() {
    let (mut app, mut actor) = fixture();
    actor.view.health = 0.;
    actor.view.yaw = 0.7;
    actor.view.pitch = -0.2;
    actor.view.selected = 2;
    actor.view.inventory.visible = 7;
    actor.combat = Some(crate::combat::Miner::new(42));
    actor.combat.as_mut().unwrap().dig_blocked = true;
    actor.crossbow_drag = Some(4);
    let entity = spawn_player(app.world_mut(), actor, true).unwrap();
    {
        let mut projection = app.world_mut().get_mut::<PlayerProjection>(entity).unwrap();
        projection.0.health = 1.;
        projection.0.yaw = 9.;
        projection.0.selected = 9;
        projection.0.acknowledged = 99;
    }
    queue(
        &mut app,
        1,
        0,
        Intent::Input(Input {
            prediction_frame: 44,
            active: false,
            axes: [1.; 3],
            jump: true,
            dig: true,
            aim_started: true,
            yaw: 1.,
            pitch: 1.,
            selected: 9,
            ..Default::default()
        }),
    );
    let result = run(&mut app).pop().unwrap().2.unwrap();
    assert!(result.cancel_weapon);
    let input = &app.world().get::<Controller>(entity).unwrap().input;
    assert_eq!((input.yaw, input.pitch, input.selected), (0.7, -0.2, 2));
    assert_eq!(input.axes, [0.; 3]);
    assert!(!input.jump && !input.dig && !input.aim_started && !input.active);
    assert_eq!(input.prediction_frame, 0);
    let actions = app.world().get::<Actions>(entity).unwrap();
    assert!(!actions.combat.as_ref().unwrap().dig_blocked);
    assert_eq!(actions.crossbow_drag, Some(4));
}

#[test]
fn ecs_admission_preserves_packet_edges_and_releases_dig_lock_before_merging() {
    let (mut app, mut actor) = fixture();
    actor.combat = Some(crate::combat::Miner::new(42));
    actor.combat.as_mut().unwrap().dig_blocked = true;
    actor.crossbow_drag = Some(4);
    let entity = spawn_player(app.world_mut(), actor, true).unwrap();
    queue(
        &mut app,
        1,
        0,
        Intent::Input(Input {
            active: true,
            jump: true,
            use_item: true,
            dig: true,
            aim_started: true,
            ..Default::default()
        }),
    );
    assert!(run(&mut app)[0].2.is_ok());
    assert_eq!(
        app.world().get::<Actions>(entity).unwrap().crossbow_drag,
        None
    );
    app.world_mut()
        .get_mut::<Actions>(entity)
        .unwrap()
        .crossbow_drag = Some(8);
    queue(
        &mut app,
        2,
        0,
        Intent::Input(Input {
            active: true,
            aim: true,
            ..Default::default()
        }),
    );
    assert!(run(&mut app)[0].2.is_ok());
    let controller = app.world().get::<Controller>(entity).unwrap();
    assert!(
        controller.input.jump
            && controller.input.use_item
            && controller.input.aim_started
            && controller.input.aim
    );
    let actions = app.world().get::<Actions>(entity).unwrap();
    assert!(!actions.combat.as_ref().unwrap().dig_blocked);
    assert_eq!(actions.crossbow_drag, Some(8));
}

#[test]
fn ecs_admission_reports_weapon_cancellation_only_after_successful_input_validation() {
    let (mut app, actor) = fixture();
    spawn_player(app.world_mut(), actor, true).unwrap();
    for (i, intent) in [
        Intent::Save,
        Intent::Debug(crate::debug_tools::Action::LevelUp),
        Intent::Equip { slot: 0, item: 999 },
        Intent::Input(Input {
            active: true,
            ..Default::default()
        }),
        Intent::Input(Input {
            active: true,
            cancel_aim: true,
            ..Default::default()
        }),
        Intent::Input(Input::default()),
        Intent::Input(Input {
            active: false,
            selected: 99,
            ..Default::default()
        }),
    ]
    .into_iter()
    .enumerate()
    {
        queue(&mut app, i as u64 + 1, 0, intent);
    }
    let results = run(&mut app);
    assert_eq!(
        results[..6]
            .iter()
            .map(|r| r.2.as_ref().unwrap().cancel_weapon)
            .collect::<Vec<_>>(),
        [false, false, true, false, true, true]
    );
    assert!(results[6].2.is_err());
}

#[test]
fn ecs_connection_transitions_apply_before_commands_and_preserve_resident_state() {
    let (mut app, mut actor) = fixture();
    actor.crossbow_drag = Some(4);
    actor.inspecting_stats = true;
    actor.view.mining = Some(([0, 64, 0], 0.5));
    actor.input = Input {
        active: true,
        axes: [1., 0., 0.],
        ..Default::default()
    };
    let entity = spawn_player(app.world_mut(), actor, true).unwrap();
    let before = app
        .world()
        .get::<PhysicalBody>(entity)
        .unwrap()
        .body
        .position;
    app.world_mut()
        .resource_mut::<Connections>()
        .0
        .push(Change {
            player: 1,
            connection: Connection::Left,
        });
    queue(
        &mut app,
        1,
        0,
        Intent::Input(Input {
            active: true,
            axes: [1., 0., 0.],
            ..Default::default()
        }),
    );
    app.world_mut().run_schedule(AuthorityStep);
    assert_eq!(
        app.world().resource::<Results>().0[0]
            .2
            .as_ref()
            .unwrap_err(),
        "Disconnected player"
    );
    assert!(app.world().get::<Simulated>(entity).is_none());
    assert_eq!(
        app.world()
            .get::<PhysicalBody>(entity)
            .unwrap()
            .body
            .position,
        before
    );
    let actions = app.world().get::<Actions>(entity).unwrap();
    assert!(actions.crossbow_drag.is_none() && !actions.inspecting_stats);
    assert!(
        app.world()
            .get::<PlayerProjection>(entity)
            .unwrap()
            .0
            .mining
            .is_none()
    );
    app.world_mut().resource_mut::<Frame>().tick = 44;
    app.world_mut()
        .resource_mut::<Connections>()
        .0
        .push(Change {
            player: 1,
            connection: Connection::Joined,
        });
    queue(
        &mut app,
        1,
        44,
        Intent::Input(Input {
            active: true,
            ..Default::default()
        }),
    );
    app.world_mut().run_schedule(AuthorityStep);
    assert!(app.world().resource::<Results>().0[0].2.is_ok());
    assert!(app.world().get::<Simulated>(entity).is_some());
    assert_eq!(
        app.world().get::<Controller>(entity).unwrap().last_input,
        44
    );
}

#[test]
fn ecs_disconnect_removes_only_that_players_spatial_registration_without_advancing_physics() {
    let (mut app, actor) = fixture();
    let entity = spawn_player(app.world_mut(), actor, true).unwrap();
    {
        let mut spatial = app.world_mut().resource_mut::<SpatialIndex>();
        spatial.0.update(BodyId::Player(1), Vec3::ZERO);
        spatial.0.update(BodyId::Creature(9), Vec3::ZERO);
    }
    app.world_mut()
        .resource_mut::<Connections>()
        .0
        .push(Change {
            player: 1,
            connection: Connection::Left,
        });
    app.world_mut().run_schedule(ConnectionStep);
    assert_eq!(
        app.world().resource::<SpatialIndex>().0.all_ids(),
        [BodyId::Creature(9)]
    );
    assert!(app.world().get::<Simulated>(entity).is_none());
    assert_eq!(app.world().resource::<Frame>().tick, 0);
}

#[test]
fn ecs_control_adapter_moves_containers_and_keeps_rejected_acknowledgements_on_cold_players() {
    let (_, mut actor) = fixture();
    actor.body = None;
    actor.view.inventory.add_slot(0, 9, 3);
    let bag = actor.view.inventory.slots.as_ptr();
    let crafting = actor.view.personal_crafting.slots.as_ptr();
    let token = actor.token.clone();
    let mut world = AuthorityWorld::new().unwrap();
    let output = world
        .control(
            Rules::default(),
            Frame::default(),
            Pass::Commands(vec![Command {
                player: 1,
                sequence: 1,
                tick: 121,
                intent: Intent::Save,
            }]),
            (vec![Participant {
                actor,
                connected: true,
            }])
            .into(),
        )
        .unwrap();
    assert!(output.commands.0[0].2.is_err());
    let actor = output.players.into_values().next().unwrap();
    assert_eq!(actor.view.acknowledged, 1);
    assert!(actor.body.is_none());
    assert_eq!(actor.token, token);
    assert_eq!(actor.view.inventory.slots.as_ptr(), bag);
    assert_eq!(actor.view.personal_crafting.slots.as_ptr(), crafting);
    assert!(world.world.resource::<Identities>().players.is_empty());
}

#[test]
fn native_command_admission_keeps_ack_cancel_disconnect_and_resume_behavior() {
    use crate::authority::{Config, Core};
    let (app, _) = fixture();
    let directory = tempfile::tempdir().unwrap();
    let mut core = Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival: true,
            save: directory.path().join("world.json"),
            legacy: None,
            source: None,
        },
        app.world().resource::<Catalog>().clone(),
    )
    .unwrap();
    let (id, token) = core.join("Player".into(), None).unwrap();
    assert_eq!(
        core.command(
            id,
            1,
            0,
            Intent::Input(Input {
                axes: [f32::NAN, 0., 0.],
                ..Default::default()
            })
        )
        .unwrap_err(),
        "Invalid input"
    );
    assert_eq!(core.player(id).unwrap().view.acknowledged, 1);
    assert!(core.command(id, 3, 0, Intent::Save).is_err());
    assert!(core.command(id, 2, 121, Intent::Save).is_err());
    assert_eq!(core.player(id).unwrap().view.acknowledged, 2);
    core.command(id, 3, 0, Intent::Save).unwrap();
    core.simulation
        .configure_player(id, |actor| {
            actor.weapon.blocked = false;
        })
        .unwrap();
    assert!(
        core.command(id, 4, 0, Intent::Equip { slot: 0, item: 999 })
            .is_err()
    );
    assert!(core.player(id).unwrap().weapon.blocked);
    core.simulation
        .configure_player(id, |actor| {
            actor.weapon.blocked = false;
        })
        .unwrap();
    assert!(
        core.command(id, 5, 0, Intent::Debug(crate::debug_tools::Action::LevelUp))
            .is_err()
    );
    assert!(!core.player(id).unwrap().weapon.blocked);
    core.disconnect(id);
    assert_eq!(
        core.command(id, 6, 0, Intent::Save).unwrap_err(),
        "Disconnected player"
    );
    assert_eq!(core.player(id).unwrap().view.acknowledged, 5);
    assert_eq!(core.join("Player".into(), Some(&token)).unwrap().0, id);
    core.command(
        id,
        6,
        0,
        Intent::Input(Input {
            active: true,
            ..Default::default()
        }),
    )
    .unwrap();
    assert_eq!(core.player(id).unwrap().view.acknowledged, 6);
    assert!(core.simulation_error.is_none());
}
