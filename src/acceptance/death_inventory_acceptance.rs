//! All mutations prepare the world before Runtime; mode changes use the actual
//! offline authority transaction, then commands go through local queues or TCP.
use super::*;
use sc_world::{
    inventory::Inventory,
    world_rules::Mode,
};
use sc_server::world_library::Library;
use serde_json::json;
fn change(library: &Library, path: &std::path::Path, mode: Mode) {
    let catalog = Catalog::load(std::path::Path::new("assets")).unwrap();
    let draft = library.properties(path, &catalog).unwrap();
    let mut rules = draft.rules.clone();
    rules.mode = mode;
    rules.adventure_respawn = true;
    library.apply_properties(&draft, rules, None, &catalog).unwrap();
}
fn setup(mode: Mode, tcp: bool) -> (Harness, usize, usize, u64, String) {
    let dir = tempfile::tempdir().unwrap();
    let library = Library {
        root: dir.path().into(),
    };
    let cat = Catalog::load(std::path::Path::new("assets")).unwrap();
    let (mut c, lease) = library
        .create(
            sc_world::world_browser::Settings {
                name: "Death Items".into(),
                seed: "42".into(),
                mode: 2,
                original_version: "2.4".into(),
                ..Default::default()
            },
            None,
            cat.clone(),
            42,
        )
        .unwrap();
    let (id, token) = c.join("Owner".into(), None).unwrap();
    c.disconnect(id);
    c.local_owner = Some(id);
    c.simulation
        .set_spawn_point([0.5, 65. + sc_world::locomotion::EYE, 0.5]);
    c.simulation.clear_creatures();
    c.simulation.time_mut().weather.enabled = false;
    for x in -4..=4 {
        for z in -4..=4 {
            c.edit(IVec3::new(x, 64, z), 2);
            for y in 65..=71 {
                c.edit(IVec3::new(x, y, z), 0);
            }
        }
    }
    let mut a = c.player(id).unwrap().saved();
    a.view.position = c.simulation.spawn_point();
    a.view.level = 10.75;
    a.view.health = 0.05;
    a.life = None;
    a.body = Some(sc_world::locomotion::Body::from_eye(Vec3::from_array(
        c.simulation.spawn_point(),
    )));
    a.view.inventory = Inventory::default();
    for (slot, value, count) in [(0, 9, 7), (10, 3, 4), (25, 37 | (7 << 14), 1)] {
        assert!(a.view.inventory.add_slot(slot, value, count));
    }
    a.view.personal_crafting = sc_world::crafting_table::Table::new(2, 0, 77);
    a.view.personal_crafting.slots[0] = sc_world::inventory::Slot { value: 9, count: 5 };
    a.view.personal_crafting.slots[5] = sc_world::inventory::Slot {
        value: 90,
        count: 1,
    };
    a.view.personal_crafting.refresh(&cat, 1.);
    let mut clothes = sc_world::clothing::State::new(42);
    for (i, values) in [vec![32, 30], vec![37, 1], vec![0], vec![26, 27]]
        .into_iter()
        .enumerate()
    {
        clothes.set(i, values.into_iter().map(|v| 203 | (v << 14)).collect());
    }
    a.view.clothes = (&clothes).into();
    a.clothing = Some(clothes);
    c.put_player(a.view.id, a);
    let path = c.storage.save.clone();
    c.save().unwrap();
    drop(c);
    drop(lease);
    change(&library, &path, Mode::Creative);
    let mut c = Core::open(
        sc_sim::world_extensions::saved_config(&path).unwrap(),
        cat.clone(),
    )
    .unwrap();
    assert!(c.player(id).unwrap().view.inventory.creative);
    assert_eq!(
        c.player(id)
            .unwrap()
            .inactive_inventory
            .as_ref()
            .unwrap()
            .inventory
            .slot(10)
            .count,
        4
    );
    let mut a = c.player(id).unwrap().saved();
    assert!(a.view.inventory.add_slot(0, 3, 1));
    assert!(a.view.inventory.add_slot(5, 89, 1));
    c.put_player(a.view.id, a);
    c.save().unwrap();
    drop(c);
    if mode != Mode::Creative {
        change(&library, &path, mode);
    }
    let c = Core::open(sc_sim::world_extensions::saved_config(&path).unwrap(), cat).unwrap();
    let runtime = Runtime::new(
        c,
        Some("127.0.0.1:0".parse().unwrap()),
        Arc::new(AtomicBool::new(false)),
        None,
    )
    .unwrap();
    let mut h = Harness {
        runtime,
        peers: Vec::new(),
        _dir: dir,
    };
    let owner = h.add(tcp, Some(token.clone())).unwrap();
    let other = h.add(true, None).unwrap();
    for who in [owner, other] {
        inventory_command(&mut h, who, Intent::Input(Input::default()), true).unwrap();
    }
    (h, owner, other, id, token)
}
#[test]
fn death_inventory_authority_actual_mode_edits_local_tcp_save_reload_and_respawn() {
    let mut cases = Vec::new();
    for mode in Mode::ALL {
        for tcp in [false, true] {
            let (mut h, owner, other, id, token) = setup(mode, tcp);
            let other_token = h.peers[other].token.clone();
            let point = {
                let (min, max) = h
                    .runtime
                    .core
                    .player(id)
                    .unwrap()
                    .body
                    .as_ref()
                    .unwrap()
                    .bounds();
                ((min + max) / 2.).to_array()
            };
            let age = h.runtime.core.simulation.time().elapsed;
            let other_health = h.peers[other].you.as_ref().unwrap().health;
            inventory_command(&mut h, owner, Intent::Choke, true).unwrap();
            h.wait(|h| h.peers[owner].pickables.len() == 9 && h.peers[other].pickables.len() == 9)
                .unwrap();
            let expected = [
                (203 | (30 << 14), 1),
                (203 | (1 << 14), 1),
                (203, 1),
                (203 | (27 << 14), 1),
                (9, 7),
                (3, 4),
                (37 | (7 << 14), 1),
                (9, 5),
                (90, 1),
            ];
            let drops = &h.peers[owner].pickables;
            assert_eq!(
                drops.iter().map(|p| (p.value, p.count)).collect::<Vec<_>>(),
                expected
            );
            assert!(
                drops
                    .iter()
                    .all(|p| p.position == point && p.creation_time == age)
            );
            assert_eq!(
                h.peers[other]
                    .pickables
                    .iter()
                    .map(|p| (p.id, p.value, p.count, p.velocity))
                    .collect::<Vec<_>>(),
                drops
                    .iter()
                    .map(|p| (p.id, p.value, p.count, p.velocity))
                    .collect::<Vec<_>>()
            );
            assert_eq!(h.peers[other].you.as_ref().unwrap().health, other_health);
            assert_eq!(h.runtime.core.simulation.time().elapsed, age);
            assert_eq!(h.runtime.core.player(id).unwrap().view.level, 5.);
            let actor = &h.runtime.core.player(id).unwrap();
            let (normal, creative) = if mode == Mode::Creative {
                (
                    &actor.inactive_inventory.as_ref().unwrap().inventory,
                    actor.view.inventory,
                )
            } else {
                (
                    actor.view.inventory,
                    &actor.inactive_inventory.as_ref().unwrap().inventory,
                )
            };
            assert!(normal.slots.iter().all(|s| s.count == 0));
            assert_eq!(creative.slot(0).value, 3);
            assert_eq!(creative.slot(5).value, 89);
            inventory_command(&mut h, owner, Intent::Choke, false).unwrap();
            inventory_command(&mut h, owner, Intent::Save, true).unwrap();
            let ids = h.peers[owner]
                .pickables
                .iter()
                .map(|p| p.id)
                .collect::<Vec<_>>();
            let config = h.runtime.core.launch_config();
            let Harness {
                runtime,
                peers,
                _dir,
            } = h;
            drop(peers);
            drop(runtime);
            let c = Core::open(
                config,
                Catalog::load(std::path::Path::new("assets")).unwrap(),
            )
            .unwrap();
            let runtime = Runtime::new(
                c,
                Some("127.0.0.1:0".parse().unwrap()),
                Arc::new(AtomicBool::new(false)),
                None,
            )
            .unwrap();
            let mut h = Harness {
                runtime,
                peers: Vec::new(),
                _dir,
            };
            let owner = h.add(tcp, Some(token.clone())).unwrap();
            let other = h.add(true, Some(other_token)).unwrap();
            for who in [owner, other] {
                inventory_command(&mut h, who, Intent::Input(Input::default()), true).unwrap();
            }
            for _ in 0..55 {
                h.pump().unwrap();
            }
            h.wait(|h| {
                h.peers[owner]
                    .you
                    .as_ref()
                    .unwrap()
                    .life
                    .as_ref()
                    .unwrap()
                    .respawn_ready
            })
            .unwrap();
            assert_eq!(
                h.peers[owner]
                    .pickables
                    .iter()
                    .map(|p| p.id)
                    .collect::<Vec<_>>(),
                ids
            );
            assert_eq!(h.runtime.core.player(id).unwrap().view.level, 5.);
            inventory_command(&mut h, owner, Intent::Respawn, mode != Mode::Cruel).unwrap();
            if mode != Mode::Cruel {
                h.wait(|h| h.peers[owner].you.as_ref().unwrap().health == 1.)
                    .unwrap();
                assert!(
                    h.runtime
                        .core
                        .player(id)
                        .unwrap()
                        .inactive_inventory
                        .is_none()
                );
                assert!(
                    h.runtime
                        .core
                        .player(id)
                        .unwrap()
                        .view
                        .inventory
                        .slots
                        .iter()
                        .all(|s| s.count == 0)
                );
                assert_eq!(*h.runtime.core.player(id).unwrap().token, token);
            }
            cases.push(json!({"mode":mode,"owner_tcp":tcp,"observer_tcp":true,"actual_world_property_switches":true,"drops":9,"inactive_normal_dropped":true,"creative_not_dropped":true,"source_component_order":true,"paused_world_unchanged":true,"save_reload_and_respawn":true,"post_runtime_state_injection":false}));
        }
    }
    std::fs::write(
        "validation/death-inventory-authority-report.json",
        serde_json::to_vec_pretty(&cases).unwrap(),
    )
    .unwrap();
}
