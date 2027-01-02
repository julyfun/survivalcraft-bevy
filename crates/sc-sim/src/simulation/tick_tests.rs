use super::*;

fn tick_fixture() -> (AuthorityWorld, crate::authority::Actor) {
    let (mut app, actor) = crate::simulation::tests::fixture();
    let world = std::mem::take(app.world_mut());
    (AuthorityWorld { world }, actor)
}

#[test]
fn resident_tick_processes_pause_death_and_lighting() {
    let (mut world, mut player) = tick_fixture();
    player.view.health = 0.;
    player.view.inventory.add_slot(0, 2, 3);
    let bow = 191 | ((15 | 16) << 14);
    player.view.inventory.add_slot(1, bow, 1);
    player.weapon.binding = Some((1, bow));
    player.weapon.state.start = Some(0.);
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
    let (mut authority, mut player) = tick_fixture();
    player.input.active = true;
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
                sc_world::protocol::ServerMessage::BlastEffect(
                    sc_world::blast::Effect::Explosion {
                        center: [1, 65, 0],
                        ..
                    }
                )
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
    let (mut authority, mut player) = tick_fixture();
    player.input.active = true;
    entities::spawn_player(&mut authority.world, player, false).unwrap();
    authority.set_player_connected(1, true).unwrap();
    authority
}

#[test]
fn player_jumps_onto_one_metre_step_and_settles() {
    let mut world = active_fixture();
    for x in -1..=1 {
        for z in -5..=-2 {
            world.terrain_mut().edit(IVec3::new(x, 65, z), 2);
        }
    }
    for _ in 0..3 {
        world.run_authority_tick().unwrap();
    }
    let mut peak: f32 = 65.;
    for tick in 0..35 {
        let command = controls::Command {
            player: 1,
            sequence: tick + 1,
            tick: world.tick(),
            intent: sc_world::protocol::Intent::Input(Input {
                active: true,
                axes: [0., 0., -1.],
                jump: tick == 2,
                ..default()
            }),
        };
        let (results, _) = world.run_control(
            world.active_rules(),
            world.phase_frame(),
            controls::Pass::Commands(vec![command]),
        );
        assert!(results.0[0].2.is_ok());
        world.run_authority_tick().unwrap();
        peak = peak.max(world.player(1).unwrap().body.as_ref().unwrap().position[1]);
    }
    let player = world.player(1).unwrap();
    let body = player.body.as_ref().unwrap();
    assert!(peak >= 66., "jump peak {peak}");
    assert!(player.grounded, "jump did not settle");
    assert!(
        body.position[2] < -1.,
        "did not reach platform: {:?}",
        body.position
    );
    assert!(
        (body.position[1] - 66.).abs() < 0.05,
        "did not land on platform: {:?}",
        body.position
    );
}

#[test]
fn collision_is_independent_of_entity_insertion_order() {
    fn run(order: [PlayerId; 3]) -> BTreeMap<PlayerId, ([f32; 3], [f32; 3])> {
        let (mut world, template) = tick_fixture();
        for id in order {
            let mut actor = template.clone();
            actor.view.id = id;
            actor.view.position = [id as f32 * 0.51, 65. + sc_world::locomotion::EYE, 0.5];
            actor.body = Some(sc_world::locomotion::Body::from_eye(Vec3::from_array(
                actor.view.position,
            )));
            actor.input = Input {
                active: true,
                axes: [if id == 1 { 1. } else { -1. }, 0., 0.],
                ..default()
            };
            entities::spawn_player(&mut world.world, actor, false).unwrap();
            world.set_player_connected(id, true).unwrap();
        }
        let mut contacted = false;
        for _ in 0..10 {
            world.run_authority_tick().unwrap();
            contacted |= !world.body_contacts().is_empty();
        }
        assert!(contacted, "no player collision in order {order:?}");
        world
            .players()
            .map(|player| {
                let body = player.body.as_ref().unwrap();
                (player.view.id, (body.position, body.velocity))
            })
            .collect()
    }
    let forward = run([1, 2, 3]);
    assert_eq!(forward.len(), 3);
    assert_eq!(forward, run([3, 2, 1]));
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
fn spoilage_skips_creative_and_adventure_without_later_catch_up() {
    use sc_world::world_rules::{Mode, Rules};
    let mut world = active_fixture();
    let player = world.player(1).unwrap().entity;
    world
        .world
        .get_mut::<entities::Equipment>(player)
        .unwrap()
        .inventory
        .add_slot(10, 161, 1);
    for (i, mode) in [Mode::Creative, Mode::Adventure, Mode::Survival]
        .into_iter()
        .enumerate()
    {
        world.world.resource_mut::<WorldConfiguration>().rules = Some(Rules { mode, ..default() });
        world.time_mut().elapsed = (i + 1) as f64 * 60.;
        world.set_tick((60. * sc_world::protocol::HZ) as u64 - 1);
        run_tick(&mut world).unwrap();
        assert_eq!(world.player(1).unwrap().view.inventory.item(10), Some(161));
    }
}

#[test]
fn spoilage_resumes_only_unscanned_minutes_after_reload() {
    use crate::authority::{Config, Core};
    let directory = tempfile::tempdir().unwrap();
    let config = Config {
        natural_spawning: false,
        seed: 42,
        flat: true,
        survival: true,
        save: directory.path().join("world.json"),
        source: None,
    };
    let catalog = active_fixture().catalog().clone();
    let mut core = Core::open(config.clone(), catalog.clone()).unwrap();
    core.simulation.time_mut().elapsed = 21. * 60. + 5.;
    core.simulation.time_mut().rot_step = 19;
    core.save().unwrap();
    let restored = Core::open(config, catalog).unwrap();
    assert_eq!(restored.simulation.time().rot_step, 19);
}

#[test]
fn spoilage_updates_stacks_drops_and_only_detached_pumpkins() {
    use sc_world::{chest::Chest, inventory::Slot, item_damage};
    let mut world = active_fixture();
    let stack = Slot {
        value: 161,
        count: 4,
    };
    let stale = Slot {
        value: item_damage::set(161, 1),
        ..stack
    };
    let player = world.player(1).unwrap().entity;
    let mut gear = world.world.get_mut::<entities::Equipment>(player).unwrap();
    gear.inventory.slots[10] = stack;
    gear.personal_crafting.slots[0] = stack;
    let mut chest = Chest::default();
    chest.slots[..2].fill(stack);
    let pos = IVec3::new(4, 65, 1);
    world.terrain_mut().edit(pos, 45);
    world.set_chest(pos.to_array(), chest).unwrap();
    world.terrain_mut().edit(pos + IVec3::X, 131);
    world.terrain_mut().edit(pos - IVec3::X, 131 | (8 << 14));
    world.add_pickable(161, 2, [4., 66., 3.], None, None, 59.);
    world.time_mut().elapsed = 60. - f64::from(DT);
    let interval = (60. * sc_world::protocol::HZ) as u64;
    world.set_tick(interval - 1);
    world
        .world
        .get_mut::<Controller>(player)
        .unwrap()
        .last_input = interval - 1;
    run_tick(&mut world).unwrap();
    let gear = world.world.get::<entities::Equipment>(player).unwrap();
    assert_eq!(gear.inventory.slot(10), stale);
    assert_eq!(gear.personal_crafting.slot(0), stale);
    assert_eq!(
        &world.chest(&pos.to_array()).unwrap().slots[..2],
        &[stale; 2]
    );
    assert_eq!(world.pickables().next().unwrap().value, stale.value);
    assert_eq!(world.terrain().value(pos + IVec3::X), 131);
    assert_eq!(world.terrain().value(pos - IVec3::X), 131 | (24 << 14));
    assert!(world.save_requested());
    world.time_mut().elapsed = 21. * 60.;
    world.set_tick(2 * interval - 1);
    run_tick(&mut world).unwrap();
    assert_eq!(
        world.player(1).unwrap().view.inventory.slot(10),
        Slot {
            value: 241,
            count: 4
        }
    );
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

fn strike(from: PlayerId, to: PlayerId, power: f32) -> strikes::Request {
    strikes::Request {
        source: Some(strikes::Source {
            id: BodyId::Player(from),
            mass: 70.,
            name: "Player".into(),
            verbs: vec!["hit".into()],
        }),
        target: BodyId::Player(to),
        power,
        direction: Vec3::Z,
        melee: false,
        experience: false,
    }
}

#[test]
fn wolves_hunt_villagers_even_when_humans_are_protected() {
    use sc_world::world_rules::Mode;
    for mode in [Mode::Creative, Mode::Harmless, Mode::Survival] {
        let mut sim = active_fixture();
        let eye = Vec3::from_array(sim.player(1).unwrap().view.position);
        // The human is closer and is also the first to make contact.
        let villager = sim.spawn_villager(eye + Vec3::new(1., 0., -2.)).unwrap();
        let at = eye + Vec3::new(1., -sc_world::locomotion::EYE, 0.);
        let hunter = sim
            .spawn_creature_from_template(42, "Wolf_Gray", at, 0., 2.)
            .unwrap();
        let bumper = sim
            .spawn_creature_from_template(42, "Wolf_Gray", at - Vec3::Z, 0., 2.)
            .unwrap();
        sim.world.resource_mut::<Rules>().mode = mode as u8;
        sim.world.resource_mut::<Rules>().survival = mode != Mode::Creative;
        sim.world.insert_resource(brains::Policy {
            enabled: true,
            sky: 1.,
        });
        sim.world.run_schedule(brains::BrainStep);
        sim.world.resource_mut::<motion::Events>().contacts = vec![
            (BodyId::Creature(bumper), BodyId::Player(1)),
            (BodyId::Creature(bumper), BodyId::Player(villager)),
        ];
        sim.world.run_system_cached(contacts::react).unwrap();
        let expected = BodyId::Player(if mode == Mode::Survival { 1 } else { villager });
        let target = |sim: &AuthorityWorld, id| {
            let wolf = sim.creature(id).unwrap();
            let navigation = wolf.navigation.as_ref().unwrap();
            navigation.chase.as_ref().unwrap().target
        };
        assert_eq!(target(&sim, bumper), Some(expected), "contact, {mode:?}");
        assert_eq!(target(&sim, hunter), None);
        // Run only the brains so movement and retaliation cannot cause acquisition.
        for _ in 0..12 {
            sim.world.resource_mut::<Frame>().game_time += 0.5;
            sim.world.run_schedule(brains::BrainStep);
            assert!(sim.world.resource::<brains::Events>().error.is_none());
        }
        assert_eq!(target(&sim, hunter), Some(expected), "proximity, {mode:?}");
    }
}

#[test]
fn attacked_villagers_warn_allies_and_fire_through_player_actions() {
    let mut sim = active_fixture();
    let eye = Vec3::from_array(sim.player(1).unwrap().view.position);
    let victim = sim.spawn_villager(eye + Vec3::new(3., 0., 10.)).unwrap();
    let ally = sim.spawn_villager(eye + Vec3::new(-3., 0., 10.)).unwrap();
    for id in [victim, ally] {
        sim.configure_player(id, |a| {
            a.view.inventory.remove_slot(0, 1);
            a.view.inventory.add_slot(0, 191 | (16 << 14), 1);
        })
        .unwrap();
    }
    assert!(
        strikes::apply(&mut sim.world, strike(ally, victim, 2.))
            .unwrap()
            .unwrap()
            .blocked
    );
    assert!(
        !strikes::apply(&mut sim.world, strike(1, victim, 2.))
            .unwrap()
            .unwrap()
            .blocked
    );
    let player = sim.player(1).unwrap().entity;
    for step in 0..115 {
        let tick = sim.tick();
        sim.world
            .get_mut::<entities::Controller>(player)
            .unwrap()
            .last_input = tick;
        sim.run_authority_tick().unwrap();
        if step == 55 {
            for id in [victim, ally] {
                assert!(sim.player(id).unwrap().weapon.binding.is_some());
            }
        }
    }
    for id in [victim, ally] {
        let bot = sim.player(id).unwrap();
        assert!(bot.ranged.as_ref().is_some_and(|r| r.attacks > 0));
        assert_eq!(bot.view.inventory.slot(1).count, 10);
    }
}

#[test]
fn villager_musket_waits_for_hammer_or_scope_settle() {
    let scoped = inventories::scope_tests::loaded_scoped_musket(20, 0);
    let musket = 212 | (11 << 14);
    for (weapon, distance) in [(musket, 10.), (scoped, 6.), (scoped, 12.)] {
        let mut sim = active_fixture();
        let eye = Vec3::from_array(sim.player(1).unwrap().view.position);
        let id = sim.spawn_villager(eye + Vec3::Z * distance).unwrap();
        sim.configure_player(id, |a| {
            a.view.level = 20.;
            a.view.inventory.remove_slot(0, 1);
            a.view.inventory.add_slot(0, weapon, 1);
        })
        .unwrap();
        sim.world
            .resource_mut::<villagers::Population>()
            .attacked(id, BodyId::Player(1), eye, 0.);
        let player = sim.player(1).unwrap().entity;
        loop {
            let tick = sim.tick();
            assert!(tick < 120, "no shot with {weapon} at {distance}");
            let bot = sim.player(id).unwrap();
            let cocked = bot.view.inventory.slot(0).value & (4 << 14) != 0;
            let zoomed = bot.weapon.zoom_level > 0;
            let since = bot.weapon.zoom_since;
            sim.world.get_mut::<entities::Controller>(player).unwrap().last_input = tick;
            sim.run_authority_tick().unwrap();
            let bot = sim.player(id).unwrap();
            if bot.ranged.as_ref().is_some_and(|r| r.attacks > 0) {
                if weapon == musket {
                    assert!(cocked);
                } else if distance == 6. {
                    assert_eq!(tick, 0);
                } else {
                    assert!(zoomed);
                    assert!(bot.weapon.last_action - since >= f64::from(sc_world::weapon_aim::SCOPE_SETTLE_SECS));
                }
                break;
            }
        }
        assert_eq!(sim.player(id).unwrap().view.inventory.slot(0).value, weapon);
    }
}

#[test]
fn creative_villager_armor_wears_like_survival_across_hit_paths() {
    let mut sim = active_fixture();
    sim.set_survival(false);
    let eye = Vec3::from_array(sim.player(1).unwrap().view.position);
    let bot = sim.spawn_villager(eye + Vec3::X * 3.).unwrap();
    let mut armor = sc_world::clothing::State::new(42);
    for piece in [10, 3, 4, 9] {
        armor.process_clothing(203 | (piece << 14), 1);
    }
    sim.configure_player(bot, |actor| actor.clothing = Some(armor.clone())).unwrap();
    sim.run_authority_tick().unwrap();

    for melee in [true, false] {
        let mut hit = strike(1, bot, 12.);
        hit.melee = melee;
        let report = strikes::apply(&mut sim.world, hit).unwrap().unwrap();
        assert!(!report.blocked);
        assert_eq!(report.health, 1.);
        armor.armor(12., false);
        assert_eq!(sim.player(bot).unwrap().view.clothes.layers, armor.layers);
    }
    let gear = physiology::Pass::Gear(physiology::Request {
        player: bot,
        operation: physiology::Operation::Armor(100.),
    });
    let result = sim.update_player_physiology(sim.active_rules(), gear).unwrap();
    assert_eq!(result, [Ok(armor.armor(100., false).0)]);
    assert_eq!(sim.player(bot).unwrap().view.clothes.layers, armor.layers);
}

#[test]
fn creative_protection_only_applies_to_human_players() {
    let mut sim = active_fixture();
    sim.set_survival(false);
    let eye = Vec3::from_array(sim.player(1).unwrap().view.position);
    let bot = sim.spawn_villager(eye + Vec3::X * 3.).unwrap();
    sim.run_authority_tick().unwrap();
    assert_eq!(sim.play_mode(), sc_world::world_rules::Mode::Creative);

    for id in [1, bot] {
        sim.injure_resident(
            life::Injury {
                target: BodyId::Player(id),
                amount: 0.25,
                ignore: false,
                cause: "Impact".into(),
            },
            false,
        )
        .unwrap();
    }
    assert_eq!(sim.player(1).unwrap().view.health, 1.);
    assert_eq!(sim.player(bot).unwrap().view.health, 0.75);

    for (from, to) in [(bot, 1), (1, bot)] {
        let mut hit = strike(from, to, 10_000.);
        hit.melee = true;
        let report = strikes::apply(&mut sim.world, hit).unwrap().unwrap();
        assert!(!report.blocked);
    }
    assert_eq!(sim.player(1).unwrap().view.health, 1.);
    assert_eq!(sim.player(bot).unwrap().view.health, 0.);
    sim.run_authority_tick().unwrap();
    assert!(sim.player(bot).is_none());
}
