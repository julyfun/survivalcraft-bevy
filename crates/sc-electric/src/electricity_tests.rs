use super::*;
use serde_json::{Value, json};
fn reference() -> Value {
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("../../../tests/fixtures/electricity24/reference.json.gz")[..],
    )
    .read_to_end(&mut bytes)
    .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}
fn u(v: &Value) -> u32 {
    v.as_u64().unwrap() as u32
}
fn f(v: &Value) -> f32 {
    v.as_f64().unwrap() as f32
}
#[derive(Default)]
struct Terrain {
    cells: BTreeMap<Point, u32>,
    changes: Vec<Point>,
    ready: bool,
}
impl World for Terrain {
    fn value(&self, cell: Point) -> u32 {
        *self.cells.get(&cell).unwrap_or(&0)
    }
    fn loaded(&self, _cell: Point) -> bool {
        self.ready
    }
    fn change(&mut self, cell: Point, value: u32) {
        if self.value(cell) != value {
            self.cells.insert(cell, value);
            self.changes.push(cell)
        }
    }
}
fn notify(state: &mut State, world: &mut Terrain) {
    for p in std::mem::take(&mut world.changes) {
        state.changed(p)
    }
}
fn effects(state: &mut State, world: &mut Terrain) -> Vec<Effect> {
    notify(state, world);
    state.begin_frame(0.05);
    let mut due = VecDeque::new();
    std::iter::from_fn(|| state.next_effect(world, &mut due)).collect()
}

#[test]
fn piston_has_one_input_only_node_for_all_six_faces() {
    let cell = [0, 0, 0];
    let request = |length| Effect::AdjustPiston { cell, length };
    let mut world = Terrain {
        ready: true,
        ..Default::default()
    };
    let mut state = State::default();
    world.change(cell, PISTON);
    assert_eq!(effects(&mut state, &mut world), [request(0)]);
    assert_eq!(state.nodes.len(), 1);
    let id = state.by_face[&CellFace::new(cell, 0)];
    let sides = [
        [0, 0, 1],
        [1, 0, 0],
        [0, 0, -1],
        [-1, 0, 0],
        [0, 1, 0],
        [0, -1, 0],
    ];
    for (face, source) in sides.into_iter().enumerate() {
        let face = face as u8;
        assert_eq!(state.by_face[&CellFace::new(cell, face)], id);
        for port in 0..6 {
            assert_eq!(connector(PISTON, face, port), Some(0));
        }
        world.change(source, set_data(141, 2 * u32::from(face) + 1));
        assert_eq!(effects(&mut state, &mut world), [request(8)]);
        assert_eq!(state.nodes[&id].output(face), 0.);
        world.change(source, 0);
        assert_eq!(effects(&mut state, &mut world), [request(0)]);
    }
    assert_eq!(connector(PISTON, 6, 0), None);
    assert_eq!(connector(PISTON, 0, 6), None);
}

#[test]
fn piston_requests_only_changes_in_maximum_input_length() {
    let cell = [0, 0, 0];
    let request = |length| Effect::AdjustPiston { cell, length };
    let mut world = Terrain {
        ready: true,
        ..Default::default()
    };
    let mut state = State::default();
    world.change(cell, PISTON);
    for level in 0..16u8 {
        world.change([1, 0, 0], set_voltage(138, level.into()));
        let events = effects(&mut state, &mut world);
        if (1..8).contains(&level) {
            assert!(events.is_empty());
        } else {
            assert_eq!(events, [request(level.saturating_sub(7))]);
        }
    }
    world.change([-1, 0, 0], set_voltage(138, 11));
    assert!(effects(&mut state, &mut world).is_empty());
    world.change([1, 0, 0], set_voltage(138, 6));
    assert_eq!(effects(&mut state, &mut world), [request(4)]);
}

#[test]
fn powered_trapdoor_toggles_once_per_rising_edge_and_requires_a_low_input() {
    let mut world = Terrain {
        ready: true,
        ..Default::default()
    };
    let door = [0, 65, 0];
    let source = [0, 65, -1];
    let mount = CellFace::new(door, 4);
    let switch = CellFace::new(source, 4);
    world.cells.insert(door, 84);
    world.cells.insert(source, 141 | (8 << 14));
    let mut state = State::default();
    state.changed(door);
    state.changed(source);
    let run = |state: &mut State, world: &mut Terrain| {
        for _ in 0..4 {
            notify(state, world);
            state.update(world, 0.1);
        }
    };
    run(&mut state, &mut world);
    assert!(
        state.nodes[&state.by_face[&mount]]
            .connections
            .iter()
            .any(|c| c.other == state.by_face[&switch])
    );
    for (power, expected) in [
        (true, 84 | crate::trapdoor::OPEN),
        (false, 84 | crate::trapdoor::OPEN),
        (true, 84),
    ] {
        world.change(source, 141 | ((8 + u32::from(power)) << 14));
        run(&mut state, &mut world);
        assert_eq!(world.value(door), expected);
    }
}

#[test]
fn original_electric_ports_paths_colors_packing_and_clock() {
    let r = reference();
    let t = tables().unwrap();
    let mut queries = 0;
    for row in r["connectors"].as_array().unwrap() {
        let value = u(&row["id"]) | (u(&row["data"]) << 14);
        for mount in 0..6 {
            for face in 0..6 {
                let expect = &row["ports"][mount as usize * 6 + face as usize];
                assert_eq!(
                    connector(value, mount, face),
                    expect.as_u64().map(|v| v as u8),
                    "id {} data {} {mount}/{face}",
                    row["id"],
                    row["data"]
                );
                queries += 1;
            }
        }
        assert_eq!(connection_mask(value), u(&row["mask"]));
        if u(&row["id"]) == 133 {
            for face in 0..6 {
                assert_eq!(
                    connected_wire_faces(value, face),
                    u(&row["connected"][face as usize]) as u8
                )
            }
        }
    }
    assert_eq!(queries, 110592);
    for (i, path) in r["paths"].as_array().unwrap().iter().enumerate() {
        assert_eq!(
            t.paths[i],
            path.as_array()
                .map(|v| std::array::from_fn(|i| v[i].as_i64().unwrap() as i8))
        );
    }
    for mount in 0..6 {
        for face in 0..6 {
            for rotation in 0..4 {
                let original = r["directions"][mount as usize * 6 + face as usize]
                    .as_u64()
                    .map(|v| v as u8);
                assert_eq!(
                    connector_direction(mount, rotation, face),
                    original.map(|d| if d < 4 { (d + rotation) % 4 } else { d })
                );
            }
        }
        for direction in 0..5 {
            assert_eq!(
                connector_face(mount, direction),
                u(&r["faces"][mount as usize * 5 + direction as usize]) as u8
            )
        }
    }
    for row in r["colors"].as_array().unwrap() {
        let value = 133 | (u(&row["next"]) << 14);
        assert_eq!(connection_mask(value), u(&row["mask"]));
    }
    for row in r["voltage_setters"].as_array().unwrap() {
        let id = u(&r["ids"][row["name"].as_str().unwrap()]);
        let value = id | (u(&row["data"]) << 14);
        let result = set_voltage(value, row["requested"].as_i64().unwrap() as u32);
        assert_eq!(result >> 14, u(&row["next"]));
        assert_eq!(u32::from(voltage_level(result)), u(&row["level"]));
    }
    for clock in r["clocks"].as_array().unwrap() {
        let mut state = State::default();
        let mut world = Terrain::default();
        for frame in clock["frames"].as_array().unwrap() {
            state.update(&mut world, f(&clock["dt"]));
            assert_eq!(state.step, u(&frame["step"]) as i32);
            assert_eq!(state.frame_start, u(&frame["frame_start"]) as i32);
            assert_eq!(state.remaining.to_bits(), f(&frame["remaining"]).to_bits());
            assert_eq!(state.simulated, u(&frame["simulated"]) as usize);
        }
    }
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/electricity-table-source-report.json"),serde_json::to_vec_pretty(&json!({"connector_queries":queries,"paths":t.paths.len(),"wire_face_queries":256*6,"color_queries":r["colors"].as_array().unwrap().len(),"voltage_setters":r["voltage_setters"].as_array().unwrap().len(),"clock_frames":r["clocks"].as_array().unwrap().iter().map(|v|v["frames"].as_array().unwrap().len()).sum::<usize>(),"differences":0})).unwrap()).unwrap();
}
#[test]
fn original_button_press_queue_and_pulse() {
    let r = reference();
    for trace in r["buttons"].as_array().unwrap() {
        let cell = [0, 64, 0];
        let cf = CellFace::new(cell, 4);
        let mut world = Terrain::default();
        world.cells.insert(cell, u(&trace["value"]));
        let mut state = State::default();
        state.add(&world, Kind::Button, vec![cf]);
        for frame in trace["frames"].as_array().unwrap() {
            state.step = u(&frame["tick"]) as i32;
            if frame["press"].as_bool().unwrap() {
                state.press(cf);
            }
            state.run_due(&mut world);
            let node = &state.nodes[&state.by_face[&cf]];
            assert_eq!(
                node.voltage.to_bits(),
                f(&frame["voltage"]).to_bits(),
                "{frame}"
            );
            assert_eq!(node.pressed, frame["was_pressed"].as_bool().unwrap());
            let queued: Vec<_> = state.queue.keys().copied().collect();
            let source: Vec<_> = frame["queued"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| u(v) as i32)
                .collect();
            assert_eq!(queued, source, "{frame}");
        }
    }
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/electricity-button-source-report.json"),serde_json::to_vec_pretty(&json!({"levels":r["buttons"].as_array().unwrap().len(),"frames":144,"queue_voltage_and_pressed_differences":0})).unwrap()).unwrap();
}
#[test]
fn original_electric_switch_wire_lamp_cut_color_and_chunk_notification_networks() {
    let r = reference();
    let mut frames = 0;
    let mut quiet = 0;
    for trace in r["networks"].as_array().unwrap() {
        let name = trace["name"].as_str().unwrap();
        let mut state = State::default();
        let mut world = Terrain {
            ready: name != "notification",
            ..Default::default()
        };
        for x in 0..4 {
            world
                .cells
                .insert([x, 65, 0], u(&trace["initial"][x as usize]));
            state.changed([x, 65, 0]);
        }
        for frame in trace["frames"].as_array().unwrap() {
            match frame["action"].as_str() {
                Some("switch") => {
                    let value = world.value([0, 65, 0]);
                    world.change([0, 65, 0], set_data(value, (value >> 14) ^ 1));
                }
                Some("cut") => world.change([2, 65, 0], 0),
                Some("connect") => world.change([2, 65, 0], u(&trace["initial"][1])),
                Some("notify_chunks") => {
                    world.ready = true;
                    state.changed([1, 65, 0]);
                    state.changed([2, 65, 0]);
                }
                None => {}
                other => panic!("Unknown source action {other:?}"),
            }
            notify(&mut state, &mut world);
            state.update(&mut world, f(&trace["dt"]));
            notify(&mut state, &mut world);
            assert_eq!(state.step, u(&frame["step"]) as i32);
            assert_eq!(state.remaining.to_bits(), f(&frame["remaining"]).to_bits());
            for x in 0..4 {
                assert_eq!(
                    world.value([x, 65, 0]),
                    u(&frame["values"][x as usize]),
                    "{name} frame {} cell {x}",
                    frame["frame"]
                )
            }
            assert_eq!(
                state.nodes.len(),
                frame["nodes"].as_array().unwrap().len(),
                "{name} frame {}",
                frame["frame"]
            );
            assert_eq!(
                state
                    .nodes
                    .values()
                    .filter(|n| n.kind == Kind::Wire)
                    .count(),
                u(&frame["wire_domains"]) as usize
            );
            assert_eq!(
                state.simulated,
                u(&frame["simulated"]) as usize,
                "{name} frame {}",
                frame["frame"]
            );
            for source in frame["nodes"].as_array().unwrap() {
                let cells: Vec<_> = source["cells"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| {
                        CellFace::new(
                            [u(&p[0]) as i32, u(&p[1]) as i32, u(&p[2]) as i32],
                            u(&p[3]) as u8,
                        )
                    })
                    .collect();
                let node = &state.nodes[&state.by_face[&cells[0]]];
                assert_eq!(node.connections.len(), u(&source["connections"]) as usize);
                assert_eq!(node.voltage.to_bits(), f(&source["outputs"][0]).to_bits());
                let mut actual = node.cells.clone();
                actual.sort();
                let mut cells = cells;
                cells.sort();
                assert_eq!(actual, cells);
            }
            frames += 1;
            if u(&frame["frame"]) >= 75 {
                assert_eq!(state.simulated, 0);
                quiet += 1
            }
        }
    }
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/electricity-source-report.json"),serde_json::to_vec_pretty(&json!({"network_traces":3,"network_frames":frames,"quiet_frames":quiet,"differences":0,"runtime_connected":false})).unwrap()).unwrap();
}

#[test]
fn counter_drives_all_hex_display_levels_and_resets_at_rollover() {
    let mut t = Terrain {
        ready: true,
        ..Default::default()
    };
    let mut s = State::default();
    let input = [1, 2, 0];
    let display = [0, 3, 0];
    t.change([0, 2, 0], 184);
    t.change(display, set_data(185, 5 << 3));
    for i in 1..=16 {
        for v in [141, set_data(141, 1)] {
            t.change(input, v);
            notify(&mut s, &mut t);
            s.update(&mut t, 0.06);
        }
        assert_eq!(t.value(display) >> 20 & 15, i & 15);
        assert_eq!(t.value(display) >> 17 & 7, 5);
    }
}

#[test]
fn bank_writes_on_low_clock_and_reads_through_an_independent_high_pulse() {
    let mut t = Terrain {
        ready: true,
        ..Default::default()
    };
    let mut s = State::default();
    let p = [0, 1, 0];
    t.change(p, set_data(186, 16));
    t.change([1, 1, 0], set_voltage(138, 5));
    t.change([-1, 1, 0], set_voltage(138, 3));
    t.change([0, 0, 0], set_data(153, 2));
    t.change([0, -1, 0], set_data(141, 11));
    t.change([0, 1, -1], set_data(182, 4));
    for (clock, expected) in [(0, 0), (5, 0), (0, 0), (12, 15)] {
        t.change([0, 1, 1], set_voltage(138, clock));
        notify(&mut s, &mut t);
        s.update(&mut t, 0.06);
        assert_eq!(t.value([0, 1, -1]) >> 20 & 15, expected);
    }
    assert_eq!(s.programs[&p][0x35], 15);
}

#[test]
fn truth_table_decodes_four_inputs_and_outputs_through_the_support() {
    let mut t = Terrain {
        ready: true,
        ..Default::default()
    };
    let mut s = State::default();
    let p = [0, 1, 0];
    t.change(p, set_data(188, 16));
    s.programs.insert(p, (0..16).rev().collect());
    t.change([0, 0, 0], set_data(153, 2));
    t.change([0, -1, 0], set_data(182, 5));
    for address in 0..16 {
        for (bit, pin) in [[0, 1, -1], [1, 1, 0], [0, 1, 1], [-1, 1, 0]]
            .into_iter()
            .enumerate()
        {
            t.change(
                pin,
                set_voltage(138, if address & (1 << bit) == 0 { 7 } else { 8 }),
            );
        }
        notify(&mut s, &mut t);
        s.update(&mut t, 0.06);
        assert_eq!(t.value([0, -1, 0]) >> 20 & 15, 15 - address);
    }
}

#[test]
fn pressure_plate_clicks_once_per_press_and_release_even_when_weight_changes() {
    let mut t = Terrain {
        ready: true,
        ..Default::default()
    };
    let mut state = State::default();
    let cf = CellFace::new([0, 1, 0], 4);
    t.change(cf.cell, set_data(144, 8));
    notify(&mut state, &mut t);
    state.update(&mut t, 0.03);
    for level in [8, 12, 12, 9] {
        state.drive(cf, level, 10);
        state.update(&mut t, 0.04);
    }
    assert!(matches!(
        state.triggers.as_slice(),
        [Trigger::PressurePlate { pressed: true, .. }]
    ));
    state.update(&mut t, 0.1);
    assert!(matches!(
        state.triggers.as_slice(),
        [Trigger::PressurePlate { pressed: true, .. }, Trigger::PressurePlate { pressed: false, .. }]
    ));
}

#[test]
fn clock_splits_time_clockwise_and_sound_defaults_apply_on_rising_edges() {
    let mut t = Terrain {
        ready: true,
        ..Default::default()
    };
    let mut s = State {
        clock_ticks: 0x54321,
        ..Default::default()
    };
    t.change([0, 0, 0], 187);
    t.change([8, 0, 0], set_data(183, 16));
    t.change([8, 0, 1], set_voltage(138, 3));
    notify(&mut s, &mut t);
    s.update(&mut t, 0.1);
    let clock = &s.nodes[&s.by_face[&CellFace::new([0, 0, 0], 0)]];
    for (face, level) in [(4, 1), (1, 2), (5, 3), (3, 4), (2, 5)] {
        assert_eq!(clock.output(face), level as f32 / 15.);
    }
    assert!(matches!(
        &s.triggers[..],
        [Trigger::Sound(_, [0, 2, 15, 3])]
    ));
    t.change([7, 0, 0], set_voltage(138, 5));
    notify(&mut s, &mut t);
    s.update(&mut t, 0.1);
    assert_eq!(s.triggers.len(), 1);
}
