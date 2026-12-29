use super::*;
use sc_world::locomotion::EYE;

fn run_sound_interaction(item: u32, value: u32, clip: &str) {
    let directory = tempfile::tempdir().unwrap();
    let mut core = Core::open(
        Config {
            seed: 42,
            flat: true,
            survival: true,
            natural_spawning: false,
            save: directory.path().join("interaction-feedback.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    core.simulation.time_mut().calendar.game_time = 100.;
    let (owner, _) = core.join("Owner".into(), None).unwrap();
    let (observer, _) = core.join("Observer".into(), None).unwrap();
    for x in -2..=4 {
        for z in -4..=2 {
            for y in 65..=69 {
                core.edit(IVec3::new(x, y, z), 0);
            }
        }
    }
    let cell = IVec3::new(0, 65, -2);
    core.edit(cell, value);
    let revision = core
        .simulation
        .chunk_revisions()
        .get(&key(cell))
        .copied()
        .unwrap_or(0);
    for (id, x) in [(owner, 0.5), (observer, 3.5)] {
        core.simulation
            .configure_player(id, |actor| {
                actor.view.position = [x, 65. + EYE, 0.5];
                actor.body = Some(Body::from_eye(Vec3::from_array(actor.view.position)));
                actor.view.inventory = Inventory::default();
                actor.view.inventory.add_slot(0, item, 2);
                actor.view.selected = 0;
                actor.view.yaw = 0.;
                actor.view.pitch = (-1.35f32).atan2(2.);
                actor.input = Input {
                    active: true,
                    use_item: true,
                    target: Some(sc_world::protocol::Target {
                        cell: cell.to_array(),
                        value,
                        revision,
                    }),
                    ..Default::default()
                };
            })
            .unwrap();
    }
    let entity = core.player(owner).unwrap().entity;
    let buffer = core.player(owner).unwrap().view.inventory.slots.as_ptr();
    core.simulation.outbox_mut().clear();
    assert!(core.interact_player(owner).unwrap());
    assert!(
        core.simulation_error.is_none(),
        "{:?}",
        core.simulation_error
    );
    assert_eq!(core.player(owner).unwrap().entity, entity);
    assert_eq!(
        core.player(owner).unwrap().view.inventory.slots.as_ptr(),
        buffer
    );
    assert_eq!(core.player(owner).unwrap().view.inventory.slot(0).count, 1);
    for id in [owner, observer] {
        let sounds = core
            .simulation
            .outbox()
            .iter()
            .filter(|(player, event)| {
                *player == id
                    && matches!(event, ServerMessage::BlastEffect(sc_world::blast::Effect::Sound {
                directory,..
            }) if directory == clip)
            })
            .count();
        assert_eq!(sounds, 1, "{clip} must be delivered once to player {id}");
    }
}
#[test]
fn resident_match_use_consumes_one_item_and_sends_one_sound_to_owner_and_observer() {
    run_sound_interaction(108, 9, "Audio/Match");
}
#[test]
fn resident_campfire_fuel_consumes_one_item_and_sends_one_sound_to_owner_and_observer() {
    run_sound_interaction(22, 209 | (1 << 14), "Audio/BlockPlaced");
}

#[test]
fn connected_body_and_stale_chunk_revision_block_resident_mining() {
    use crate::simulation::interactions::Resolution;
    let directory = tempfile::tempdir().unwrap();
    let mut core = Core::open(
        Config {
            seed: 42,
            flat: true,
            survival: false,
            natural_spawning: false,
            save: directory.path().join("resident-target.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    core.simulation.time_mut().calendar.game_time = 100.;
    let (owner, _) = core.join("Owner".into(), None).unwrap();
    let (peer, _) = core.join("Peer".into(), None).unwrap();
    let cell = IVec3::new(0, 67, -3);
    core.edit(cell, 3);
    let revision = core.simulation.chunk_revisions()[&key(cell)];
    for (id, z) in [(owner, 0.5), (peer, -0.8)] {
        core.simulation
            .configure_player(id, |actor| {
                actor.view.position = [0.5, 67.5, z];
                actor.body = Some(Body::from_eye(Vec3::from_array(actor.view.position)));
                actor.view.yaw = 0.;
                actor.view.pitch = 0.;
            })
            .unwrap();
    }
    let input = |revision| Input {
        active: true,
        dig: true,
        target: Some(sc_world::protocol::Target {
            cell: cell.to_array(),
            value: 3,
            revision,
        }),
        ..Default::default()
    };
    core.simulation
        .configure_player(owner, |actor| {
            // Exercise the targeted attack path. Fists and machetes use swept contacts.
            actor.view.inventory.slots[0] = Default::default();
            assert!(actor.view.inventory.add_slot(0, 3, 1));
            actor.view.selected = 0;
            actor.input = Input {
                fire_weapon: true,
                dig: false,
                ..input(revision)
            };
        })
        .unwrap();
    assert!(matches!(
        core.simulation.resolve_interaction(owner, false).unwrap(),
        Resolution::Melee(request) if request.target == BodyId::Player(peer)
    ));
    core.simulation
        .configure_player(owner, |actor| actor.input = input(revision))
        .unwrap();
    assert!(matches!(
        core.simulation.resolve_interaction(owner, false).unwrap(),
        Resolution::Done
    ));
    core.disconnect(peer);
    // Update the revision before the owner has established a held-dig anchor.
    core.edit(cell + IVec3::X, 3);
    core.tick_player_action(owner);
    assert_eq!(core.simulation.terrain().value(cell), 3);
    assert!(core.simulation_error.is_none());
    let revision = core.simulation.chunk_revisions()[&key(cell)];
    core.simulation
        .configure_player(owner, |actor| actor.input = input(revision))
        .unwrap();
    assert!(matches!(
        core.simulation.resolve_interaction(owner, false).unwrap(),
        Resolution::Mine(hit) if hit.cell == cell
    ));
    core.tick_player_action(owner);
    assert_eq!(core.simulation.terrain().value(cell), 0);
    assert!(core.simulation_error.is_none());
}

#[test]
fn client_match_raycast_ignites_plants_and_detonator_without_consuming_on_failure() {
    let directory = tempfile::tempdir().unwrap();
    let mut core = Core::open(
        Config {
            seed: 42,
            flat: true,
            survival: true,
            natural_spawning: false,
            save: directory.path().join("match-plants.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    core.simulation.time_mut().calendar.game_time = 100.;
    let (owner, _) = core.join("Owner".into(), None).unwrap();
    let cell = IVec3::new(0, 67, -2);
    let behind = IVec3::new(0, 67, -3);
    let front_eye = Vec3::new(0.5, 67.5, 0.5);

    let try_match = |core: &mut Core, eye: Vec3, dir: Vec3, pitch: f32| -> (bool, u32, usize) {
        let hit = sc_world::raycast::action(
            core.simulation.terrain(),
            eye,
            dir,
            Some(108),
            false,
            true,
        )
        .expect("match raycast must hit target");
        assert_eq!(hit.cell, cell);
        let target = sc_world::protocol::Target {
            cell: hit.cell.to_array(),
            value: core.simulation.terrain().value(hit.cell),
            revision: core.simulation.chunk_revisions()[&key(hit.cell)],
        };
        core.simulation
            .configure_player(owner, |actor| {
                actor.view.position = eye.to_array();
                actor.body = Some(Body::from_eye(eye));
                actor.view.yaw = 0.;
                actor.view.pitch = pitch;
                actor.view.inventory.slots[0] = sc_world::inventory::Slot {
                    value: 108,
                    count: 2,
                };
                actor.input = Input {
                    active: true,
                    use_item: true,
                    target: Some(target),
                    ..Default::default()
                };
            })
            .unwrap();
        core.simulation.outbox_mut().clear();
        let ignited = core.interact_player(owner).unwrap();
        let remaining = core.player(owner).unwrap().view.inventory.slot(0).count;
        let sounds = core
            .simulation
            .outbox()
            .iter()
            .filter(|(_, msg)| {
                matches!(
                    msg,
                    ServerMessage::BlastEffect(sc_world::blast::Effect::Sound { directory, .. })
                        if directory == "Audio/Match"
                )
            })
            .count();
        (ignited, remaining, sounds)
    };

    let setup_open = |core: &mut Core, block: u32| {
        for d in [IVec3::Z, IVec3::X, IVec3::NEG_Z, IVec3::NEG_X, IVec3::Y] {
            core.edit(cell + d, 0);
        }
        core.edit(cell - IVec3::Y, 2);
        core.edit(behind, 3);
        core.edit(cell, block);
    };

    for plant in [19, 204] {
        setup_open(&mut core, plant);
        assert_eq!(
            sc_world::raycast::action(core.simulation.terrain(), front_eye, Vec3::NEG_Z, None, false, true)
                .map(|h| h.cell),
            Some(behind),
        );
        assert_eq!(try_match(&mut core, front_eye, Vec3::NEG_Z, 0.), (true, 1, 1));
        assert_eq!(core.simulation.terrain().get(cell + IVec3::Y), 104);
    }

    setup_open(&mut core, 147);
    assert_eq!(try_match(&mut core, front_eye, Vec3::NEG_Z, 0.), (true, 1, 1));
    assert!(core.simulation.fuses().iter().any(|f| f.cell == cell.to_array()));

    // Non-flammable dirt: must not ignite, consume match, or play sound.
    setup_open(&mut core, 2);
    assert_eq!(try_match(&mut core, front_eye, Vec3::NEG_Z, 0.), (false, 2, 0));

    // Enclosed flammable wood: all 5 fire faces (+Z,+X,-Z,-X,+Y) blocked by stone; aim from below.
    for d in [IVec3::Z, IVec3::X, IVec3::NEG_Z, IVec3::NEG_X, IVec3::Y] {
        core.edit(cell + d, 3);
    }
    core.edit(cell - IVec3::Y, 0);
    core.edit(cell - IVec3::Y * 2, 0);
    core.edit(cell, 21);
    assert_eq!(
        try_match(&mut core, Vec3::new(0.5, 65.5, -1.5), Vec3::Y, std::f32::consts::FRAC_PI_2),
        (false, 2, 0),
    );
}

#[test]
fn piston_edits_validate_observations_and_preserve_state() {
    use sc_electric::piston::{self, PistonSettings};
    let directory = tempfile::tempdir().unwrap();
    let mut core = Core::open(
        Config {
            seed: 42,
            flat: true,
            survival: true,
            natural_spawning: false,
            save: directory.path().join("interaction-feedback.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();

    let (id, _) = core.join("Owner".into(), None).unwrap();
    let cell = IVec3::new(0, 80, -2);
    let value = piston::with_extended(piston::with_face(237 | (2 << 15), 4), true);
    core.edit(cell, value);
    let settings = PistonSettings {
        max_extension: 4,
        pull_count: 7,
        speed: 2,
    };
    let item = 237 | (1 << 15);
    core.simulation
        .configure_player(id, |actor| {
            actor.view.position = [0.5, 80.5, 0.5];
            actor.view.yaw = 0.;
            actor.view.pitch = 0.;
            actor.view.inventory = Inventory::default();
            assert!(actor.view.inventory.add_slot(0, item, 3));
        })
        .unwrap();
    let expected = core.player(id).unwrap().view.inventory.slot(0);
    let observed = |core: &Core| {
        EditTarget::Block(Target {
            cell: cell.to_array(),
            value: core.simulation.terrain().value(cell),
            revision: core.simulation.chunk_revisions()[&key(cell)],
        })
    };
    let mut sequence = 0;
    let mut edit = |core: &mut Core, target, settings| {
        sequence += 1;
        core.command(
            id,
            sequence,
            core.tick(),
            Intent::EditPiston { target, settings },
        )
    };
    let old = observed(&core);
    let revision = core.revision();
    for invalid in [
        PistonSettings {
            max_extension: 0,
            ..settings
        },
        PistonSettings {
            pull_count: 9,
            ..settings
        },
        PistonSettings {
            speed: 4,
            ..settings
        },
    ] {
        assert_eq!(
            edit(&mut core, old.clone(), invalid).unwrap_err(),
            "piston:invalid"
        );
    }
    assert_eq!(core.revision(), revision);
    core.edit(cell + IVec3::X, 2);
    assert_eq!(
        edit(&mut core, old, settings).unwrap_err(),
        "piston:changed"
    );
    let current = observed(&core);
    edit(&mut core, current, settings).unwrap();
    assert_eq!(
        core.simulation.terrain().value(cell),
        piston::with_settings(value, settings)
    );
    let current = observed(&core);
    let revision = core.revision();
    edit(&mut core, current.clone(), settings).unwrap();
    assert_eq!(core.revision(), revision);
    core.simulation
        .configure_player(id, |actor| actor.view.position[2] = 2.)
        .unwrap();
    assert_eq!(
        edit(&mut core, current, settings).unwrap_err(),
        "piston:reach"
    );
    let slot = EditTarget::Item { slot: 0, expected };
    edit(&mut core, slot.clone(), settings).unwrap();
    assert_eq!(
        edit(&mut core, slot, settings).unwrap_err(),
        "piston:changed"
    );
    let next = core.player(id).unwrap().view.inventory.slot(0);
    assert_eq!(
        (next.value, next.count),
        (piston::with_settings(item, settings), 1)
    );
}
