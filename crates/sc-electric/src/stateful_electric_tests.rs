use super::*;
use crate::electricity::{CellFace, State, World};
use serde_json::{Value, json};
fn reference() -> Value {
    serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../../tests/fixtures/stateful-electric24/reference.json.gz")[..],
    ))
    .unwrap()
}
fn u(v: &Value) -> u32 {
    v.as_u64().unwrap() as u32
}
fn f(v: &Value) -> f32 {
    v.as_f64().unwrap() as f32
}
#[test]
fn original_stateful_ports_placement_and_rotation() {
    let r = reference();
    let mut count = 0;
    for row in r["ports"].as_array().unwrap() {
        let value = u(&row["id"]) | (u(&row["data"]) << 14);
        for mount in 0..6 {
            for face in 0..6 {
                assert_eq!(
                    crate::electricity::connector(value, mount, face),
                    row["ports"][usize::from(mount) * 6 + usize::from(face)]
                        .as_u64()
                        .map(|n| n as u8),
                    "{row}"
                );
                count += 1;
            }
        }
    }
    for row in r["placements"].as_array().unwrap() {
        let forward = std::array::from_fn(|i| f(&row["forward"][i]));
        assert_eq!(
            crate::logic_gates::mounted_placement(
                u(&row["item"]),
                u(&row["face"]) as usize,
                forward
            ),
            u(&row["value"])
        );
    }
    for row in r["rotations"].as_array().unwrap() {
        assert_eq!(
            crate::logic_gates::rotate(u(&row["value"])),
            u(&row["next"])
        );
    }
    assert_eq!(count, 18432);
    std::fs::write(
        sc_core::test_fixtures::workspace_path("validation/stateful-electric-source-rules.json"),
        serde_json::to_vec_pretty(
            &json!({"ports":count,"placements":300,"rotations":52,"differences":0}),
        )
        .unwrap(),
    )
    .unwrap();
}

fn bits(v: &Value) -> Option<u32> {
    v.as_i64().map(|v| v as u32)
}
fn decoded(v: &Value) -> Option<f32> {
    bits(v).map(f32::from_bits)
}
#[test]
fn original_stateful_ordered_inputs_edges_priority_clock_and_reload() {
    let r = reference();
    let mut frames = 0;
    for trace in r["traces"].as_array().unwrap() {
        let id = u(&trace["id"]) as u16;
        let data = u(&trace["data"]);
        let mut memory = Memory::new(id, decoded(&trace["initial_bits"]));
        let outputs = |m: &Memory| -> Vec<u32> {
            (0..6)
                .map(|face| {
                    m.output(crate::electricity::connector_direction(
                        (data >> 2) as u8,
                        (data & 3) as u8,
                        face,
                    ))
                    .to_bits()
                })
                .collect()
        };
        let expected = |v: &Value| -> Vec<u32> {
            v.as_array()
                .unwrap()
                .iter()
                .map(|v| bits(v).unwrap())
                .collect()
        };
        assert_eq!(outputs(&memory), expected(&trace["before"]));
        let mut store = crate::electric_memory::Store::default();
        if let Some(v) = decoded(&trace["initial_bits"]) {
            store.write([0, 65, 0], v);
        }
        for frame in trace["frames"].as_array().unwrap() {
            let inputs: Vec<_> = frame["links"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|l| l[2] != 1 && l[3] != 0)
                .filter_map(|l| {
                    crate::electricity::connector_direction(
                        (data >> 2) as u8,
                        (data & 3) as u8,
                        u(&l[0]) as u8,
                    )
                    .map(|d| (d, u(&l[1]) as f32 / 15.))
                })
                .collect();
            let written = memory.advance(&inputs);
            assert_eq!(
                written.is_some(),
                frame["changed"].as_bool().unwrap(),
                "id {id} data {data} frame {}",
                frame["step"]
            );
            if let Some(v) = written {
                store.write([0, 65, 0], v);
            }
            assert_eq!(
                outputs(&memory),
                expected(&frame["outputs"]),
                "id {id} data {data} frame {}",
                frame["step"]
            );
            assert_eq!(
                store.get([0, 65, 0]).map(f32::to_bits),
                bits(&frame["persistent"])
            );
            frames += 1;
        }
        let restored =
            crate::electric_memory::Store::import(trace["saved"].as_str().unwrap()).unwrap();
        let again = Memory::new(id, restored.get([0, 65, 0]));
        assert_eq!(outputs(&again), expected(&trace["reload_outputs"]));
        assert_eq!(
            restored.get([0, 65, 0]).map(f32::to_bits),
            bits(&trace["reload_persistent"])
        );
    }
    assert_eq!(frames, 30720);
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/stateful-electric-source-state.json"), serde_json::to_vec_pretty(&json!({"courses":240,"frames":frames,"ordered_input_float_bits_and_reload_differences":0})).unwrap()).unwrap();
}
#[test]
fn original_electric_memory_slot_reuse_save_limit_load_duplicates_and_signed_zero() {
    use crate::electric_memory::Store;
    let r = reference();
    let mut s = Store::default();
    for i in 0..506 {
        s.write([i, 65, 0], (i % 16) as f32 / 15.);
    }
    for row in r["persistence"].as_array().unwrap() {
        match row["name"].as_str().unwrap() {
            "remove" => {
                for i in [2, 4, 0] {
                    s.remove([i, 65, 0]);
                }
            }
            "reuse" => {
                for i in [700, 701, 702] {
                    s.write([i, 65, 0], 1.);
                }
            }
            "overwrite" => s.write([3, 65, 0], 0.),
            "load" => {
                s = Store::import(row["input"].as_str().unwrap()).unwrap();
                assert_eq!(s.get([0, 65, 0]).map(f32::to_bits), bits(&row["bits"]));
            }
            "full" => {}
            _ => unreachable!(),
        }
        let original = Store::import(row["saved"].as_str().unwrap()).unwrap();
        let pairs = |rows: Vec<([i32; 3], f32)>| {
            rows.into_iter()
                .map(|(p, v)| (p, v.to_bits()))
                .collect::<Vec<_>>()
        };
        assert_eq!(pairs(s.save().unwrap()), pairs(original.all()));
        assert_eq!(s.all().len(), u(&row["count"]) as usize);
    }
    for invalid in [
        "1,2,3",
        "1,65,2,NaN;",
        "1,65,2,inf;",
        "1,65,2,2;",
        "1,-1,2,1;",
        "1000001,65,0,0;",
    ] {
        assert!(Store::import(invalid).is_err());
    }
    let mut counter = Memory::new(184, Some(1.));
    assert_eq!(
        counter.advance(&[(3, 1.)]).unwrap().to_bits(),
        (-0f32).to_bits()
    );
    assert_eq!(counter.output(Some(2)), 1.);
    assert_eq!(Memory::new(184, Some(-0f32)).output(Some(2)), 0.);
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/stateful-electric-source-persistence.json"), serde_json::to_vec_pretty(&json!({"queries":7,"save_limit":501,"signed_zero_preserved":true,"invalid_inputs_rejected":6,"differences":0})).unwrap()).unwrap();
}
#[derive(Default)]
struct Terrain {
    cells: std::collections::BTreeMap<[i32; 3], u32>,
    changes: Vec<[i32; 3]>,
}
impl World for Terrain {
    fn loaded(&self, _: [i32; 3]) -> bool {
        true
    }
    fn value(&self, p: [i32; 3]) -> u32 {
        *self.cells.get(&p).unwrap_or(&0)
    }
    fn change(&mut self, p: [i32; 3], v: u32) {
        if self.value(p) != v {
            self.cells.insert(p, v);
            self.changes.push(p);
        }
    }
}
#[test]
fn original_stateful_full_queued_networks_face_outputs_lifecycle_and_memory() {
    let r = reference();
    let mut frames = 0;
    for (course, trace) in r["networks"].as_array().unwrap().iter().enumerate() {
        let mut s = State::default();
        let mut w = Terrain::default();
        let points: Vec<[i32; 3]> = serde_json::from_value(trace["points"].clone()).unwrap();
        for (i, &p) in points.iter().enumerate() {
            w.cells.insert([p[0], p[1] - 1, p[2]], 3);
            w.cells.insert(p, u(&trace["initial"][i]));
            s.changed(p);
        }
        if let Some(v) = decoded(&trace["seed_bits"]) {
            s.persistent.write([0, 65, 0], v);
        }
        for frame in trace["frames"].as_array().unwrap() {
            for action in frame["actions"].as_array().unwrap() {
                let p: [i32; 3] = serde_json::from_value(action["cell"].clone()).unwrap();
                match action["op"].as_str().unwrap() {
                    "toggle" => {
                        w.cells.insert(p, w.value(p) ^ (1 << 14));
                        s.modified(p);
                    }
                    "write" => {
                        w.cells.insert(p, u(&action["value"]));
                        s.modified(p);
                    }
                    "rotate" => {
                        w.cells.insert(p, crate::logic_gates::rotate(w.value(p)));
                        s.modified(p);
                    }
                    "generated" => s.changed(p),
                    "modified-generated" => {
                        s.modified(p);
                        s.changed(p);
                    }
                    "generated-modified" => {
                        s.changed(p);
                        s.modified(p);
                    }
                    _ => unreachable!(),
                }
            }
            s.update(&mut w, f(&trace["dt"]));
            for p in std::mem::take(&mut w.changes) {
                s.modified(p);
            }
            let ctx = format!("course {course} frame {}", frame["frame"]);
            assert_eq!(s.step, u(&frame["step"]) as i32, "{ctx}");
            assert_eq!(
                s.remaining.to_bits(),
                f(&frame["remaining"]).to_bits(),
                "{ctx}"
            );
            assert_eq!(s.simulated, u(&frame["simulated"]) as usize, "{ctx}");
            assert_eq!(
                s.persistent.get([0, 65, 0]).map(f32::to_bits),
                bits(&frame["persistent"]),
                "{ctx}"
            );
            for (i, &p) in points.iter().enumerate() {
                assert_eq!(w.value(p), u(&frame["values"][i]), "{ctx} point {p:?}");
            }
            assert_eq!(
                s.nodes.len(),
                frame["nodes"].as_array().unwrap().len(),
                "{ctx}"
            );
            for node in frame["nodes"].as_array().unwrap() {
                let cells: Vec<[i32; 4]> = serde_json::from_value(node["cells"].clone()).unwrap();
                let p = cells[0];
                let n = &s.nodes[&s.by_face[&CellFace::new([p[0], p[1], p[2]], p[3] as u8)]];
                assert_eq!(
                    n.connections.len(),
                    u(&node["connections"]) as usize,
                    "{ctx}"
                );
                for face in 0..6 {
                    assert_eq!(
                        n.output(face).to_bits(),
                        bits(&node["outputs"][usize::from(face)]).unwrap(),
                        "{ctx} cells {cells:?} face {face}"
                    );
                }
            }
            frames += 1;
        }
    }
    assert_eq!(frames, 4320);
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/stateful-electric-source-networks.json"),serde_json::to_vec_pretty(&json!({"networks":24,"frames":frames,"float_bits_topology_queues_terrain_and_persistence_differences":0})).unwrap()).unwrap();
}
