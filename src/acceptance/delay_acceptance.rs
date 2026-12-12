//! Normal production commands after declared scenes. No live Core/clock writes.
use super::*;
use sc_world::protocol::VoltageTarget;
use serde_json::json;
fn scene(
    survival: bool,
    tcp: bool,
    id: u32,
    count: usize,
    gap: bool,
    delay: u8,
    west: bool,
) -> (Harness, usize, usize, IVec3, IVec3) {
    let mut last = 2;
    let (h, who, other) = setup_with(survival, tcp, |c| {
        sc_validation::electric_course::prepare_delay(c).unwrap();
        for x in 0..=14 {
            c.edit(IVec3::new(x, 65, 0), 0);
        }
        c.edit(IVec3::new(0, 65, 0), 141 | (8 << 14));
        c.edit(IVec3::new(1, 65, 0), 133 | (16 << 14));
        for i in 0..count {
            last = 2 + i as i32 * if gap { 2 } else { 1 };
            c.edit(
                IVec3::new(last, 65, 0),
                id | ((17 | (u32::from(delay) << 5)) << 14),
            );
            if gap && i + 1 < count {
                c.edit(IVec3::new(last + 1, 65, 0), 133 | (16 << 14));
            }
        }
        c.edit(IVec3::new(last + 1, 65, 0), 133 | (16 << 14));
        c.edit(IVec3::new(last + 2, 65, 0), 139 | (4 << 14));
        let fixture_id = c.simulation.player_ids().next().unwrap();
        let mut fixture_player = c.player(fixture_id).unwrap().saved();
        let bag = &mut fixture_player.view.inventory;
        bag.remove_slot(6, sc_world::creative::COUNT);
        assert!(bag.add_slot(
            6,
            sc_electric::delay_gates::set_parameter(224, u32::from(delay)),
            8
        ));
        c.put_player(fixture_player.view.id, fixture_player);
        if west {
            let fixture_id = c.simulation.player_ids().next().unwrap();
            let mut fixture_player = c.player(fixture_id).unwrap().saved();
            let bag = &mut fixture_player.view.inventory;
            bag.remove_slot(0, sc_world::creative::COUNT);
            assert!(bag.add_slot(0, 162, 1));
            c.put_player(fixture_player.view.id, fixture_player);
            let fixture_id = c.simulation.player_ids().next().unwrap();
            let mut actor = c.player(fixture_id).unwrap().saved();
            actor.view.position = [0.5, 65. + sc_world::locomotion::EYE, 0.5];
            actor.body = Some(sc_world::locomotion::Body::from_eye(Vec3::from_array(
                actor.view.position,
            )));
            c.put_player(actor.view.id, actor);
        }
    });
    (
        h,
        who,
        other,
        IVec3::new(last, 65, 0),
        IVec3::new(last + 2, 65, 0),
    )
}
#[track_caller]
fn until(h: &mut Harness, who: usize, p: IVec3, done: impl Fn(&Harness) -> bool) {
    for i in 0..25000 {
        if i % 4 == 0 {
            let request = aim(h, who, p, false, false, 0);
            h.peers[who].send(Intent::Input(request)).unwrap();
        }
        h.pump().unwrap();
        if done(h) {
            return;
        }
    }
    panic!(
        "delay authority timeout at tick {} step {}",
        h.runtime.core.tick(),
        h.runtime.core.simulation.circuit().state.step
    );
}
fn signal(h: &mut Harness, who: usize, other: usize, lamp: IVec3, intensity: u8) {
    until(h, who, IVec3::new(2, 65, 0), |h| {
        [who, other].into_iter().all(|peer| {
            observed(h, peer, lamp)
                .is_some_and(|t| sc_electric::electricity::intensity(t.value) == intensity)
        })
    });
}
fn edit(h: &mut Harness, who: usize, target: VoltageTarget, delay: u8, accepted: bool) {
    inventory_command(h, who, Intent::EditDelay { target, delay }, accepted).unwrap();
}
#[test]
fn delay_authority_chains_wire_gap_adjustable_and_actual_restart_local_tcp_modes() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            for (id, count, gap, delay) in [
                (145, 1, false, 0),
                (145, 2, false, 0),
                (145, 3, false, 0),
                (145, 2, true, 0),
                (224, 1, false, 0),
                (224, 1, false, 1),
                (224, 1, false, 255),
            ] {
                let (mut h, who, other, last, lamp) =
                    scene(survival, tcp, id, count, gap, delay, false);
                until(&mut h, who, IVec3::new(2, 65, 0), |h| {
                    observed(h, who, lamp).is_some()
                        && h.runtime
                            .core
                            .simulation
                            .circuit()
                            .state
                            .observes(last.to_array())
                });
                signal(&mut h, who, other, lamp, 0);
                let inventory = h.peers[who].you.as_ref().unwrap().inventory.clone();
                use_at(&mut h, who, IVec3::new(0, 65, 0));
                signal(&mut h, who, other, lamp, 15);
                let tick = h.runtime.core.tick();
                until(&mut h, who, last, |h| h.runtime.core.tick() >= tick + 15);
                let evaluated = h.runtime.core.simulation.circuit().evaluated;
                let tick = h.runtime.core.tick();
                until(&mut h, who, last, |h| h.runtime.core.tick() >= tick + 20);
                assert_eq!(
                    h.runtime.core.simulation.circuit().evaluated,
                    evaluated,
                    "settled delay circuits must not poll elements"
                );
                use_at(&mut h, who, IVec3::new(0, 65, 0));
                signal(&mut h, who, other, lamp, 0);
                assert_eq!(h.peers[who].you.as_ref().unwrap().inventory, inventory);
                let word = value(&h, who, last);
                inventory_command(&mut h, who, Intent::Input(Input::default()), true).unwrap();
                inventory_command(&mut h, who, Intent::Save, true).unwrap();
                h.wait(|h| h.peers[who].saved).unwrap();
                let (mut h, who, other) = super::gates::reopen(h, who, other, tcp);
                until(&mut h, who, IVec3::new(2, 65, 0), |h| {
                    observed(h, who, last).is_some()
                        && h.runtime
                            .core
                            .simulation
                            .circuit()
                            .state
                            .observes(last.to_array())
                });
                assert_eq!(value(&h, who, last), word);
                assert_eq!(h.peers[who].you.as_ref().unwrap().inventory, inventory);
                assert!(h.peers[who].material_sounds.is_empty());
                if id == 224 {
                    let target = observed(&h, who, last).unwrap();
                    edit(&mut h, who, VoltageTarget::Block(target), 80, true);
                    until(&mut h, who, last, |h| {
                        [who, other].into_iter().all(|peer| {
                            observed(h, peer, last)
                                .is_some_and(|t| sc_electric::delay_gates::parameter(t.value) == 80)
                        })
                    });
                }
                use_at(&mut h, who, IVec3::new(0, 65, 0));
                signal(&mut h, who, other, lamp, 15);
                reports.push(json!({"survival":survival,"tcp_owner":tcp,"id":id,"count":count,"wire_gap":gap,"parameter":delay,"normal_switch_on_off":true,"settled_evaluations":0,"actual_runtime_restart":true,"saved_data_and_inventory":true,"post_restart_edit_or_switch_rebuilds_graph":true,"no_old_click_replay":true,"post_runtime_state_injection":false}));
            }
        }
    }
    std::fs::write(
        "validation/delay-gates-authority-networks.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
#[test]
fn delay_authority_item_and_world_edit_staleness_boundaries_local_tcp_modes() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            let (mut h, who, other, gate, lamp) = scene(survival, tcp, 224, 1, false, 0, false);
            until(&mut h, who, gate, |h| observed(h, who, gate).is_some());
            let other_before = h.peers[other].you.as_ref().unwrap().inventory.clone();
            let first = h.peers[who].you.as_ref().unwrap().inventory.slot(6);
            edit(
                &mut h,
                who,
                VoltageTarget::Item {
                    slot: 6,
                    expected: first,
                },
                0,
                true,
            );
            assert_eq!(h.peers[who].you.as_ref().unwrap().inventory.slot(6), first);
            for delay in [1, 80, 255, 0] {
                let old = h.peers[who].you.as_ref().unwrap().inventory.slot(6);
                edit(
                    &mut h,
                    who,
                    VoltageTarget::Item {
                        slot: 6,
                        expected: old,
                    },
                    delay,
                    true,
                );
                h.wait(|h| h.peers[who].you.as_ref().unwrap().inventory.slot(6) != old)
                    .unwrap();
                let now = h.peers[who].you.as_ref().unwrap().inventory.slot(6);
                assert_eq!(
                    now,
                    sc_world::electric_parameter::Kind::Delay
                        .edited_slot(old, delay, !survival)
                        .unwrap()
                );
                edit(
                    &mut h,
                    who,
                    VoltageTarget::Item {
                        slot: 6,
                        expected: old,
                    },
                    7,
                    false,
                );
                inventory_command(
                    &mut h,
                    who,
                    Intent::EditVoltage {
                        target: VoltageTarget::Item {
                            slot: 6,
                            expected: now,
                        },
                        level: 7,
                    },
                    false,
                )
                .unwrap();
            }
            let inventory = h.peers[who].you.as_ref().unwrap().inventory.clone();
            for slot in [0usize, 25, 26, 255] {
                edit(
                    &mut h,
                    who,
                    VoltageTarget::Item {
                        slot: slot as u8,
                        expected: inventory.slot(slot),
                    },
                    20,
                    false,
                );
            }
            for delay in [1, 255, 0, 80] {
                let target = observed(&h, who, gate).unwrap();
                edit(
                    &mut h,
                    who,
                    VoltageTarget::Block(target.clone()),
                    delay,
                    true,
                );
                until(&mut h, who, gate, |h| {
                    [who, other].into_iter().all(|peer| {
                        observed(h, peer, gate)
                            .is_some_and(|t| sc_electric::delay_gates::parameter(t.value) == delay)
                    })
                });
                edit(&mut h, who, VoltageTarget::Block(target), 20, false);
            }
            use_at(&mut h, who, IVec3::new(0, 65, 0));
            signal(&mut h, who, other, lamp, 15);
            assert_eq!(h.peers[who].you.as_ref().unwrap().inventory, inventory);
            assert_eq!(h.peers[other].you.as_ref().unwrap().inventory, other_before);
            reports.push(json!({"survival":survival,"tcp_owner":tcp,"parameters":[0,1,80,255],"source_stack_and_noop":true,"stale_slots_and_cells_rejected":true,"unsupported_cross_parameter_and_catalog_slots_rejected":true,"other_inventory_unchanged":true,"post_runtime_state_injection":false}));
        }
    }
    std::fs::write(
        "validation/delay-gates-authority-editing.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
#[test]
fn delay_authority_normal_rotation_mining_replacement_support_and_tuned_drops() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            for id in [145, 224] {
                let (mut h, who, other, gate, lamp) = scene(survival, tcp, id, 1, false, 80, true);
                until(&mut h, who, gate, |h| observed(h, who, gate).is_some());
                for rotation in [2, 3, 0, 1] {
                    drive(
                        &mut h,
                        who,
                        |h| aim(h, who, gate, true, false, 0),
                        |h| value(h, who, gate) >> 14 & 3 == rotation,
                    );
                    if id == 224 {
                        assert_eq!(sc_electric::delay_gates::parameter(value(&h, who, gate)), 80);
                    }
                }
                use_at(&mut h, who, IVec3::new(0, 65, 0));
                signal(&mut h, who, other, lamp, 15);
                drive(
                    &mut h,
                    who,
                    |h| aim(h, who, gate, false, true, 0),
                    |h| value(h, who, gate) == 0,
                );
                let expected = if id == 224 {
                    sc_electric::delay_gates::set_parameter(224, 80)
                } else {
                    145
                };
                assert!(
                    h.runtime
                        .core
                        .simulation
                        .pickables()
                        .any(|p| p.value == expected && !p.removed)
                );
                let slot = if id == 224 { 6 } else { 5 };
                drive(
                    &mut h,
                    who,
                    |h| aim(h, who, gate - IVec3::Y, true, false, slot),
                    |h| value(h, who, gate) & 1023 == id,
                );
                assert_eq!(value(&h, who, gate) >> 14 & 3, 1);
                if id == 224 {
                    assert_eq!(sc_electric::delay_gates::parameter(value(&h, who, gate)), 80);
                }
                signal(&mut h, who, other, lamp, 15);
                drive(
                    &mut h,
                    who,
                    |h| {
                        let mut request =
                            aim_offset(h, who, gate - IVec3::Y, Vec3::new(0.95, 0.9999, 0.95));
                        request.dig = true;
                        request
                    },
                    |h| value(h, who, gate) == 0,
                );
                assert!(
                    h.runtime
                        .core
                        .simulation
                        .pickables()
                        .any(|p| p.value == expected && !p.removed)
                );
                reports.push(json!({"survival":survival,"tcp_owner":tcp,"id":id,"four_normal_rotations_preserve_parameter":true,"normal_dig_and_replacement":true,"support_loss_drops":true,"tuned_drop_retained":true,"post_runtime_state_injection":false}));
            }
        }
    }
    std::fs::write(
        "validation/delay-gates-authority-interactions.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
#[test]
fn delay_authority_world_reach_terrain_body_and_wrong_device_rejections() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            for obstruction in [0, 1, 2, 3] {
                let (mut h, who, _) = setup_with(survival, tcp, |c| {
                    sc_validation::electric_course::prepare_delay(c).unwrap();
                    if obstruction == 0 {
                        let fixture_id = c.simulation.player_ids().next().unwrap();
                        let mut a = c.player(fixture_id).unwrap().saved();
                        a.view.position[2] = 4.5;
                        a.body = Some(sc_world::locomotion::Body::from_eye(Vec3::from_array(
                            a.view.position,
                        )));
                        c.put_player(a.view.id, a);
                    } else if obstruction == 1 {
                        c.edit(IVec3::new(2, 65, 1), 3);
                        c.edit(IVec3::new(2, 66, 1), 3);
                    } else if obstruction == 2 {
                        let fixture_id = c.simulation.player_ids().nth(1).unwrap();
                        let mut a = c.player(fixture_id).unwrap().saved();
                        a.view.position = [2.5, 65. + sc_world::locomotion::EYE, 1.5];
                        a.body = Some(sc_world::locomotion::Body::from_eye(Vec3::from_array(
                            a.view.position,
                        )));
                        c.put_player(a.view.id, a);
                    } else {
                        c.edit(IVec3::new(2, 65, 0), 145 | (17 << 14));
                    }
                });
                let gate = IVec3::new(2, 65, 0);
                until(&mut h, who, gate, |h| observed(h, who, gate).is_some());
                let target = observed(&h, who, gate).unwrap();
                let old = target.value;
                edit(&mut h, who, VoltageTarget::Block(target), 255, false);
                assert_eq!(value(&h, who, gate), old);
                reports.push(json!({"survival":survival,"tcp_owner":tcp,"obstruction":obstruction,"rejected":true,"post_runtime_state_injection":false}));
            }
        }
    }
    std::fs::write(
        "validation/delay-gates-authority-rejections.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
