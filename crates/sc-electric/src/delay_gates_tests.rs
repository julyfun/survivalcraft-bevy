use super::*;
use crate::electricity::{CellFace, State, World};
use serde_json::{Value, json};
fn reference() -> Value {
    serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../../tests/fixtures/delay-gates24/reference.json.gz")[..],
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
fn original_delay_ports_packing_placement_and_rotation() {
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
    for row in r["setters"].as_array().unwrap() {
        let value = 224 | (u(&row["data"]) << 14);
        let next = set_parameter(value, row["requested"].as_i64().unwrap() as u32);
        assert_eq!(next >> 14, u(&row["next"]));
        assert_eq!(u32::from(parameter(next)), u(&row["delay"]));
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
        sc_core::test_fixtures::workspace_path("validation/delay-gates-source-rules.json"),
        serde_json::to_vec_pretty(
            &json!({"ports":count,"packing":63,"placements":300,"rotations":52,"differences":0}),
        )
        .unwrap(),
    )
    .unwrap();
}
#[test]
fn original_delay_history_bounded_edges_zero_delay_and_predecessor_cache() {
    let r = reference();
    let mut frames = 0;
    let mut max_pending = 0;
    for trace in r["traces"].as_array().unwrap() {
        let mut timing = Timing::new(u(&trace["value"]));
        for frame in trace["frames"].as_array().unwrap() {
            let step = u(&frame["step"]) as i32;
            let delay = timing.delay(step, u(&trace["parameter"]) as usize);
            assert_eq!(delay, u(&frame["delay"]) as i32);
            let old = timing.output;
            let _queued = timing.advance(step, f(&frame["input"]) / 15., delay);
            assert_eq!(
                timing.output.to_bits(),
                f(&frame["output"]).to_bits(),
                "id {} parameter {} step {step}",
                trace["id"],
                trace["parameter"]
            );
            assert_eq!(timing.output != old, frame["changed"].as_bool().unwrap());
            assert_eq!(timing.last_stored.to_bits(), f(&frame["last"]).to_bits());
            let expected: Vec<(i32, f32)> = frame["history"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| (u(&p[0]) as i32, f(&p[1])))
                .collect();
            assert_eq!(
                timing
                    .history
                    .iter()
                    .map(|(&k, &v)| (k, v))
                    .collect::<Vec<_>>(),
                expected
            );
            max_pending = max_pending.max(timing.pending());
            frames += 1;
        }
    }
    for parents in 0..4 {
        let mut timing = Timing::new(145 | (16 << 14));
        for row in r["cache"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| u(&r["initial_parents"]) as usize == parents)
        {
            let step = u(&row["step"]) as i32;
            let count = if step >= 49 { 0 } else { parents };
            assert_eq!(timing.delay(step, count), u(&row["delay"]) as i32);
            assert_eq!(timing.last_calculation, u(&row["last_calculation"]) as i32);
        }
    }
    assert_eq!((frames, max_pending), (14300, 300));
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/delay-gates-source-history.json"),serde_json::to_vec_pretty(&json!({"courses":22,"frames":frames,"cache_queries":40,"max_pending":max_pending,"float_bits_and_history_differences":0})).unwrap()).unwrap();
}
#[derive(Default)]
struct Terrain {
    cells: BTreeMap<[i32; 3], u32>,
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
fn notify(s: &mut State, w: &mut Terrain) {
    for p in std::mem::take(&mut w.changes) {
        s.changed(p);
    }
}
#[test]
fn original_delay_full_queued_networks_direct_chains_and_wire_separation() {
    let r = reference();
    let mut frames = 0;
    for trace in r["networks"].as_array().unwrap() {
        let mut s = State::default();
        let mut w = Terrain::default();
        let points: Vec<[i32; 3]> = serde_json::from_value(trace["points"].clone()).unwrap();
        for (i, &p) in points.iter().enumerate() {
            w.change(p, u(&trace["initial"][i]));
            w.cells.insert([p[0], 64, p[2]], 3);
        }
        for frame in trace["frames"].as_array().unwrap() {
            if frame["action"] == "toggle" {
                let p = points[0];
                w.change(p, w.value(p) ^ (1 << 14));
            }
            notify(&mut s, &mut w);
            s.update(&mut w, f(&trace["dt"]));
            notify(&mut s, &mut w);
            assert_eq!(s.step, u(&frame["step"]) as i32);
            assert_eq!(s.remaining.to_bits(), f(&frame["remaining"]).to_bits());
            assert_eq!(
                s.simulated,
                u(&frame["simulated"]) as usize,
                "id {} count {} gap {} frame {}",
                trace["id"],
                trace["count"],
                trace["gap"],
                frame["frame"]
            );
            for (i, &p) in points.iter().enumerate() {
                assert_eq!(
                    w.value(p),
                    u(&frame["values"][i]),
                    "point {p:?} frame {}",
                    frame["frame"]
                );
            }
            assert_eq!(s.nodes.len(), frame["nodes"].as_array().unwrap().len());
            for node in frame["nodes"].as_array().unwrap() {
                let cells: Vec<[i32; 4]> = serde_json::from_value(node["cells"].clone()).unwrap();
                let p = cells[0];
                let n = &s.nodes[&s.by_face[&CellFace::new([p[0], p[1], p[2]], p[3] as u8)]];
                assert_eq!(n.voltage.to_bits(), f(&node["output"]).to_bits());
                assert_eq!(n.connections.len(), u(&node["connections"]) as usize);
                if let Some(count) = node["history_count"].as_u64() {
                    assert_eq!(n.timing().unwrap().pending(), count as usize);
                }
            }
            frames += 1;
        }
    }
    assert_eq!(frames, 4680);
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/delay-gates-source-networks.json"),serde_json::to_vec_pretty(&json!({"networks":14,"frames":frames,"float_bits_topology_queues_and_terrain_differences":0})).unwrap()).unwrap();
}

#[test]
fn original_adjustable_delay_world_edit_queue_and_circuit_continuation() {
    let r: Value = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../../tests/fixtures/delay-editor24/reference.json.gz")[..],
    ))
    .unwrap();
    let mut frames = 0;
    for row in r["world"].as_array().unwrap() {
        let mut s = State::default();
        let mut w = Terrain::default();
        let dt = f(&row["dt"]);
        for x in 0..5 {
            w.change([x, 65, 0], u(&row["initial"][x as usize]));
            w.cells.insert([x, 64, 0], 3);
        }
        for _ in 0..105 {
            notify(&mut s, &mut w);
            s.update(&mut w, dt);
            notify(&mut s, &mut w);
        }
        assert_eq!(s.step, u(&row["before_step"]) as i32);
        for x in 0..5 {
            assert_eq!(w.value([x, 65, 0]), u(&row["before"][x as usize]));
        }
        let old = w.value([2, 65, 0]);
        let next = if row["cancel"] == true {
            old
        } else {
            set_parameter(old, u(&row["delay"]))
        };
        if next != old {
            w.change([2, 65, 0], next);
            s.queue_cell(CellFace::new([2, 65, 0], 4));
        }
        assert_eq!(w.value([2, 65, 0]), u(&row["edited"]));
        for frame in row["frames"].as_array().unwrap() {
            notify(&mut s, &mut w);
            s.update(&mut w, dt);
            notify(&mut s, &mut w);
            assert_eq!(s.step, u(&frame["step"]) as i32);
            assert_eq!(s.remaining.to_bits(), f(&frame["remaining"]).to_bits());
            assert_eq!(
                s.simulated,
                u(&frame["simulated"]) as usize,
                "initial {} new {} cancel {} frame {}",
                row["initial_delay"],
                row["delay"],
                row["cancel"],
                frame["frame"]
            );
            for x in 0..5 {
                assert_eq!(w.value([x, 65, 0]), u(&frame["values"][x as usize]));
            }
            assert_eq!(s.nodes.len(), frame["nodes"].as_array().unwrap().len());
            for node in frame["nodes"].as_array().unwrap() {
                let cells: Vec<[i32; 4]> = serde_json::from_value(node["cells"].clone()).unwrap();
                let p = cells[0];
                let n = &s.nodes[&s.by_face[&CellFace::new([p[0], p[1], p[2]], p[3] as u8)]];
                assert_eq!(n.voltage.to_bits(), f(&node["output"]).to_bits());
                assert_eq!(n.connections.len(), u(&node["connections"]) as usize);
                if let Some(count) = node["history_count"].as_u64() {
                    assert_eq!(n.timing().unwrap().pending(), count as usize);
                }
            }
            frames += 1;
        }
    }
    assert_eq!(frames, 2400);
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/delay-editor-source-world.json"),serde_json::to_vec_pretty(&json!({"courses":24,"frames":frames,"float_bits_topology_queues_and_terrain_differences":0})).unwrap()).unwrap();
}
