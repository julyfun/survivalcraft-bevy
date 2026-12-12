//! Production input after declared scenes; no live Core/clock/camera mutation.
use super::*;
use serde_json::{Value, json};
use std::sync::OnceLock;
fn reference() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_reader(flate2::read::GzDecoder::new(
            &include_bytes!("../../tests/fixtures/converters24/reference.json.gz")[..],
        ))
        .unwrap()
    })
}
fn p(a: [i32; 3]) -> IVec3 {
    IVec3::from_array(a)
}
const INPUTS: [[i32; 3]; 4] = [[0, 67, 1], [1, 66, 1], [0, 65, 1], [-1, 66, 1]];
const LAMPS: [[i32; 3]; 4] = [[0, 67, -1], [-1, 66, -1], [0, 65, -1], [1, 66, -1]];
fn request(h: &Harness, who: usize, cell: IVec3, use_item: bool, dig: bool, slot: u8) -> Input {
    let Some(target) = observed(h, who, cell) else {
        return Input {
            active: true,
            ..Default::default()
        };
    };
    let word = target.value;
    let face = sc_electric::electricity::mounted_face(word);
    let normals = [
        Vec3::Z,
        Vec3::X,
        Vec3::NEG_Z,
        Vec3::NEG_X,
        Vec3::Y,
        Vec3::NEG_Y,
    ];
    let offset = if matches!(word & 1023, 141 | 139) || sc_electric::signal_converter::supported(word) {
        Vec3::splat(0.5) - normals[usize::from(face)] * 0.475
    } else {
        Vec3::splat(0.5)
    };
    let mut i = aim_offset(h, who, cell, offset);
    i.use_item = use_item;
    i.dig = dig;
    i.selected = slot;
    i
}
#[track_caller]
fn settled(h: &mut Harness, who: usize) {
    let tick = h.runtime.core.tick();
    drive(
        h,
        who,
        |h| request(h, who, p(INPUTS[0]), false, false, 0),
        |h| h.runtime.core.tick() >= tick + 15,
    );
}
fn press(h: &mut Harness, who: usize, cell: IVec3) {
    let i = request(h, who, cell, true, false, 0);
    inventory_command(h, who, Intent::Input(i), true).unwrap();
    settled(h, who);
}
fn source_levels(id: u32, rotation: u32, mask: u32) -> [u8; 4] {
    let r = reference()["networks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["mode"] == "converters" && r["wire_id"] == id && r["rotation"] == rotation)
        .unwrap();
    let frame = r["frames"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| {
            f["frame"].as_u64().unwrap() < 80
                && f["mask"] == mask
                && f["frame"].as_u64().unwrap() % 5 == 4
        })
        .unwrap();
    std::array::from_fn(|i| {
        sc_electric::electricity::intensity(
            frame["values"][r["lamps"][i].as_u64().unwrap() as usize]
                .as_u64()
                .unwrap() as u32,
        )
    })
}
#[track_caller]
fn levels(h: &mut Harness, who: usize, other: usize, expected: [u8; 4]) {
    drive(
        h,
        who,
        |h| request(h, who, p(INPUTS[0]), false, false, 0),
        |h| {
            [who, other].into_iter().all(|peer| {
                LAMPS.into_iter().enumerate().all(|(i, cell)| {
                    observed(h, peer, p(cell))
                        .is_some_and(|t| sc_electric::electricity::intensity(t.value) == expected[i])
                })
            })
        },
    );
}
#[test]
fn converters_authority_all_materials_gray_codes_rotations_and_actual_restarts_local_tcp_modes() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            for id in sc_electric::wire_through::IDS {
                let rotation = u32::from(tcp) + 2 * u32::from(!survival);
                let (mut h, who, other) = setup_with(survival, tcp, |c| {
                    sc_validation::electric_course::prepare_converters(c, u32::from(id)).unwrap();
                    c.edit(p([0, 66, 1]), 180 | (rotation << 14));
                    c.edit(p([0, 66, -1]), 181 | ((8 | rotation) << 14));
                });
                settled(&mut h, who);
                let inventory = h.peers[who].you.as_ref().unwrap().inventory.clone();
                let mut mask = 0;
                for n in 0u32..16 {
                    let next = n ^ (n >> 1);
                    if next != mask {
                        press(
                            &mut h,
                            who,
                            p(INPUTS[(next ^ mask).trailing_zeros() as usize]),
                        );
                    }
                    mask = next;
                    levels(
                        &mut h,
                        who,
                        other,
                        source_levels(u32::from(id), rotation, mask),
                    );
                }
                press(&mut h, who, p(INPUTS[3]));
                levels(&mut h, who, other, [0; 4]);
                for cell in INPUTS {
                    press(&mut h, who, p(cell));
                }
                levels(&mut h, who, other, [15; 4]);
                settled(&mut h, who);
                let evaluated = h.runtime.core.simulation.circuit().evaluated;
                settled(&mut h, who);
                assert_eq!(h.runtime.core.simulation.circuit().evaluated, evaluated);
                inventory_command(&mut h, who, Intent::Input(Input::default()), true).unwrap();
                inventory_command(&mut h, who, Intent::Save, true).unwrap();
                h.wait(|h| h.peers[who].saved).unwrap();
                let saved: Value =
                    serde_json::from_slice(&std::fs::read(&h.runtime.core.storage.save).unwrap())
                        .unwrap();
                assert_eq!(saved["version"], sc_sim::authority::SAVE_VERSION);
                assert!(saved.get("electric_memory").is_none());
                let (mut h, who, other) = super::gates::reopen(h, who, other, tcp);
                settled(&mut h, who);
                levels(&mut h, who, other, [15; 4]);
                assert!(h.peers[who].material_sounds.is_empty());
                for cell in INPUTS {
                    press(&mut h, who, p(cell));
                }
                levels(&mut h, who, other, [0; 4]);
                assert_eq!(h.peers[who].you.as_ref().unwrap().inventory, inventory);
                reports.push(json!({"through":id,"rotation":rotation,"survival":survival,"tcp":tcp,"source_gray_combinations":16,"separate_four_output_faces":true,"settled_evaluations":0,"actual_runtime_restart":true,"post_restart_normal_switches":true,"inventory_unchanged":true,"save_version":sc_sim::authority::SAVE_VERSION,"transient_converter_state_not_saved":true,"post_runtime_state_injection":false}));
            }
        }
    }
    std::fs::write(
        "validation/converters-authority-networks.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
#[test]
fn converter_authority_normal_rotations_mine_place_and_support_local_tcp_modes() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            for id in [180, 181] {
                let gate = p([2, 65, 0]);
                let (mut h, who, _) = setup_with(survival, tcp, |c| {
                    for x in 0..=8 {
                        c.edit(p([x, 65, 0]), 0);
                    }
                    c.edit(gate, id | (17 << 14));
                    let fixture_id = c.simulation.player_ids().next().unwrap();
                    let mut a = c.player(fixture_id).unwrap().saved();
                    a.view.position = [0.5, 65. + sc_world::locomotion::EYE, 0.5];
                    a.body = Some(sc_world::locomotion::Body::from_eye(Vec3::from_array(
                        a.view.position,
                    )));
                    a.view.inventory.remove_slot(0, sc_world::creative::COUNT);
                    assert!(a.view.inventory.add_slot(0, 162, 1));
                    a.view.inventory.remove_slot(5, sc_world::creative::COUNT);
                    assert!(a.view.inventory.add_slot(5, id, 8));
                    c.put_player(a.view.id, a);
                });
                drive(
                    &mut h,
                    who,
                    |h| request(h, who, gate, false, false, 0),
                    |h| observed(h, who, gate).is_some(),
                );
                for rotation in [2, 3, 0, 1] {
                    drive(
                        &mut h,
                        who,
                        |h| request(h, who, gate, true, false, 0),
                        |h| value(h, who, gate) >> 14 & 3 == rotation,
                    );
                }
                drive(
                    &mut h,
                    who,
                    |h| request(h, who, gate, false, true, 0),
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
                reports.push(json!({"id":id,"survival":survival,"tcp":tcp,"four_rotations":true,"normal_mining_default_drop":true,"normal_placement_eye_orientation":true,"mode_consumption":true,"support_loss_new_drop":true,"post_runtime_state_injection":false}));
            }
        }
    }
    std::fs::write(
        "validation/converters-authority-interactions.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
#[test]
fn through_wire_authority_three_eye_axes_all_materials_normal_placement_and_mining() {
    let mut reports = Vec::new();
    for (index, id) in sc_electric::wire_through::IDS.into_iter().enumerate() {
        for axis in 0..3 {
            let survival = (index + axis) % 2 == 0;
            let tcp = (index + axis) % 3 != 0;
            let block = p([2, 65, 0]);
            let (mut h, who, other) = setup_with(survival, tcp, |c| {
                for x in 0..=8 {
                    c.edit(p([x, 65, 0]), 0);
                }
                let fixture_id = c.simulation.player_ids().next().unwrap();
                let mut a = c.player(fixture_id).unwrap().saved();
                a.view.position = match axis {
                    0 => [2.5, 65. + sc_world::locomotion::EYE, 3.5],
                    1 => [0.5, 65. + sc_world::locomotion::EYE, 0.5],
                    _ => [2.5, 65. + sc_world::locomotion::EYE, 1.5],
                };
                a.body = Some(sc_world::locomotion::Body::from_eye(Vec3::from_array(
                    a.view.position,
                )));
                a.view.inventory.remove_slot(0, sc_world::creative::COUNT);
                assert!(a.view.inventory.add_slot(0, 162, 1));
                a.view.inventory.remove_slot(5, sc_world::creative::COUNT);
                assert!(a.view.inventory.add_slot(5, u32::from(id), 8));
                c.put_player(a.view.id, a);
            });
            drive(
                &mut h,
                who,
                |h| aim(h, who, block - IVec3::Y, false, false, 5),
                |h| observed(h, who, block).is_some(),
            );
            let count = h.peers[who].you.as_ref().unwrap().inventory.slot(5).count;
            drive(
                &mut h,
                who,
                |h| aim(h, who, block - IVec3::Y, true, false, 5),
                |h| {
                    [who, other].into_iter().all(|peer| {
                        observed(h, peer, block).is_some_and(|t| t.value & 1023 == u32::from(id))
                    })
                },
            );
            assert_eq!(value(&h, who, block) >> 14, axis as u32);
            assert_eq!(
                h.peers[who].you.as_ref().unwrap().inventory.slot(5).count,
                count - u32::from(survival)
            );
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
                |h| request(h, who, block, false, true, 0),
                |h| value(h, who, block) == 0,
            );
            assert!(
                h.runtime
                    .core
                    .simulation
                    .pickables()
                    .any(|p| p.value == u32::from(id) && !p.removed && !old.contains(&p.id))
            );
            reports.push(json!({"id":id,"axis":axis,"survival":survival,"tcp":tcp,"eye_direction_placement":true,"normal_mining_default_drop":true,"mode_consumption":true,"post_runtime_state_injection":false}));
        }
    }
    std::fs::write(
        "validation/converters-authority-through-placement.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}

#[test]
fn through_wire_authority_signal_three_axes_actual_restart_and_support_collapse() {
    let mut reports = Vec::new();
    for (index, id) in sc_electric::wire_through::IDS.into_iter().enumerate() {
        for axis in 0..3 {
            let survival = (index + axis) % 2 == 0;
            let tcp = (index + axis) % 3 != 0;
            let row = reference()["networks"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["mode"] == "wire" && r["wire_id"] == u32::from(id) && r["axis"] == axis)
                .unwrap();
            let points: Vec<[i32; 3]> = serde_json::from_value(row["points"].clone()).unwrap();
            let source = p(points[1]);
            let lamp = p(points[2]);
            let through = p(points[0]);
            let (mut h, who, other) = setup_with(survival, tcp, |c| {
                for x in -2..=9 {
                    for y in 65..=70 {
                        for z in -2..=3 {
                            c.edit(p([x, y, z]), 0);
                        }
                    }
                }
                for (i, &cell) in points.iter().enumerate() {
                    c.edit(p(cell), row["initial"][i].as_u64().unwrap() as u32);
                }
                if axis == 2 {
                    c.edit(p([2, 67, 2]), 3);
                }
                let fixture_id = c.simulation.player_ids().next().unwrap();
                let mut a = c.player(fixture_id).unwrap().saved();
                a.view.position = match axis {
                    0 => [2.5, 65. + sc_world::locomotion::EYE, 3.5],
                    1 => [3.5, 65. + sc_world::locomotion::EYE, 2.5],
                    _ => [2.5, 68. + sc_world::locomotion::EYE, 2.5],
                };
                a.body = Some(sc_world::locomotion::Body::from_eye(Vec3::from_array(
                    a.view.position,
                )));
                a.view.inventory.remove_slot(0, sc_world::creative::COUNT);
                assert!(a.view.inventory.add_slot(0, 162, 1));
                c.put_player(a.view.id, a);
            });
            let signal = |h: &mut Harness, expected: u8| {
                drive(
                    h,
                    who,
                    |h| request(h, who, source, false, false, 0),
                    |h| {
                        [who, other].into_iter().all(|peer| {
                            observed(h, peer, lamp)
                                .is_some_and(|t| sc_electric::electricity::intensity(t.value) == expected)
                        })
                    },
                );
            };
            signal(&mut h, 0);
            press(&mut h, who, source);
            signal(&mut h, 15);
            press(&mut h, who, source);
            signal(&mut h, 0);
            press(&mut h, who, source);
            signal(&mut h, 15);
            inventory_command(&mut h, who, Intent::Input(Input::default()), true).unwrap();
            inventory_command(&mut h, who, Intent::Save, true).unwrap();
            h.wait(|h| h.peers[who].saved).unwrap();
            let (mut h, who, other) = super::gates::reopen(h, who, other, tcp);
            drive(
                &mut h,
                who,
                |h| request(h, who, source, false, false, 0),
                |h| {
                    [who, other].into_iter().all(|peer| {
                        observed(h, peer, lamp)
                            .is_some_and(|t| sc_electric::electricity::intensity(t.value) == 15)
                    })
                },
            );
            press(&mut h, who, source);
            drive(
                &mut h,
                who,
                |h| request(h, who, source, false, false, 0),
                |h| {
                    [who, other]
                        .into_iter()
                        .all(|peer| sc_electric::electricity::intensity(value(h, peer, lamp)) == 0)
                },
            );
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
                    let mut i = aim_offset(h, who, through, Vec3::splat(0.95));
                    i.dig = true;
                    i.selected = 0;
                    i
                },
                |h| {
                    [through, source, lamp]
                        .into_iter()
                        .all(|p| value(h, who, p) == 0)
                },
            );
            for value in [u32::from(id), 141, 139] {
                assert!(
                    h.runtime
                        .core
                        .simulation
                        .pickables()
                        .any(|p| p.value == value && !p.removed && !old.contains(&p.id))
                );
            }
            reports.push(json!({"id":id,"axis":axis,"survival":survival,"tcp":tcp,"normal_switch_shared_signal":true,"actual_runtime_restart":true,"post_restart_switch":true,"normal_cube_mining_drops_both_supported_devices":true,"three_new_default_drops":true,"post_runtime_state_injection":false}));
        }
    }
    std::fs::write(
        "validation/converters-authority-through-signals.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
