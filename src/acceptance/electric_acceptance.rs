//! Real local/TCP production intents after a declared initial scene.
#[path = "converter_acceptance.rs"]
mod converters;
#[path = "delay_acceptance.rs"]
mod delays;
#[path = "logic_acceptance.rs"]
mod gates;
#[path = "stateful_acceptance.rs"]
mod stateful;
#[path = "voltage_acceptance.rs"]
mod voltage;
use super::*;
fn setup(survival: bool, tcp: bool) -> (Harness, usize, usize) {
    setup_with(survival, tcp, |_| {})
}
fn setup_with(
    survival: bool,
    tcp: bool,
    configure: impl FnOnce(&mut Core),
) -> (Harness, usize, usize) {
    let dir = tempfile::tempdir().unwrap();
    let mut core = Core::open(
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
    for name in ["Electrician", "Observer"] {
        let (id, token) = core.join(name.into(), None).unwrap();
        core.disconnect(id);
        tokens.push(token)
    }
    sc_validation::electric_course::prepare(&mut core).unwrap();
    configure(&mut core);
    core.save().unwrap();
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
        _dir: dir,
    };
    let who = h.add(tcp, Some(tokens[0].clone())).unwrap();
    let other = h.add(!tcp, Some(tokens[1].clone())).unwrap();
    inventory_command(
        &mut h,
        who,
        Intent::Input(Input {
            active: true,
            ..Default::default()
        }),
        true,
    )
    .unwrap();
    inventory_command(&mut h, other, Intent::Input(Input::default()), true).unwrap();
    (h, who, other)
}
fn observed(h: &Harness, who: usize, p: IVec3) -> Option<Target> {
    let chunk = h.peers[who].chunks.get(&key(p))?;
    let index = (p.y + 256 * ((p.x & 15) + 16 * (p.z & 15))) as u32;
    let mut at = 0;
    for (count, value) in sc_world::terrain_wire::decode_chunk(&chunk.data).unwrap().network_runs() {
        if index < at + count {
            return Some(Target {
                cell: p.to_array(),
                value,
                revision: chunk.revision,
            });
        }
        at += count
    }
    None
}
fn value(h: &Harness, who: usize, p: IVec3) -> u32 {
    observed(h, who, p).unwrap().value
}
fn aim(h: &Harness, who: usize, p: IVec3, use_item: bool, dig: bool, slot: u8) -> Input {
    let eye = Vec3::from_array(h.peers[who].you.as_ref().unwrap().position);
    let height = match observed(h, who, p).map(|t| t.value & 1023) {
        Some(133) => 0.025,
        Some(id)
            if sc_electric::logic_gates::supported(id)
                || sc_electric::delay_gates::supported(id)
                || sc_electric::stateful_electric::supported(id) =>
        {
            0.025
        }
        Some(3) => 0.9999,
        _ => 0.1,
    };
    let target = p.as_vec3() + Vec3::new(0.5, height, 0.5);
    let d = target - eye;
    Input {
        active: true,
        yaw: (-d.x).atan2(-d.z),
        pitch: (d.y / d.length()).asin(),
        target: observed(h, who, p),
        use_item,
        dig,
        selected: slot,
        ..Default::default()
    }
}
#[track_caller]
fn drive(
    h: &mut Harness,
    who: usize,
    mut input: impl FnMut(&Harness) -> Input,
    done: impl Fn(&Harness) -> bool,
) {
    for i in 0..2000 {
        if i % 4 == 0 {
            let request = input(h);
            h.peers[who].send(Intent::Input(request)).unwrap();
        }
        h.pump().unwrap();
        if done(h) {
            return;
        }
    }
    let request = input(h);
    let eye = Vec3::from_array(h.peers[who].you.as_ref().unwrap().position);
    let d = Vec3::new(
        -request.yaw.sin() * request.pitch.cos(),
        request.pitch.sin(),
        -request.yaw.cos() * request.pitch.cos(),
    );
    panic!(
        "Electric authority timeout: step {} nodes {} input {:?} replica inventory {:?} ray {:?} wire {} lamp {}",
        h.runtime.core.simulation.circuit().state.step,
        h.runtime.core.simulation.circuit().state.nodes.len(),
        request,
        h.peers[who].you.as_ref().unwrap().inventory,
        h.runtime
            .core
            .simulation
            .terrain()
            .ray_hit(eye, d)
            .map(|r| (r.cell, r.face, r.box_index)),
        h.runtime
            .core
            .simulation
            .terrain()
            .value(IVec3::new(2, 65, 0)),
        h.runtime
            .core
            .simulation
            .terrain()
            .value(IVec3::new(3, 65, 0))
    )
}
fn use_at(h: &mut Harness, who: usize, p: IVec3) {
    let input = aim(h, who, p, true, false, 0);
    inventory_command(h, who, Intent::Input(input), true).unwrap();
}
fn aim_offset(h: &Harness, who: usize, p: IVec3, offset: Vec3) -> Input {
    let mut input = aim(h, who, p, false, false, 0);
    let eye = Vec3::from_array(h.peers[who].you.as_ref().unwrap().position);
    let d = p.as_vec3() + offset - eye;
    input.yaw = (-d.x).atan2(-d.z);
    input.pitch = (d.y / d.length()).asin();
    input
}
fn voltage(h: &Harness, p: IVec3) -> f32 {
    let state = &h.runtime.core.simulation.circuit().state;
    state
        .by_face
        .get(&sc_electric::electricity::CellFace::new(p.to_array(), 4))
        .and_then(|id| state.nodes.get(id))
        .map_or(0., |n| n.voltage)
}
fn move_initial(core: &mut Core, x: f32) {
    let fixture_id = core.simulation.player_ids().next().unwrap();
    let mut actor = core.player(fixture_id).unwrap().saved();
    actor.view.position[0] = x;
    actor.body = Some(sc_world::locomotion::Body::from_eye(Vec3::from_array(
        actor.view.position,
    )));
    core.put_player(actor.view.id, actor);
}
#[test]
fn electric_authority_button_pulse_and_thrown_item_local_tcp() {
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let (mut h, who, other) = setup_with(true, tcp, |c| move_initial(c, 6.5));
        let button = IVec3::new(6, 65, 0);
        drive(
            &mut h,
            who,
            |h| aim(h, who, button, false, false, 0),
            |h| h.runtime.core.simulation.circuit().state.nodes.len() >= 6,
        );
        use_at(&mut h, who, button);
        drive(
            &mut h,
            who,
            |h| aim(h, who, button, false, false, 0),
            |h| voltage(h, button) == 1.,
        );
        let first = h.runtime.core.simulation.circuit().state.step;
        use_at(&mut h, who, button);
        drive(
            &mut h,
            who,
            |h| aim(h, who, button, false, false, 0),
            |h| voltage(h, button) == 0.,
        );
        assert!(
            h.runtime.core.simulation.circuit().state.step <= first + 13,
            "Repeated use must not extend the pulse"
        );
        let tick = h.runtime.core.tick();
        drive(
            &mut h,
            who,
            |h| aim(h, who, button, false, false, 0),
            |h| h.runtime.core.tick() >= tick + 8,
        );
        let sound_count = h.peers[other]
            .material_sounds
            .iter()
            .filter(|s| s.name == "Audio/Click")
            .count();
        assert_eq!(sound_count, 1);
        let expected = h.peers[who].you.as_ref().unwrap().inventory.slot(10);
        let eye = Vec3::from_array(h.peers[who].you.as_ref().unwrap().position);
        let direction = (button.as_vec3() + Vec3::new(0.5, 0.12, 0.5) - eye)
            .normalize()
            .to_array();
        inventory_command(
            &mut h,
            who,
            Intent::WorldDrop {
                inventory: WorldDropSource::Bag,
                slot: 10,
                expected,
                single: true,
                direction,
            },
            true,
        )
        .unwrap();
        drive(
            &mut h,
            who,
            |h| aim(h, who, button, false, false, 0),
            |h| {
                h.peers[other]
                    .material_sounds
                    .iter()
                    .filter(|s| s.name == "Audio/Click")
                    .count()
                    > sound_count
            },
        );
        assert_eq!(
            h.peers[who].you.as_ref().unwrap().inventory.slot(10).count,
            expected.count - 1
        );
        reports.push(serde_json::json!({"tcp":tcp,"ordinary_use_pulse":true,"repeat_does_not_extend":true,"ordinary_world_drop_hits_button":true,"observer_hears_both_clicks":true,"post_runtime_state_injection":false}));
    }
    std::fs::write(
        "validation/electricity-button-report.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
#[test]
fn electric_authority_wire_cut_place_and_support_local_tcp_modes() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            let (mut h, who, other) = setup_with(survival, tcp, |c| move_initial(c, 1.5));
            let switch = IVec3::new(0, 65, 0);
            let wire = IVec3::new(2, 65, 0);
            let lamp = IVec3::new(3, 65, 0);
            let floor = wire - IVec3::Y;
            drive(
                &mut h,
                who,
                |h| aim(h, who, switch, false, false, 0),
                |h| h.runtime.core.simulation.circuit().state.nodes.len() >= 6,
            );
            use_at(&mut h, who, switch);
            drive(
                &mut h,
                who,
                |h| aim(h, who, switch, false, false, 0),
                |h| sc_electric::electricity::intensity(value(h, who, lamp)) == 15,
            );
            drive(
                &mut h,
                who,
                |h| aim(h, who, wire, false, true, 5),
                |h| value(h, who, wire) & 1023 == 0,
            );
            drive(
                &mut h,
                who,
                |h| aim(h, who, floor, false, false, 0),
                |h| {
                    sc_electric::electricity::intensity(value(h, who, lamp)) == 0
                        && sc_electric::electricity::intensity(value(h, other, lamp)) == 0
                },
            );
            let before = h.peers[who].you.as_ref().unwrap().inventory.slot(0);
            drive(
                &mut h,
                who,
                |h| aim(h, who, floor, true, false, 0),
                |h| {
                    value(h, who, wire) & 1023 == 133
                        && sc_electric::electricity::intensity(value(h, who, lamp)) == 15
                },
            );
            let after = h.peers[who].you.as_ref().unwrap().inventory.slot(0);
            assert_eq!(after.count, before.count - u32::from(survival));
            assert_eq!(value(&h, who, wire) >> 14 & 63, 16);
            // Open the adjacent floor first so its side can be reached without
            // mining through the wire's complete mounting-face collision box.
            let front = floor + IVec3::Z;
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
                    let mut input = aim(h, who, floor, false, true, 5);
                    let eye = Vec3::from_array(h.peers[who].you.as_ref().unwrap().position);
                    let d = floor.as_vec3() + Vec3::new(0.5, 0.8, 0.9999) - eye;
                    input.yaw = (-d.x).atan2(-d.z);
                    input.pitch = (d.y / d.length()).asin();
                    input
                },
                |h| value(h, who, floor) & 1023 == 0,
            );
            drive(
                &mut h,
                who,
                |h| aim(h, who, floor, false, false, 0),
                |h| {
                    value(h, who, wire) & 1023 == 0
                        && sc_electric::electricity::intensity(value(h, who, lamp)) == 0
                },
            );
            reports.push(serde_json::json!({"survival":survival,"tcp":tcp,"normal_dig_cuts_circuit":true,"normal_place_reconnects":true,"consumption_matches_mode":true,"support_removal_detaches_wire":true,"shared_lamp":true,"post_runtime_state_injection":false}));
        }
    }
    std::fs::write(
        "validation/electricity-wire-report.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
#[test]
fn electric_authority_battery_four_bit_or_local_tcp() {
    let mut reports = Vec::new();
    for tcp in [false, true] {
        let (mut h, who, _) = setup_with(true, tcp, |c| {
            move_initial(c, 1.5);
            c.edit(
                IVec3::new(0, 65, 0),
                sc_electric::electricity::set_voltage(138, 5),
            );
            c.edit(
                IVec3::new(3, 65, 0),
                sc_electric::electricity::set_voltage(138, 10),
            );
            // A battery's complete packed voltage is an ordinary held item.
            let fixture_id = c.simulation.player_ids().next().unwrap();
            let mut fixture_player = c.player(fixture_id).unwrap().saved();
            let bag = &mut fixture_player.view.inventory;
            bag.remove_slot(4, 8);
            assert!(bag.add_slot(4, sc_electric::electricity::set_voltage(138, 10), 8));
            c.put_player(fixture_player.view.id, fixture_player);
        });
        let right = IVec3::new(3, 65, 0);
        let wire = IVec3::new(2, 65, 0);
        drive(
            &mut h,
            who,
            |h| aim(h, who, right, false, false, 5),
            |h| voltage(h, wire) == 1.,
        );
        drive(
            &mut h,
            who,
            |h| aim(h, who, right, false, true, 5),
            |h| value(h, who, right) & 1023 == 0,
        );
        drive(
            &mut h,
            who,
            |h| aim(h, who, right - IVec3::Y, false, false, 4),
            |h| voltage(h, wire) == 5. / 15.,
        );
        drive(
            &mut h,
            who,
            |h| aim(h, who, right - IVec3::Y, true, false, 4),
            |h| value(h, who, right) & 1023 == 138 && voltage(h, wire) == 1.,
        );
        assert_eq!(value(&h, who, right) >> 14 & 15, 5);
        let floor = right - IVec3::Y;
        let front = floor + IVec3::Z;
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
                let mut input = aim_offset(h, who, floor, Vec3::new(0.5, 0.8, 0.9999));
                input.dig = true;
                input.selected = 5;
                input
            },
            |h| value(h, who, floor) & 1023 == 0,
        );
        drive(
            &mut h,
            who,
            |h| aim(h, who, floor, false, false, 0),
            |h| value(h, who, right) & 1023 == 0 && voltage(h, wire) == 5. / 15.,
        );
        reports.push(serde_json::json!({"tcp":tcp,"bitwise_or_5_and_10_is_15":true,"normal_dig_removes_source":true,"normal_place_preserves_battery_voltage":true,"normal_support_removal_drops_battery":true,"post_runtime_state_injection":false}));
    }
    std::fs::write(
        "validation/electricity-battery-report.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
#[test]
fn electric_authority_wire_face_merge_partial_dig_local_tcp_modes() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            let wire = IVec3::new(0, 65, 5);
            let backing = wire + IVec3::Z;
            let (mut h, who, _) = setup_with(survival, tcp, |c| {
                c.edit(backing, 3);
                c.edit(wire, 133 | (16 << 14));
            });
            drive(
                &mut h,
                who,
                |h| aim(h, who, backing, false, false, 0),
                |h| observed(h, who, wire).is_some(),
            );
            let before = h.peers[who].you.as_ref().unwrap().inventory.slot(0).count;
            let mut side = aim_offset(&h, who, backing, Vec3::new(0.5, 0.4, 0.001));
            side.use_item = true;
            inventory_command(&mut h, who, Intent::Input(side), true).unwrap();
            drive(
                &mut h,
                who,
                |h| aim(h, who, backing, false, false, 0),
                |h| value(h, who, wire) >> 14 & 63 == 20,
            );
            assert_eq!(
                h.peers[who].you.as_ref().unwrap().inventory.slot(0).count,
                before - u32::from(survival)
            );
            drive(
                &mut h,
                who,
                |h| aim(h, who, wire, false, true, 5),
                |h| value(h, who, wire) >> 14 & 63 == 4,
            );
            let tick = h.runtime.core.tick();
            drive(
                &mut h,
                who,
                |h| aim(h, who, wire, false, false, 0),
                |h| h.runtime.core.tick() > tick + 3,
            );
            assert_eq!(
                value(&h, who, wire) >> 14 & 63,
                4,
                "Digging the floor face retains the wall face"
            );
            assert!(
                h.runtime
                    .core
                    .simulation
                    .pickables()
                    .any(|p| p.value & 1023 == 133 && p.count == 1 && !p.removed)
            );
            reports.push(serde_json::json!({"survival":survival,"tcp":tcp,"normal_place_merges_faces":true,"normal_dig_removes_hit_face_only":true,"one_wire_dropped":true,"post_runtime_state_injection":false}));
        }
    }
    std::fs::write(
        "validation/electricity-partial-wire-report.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
#[test]
fn electric_authority_switch_replication_quiet_save_reload_local_tcp_modes() {
    let mut reports = Vec::new();
    for survival in [true, false] {
        for tcp in [false, true] {
            let (mut h, who, other) = setup(survival, tcp);
            let switch = IVec3::new(0, 65, 0);
            let lamp = IVec3::new(3, 65, 0);
            drive(
                &mut h,
                who,
                |h| aim(h, who, switch, false, false, 0),
                |h| {
                    observed(h, who, lamp).is_some()
                        && h.runtime.core.simulation.circuit().state.nodes.len() >= 5
                },
            );
            use_at(&mut h, who, switch);
            drive(
                &mut h,
                who,
                |h| aim(h, who, switch, false, false, 0),
                |h| {
                    sc_electric::electricity::intensity(value(h, who, lamp)) == 15
                        && observed(h, other, lamp)
                            .is_some_and(|t| sc_electric::electricity::intensity(t.value) == 15)
                },
            );
            assert_eq!((value(&h, who, switch) >> 14) & 1, 1);
            let before = h.peers[who].you.as_ref().unwrap().inventory.clone();
            let tick = h.runtime.core.tick();
            drive(
                &mut h,
                who,
                |h| aim(h, who, switch, false, false, 0),
                |h| h.runtime.core.tick() >= tick + 20,
            );
            let evaluated = h.runtime.core.simulation.circuit().evaluated;
            let step = h.runtime.core.simulation.circuit().state.step;
            let tick = h.runtime.core.tick();
            drive(
                &mut h,
                who,
                |h| aim(h, who, switch, false, false, 0),
                |h| h.runtime.core.tick() >= tick + 80,
            );
            assert_eq!(
                h.runtime.core.simulation.circuit().evaluated,
                evaluated,
                "Settled network must not poll its nodes"
            );
            assert!(h.runtime.core.simulation.circuit().state.step > step + 200);
            assert_eq!(h.peers[who].you.as_ref().unwrap().inventory, before);
            use_at(&mut h, who, switch);
            drive(
                &mut h,
                who,
                |h| aim(h, who, switch, false, false, 0),
                |h| {
                    sc_electric::electricity::intensity(value(h, who, lamp)) == 0
                        && observed(h, other, lamp)
                            .is_some_and(|t| sc_electric::electricity::intensity(t.value) == 0)
                },
            );
            use_at(&mut h, who, switch);
            drive(
                &mut h,
                who,
                |h| aim(h, who, switch, false, false, 0),
                |h| sc_electric::electricity::intensity(value(h, who, lamp)) == 15,
            );
            inventory_command(&mut h, who, Intent::Input(Input::default()), true).unwrap();
            inventory_command(&mut h, who, Intent::Save, true).unwrap();
            h.wait(|h| h.peers[who].saved).unwrap();
            let saved = h.runtime.core.launch_config();
            let ids = [h.peers[who].id, h.peers[other].id];
            let tokens = [h.peers[who].token.clone(), h.peers[other].token.clone()];
            assert!(
                h.peers[who]
                    .material_sounds
                    .iter()
                    .any(|s| s.name == "Audio/Click")
            );
            assert!(
                h.peers[other]
                    .material_sounds
                    .iter()
                    .any(|s| s.name == "Audio/Click")
            );
            let Harness {
                runtime,
                peers,
                _dir,
            } = h;
            drop(peers);
            drop(runtime);
            let loaded = Core::open(
                saved,
                Catalog::load(std::path::Path::new("assets")).unwrap(),
            )
            .unwrap();
            assert!(loaded.simulation.circuit().state.nodes.is_empty());
            assert_eq!(
                sc_electric::electricity::intensity(loaded.simulation.terrain().value(lamp)),
                15
            );
            assert_eq!(*loaded.player(ids[0]).unwrap().view.inventory, before);
            let runtime = Runtime::new(
                loaded,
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
            drive(
                &mut h,
                who,
                |h| aim(h, who, switch, false, false, 0),
                |h| {
                    h.runtime.core.simulation.circuit().state.nodes.len() >= 5
                        && observed(h, who, lamp).is_some()
                },
            );
            assert_eq!(sc_electric::electricity::intensity(value(&h, who, lamp)), 15);
            assert!(h.peers[who].material_sounds.is_empty());
            reports.push(serde_json::json!({"survival":survival,"tcp_owner":tcp,"normal_use_switch_on_off":true,"shared_lamp_and_click":true,"settled_evaluations":0,"inventory_unchanged":true,"actual_runtime_restart":true,"saved_terrain_and_new_transient_graph":true,"no_click_replay":true,"post_runtime_state_injection":false}));
        }
    }
    std::fs::write(
        "validation/electricity-authority-report.json",
        serde_json::to_vec_pretty(&reports).unwrap(),
    )
    .unwrap();
}
