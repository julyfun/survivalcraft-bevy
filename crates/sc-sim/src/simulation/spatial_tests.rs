use super::*;
use crate::authority::{Config, Core};
use sc_world::locomotion::Body;
use serde_json::{Value, json};

fn snapshot(space: &BodySpace) -> Value {
    serde_json::to_value(space).unwrap()
}

#[test]
fn spatial_cold_restore_preserves_source_area_order_and_rejects_invalid_state_atomically() {
    let saved = json!({"areas": [
        {"key": [-1, 0], "members": [BodyId::Creature(9), BodyId::Player(2)]},
        {"key": [0, 0], "members": [BodyId::Creature(8), BodyId::Player(1), BodyId::Creature(3)]}
    ]});
    let mut authority = AuthorityWorld::new().unwrap();
    authority
        .restore_body_space(serde_json::from_value(saved.clone()).unwrap())
        .unwrap();
    assert_eq!(snapshot(authority.body_space()), saved);
    assert_eq!(
        authority.body_space().nearby(Vec3::ZERO),
        [
            BodyId::Creature(9),
            BodyId::Player(2),
            BodyId::Creature(8),
            BodyId::Player(1),
            BodyId::Creature(3)
        ]
    );
    let address = std::ptr::from_ref(authority.body_space());
    for bad in [
        json!({"areas": [{"key": [0, 0], "members": []}]}),
        json!({"areas": [
            {"key": [0, 0], "members": [BodyId::Player(1)]},
            {"key": [-1, 0], "members": [BodyId::Player(2)]}
        ]}),
        json!({"areas": [
            {"key": [0, 0], "members": [BodyId::Player(1)]},
            {"key": [0, 1], "members": [BodyId::Player(1)]}
        ]}),
    ] {
        assert!(
            authority
                .restore_body_space(serde_json::from_value(bad).unwrap())
                .is_err()
        );
        assert_eq!(snapshot(authority.body_space()), saved);
        assert_eq!(std::ptr::from_ref(authority.body_space()), address);
    }
    // Crossing an area boundary appends only that body, never sorts the member list.
    authority
        .body_space_mut()
        .update(BodyId::Creature(8), Vec3::new(-0.5, 65., 0.5));
    assert_eq!(
        authority.body_space().all_ids(),
        [
            BodyId::Creature(9),
            BodyId::Player(2),
            BodyId::Creature(8),
            BodyId::Player(1),
            BodyId::Creature(3)
        ]
    );
    authority.body_space_mut().remove(BodyId::Player(2));
    authority
        .body_space_mut()
        .update(BodyId::Player(2), Vec3::ZERO);
    assert_eq!(
        authority.body_space().all_ids(),
        [
            BodyId::Creature(9),
            BodyId::Creature(8),
            BodyId::Player(1),
            BodyId::Creature(3),
            BodyId::Player(2)
        ]
    );
}

fn positions(core: &Core) -> Vec<(BodyId, Vec3)> {
    core.simulation
        .connected()
        .iter()
        .map(|id| {
            (
                BodyId::Player(*id),
                Vec3::from_array(core.player(*id).unwrap().body.as_ref().unwrap().position),
            )
        })
        .chain(core.creatures().map(|c| {
            (
                BodyId::Creature(c.view.id),
                Vec3::from_array(c.body.as_ref().unwrap().position),
            )
        }))
        .collect()
}

fn phases(core: &mut Core, expected: &mut BodySpace) {
    // Source ignition prepares players by ID, then creatures by resident order.
    for (id, position) in positions(core) {
        expected.update(id, position);
    }
    core.update_on_fire().unwrap();
    assert_eq!(snapshot(core.simulation.body_space()), snapshot(expected));
    core.update_lightning().unwrap();
    core.update_natural_population().unwrap();
    core.make_noise(None, Vec3::new(4., 65., 4.), 0.5, 12.);
    assert!(
        core.simulation_error.is_none(),
        "{:?}",
        core.simulation_error
    );
    assert_eq!(snapshot(core.simulation.body_space()), snapshot(expected));
    // Original integration visits players first, then creatures, in ID order.
    core.update_actors().unwrap();
    let mut after = positions(core);
    after.sort_by_key(|(id, _)| *id);
    expected.retain(|id| after.iter().any(|(other, _)| id == *other));
    for (id, position) in after {
        expected.update(id, position);
    }
    assert_eq!(snapshot(core.simulation.body_space()), snapshot(expected));
    core.initialize_blast_bodies();
    assert_eq!(snapshot(core.simulation.body_space()), snapshot(expected));
}

#[test]
fn resident_spatial_index_survives_interleaved_body_phases_disconnect_birth_and_actual_reload() {
    let (mut app, _) = crate::simulation::tests::fixture();
    let directory = tempfile::tempdir().unwrap();
    let mut core = Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival: true,
            save: directory.path().join("resident-spatial.server.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    *core.simulation.terrain_mut() = app.world_mut().remove_resource::<Terrain>().unwrap();
    // Persist the isolated floor as actual terrain edits so a real reload sees it.
    for x in -16..32 {
        for z in -16..32 {
            core.simulation.terrain_mut().edit(IVec3::new(x, 64, z), 2);
        }
    }
    let (first, _) = core.join("First".into(), None).unwrap();
    let (second, token) = core.join("Second".into(), None).unwrap();
    for (id, at) in [(first, [1.5, 65., 1.5]), (second, [6.5, 65., 1.5])] {
        let mut actor = core.player(id).unwrap().saved();
        let body = Body {
            position: at,
            ..Default::default()
        };
        actor.view.position = body.eye_with_yaw(0.).to_array();
        actor.body = Some(body);
        core.put_player(actor.view.id, actor);
    }
    let cow = core
        .spawn_creature("Cow_Brown", Vec3::new(4.5, 65., 5.5), 0., 2.)
        .unwrap();
    let bird = core
        .spawn_creature("Duck", Vec3::new(1.5, 65., 5.5), 0., 2.)
        .unwrap();
    let initial = positions(&core);
    let mut expected = BodySpace::default();
    for id in [
        BodyId::Creature(bird),
        BodyId::Player(second),
        BodyId::Creature(cow),
        BodyId::Player(first),
    ] {
        expected.update(
            id,
            initial.iter().find(|(other, _)| *other == id).unwrap().1,
        );
    }
    core.simulation
        .restore_body_space(expected.clone())
        .unwrap();
    let address = std::ptr::from_ref(core.simulation.body_space());
    let mut resumed: Option<(Core, BodySpace)> = None;
    for tick in 1..=180 {
        core.simulation.set_tick(tick);
        core.simulation.time_mut().elapsed = tick as f64 * f64::from(DT);
        core.simulation.time_mut().calendar.game_time = tick as f64 * f64::from(DT);
        if tick == 30 {
            core.disconnect(second);
            expected.remove(BodyId::Player(second));
            assert_eq!(snapshot(core.simulation.body_space()), snapshot(&expected));
        }
        if tick == 45 {
            assert_eq!(core.join("Second".into(), Some(&token)).unwrap().0, second);
        }
        if tick == 60 {
            let id = core
                .spawn_creature("Cow_Brown", Vec3::new(-0.5, 65., 5.5), 0., 2.)
                .unwrap();
            expected.update(BodyId::Creature(id), Vec3::new(-0.5, 65., 5.5));
        }
        if tick == 90 {
            core.simulation
                .configure_player(first, |actor| {
                    actor.body.as_mut().unwrap().position[0] += 8.;
                })
                .unwrap();
        }
        phases(&mut core, &mut expected);
        assert_eq!(std::ptr::from_ref(core.simulation.body_space()), address);
        if let Some((loaded, reference)) = &mut resumed {
            loaded.simulation.set_tick(tick);
            loaded.simulation.time_mut().elapsed = core.simulation.time().elapsed;
            loaded.simulation.time_mut().calendar.game_time =
                core.simulation.time().calendar.game_time;
            // Existing saves restart transient AI/animation state. Check the loaded
            // world's own original registration contract as it continues moving.
            phases(loaded, reference);
            assert_eq!(loaded.simulation.body_space().all_ids().len(), 5);
            assert_eq!(
                loaded.simulation.next_creature(),
                core.simulation.next_creature()
            );
        }
        if tick == 120 {
            core.save().unwrap();
            let saved: Value =
                serde_json::from_slice(&std::fs::read(&core.storage.save).unwrap()).unwrap();
            assert_eq!(saved["body_space"], snapshot(&expected));
            let mut loaded =
                Core::open(core.launch_config(), core.simulation.catalog().clone()).unwrap();
            loaded
                .simulation
                .restore_connections(core.simulation.connected())
                .unwrap();
            assert_eq!(
                snapshot(loaded.simulation.body_space()),
                snapshot(&expected)
            );
            resumed = Some((loaded, expected.clone()));
        }
    }
}
