//! Only initial scene construction mutates Core. Every subsequent action is a
//! production intent over local queues or TCP, followed by authority snapshots.
use super::*;
use sc_world::weapon_editor::CrossbowAction;
use sc_world::{
    crafting_table::Table,
    inventory::Slot,
};

fn setup(survival: bool, tcp: bool, cocked: bool) -> (Harness, Vec<usize>) {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Core::open(
        Config {
            natural_spawning: false,
            seed: 42,
            flat: true,
            survival,
            save: dir.path().join("world.server.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    let mut tokens = Vec::new();
    for name in ["Owner", "Guest"] {
        let (id, token) = c.join(name.into(), None).unwrap();
        c.disconnect(id);
        c.local_owner.get_or_insert(id);
        tokens.push(token);
    }
    sc_validation::item_processing_course::prepare(&mut c).unwrap();
    if !cocked {
        for player_id in c.simulation.player_ids().collect::<Vec<_>>().into_iter() {
            c.simulation
                .configure_player(player_id, |actor| {
                    actor.view.inventory.remove_slot(3, 1);
                    assert!(
                        actor
                            .view
                            .inventory
                            .add_slot(3, sc_world::item_damage::set(200, 19), 1)
                    );
                })
                .unwrap();
        }
    }

    for (i, token) in tokens.iter().enumerate() {
        let actor_id = c.players().find(|a| a.token == token).unwrap().view.id;
        let mut actor = c.player(actor_id).unwrap().saved();
        actor.view.position[0] = 0.35 + i as f32 * 0.3;
        actor.body = Some(sc_world::locomotion::Body::from_eye(Vec3::from_array(
            actor.view.position,
        )));
        c.put_player(actor.view.id, actor);
    }
    for (x, block) in [(0, 27), (-2, 45), (2, 64)] {
        let p = IVec3::new(x, 66, -3);
        c.edit(p, block);
        let slot = Slot {
            value: sc_world::item_damage::set(191, 11),
            count: 1,
        };
        match block {
            27 => {
                let mut t = Table::new(3, c.revision(), 42);
                t.slots[0] = slot;
                c.simulation
                    .set_table(p.to_array(), t)
                    .unwrap_or_else(|error| c.simulation_error = Some(error));
            }
            45 => {
                c.add_chest(p)
                    .map(|mut chest| chest.slots[0] = slot)
                    .unwrap_or_else(|error| c.simulation_error = Some(error));
            }
            _ => {
                let mut f = sc_world::furnace::Furnace::new(2, c.revision(), 42);
                assert!(f.add(0, slot.value, 1));
                c.simulation
                    .set_furnace(p.to_array(), f)
                    .unwrap_or_else(|error| c.simulation_error = Some(error));
            }
        }
    }
    c.save().unwrap();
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
    let peers = vec![
        h.add(tcp, Some(tokens[0].clone())).unwrap(),
        h.add(true, Some(tokens[1].clone())).unwrap(),
    ];
    for &peer in &peers {
        inventory_command(&mut h, peer, Intent::Input(Input::default()), true).unwrap();
    }
    (h, peers)
}

fn bag_move(h: &Harness, peer: usize, from: usize, to: usize) -> Intent {
    let bag = &h.peers[peer].you.as_ref().unwrap().inventory;
    if bag.creative {
        Intent::CreativeMove {
            from: from as u16,
            to: to as u16,
            source: bag.slot(from),
            target: bag.slot(to),
            single: false,
            split: false,
        }
    } else {
        Intent::InventoryMove {
            from: from as u8,
            to: to as u8,
            source: bag.slot(from),
            target: bag.slot(to),
            single: false,
            split: false,
        }
    }
}

fn synchronized(h: &mut Harness, peer: usize, request: Intent, accepted: bool) {
    let seq = h.peers[peer].send(request).unwrap();
    h.wait(|h| {
        h.peers[peer].accepted(seq).is_some()
            && h.peers[peer].you.as_ref().unwrap().acknowledged >= seq
    })
    .unwrap();
    assert_eq!(
        h.peers[peer].accepted(seq),
        Some(accepted),
        "{:?}",
        h.peers[peer].results
    );
}
fn pull(h: &mut Harness, peer: usize, action: CrossbowAction, accepted: bool) {
    let expected = h.peers[peer].you.as_ref().unwrap().inventory.slot(3);
    synchronized(
        h,
        peer,
        Intent::CrossbowDraw {
            slot: 3,
            expected,
            action,
        },
        accepted,
    );
}
#[test]
fn weapon_editor_authority_pull_release_load_stale_permissions_and_reload() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            let (mut h, peers) = setup(survival, tcp, false);
            let owner = peers[0];
            let other = peers[1];
            let id = h.peers[owner].id;
            let original = h.peers[owner].you.as_ref().unwrap().inventory.slot(3);
            pull(&mut h, owner, CrossbowAction::Pull(15), false);
            pull(&mut h, owner, CrossbowAction::Begin, true);
            synchronized(
                &mut h,
                owner,
                Intent::Input(Input {
                    active: true,
                    ..Default::default()
                }),
                true,
            );
            pull(&mut h, owner, CrossbowAction::Pull(10), true);
            pull(&mut h, owner, CrossbowAction::Release, true);
            assert_eq!(
                h.peers[owner].you.as_ref().unwrap().inventory.slot(3),
                original
            );
            pull(&mut h, owner, CrossbowAction::Begin, true);
            pull(&mut h, owner, CrossbowAction::Pull(8), true);
            synchronized(&mut h, owner, Intent::CloseCrafting, true);
            pull(&mut h, owner, CrossbowAction::Pull(15), false);
            assert_eq!(
                (h.peers[owner].you.as_ref().unwrap().inventory.slot(3).value >> 14) & 15,
                8
            );
            pull(&mut h, owner, CrossbowAction::Begin, true);
            pull(&mut h, owner, CrossbowAction::Pull(16), false);
            pull(&mut h, owner, CrossbowAction::Pull(15), true);
            pull(&mut h, owner, CrossbowAction::Release, true);
            let loaded = bag_move(&h, owner, 2, 3);
            synchronized(&mut h, owner, loaded, true);
            let ready = h.peers[owner].you.as_ref().unwrap().inventory.slot(3);
            assert_eq!(
                ready.value,
                sc_world::item_damage::set(200 | ((15 | 96) << 14), 19)
            );
            pull(&mut h, owner, CrossbowAction::Begin, false);
            pull(&mut h, owner, CrossbowAction::Pull(0), false);
            synchronized(
                &mut h,
                owner,
                Intent::CrossbowDraw {
                    slot: 3,
                    expected: original,
                    action: CrossbowAction::Begin,
                },
                false,
            );
            assert_eq!(
                h.peers[owner].you.as_ref().unwrap().inventory.slot(3),
                ready
            );
            assert_eq!(
                h.peers[other].you.as_ref().unwrap().inventory.slot(3),
                original
            );
            pull(&mut h, other, CrossbowAction::Begin, true);
            pull(&mut h, other, CrossbowAction::Pull(7), true);
            synchronized(
                &mut h,
                other,
                Intent::Input(Input {
                    active: true,
                    axes: [1., 0., 0.],
                    ..Default::default()
                }),
                true,
            );
            synchronized(&mut h, other, Intent::Input(Input::default()), true);
            pull(&mut h, other, CrossbowAction::Pull(15), false);
            for slot in [1, 26, 255] {
                let expected = h.peers[owner]
                    .you
                    .as_ref()
                    .unwrap()
                    .inventory
                    .slot(slot as usize);
                synchronized(
                    &mut h,
                    owner,
                    Intent::CrossbowDraw {
                        slot,
                        expected,
                        action: CrossbowAction::Begin,
                    },
                    false,
                );
            }
            h.peers[owner].saved = false;
            synchronized(&mut h, owner, Intent::Save, true);
            h.wait(|h| h.peers[owner].saved).unwrap();
            let restored = Core::open(
                h.runtime.core.launch_config(),
                Catalog::load(std::path::Path::new("assets")).unwrap(),
            )
            .unwrap();
            assert_eq!(
                restored.player(id).unwrap().view.inventory,
                h.runtime.core.player(id).unwrap().view.inventory
            );
            let other_id = h.peers[other].id;
            assert_eq!(
                restored.player(other_id).unwrap().view.inventory,
                h.runtime.core.player(other_id).unwrap().view.inventory
            );
            assert!(restored.players().all(|a| a.crossbow_drag.is_none()));
            let stored = std::fs::read_to_string(&h.runtime.core.storage.save).unwrap();
            assert!(!stored.contains("crossbow_drag"));
            reports.push(serde_json::json!({"survival":survival,"primary_tcp":tcp,"other_tcp":true,"partial_release_resets":true,"partial_close_preserves":true,"full_pull_then_actual_bolt_load":true,"stale_or_unbegun_or_ready_or_out_of_range_rejected":true,"movement_clears_drag":true,"active_modal_world_preserves_drag":true,"other_player_unmodified":true,"save_reload":true,"transient_drag_not_saved":true,"post_runtime_core_writes":false}));
        }
    }
    std::fs::write(
        "validation/weapon-editor-authority.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}

#[test]
fn item_processing_authority_local_tcp_races_stale_intents_and_save_reload() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            let (mut h, peers) = setup(survival, tcp, true);
            let owner = peers[0];
            let id = h.peers[owner].id;
            for (from, to) in [(0, 1), (2, 3), (4, 6), (5, 6), (10, 6)] {
                let request = bag_move(&h, owner, from, to);
                synchronized(&mut h, owner, request.clone(), true);
                let after = h.peers[owner].you.as_ref().unwrap().inventory.clone();
                synchronized(&mut h, owner, request, false);
                assert_eq!(h.peers[owner].you.as_ref().unwrap().inventory, after);
            }
            let bag = &h.peers[owner].you.as_ref().unwrap().inventory;
            assert_eq!(sc_world::item_damage::get(bag.slot(1).value), 37);
            assert_eq!(sc_world::item_damage::get(bag.slot(3).value), 19);
            assert_eq!(sc_world::item_damage::get(bag.slot(6).value), 23);
            for (x, block) in [(0, 27), (-2, 45), (2, 64)] {
                let cell = IVec3::new(x, 66, -3);
                for &peer in &peers {
                    synchronized(&mut h, peer, Intent::CloseCrafting, true);
                    let eye = Vec3::from_array(h.peers[peer].you.as_ref().unwrap().position);
                    let d = cell.as_vec3() + Vec3::splat(0.5) - eye;
                    let yaw = (-d.x).atan2(-d.z);
                    let pitch = (-d.y).atan2(Vec3::new(d.x, 0., d.z).length());
                    let target = h.target(cell);
                    synchronized(
                        &mut h,
                        peer,
                        Intent::Input(Input {
                            active: true,
                            use_item: true,
                            yaw,
                            pitch,
                            target: Some(target),
                            ..Default::default()
                        }),
                        true,
                    );
                    h.wait(|h| match block {
                        27 => h.peers[peer].workbench.is_some(),
                        45 => h.peers[peer].chest.is_some(),
                        _ => h.peers[peer].furnace.is_some(),
                    })
                    .unwrap();
                    synchronized(
                        &mut h,
                        peer,
                        Intent::Input(Input {
                            yaw,
                            pitch,
                            ..Default::default()
                        }),
                        true,
                    );
                }
                let before: Vec<_> = peers
                    .iter()
                    .map(|&p| h.peers[p].you.as_ref().unwrap().inventory.slot(0).count)
                    .collect();
                let requests: Vec<_> = peers
                    .iter()
                    .map(|&peer| {
                        container_intent(
                            &h.runtime.core,
                            h.peers[peer].id,
                            Some(cell.to_array()),
                            0,
                            26,
                            false,
                            false,
                        )
                    })
                    .collect();
                let seqs: Vec<_> = peers
                    .iter()
                    .zip(requests)
                    .map(|(&peer, r)| h.peers[peer].send(r).unwrap())
                    .collect();
                h.wait(|h| {
                    peers.iter().zip(&seqs).all(|(&p, &s)| {
                        h.peers[p].accepted(s).is_some()
                            && h.peers[p].you.as_ref().unwrap().acknowledged >= s
                    })
                })
                .unwrap();
                assert_eq!(
                    peers
                        .iter()
                        .zip(&seqs)
                        .filter(|&(&p, &s)| h.peers[p].accepted(s) == Some(true))
                        .count(),
                    1
                );
                let after: Vec<_> = peers
                    .iter()
                    .map(|&p| h.peers[p].you.as_ref().unwrap().inventory.slot(0).count)
                    .collect();
                assert_eq!(
                    before.iter().sum::<u32>() - after.iter().sum::<u32>(),
                    u32::from(survival)
                );
                let actual = match block {
                    27 => h.runtime.core.simulation.tables_snapshot()[&cell.to_array()].slot(0),
                    45 => h.runtime.core.simulation.chests_snapshot()[&cell.to_array()].slot(0),
                    _ => h.runtime.core.simulation.furnaces_snapshot()[&cell.to_array()].slot(0),
                };
                assert_eq!(actual.value, sc_world::item_damage::set(191 | (1 << 18), 11));
                assert_eq!(actual.count, 1);
                h.wait(|h| {
                    peers.iter().all(|&peer| {
                        let p = &h.peers[peer];
                        match block {
                            27 => p
                                .workbench
                                .as_ref()
                                .is_some_and(|v| v.table.slot(0) == actual),
                            45 => p.chest.as_ref().is_some_and(|v| v.chest.slot(0) == actual),
                            _ => p
                                .furnace
                                .as_ref()
                                .is_some_and(|v| v.furnace.slot(0) == actual),
                        }
                    })
                })
                .unwrap();
            }
            h.peers[owner].saved = false;
            synchronized(&mut h, owner, Intent::Save, true);
            h.wait(|h| h.peers[owner].saved).unwrap();
            let snapshot_tick = h.peers[owner].tick;
            h.wait(|h| h.peers[owner].tick > snapshot_tick).unwrap();
            let config = h.runtime.core.launch_config();
            let expected = h.runtime.core.player(id).unwrap().view.inventory.clone();
            let tables = h.runtime.core.simulation.tables_snapshot().clone();
            let chests = h.runtime.core.simulation.chests_snapshot().clone();
            let furnaces = h.runtime.core.simulation.furnaces_snapshot().clone();
            let reopened = Core::open(
                config,
                Catalog::load(std::path::Path::new("assets")).unwrap(),
            )
            .unwrap();
            assert_eq!(*reopened.player(id).unwrap().view.inventory, expected);
            for &peer in &peers {
                let player = h.peers[peer].id;
                assert_eq!(
                    reopened.player(player).unwrap().view.inventory,
                    h.runtime.core.player(player).unwrap().view.inventory
                );
            }
            assert_eq!(reopened.simulation.tables_snapshot(), tables);
            for (p, c) in chests {
                assert_eq!(reopened.simulation.chests_snapshot()[&p].slots, c.slots);
            }
            for (p, f) in furnaces {
                assert_eq!(reopened.simulation.furnaces_snapshot()[&p].slots, f.slots);
            }
            reports.push(serde_json::json!({"mode":if survival{"Survival"}else{"Creative"},"primary_transport":if tcp{"TCP"}else{"LocalQueue"},"other_transport":"TCP","owned_load_steps":5,"stale_rejections":5,"shared_container_races":3,"each_race_successes":1,"save_reload":true,"post_runtime_core_writes":false}));
        }
    }
    std::fs::write(
        "validation/item-processing-authority.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
