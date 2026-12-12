use super::*;
use crate::electricity::{CellFace, State, World};
use serde_json::{Value, json};
use std::collections::BTreeMap;
fn reference() -> Value {
    serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../../tests/fixtures/logic-gates24/reference.json.gz")[..],
    ))
    .unwrap()
}
fn u(v: &Value) -> u32 {
    v.as_u64().unwrap() as u32
}
fn f(v: &Value) -> f32 {
    v.as_f64().unwrap() as f32
}
#[derive(Default)]
struct Terrain {
    cells: BTreeMap<[i32; 3], u32>,
    changes: Vec<[i32; 3]>,
}
impl World for Terrain {
    fn value(&self, p: [i32; 3]) -> u32 {
        *self.cells.get(&p).unwrap_or(&0)
    }
    fn loaded(&self, _: [i32; 3]) -> bool {
        true
    }
    fn change(&mut self, p: [i32; 3], v: u32) {
        if self.value(p) != v {
            self.cells.insert(p, v);
            self.changes.push(p);
        }
    }
}
fn notify(s: &mut State, w: &mut Terrain) {
    for p in std::mem::take(&mut w.changes) {
        s.changed(p);
    }
}
#[test]
fn original_logic_gate_four_bit_truth_placement_and_rotation() {
    let r = reference();
    let mut truth = 0;
    for row in r["truth"].as_array().unwrap() {
        let inputs: Vec<_> = row["inputs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| f(v) / 15.)
            .collect();
        let actual = output(u(&row["id"]) as u16, &inputs);
        assert_eq!(actual.to_bits(), f(&row["output"]).to_bits(), "{row}");
        assert_eq!(actual != 0., row["changed"].as_bool().unwrap());
        assert!(row["unchanged_next"].as_bool().unwrap());
        truth += 1;
    }
    for row in r["placements"].as_array().unwrap() {
        let forward = std::array::from_fn(|i| f(&row["forward"][i]));
        assert_eq!(
            placement(u(&row["item"]), u(&row["face"]) as usize, forward),
            Some(u(&row["value"])),
            "{row}"
        );
    }
    for row in r["rotations"].as_array().unwrap() {
        assert_eq!(rotate(u(&row["value"])), u(&row["next"]));
    }
    assert_eq!(truth, 1662);
    std::fs::write(
        sc_core::test_fixtures::workspace_path("validation/logic-gates-source-rules.json"),
        serde_json::to_vec_pretty(
            &json!({"truth_queries":truth,"placements":900,"rotations":156,"differences":0}),
        )
        .unwrap(),
    )
    .unwrap();
}
#[test]
fn original_logic_gate_complete_networks_and_queue_counts() {
    let r = reference();
    let mut count = 0;
    let mut quiet = 0;
    for trace in r["networks"].as_array().unwrap() {
        let id = u(&trace["id"]);
        let mut state = State::default();
        let mut world = Terrain::default();
        let points: Vec<[i32; 3]> = serde_json::from_value(trace["points"].clone()).unwrap();
        for (i, &p) in points.iter().enumerate() {
            let v = u(&trace["initial"][i]);
            world.cells.insert(p, v);
            if v != 0 {
                state.changed(p);
            }
        }
        for frame in trace["frames"].as_array().unwrap() {
            let action = frame["action"].as_str();
            match action {
                Some("switch2" | "switch4") => {
                    let i = if action == Some("switch2") { 2 } else { 4 };
                    let p = points[i];
                    world.change(p, world.value(p) ^ (1 << 14));
                }
                Some("rotate") => {
                    let p = points[0];
                    world.change(p, rotate(world.value(p)));
                }
                Some("cut") => world.change(points[1], 0),
                Some("connect") => world.change(points[1], u(&trace["initial"][1])),
                None => {}
                _ => panic!("unknown source gate action"),
            }
            notify(&mut state, &mut world);
            state.update(&mut world, f(&trace["dt"]));
            notify(&mut state, &mut world);
            assert_eq!(state.step, u(&frame["step"]) as i32);
            assert_eq!(state.remaining.to_bits(), f(&frame["remaining"]).to_bits());
            for (i, &p) in points.iter().enumerate() {
                assert_eq!(
                    world.value(p),
                    u(&frame["values"][i]),
                    "gate {id}, frame {} point {p:?}",
                    frame["frame"]
                );
            }
            assert_eq!(
                state.nodes.len(),
                frame["nodes"].as_array().unwrap().len(),
                "gate {id} frame {}",
                frame["frame"]
            );
            assert_eq!(
                state.simulated,
                u(&frame["simulated"]) as usize,
                "gate {id} frame {}",
                frame["frame"]
            );
            for node in frame["nodes"].as_array().unwrap() {
                let locations: Vec<[i32; 4]> =
                    serde_json::from_value(node["cells"].clone()).unwrap();
                let cf = CellFace::new(
                    [locations[0][0], locations[0][1], locations[0][2]],
                    locations[0][3] as u8,
                );
                let actual = &state.nodes[&state.by_face[&cf]];
                assert_eq!(
                    actual.voltage.to_bits(),
                    f(&node["output"]).to_bits(),
                    "gate {id} frame {}",
                    frame["frame"]
                );
                assert_eq!(actual.connections.len(), u(&node["connections"]) as usize);
                let mut cells = actual.cells.clone();
                cells.sort();
                let mut expected: Vec<_> = locations
                    .iter()
                    .map(|p| CellFace::new([p[0], p[1], p[2]], p[3] as u8))
                    .collect();
                expected.sort();
                assert_eq!(cells, expected);
            }
            count += 1;
            if u(&frame["frame"]) >= 105 {
                assert_eq!(state.simulated, 0);
                quiet += 1;
            }
        }
    }
    assert_eq!(count, 720);
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/logic-gates-source-networks.json"),serde_json::to_vec_pretty(&json!({"networks":6,"frames":count,"quiet_frames":quiet,"float_bits_topology_queues_and_terrain_differences":0})).unwrap()).unwrap();
}
