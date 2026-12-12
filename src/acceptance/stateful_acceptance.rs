//! Local and TCP peers exercise production input; direct writes end before Runtime.
use super::*;
use serde_json::json;
fn p(x: i32, z: i32) -> IVec3 {
    IVec3::new(x, 65, z)
}
#[track_caller]
fn settled(h: &mut Harness, who: usize) {
    let tick = h.runtime.core.tick();
    drive(
        h,
        who,
        |h| aim(h, who, p(0, 0), false, false, 0),
        |h| h.runtime.core.tick() >= tick + 15,
    );
}
#[track_caller]
fn signal(h: &mut Harness, who: usize, other: usize, cell: IVec3, level: u8) {
    drive(
        h,
        who,
        |h| aim(h, who, cell, false, false, 0),
        |h| {
            [who, other].into_iter().all(|i| {
                observed(h, i, cell)
                    .is_some_and(|t| sc_electric::electricity::intensity(t.value) == level)
            })
        },
    );
}
#[track_caller]
fn press(h: &mut Harness, who: usize, cell: IVec3) {
    use_at(h, who, cell);
    settled(h, who);
}
fn memory(h: &Harness, cell: IVec3) -> Option<u32> {
    h.runtime
        .core
        .simulation
        .circuit()
        .state
        .persistent
        .get(cell.to_array())
        .map(f32::to_bits)
}
#[test]
fn stateful_authority_counter_overflow_latch_clock_actual_restart_local_tcp_modes() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            let (mut h, who, other) = setup_with(survival, tcp, |c| {
                sc_validation::electric_course::prepare_stateful(c).unwrap()
            });
            settled(&mut h, who);
            assert_eq!(memory(&h, p(0, 0)), Some((14f32 / 15.).to_bits()));
            signal(&mut h, who, other, p(0, -2), 13);
            let inventory = h.peers[who].you.as_ref().unwrap().inventory.clone();
            press(&mut h, who, p(1, 0));
            signal(&mut h, who, other, p(0, -2), 15);
            assert_eq!(memory(&h, p(0, 0)), Some(1f32.to_bits()));
            press(&mut h, who, p(1, 0));
            signal(&mut h, who, other, p(0, -2), 0);
            signal(&mut h, who, other, p(0, 2), 15);
            assert_eq!(memory(&h, p(0, 0)), Some((-0f32).to_bits()));
            press(&mut h, who, p(-1, 0));
            signal(&mut h, who, other, p(0, -2), 15);
            signal(&mut h, who, other, p(0, 2), 15);
            assert_eq!(memory(&h, p(0, 0)), Some((-1f32).to_bits()));
            press(&mut h, who, p(-1, 0));
            signal(&mut h, who, other, p(0, -2), 13);
            signal(&mut h, who, other, p(0, 2), 0);
            press(&mut h, who, p(5, 0));
            signal(&mut h, who, other, p(6, -2), 0);
            press(&mut h, who, p(6, 2));
            signal(&mut h, who, other, p(6, -2), 15);
            press(&mut h, who, p(7, 0));
            signal(&mut h, who, other, p(6, -2), 15);
            press(&mut h, who, p(6, 2));
            press(&mut h, who, p(6, 2));
            signal(&mut h, who, other, p(6, -2), 0);
            press(&mut h, who, p(7, 0)); // Set high, reset low.
            press(&mut h, who, p(6, 2));
            press(&mut h, who, p(6, 2));
            signal(&mut h, who, other, p(6, -2), 15);
            press(&mut h, who, p(6, 2));
            press(&mut h, who, p(5, 0)); // All clocked inputs low, memory high.
            signal(&mut h, who, other, p(6, -2), 15);
            let before = [memory(&h, p(0, 0)), memory(&h, p(6, 0))];
            settled(&mut h, who);
            let evaluated = h.runtime.core.simulation.circuit().evaluated;
            settled(&mut h, who);
            assert_eq!(h.runtime.core.simulation.circuit().evaluated, evaluated);
            inventory_command(&mut h, who, Intent::Input(Input::default()), true).unwrap();
            inventory_command(&mut h, who, Intent::Save, true).unwrap();
            h.wait(|h| h.peers[who].saved).unwrap();
            let save: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&h.runtime.core.storage.save).unwrap())
                    .unwrap();
            assert_eq!(save["version"], sc_sim::authority::SAVE_VERSION);
            assert!(save.get("electricity").is_none());
            assert!(save["electric_memory"].is_array());
            let (mut h, who, other) = super::gates::reopen(h, who, other, tcp);
            settled(&mut h, who);
            signal(&mut h, who, other, p(0, -2), 13);
            signal(&mut h, who, other, p(6, -2), 15);
            assert_eq!([memory(&h, p(0, 0)), memory(&h, p(6, 0))], before);
            assert!(h.peers[who].material_sounds.is_empty());
            press(&mut h, who, p(1, 0));
            signal(&mut h, who, other, p(0, -2), 15);
            assert_eq!(h.peers[who].you.as_ref().unwrap().inventory, inventory);
            // Normal interaction rotates the component and clears its remembered voltage.
            press(&mut h, who, p(0, 0));
            assert_eq!(value(&h, who, p(0, 0)) >> 14 & 3, 1);
            assert_eq!(memory(&h, p(0, 0)), None);
            reports.push(json!({"survival":survival,"tcp":tcp,"counter_two_face_outputs":true,"signed_zero_overflow":true,"underflow_and_recovery":true,"latch_clock_toggle":true,"saved_version":sc_sim::authority::SAVE_VERSION,"actual_runtime_restart":true,"post_restart_button":true,"rotation_clears_memory":true,"settled_evaluations":0,"inventory_unchanged":true,"post_runtime_state_injection":false}));
        }
    }
    std::fs::write(
        "validation/stateful-electric-authority.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}

#[test]
fn stateful_authority_normal_rotations_mining_placement_support_and_fresh_memory() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            for id in [184, 146] {
                let (mut h, who, other) = setup_with(survival, tcp, |c| {
                    for x in 0..=8 {
                        c.edit(p(x, 0), 0);
                    }
                    c.edit(p(2, 0), id | (17 << 14));
                    c.edit(p(3, 0), 133 | (16 << 14));
                    c.edit(p(4, 0), 139 | (4 << 14));
                    let fixture_id = c.simulation.player_ids().next().unwrap();
                    let mut actor = c.player(fixture_id).unwrap().saved();
                    actor.view.position = [0.5, 65. + sc_world::locomotion::EYE, 0.5];
                    actor.body = Some(sc_world::locomotion::Body::from_eye(Vec3::from_array(
                        actor.view.position,
                    )));
                    actor.view.inventory.remove_slot(0, sc_world::creative::COUNT);
                    assert!(actor.view.inventory.add_slot(0, 162, 1));
                    actor.view.inventory.remove_slot(5, sc_world::creative::COUNT);
                    assert!(actor.view.inventory.add_slot(5, id, 8));
                    c.put_player(actor.view.id, actor);
                    c.simulation.circuit_mut().state.drain_notifications();
                    c.simulation
                        .circuit_mut()
                        .state
                        .persistent
                        .write([2, 65, 0], if id == 184 { 14. / 15. } else { 1. });
                });
                let gate = p(2, 0);
                let lamp = p(4, 0);
                settled(&mut h, who);
                signal(&mut h, who, other, lamp, if id == 184 { 13 } else { 15 });
                for rotation in [2, 3, 0, 1] {
                    drive(
                        &mut h,
                        who,
                        |h| aim(h, who, gate, true, false, 0),
                        |h| value(h, who, gate) >> 14 & 3 == rotation,
                    );
                    settled(&mut h, who);
                    assert_eq!(memory(&h, gate), None);
                }
                signal(&mut h, who, other, lamp, 0);
                drive(
                    &mut h,
                    who,
                    |h| aim(h, who, gate, false, true, 0),
                    |h| value(h, who, gate) == 0,
                );
                assert!(
                    h.runtime
                        .core
                        .simulation
                        .pickables()
                        .any(|p| p.value == id && !p.removed)
                );
                let count = h.peers[who].you.as_ref().unwrap().inventory.slot(5).count;
                drive(
                    &mut h,
                    who,
                    |h| aim(h, who, gate - IVec3::Y, true, false, 5),
                    |h| value(h, who, gate) & 1023 == id,
                );
                assert_eq!(value(&h, who, gate) >> 14 & 31, 17);
                assert_eq!(
                    h.peers[who].you.as_ref().unwrap().inventory.slot(5).count,
                    count - u32::from(survival)
                );
                settled(&mut h, who);
                signal(&mut h, who, other, lamp, 0);
                assert_eq!(memory(&h, gate), None);
                let old: std::collections::BTreeSet<_> = h
                    .runtime
                    .core
                    .simulation
                    .pickables()
                    .map(|p| p.id)
                    .collect();
                drive(
                    &mut h,
                    who,
                    |h| {
                        let mut i =
                            aim_offset(h, who, gate - IVec3::Y, Vec3::new(0.95, 0.9999, 0.95));
                        i.dig = true;
                        i.selected = 0;
                        i
                    },
                    |h| value(h, who, gate) == 0,
                );
                assert!(
                    h.runtime
                        .core
                        .simulation
                        .pickables()
                        .any(|p| p.value == id && !p.removed && !old.contains(&p.id))
                );
                reports.push(json!({"id":id,"survival":survival,"tcp":tcp,"four_rotations_clear_memory":true,"normal_mine_default_drop":true,"normal_placement_eye_orientation":true,"mode_consumption":true,"replacement_starts_empty":true,"support_loss_new_drop":true,"post_runtime_state_injection":false}));
            }
        }
    }
    std::fs::write(
        "validation/stateful-electric-authority-interactions.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
