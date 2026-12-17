use super::*;

#[test]
fn resident_tick_processes_pause_death_and_lighting() {
    let (mut app, mut player) = crate::simulation::tests::fixture();
    player.view.health = 0.;
    player.view.inventory.add_slot(0, 2, 3);
    let bow = 191 | ((15 | 16) << 14);
    player.view.inventory.add_slot(1, bow, 1);
    player.weapon.binding = Some((1, bow));
    player.weapon.state.start = Some(0.);
    let mut world = AuthorityWorld {
        world: std::mem::take(app.world_mut()),
    };
    let entity = entities::spawn_player(&mut world.world, player, false).unwrap();
    world.set_player_connected(1, true).unwrap();
    let unsupported = IVec3::new(5, 90, 5);
    world.terrain_mut().edit(unsupported, 127);
    world.changed_block(unsupported.to_array());
    world.set_tick(41);
    world.run_authority_tick().unwrap();
    assert_eq!(world.tick(), 42);
    assert_eq!(world.time().elapsed, 0.);
    assert_eq!(world.player(1).unwrap().entity, entity);
    assert!(world.player(1).unwrap().weapon.binding.is_none());
    let dropped_bow = world.pickables().find(|item| item.value & 1023 == 191);
    assert_eq!(dropped_bow.map(|item| item.value), Some(bow & !(15 << 14)));
    assert_eq!(world.terrain().value(unsupported), 0);
    assert_eq!(world.revision(), 1);
    assert_eq!(
        world.player(1).unwrap().life.as_ref().unwrap().death_tick,
        Some(42)
    );
    assert_eq!(
        world
            .pickables()
            .filter(|p| p.value == 2)
            .map(|p| p.count)
            .sum::<u32>(),
        3
    );
    assert!(world.outbox().iter().any(|(player, message)| {
        *player == 1
            && matches!(
                message,
                sc_world::protocol::ServerMessage::BlastEffect(
                    sc_world::blast::Effect::DeathParticles { .. }
                )
            )
    }));
    let drop_count = world.pickable_count();
    life::update(&mut world.world, life::Pass::Finalize).unwrap();
    assert_eq!(world.pickable_count(), drop_count);
    let view = world.time().calendar.view(0.);
    assert_eq!(
        world.lighting().last_sky,
        Some(sc_world::lighting::sky(view.sky, view.moon))
    );
}

#[test]
fn active_tick_consumes_pending_blast_and_keeps_the_save_request_until_acknowledged() {
    let (mut app, mut player) = crate::simulation::tests::fixture();
    player.input.active = true;
    let mut authority = AuthorityWorld {
        world: std::mem::take(app.world_mut()),
    };
    let entity = entities::spawn_player(&mut authority.world, player, false).unwrap();
    authority.set_player_connected(1, true).unwrap();
    authority.defer_blast(sc_world::furnace::ExplosionRequest {
        cell: [1, 65, 0],
        pressure: 60.,
        incendiary: false,
    });
    authority.set_natural_spawning(false);
    authority.run_authority_tick().unwrap();

    assert!(authority.outbox().iter().any(|(player, message)| {
        *player == 1
            && matches!(
                message,
                sc_world::protocol::ServerMessage::BlastEffect(sc_world::blast::Effect::Explosion {
                    center: [1, 65, 0],
                    ..
                })
            )
    }));
    assert!(authority.deferred_blasts().is_empty());
    assert_eq!(authority.explosion_state().queued.len(), 0);
    assert_eq!(authority.player(1).unwrap().entity, entity);
    assert!(authority.save_requested());
    authority.request_save(false);
    assert!(authority.save_requested());
    authority.acknowledge_save();
    assert!(!authority.save_requested());
}

fn active_fixture() -> AuthorityWorld {
    let (mut app, mut player) = crate::simulation::tests::fixture();
    player.input.active = true;
    let mut authority = AuthorityWorld {
        world: std::mem::take(app.world_mut()),
    };
    entities::spawn_player(&mut authority.world, player, false).unwrap();
    authority.set_player_connected(1, true).unwrap();
    authority
}

#[test]
fn accelerated_population_sees_the_current_night_lighting_epoch() {
    let mut authority = active_fixture();
    authority.time_mut().calendar.mode = 1;
    authority.update_logical_lighting().unwrap();
    let daylight = authority.lighting().last_sky;
    authority.time_mut().calendar.mode = 2;
    authority.time_mut().calendar.game_time = 1.;
    authority.world.insert_resource(authority.phase_frame());
    authority.world.insert_resource(Policy {
        natural_spawning: true,
        living_environment: true,
        supernatural: true,
        friendly_fire: true,
    });
    authority.time_mut().policy.updates = 20;
    update_population(&mut authority.world).unwrap();

    let view = authority.time().calendar.view(authority.time().elapsed);
    assert_ne!(daylight, authority.lighting().last_sky);
    assert_eq!(
        authority.lighting().last_sky,
        Some(sc_world::lighting::sky(view.sky, view.moon))
    );

    // Non-spawn substeps skip redundant lighting rebuilds during sleep.
    let night = authority.lighting().last_sky;
    authority.time_mut().calendar.mode = 1;
    authority.time_mut().calendar.game_time = 1.05;
    authority.world.insert_resource(authority.phase_frame());
    update_population(&mut authority.world).unwrap();
    assert_eq!(authority.lighting().last_sky, night);

    // Manager-only despawn timer (next[3] = 3.0) runs without forcing lighting.
    authority.time_mut().calendar.game_time = 3.0;
    authority.world.insert_resource(authority.phase_frame());
    update_population(&mut authority.world).unwrap();
    assert_eq!(authority.lighting().last_sky, night);
    assert_eq!(authority.population_state().as_ref().unwrap().next[3], 5.);

    // Even when living_environment is false, next[2] (5.0) refreshes lighting for stored restores.
    authority.world.resource_mut::<Policy>().living_environment = false;
    authority.time_mut().calendar.game_time = 5.0;
    authority.world.insert_resource(authority.phase_frame());
    update_population(&mut authority.world).unwrap();
    assert_eq!(authority.lighting().last_sky, daylight);
}

fn run_tick(authority: &mut AuthorityWorld) -> Result<(), String> {
    authority.set_natural_spawning(false);
    authority.run_authority_tick()
}

#[test]
fn a_paused_tick_omits_substeps_but_an_active_tick_runs_all_phases_in_order() {
    #[derive(Resource, Default)]
    struct Trace(Vec<(u64, SubstepPhase)>);

    let mut authority = active_fixture();
    authority.world.init_resource::<Trace>();
    let phases = [
        SubstepPhase::Environment,
        SubstepPhase::World,
        SubstepPhase::Characters,
        SubstepPhase::Changes,
    ];
    authority.world.schedule_scope(Substep, |_, schedule| {
        for (index, phase) in phases.into_iter().enumerate() {
            let probe = move |frame: Res<Frame>, mut trace: ResMut<Trace>| {
                trace.0.push((frame.tick, phase));
            };
            let probe = probe.after(phase);
            if let Some(&next) = phases.get(index + 1) {
                schedule.add_systems(probe.before(next));
            } else {
                schedule.add_systems(probe);
            }
        }
    });

    let entity = authority.player(1).unwrap().entity;
    authority
        .world
        .get_mut::<Controller>(entity)
        .unwrap()
        .input
        .active = false;
    run_tick(&mut authority).unwrap();
    assert!(authority.world.resource::<Trace>().0.is_empty());
    assert_eq!(authority.tick(), 1);
    assert_eq!(authority.time().elapsed, 0.);

    authority
        .world
        .get_mut::<Controller>(entity)
        .unwrap()
        .input
        .active = true;
    run_tick(&mut authority).unwrap();
    assert_eq!(
        authority.world.resource::<Trace>().0,
        phases.map(|phase| (2, phase)),
    );
    assert_eq!(authority.tick(), 2);
    assert_eq!(authority.time().elapsed, f64::from(DT));
}

#[test]
fn a_failed_substep_stops_later_phases_and_the_next_tick_recovers() {
    #[derive(Resource)]
    struct FailOnce(bool);

    let mut authority = active_fixture();
    authority.world.insert_resource(FailOnce(true));
    authority.world.schedule_scope(Substep, |_, schedule| {
        schedule.add_systems(
            stage(
                |mut fail: ResMut<FailOnce>, mut blasts: ResMut<exploding::DeferredBlasts>| {
                    if std::mem::take(&mut fail.0) {
                        blasts.0.push(sc_world::furnace::ExplosionRequest {
                            cell: [1, 65, 0],
                            pressure: 60.,
                            incendiary: false,
                        });
                        Err("Injected failure after characters".into())
                    } else {
                        Ok(())
                    }
                },
            )
            .after(SubstepPhase::Characters)
            .before(SubstepPhase::Changes)
            .run_if(healthy),
        );
    });
    let sky = authority.lighting().last_sky;
    assert_eq!(
        run_tick(&mut authority).unwrap_err(),
        "Injected failure after characters"
    );
    assert_eq!(authority.tick(), 1);
    assert_eq!(authority.time().elapsed, f64::from(DT));
    assert_eq!(authority.deferred_blasts().len(), 1);
    assert_eq!(authority.lighting().last_sky, sky);

    run_tick(&mut authority).unwrap();
    assert_eq!(authority.tick(), 2);
    assert!(authority.deferred_blasts().is_empty());
    assert!(authority.lighting().last_sky.is_some());
}

#[test]
fn tick_counter_error_skips_later_tick_phases_and_is_cleared_on_retry() {
    let mut authority = active_fixture();
    authority.set_tick(u64::MAX);
    let sky = authority.lighting().last_sky;
    assert_eq!(
        run_tick(&mut authority).unwrap_err(),
        "Authority tick counter exhausted"
    );
    assert_eq!(authority.time().elapsed, 0.);
    assert_eq!(authority.lighting().last_sky, sky);

    authority.set_tick(0);
    run_tick(&mut authority).unwrap();
    assert_eq!(authority.tick(), 1);
    assert_eq!(authority.time().elapsed, f64::from(DT));
    assert!(authority.lighting().last_sky.is_some());
}
