//! Six playable gates through ordinary production input, including real restart.
use super::*;
use serde_json::{Value, json};
fn fixture() -> Value {
    serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../tests/fixtures/logic-gates24/reference.json.gz")[..],
    ))
    .unwrap()
}
fn expected(r: &Value, id: u16, a: bool, b: bool) -> f32 {
    let inputs = if id == 140 {
        vec![u8::from(a) * 15]
    } else {
        vec![u8::from(a) * 15, u8::from(b) * 15]
    };
    let row = r["truth"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"].as_u64() == Some(u64::from(id)) && row["inputs"] == json!(inputs))
        .unwrap();
    row["output"].as_f64().unwrap() as f32
}
fn scene(
    survival: bool,
    tcp: bool,
    id: u16,
) -> (Harness, usize, usize, IVec3, IVec3, IVec3, IVec3) {
    let (gate, first, second, lamp) = if id == 140 {
        (
            IVec3::new(2, 65, 0),
            IVec3::new(0, 65, 0),
            IVec3::new(0, 65, 0),
            IVec3::new(3, 65, 0),
        )
    } else {
        (
            IVec3::new(0, 65, 0),
            IVec3::new(0, 65, 2),
            IVec3::new(0, 65, -2),
            IVec3::new(2, 65, 0),
        )
    };
    let (h, who, other) = setup_with(survival, tcp, |c| {
        for x in 0..=8 {
            c.edit(IVec3::new(x, 65, 0), 0);
        }
        if id == 140 {
            for (p, v) in [
                (first, 141 | (8 << 14)),
                (IVec3::new(1, 65, 0), 133 | (16 << 14)),
            ] {
                c.edit(p, v);
            }
        } else {
            for (p, v) in [
                (first, 141 | (8 << 14)),
                (second, 141 | (8 << 14)),
                (IVec3::new(0, 65, 1), 133 | (16 << 14)),
                (IVec3::new(0, 65, -1), 133 | (16 << 14)),
                (IVec3::new(1, 65, 0), 133 | (16 << 14)),
            ] {
                c.edit(p, v);
            }
            let fixture_id = c.simulation.player_ids().next().unwrap();
            let mut actor = c.player(fixture_id).unwrap().saved();
            actor.view.position = [-2.5, 65. + sc_world::locomotion::EYE, 0.5];
            actor.body = Some(sc_world::locomotion::Body::from_eye(Vec3::from_array(
                actor.view.position,
            )));
            c.put_player(actor.view.id, actor);
        }
        c.edit(gate, u32::from(id) | (17 << 14));
        c.edit(lamp, 139 | (4 << 14));
        let fixture_id = c.simulation.player_ids().next().unwrap();
        let mut fixture_player = c.player(fixture_id).unwrap().saved();
        let bag = &mut fixture_player.view.inventory;
        bag.remove_slot(4, 8);
        assert!(bag.add_slot(4, u32::from(id), 8));
        c.put_player(fixture_player.view.id, fixture_player);
    });
    (h, who, other, gate, first, second, lamp)
}
fn switch(h: &mut Harness, who: usize, p: IVec3, on: bool) {
    if value(h, who, p) >> 14 & 1 == u32::from(on) {
        return;
    }
    drive(
        h,
        who,
        |h| aim(h, who, p, true, false, 0),
        |h| value(h, who, p) >> 14 & 1 == u32::from(on),
    );
}
fn rotation(h: &mut Harness, who: usize, p: IVec3, wanted: u32) {
    if value(h, who, p) >> 14 & 3 == wanted {
        return;
    }
    drive(
        h,
        who,
        |h| aim(h, who, p, true, false, 0),
        |h| value(h, who, p) >> 14 & 3 == wanted,
    );
}
fn signal(h: &mut Harness, who: usize, other: usize, gate: IVec3, lamp: IVec3, expected: f32) {
    let intensity = if expected == 1. { 15 } else { 0 };
    drive(
        h,
        who,
        |h| aim(h, who, gate, false, false, 0),
        |h| {
            voltage(h, gate).to_bits() == expected.to_bits()
                && observed(h, who, lamp)
                    .is_some_and(|t| sc_electric::electricity::intensity(t.value) == intensity)
                && observed(h, other, lamp)
                    .is_some_and(|t| sc_electric::electricity::intensity(t.value) == intensity)
        },
    );
}
#[test]
fn logic_gate_authority_all_six_truth_rotation_dig_place_support_local_tcp_modes() {
    let r = fixture();
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            for id in sc_electric::logic_gates::IDS {
                let (mut h, who, other, gate, a, b, lamp) = scene(survival, tcp, id);
                drive(
                    &mut h,
                    who,
                    |h| aim(h, who, gate, false, false, 0),
                    |h| {
                        h.runtime
                            .core
                            .simulation
                            .circuit()
                            .state
                            .by_face
                            .contains_key(&sc_electric::electricity::CellFace::new(gate.to_array(), 4))
                            && observed(h, who, a).is_some()
                            && observed(h, who, b).is_some()
                            && observed(h, who, lamp).is_some()
                    },
                );
                for (av, bv) in [
                    (false, false),
                    (true, false),
                    (true, true),
                    (false, true),
                    (false, false),
                ] {
                    switch(&mut h, who, a, av);
                    if id != 140 {
                        switch(&mut h, who, b, bv);
                    }
                    signal(&mut h, who, other, gate, lamp, expected(&r, id, av, bv));
                }
                let tick = h.runtime.core.tick();
                drive(
                    &mut h,
                    who,
                    |h| aim(h, who, gate, false, false, 0),
                    |h| h.runtime.core.tick() >= tick + 12,
                );
                let before = h.runtime.core.simulation.circuit().evaluated;
                let tick = h.runtime.core.tick();
                drive(
                    &mut h,
                    who,
                    |h| aim(h, who, gate, false, false, 0),
                    |h| h.runtime.core.tick() >= tick + 32,
                );
                assert_eq!(
                    h.runtime.core.simulation.circuit().evaluated,
                    before,
                    "stable gate must not poll"
                );
                for rot in [2, 3, 0, 1] {
                    rotation(&mut h, who, gate, rot);
                }
                signal(
                    &mut h,
                    who,
                    other,
                    gate,
                    lamp,
                    expected(&r, id, false, false),
                );
                drive(
                    &mut h,
                    who,
                    |h| aim(h, who, gate, false, true, 5),
                    |h| value(h, who, gate) & 1023 == 0,
                );
                let floor = gate - IVec3::Y;
                drive(
                    &mut h,
                    who,
                    |h| aim(h, who, floor, false, false, 4),
                    |h| sc_electric::electricity::intensity(value(h, who, lamp)) == 0,
                );
                let count = h.peers[who].you.as_ref().unwrap().inventory.slot(4).count;
                drive(
                    &mut h,
                    who,
                    |h| aim(h, who, floor, true, false, 4),
                    |h| value(h, who, gate) & 1023 == u32::from(id),
                );
                assert_eq!(value(&h, who, gate) >> 16 & 7, 4);
                assert_eq!(
                    value(&h, who, gate) >> 14 & 3,
                    if id == 140 { 0 } else { 1 },
                    "normal placement follows eye forward"
                );
                assert_eq!(
                    h.peers[who].you.as_ref().unwrap().inventory.slot(4).count,
                    count - u32::from(survival)
                );
                rotation(&mut h, who, gate, 1);
                signal(
                    &mut h,
                    who,
                    other,
                    gate,
                    lamp,
                    expected(&r, id, false, false),
                );
                let (front, offset) = if id == 140 {
                    (floor + IVec3::Z, Vec3::new(0.5, 0.8, 0.9999))
                } else {
                    (floor - IVec3::X, Vec3::new(0.001, 0.8, 0.5))
                };
                drive(
                    &mut h,
                    who,
                    |h| aim(h, who, front, false, true, 5),
                    |h| value(h, who, front) & 1023 == 0,
                );
                drive(
                    &mut h,
                    who,
                    |h| {
                        let mut request = aim_offset(h, who, floor, offset);
                        request.dig = true;
                        request.selected = 5;
                        request
                    },
                    |h| value(h, who, floor) & 1023 == 0,
                );
                drive(
                    &mut h,
                    who,
                    |h| aim(h, who, gate, false, false, 0),
                    |h| {
                        value(h, who, gate) & 1023 == 0
                            && sc_electric::electricity::intensity(value(h, who, lamp)) == 0
                    },
                );
                assert!(
                    h.runtime
                        .core
                        .simulation
                        .pickables()
                        .any(|p| p.value & 1023 == u32::from(id) && !p.removed)
                );
                reports.push(json!({"id":id,"survival":survival,"tcp_owner":tcp,"source_truth_shared_lamp":true,"normal_four_rotations":true,"normal_dig_and_replacement":true,"placement_eye_orientation":true,"mode_consumption":true,"normal_support_removal_drops_gate":true,"settled_evaluations":0,"post_runtime_state_injection":false}));
            }
        }
    }
    std::fs::write(
        "validation/logic-gates-authority-report.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
pub(super) fn reopen(h: Harness, who: usize, other: usize, tcp: bool) -> (Harness, usize, usize) {
    let config = h.runtime.core.launch_config();
    let tokens = [h.peers[who].token.clone(), h.peers[other].token.clone()];
    let Harness {
        runtime,
        peers,
        _dir,
    } = h;
    drop(peers);
    drop(runtime);
    let core = Core::open(
        config,
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    assert!(core.simulation.circuit().state.nodes.is_empty());
    let runtime = Runtime::new(
        core,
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
    let who = h.add(tcp, Some(tokens[0].clone())).unwrap();
    let other = h.add(!tcp, Some(tokens[1].clone())).unwrap();
    inventory_command(&mut h, other, Intent::Input(Input::default()), true).unwrap();
    (h, who, other)
}
#[test]
fn logic_gate_authority_actual_restart_preserves_rotation_and_rebuilds_local_tcp_modes() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            let (mut h, who, other, gate, a, _, lamp) = scene(survival, tcp, 143);
            drive(
                &mut h,
                who,
                |h| aim(h, who, gate, false, false, 0),
                |h| observed(h, who, gate).is_some() && observed(h, who, a).is_some(),
            );
            switch(&mut h, who, a, true);
            signal(&mut h, who, other, gate, lamp, 1.);
            rotation(&mut h, who, gate, 2);
            let inventory = h.peers[who].you.as_ref().unwrap().inventory.clone();
            inventory_command(&mut h, who, Intent::Input(Input::default()), true).unwrap();
            inventory_command(&mut h, who, Intent::Save, true).unwrap();
            h.wait(|h| h.peers[who].saved).unwrap();
            let (mut h, who, other) = reopen(h, who, other, tcp);
            drive(
                &mut h,
                who,
                |h| aim(h, who, gate, false, false, 0),
                |h| {
                    observed(h, who, gate).is_some()
                        && h.runtime
                            .core
                            .simulation
                            .circuit()
                            .state
                            .by_face
                            .contains_key(&sc_electric::electricity::CellFace::new(gate.to_array(), 4))
                },
            );
            assert_eq!(value(&h, who, gate) >> 14 & 31, 18);
            assert_eq!(h.peers[who].you.as_ref().unwrap().inventory, inventory);
            assert!(h.peers[who].material_sounds.is_empty());
            for rot in [3, 0, 1] {
                rotation(&mut h, who, gate, rot);
            }
            signal(&mut h, who, other, gate, lamp, 1.);
            reports.push(json!({"survival":survival,"tcp_owner":tcp,"actual_runtime_restart":true,"saved_nondefault_rotation":2,"transient_graph_rebuilt":true,"post_restart_rotations_restore_signal":true,"inventory_preserved":true,"no_old_click_replay":true,"post_runtime_state_injection":false}));
        }
    }
    std::fs::write(
        "validation/logic-gates-restart-report.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
