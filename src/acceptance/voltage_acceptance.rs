//! Production local/TCP commands only after declared initial scenes.
use super::*;
use sc_world::protocol::EditTarget;
use serde_json::json;
fn scene(survival: bool, tcp: bool, id: u32, z: f32) -> (Harness, usize, usize) {
    setup_with(survival, tcp, |core| {
        sc_validation::electric_course::prepare_voltage(core).unwrap();
        core.edit(
            IVec3::new(0, 65, 0),
            id | ((if id == 138 {
                0
            } else if id == 141 {
                9
            } else {
                4
            }) << 14),
        );
        let fixture_id = core.simulation.player_ids().next().unwrap();
        let mut a = core.player(fixture_id).unwrap().saved();
        a.view.position[2] = z;
        a.body = Some(sc_world::locomotion::Body::from_eye(Vec3::from_array(
            a.view.position,
        )));
        core.put_player(a.view.id, a);
    })
}
fn submit(h: &mut Harness, who: usize, target: EditTarget, level: u8, accepted: bool) {
    inventory_command(h, who, Intent::EditVoltage { target, level }, accepted).unwrap();
}
#[test]
fn voltage_editor_authority_items_stale_owned_slots_local_tcp_modes() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            let (mut h, who, other) = scene(survival, tcp, 141, 2.5);
            let other_before = h.peers[other].you.as_ref().unwrap().inventory.clone();
            for slot in [1usize, 2, 4] {
                let original = h.peers[who].you.as_ref().unwrap().inventory.slot(slot);
                submit(
                    &mut h,
                    who,
                    EditTarget::Item {
                        slot: slot as u8,
                        expected: original,
                    },
                    15,
                    true,
                );
                assert_eq!(
                    h.peers[who].you.as_ref().unwrap().inventory.slot(slot),
                    original
                );
                for level in [7, 8, 0, 15] {
                    let old = h.peers[who].you.as_ref().unwrap().inventory.slot(slot);
                    submit(
                        &mut h,
                        who,
                        EditTarget::Item {
                            slot: slot as u8,
                            expected: old,
                        },
                        level,
                        true,
                    );
                    h.wait(|h| h.peers[who].you.as_ref().unwrap().inventory.slot(slot) != old)
                        .unwrap();
                    let now = h.peers[who].you.as_ref().unwrap().inventory.slot(slot);
                    assert_eq!(
                        now,
                        sc_world::electric_parameter::Parameter::Scalar(sc_world::electric_parameter::Kind::Voltage, level).edited_slot(old, !survival).unwrap()
                    );
                    submit(
                        &mut h,
                        who,
                        EditTarget::Item {
                            slot: slot as u8,
                            expected: old,
                        },
                        8,
                        false,
                    );
                    submit(
                        &mut h,
                        who,
                        EditTarget::Item {
                            slot: slot as u8,
                            expected: now,
                        },
                        255,
                        false,
                    );
                }
            }
            let before = h.peers[who].you.as_ref().unwrap().inventory.clone();
            for slot in [0usize, 25, 26, 255] {
                let expected = before.slot(slot);
                submit(
                    &mut h,
                    who,
                    EditTarget::Item {
                        slot: slot as u8,
                        expected,
                    },
                    7,
                    false,
                );
            }
            assert_eq!(h.peers[who].you.as_ref().unwrap().inventory, before);
            assert_eq!(h.peers[other].you.as_ref().unwrap().inventory, other_before);
            reports.push(json!({"survival":survival,"tcp_owner":tcp,"devices":3,"levels":4,"same_value_keeps_stack":true,"source_changed_stack_count":true,"stale_item_invalid_level_and_unowned_slot_rejected":true,"other_player_inventory_unchanged":true,"post_runtime_state_injection":false}));
        }
    }
    std::fs::write(
        "validation/voltage-editor-authority-items.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
#[test]
fn voltage_editor_authority_world_circuits_restart_local_tcp_modes() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            for id in [138, 141, 142] {
                let (mut h, who, other) = scene(survival, tcp, id, 2.5);
                let p = IVec3::new(0, 65, 0);
                let lamp = IVec3::new(3, 65, 0);
                drive(
                    &mut h,
                    who,
                    |h| aim(h, who, p, false, false, 0),
                    |h| {
                        observed(h, who, p).is_some()
                            && h.runtime
                                .core
                                .simulation
                                .circuit()
                                .state
                                .observes(p.to_array())
                    },
                );
                let inventory = h.peers[who].you.as_ref().unwrap().inventory.clone();
                for level in [7u8, 8, 15] {
                    let old = observed(&h, who, p).unwrap();
                    submit(&mut h, who, EditTarget::Block(old.clone()), level, true);
                    let wanted = sc_electric::electricity::set_voltage(old.value, u32::from(level));
                    drive(
                        &mut h,
                        who,
                        |h| aim(h, who, p, false, false, 0),
                        |h| {
                            observed(h, who, p).is_some_and(|t| t.value == wanted)
                                && observed(h, other, p).is_some_and(|t| t.value == wanted)
                        },
                    );
                    if id == 142 {
                        use_at(&mut h, who, p);
                    }
                    drive(
                        &mut h,
                        who,
                        |h| aim(h, who, p, false, false, 0),
                        |h| voltage(h, p).to_bits() == (f32::from(level) / 15.).to_bits(),
                    );
                    if id != 142 {
                        let intensity = (((f32::from(level) / 15. - 0.5) * 30.).round_ties_even()
                            as i32)
                            .clamp(0, 15) as u8;
                        drive(
                            &mut h,
                            who,
                            |h| aim(h, who, p, false, false, 0),
                            |h| {
                                [who, other].into_iter().all(|peer| {
                                    observed(h, peer, lamp).is_some_and(|t| {
                                        sc_electric::electricity::intensity(t.value) == intensity
                                    })
                                })
                            },
                        );
                    } else {
                        drive(
                            &mut h,
                            who,
                            |h| aim(h, who, p, false, false, 0),
                            |h| voltage(h, p) == 0.,
                        );
                    }
                    submit(&mut h, who, EditTarget::Block(old), 8, false);
                }
                assert_eq!(h.peers[who].you.as_ref().unwrap().inventory, inventory);
                let saved = value(&h, who, p);
                inventory_command(&mut h, who, Intent::Input(Input::default()), true).unwrap();
                inventory_command(&mut h, who, Intent::Save, true).unwrap();
                h.wait(|h| h.peers[who].saved).unwrap();
                let (mut h, who, other) = super::gates::reopen(h, who, other, tcp);
                drive(
                    &mut h,
                    who,
                    |h| aim(h, who, p, false, false, 0),
                    |h| {
                        observed(h, who, p).is_some()
                            && h.runtime
                                .core
                                .simulation
                                .circuit()
                                .state
                                .observes(p.to_array())
                    },
                );
                assert_eq!(value(&h, who, p), saved);
                assert_eq!(h.peers[who].you.as_ref().unwrap().inventory, inventory);
                assert!(h.peers[who].material_sounds.is_empty());
                let target = observed(&h, who, p).unwrap();
                submit(&mut h, who, EditTarget::Block(target), 7, true);
                drive(
                    &mut h,
                    who,
                    |h| aim(h, who, p, false, false, 0),
                    |h| {
                        [who, other].into_iter().all(|peer| {
                            observed(h, peer, p)
                                .is_some_and(|t| sc_electric::electricity::voltage_level(t.value) == 7)
                        })
                    },
                );
                if id == 142 {
                    use_at(&mut h, who, p);
                }
                drive(
                    &mut h,
                    who,
                    |h| aim(h, who, p, false, false, 0),
                    |h| voltage(h, p).to_bits() == (7f32 / 15.).to_bits(),
                );
                reports.push(json!({"survival":survival,"tcp_owner":tcp,"id":id,"levels":[7,8,15],"shared_voltage_and_threshold":true,"stale_world_rejected":true,"inventory_unchanged":true,"actual_runtime_restart":true,"post_restart_edit_rebuilds_graph":true,"no_click_replay":true,"post_runtime_state_injection":false}));
            }
        }
    }
    std::fs::write(
        "validation/voltage-editor-authority-world.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
#[test]
fn voltage_editor_authority_strict_reach_and_occlusion_local_tcp_modes() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            for obstruction in [false, true] {
                let (mut h, who, _) = setup_with(survival, tcp, |c| {
                    sc_validation::electric_course::prepare_voltage(c).unwrap();
                    if obstruction {
                        c.edit(IVec3::new(0, 65, 1), 3);
                        c.edit(IVec3::new(0, 66, 1), 3);
                    } else {
                        let fixture_id = c.simulation.player_ids().next().unwrap();
                        let mut a = c.player(fixture_id).unwrap().saved();
                        a.view.position[2] = 4.5;
                        a.body = Some(sc_world::locomotion::Body::from_eye(Vec3::from_array(
                            a.view.position,
                        )));
                        c.put_player(a.view.id, a);
                    }
                });
                let p = IVec3::new(0, 65, 0);
                drive(
                    &mut h,
                    who,
                    |h| aim(h, who, p, false, false, 0),
                    |h| observed(h, who, p).is_some(),
                );
                let target = observed(&h, who, p).unwrap();
                let before = target.value;
                submit(&mut h, who, EditTarget::Block(target), 7, false);
                assert_eq!(value(&h, who, p), before);
                reports.push(json!({"survival":survival,"tcp":tcp,"obstruction":obstruction,"rejected":true,"post_runtime_state_injection":false}));
            }
        }
    }
    std::fs::write(
        "validation/voltage-editor-authority-rejections.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}

#[test]
fn voltage_editor_authority_other_player_occludes_world_local_tcp_modes() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            let (mut h, who, other) = setup_with(survival, tcp, |c| {
                sc_validation::electric_course::prepare_voltage(c).unwrap();
                let fixture_id = c.simulation.player_ids().nth(1).unwrap();
                let mut a = c.player(fixture_id).unwrap().saved();
                a.view.position = [0.5, 65. + sc_world::locomotion::EYE, 1.5];
                a.body = Some(sc_world::locomotion::Body::from_eye(Vec3::from_array(
                    a.view.position,
                )));
                c.put_player(a.view.id, a);
            });
            let p = IVec3::new(0, 65, 0);
            drive(
                &mut h,
                who,
                |h| aim(h, who, p, false, false, 0),
                |h| observed(h, who, p).is_some(),
            );
            let target = observed(&h, who, p).unwrap();
            let before = target.value;
            submit(&mut h, who, EditTarget::Block(target), 7, false);
            assert_eq!(value(&h, who, p), before);
            assert_eq!(h.peers[other].you.as_ref().unwrap().health, 1.);
            reports.push(json!({"survival":survival,"tcp":tcp,"other_player_occludes":true,"rejected_without_edit_or_attack":true,"post_runtime_state_injection":false}));
        }
    }
    std::fs::write(
        "validation/voltage-editor-authority-body-occlusion.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
