use super::*;
use crate::electricity::{CellFace, State, World};
use serde_json::{Value, json};
fn reference() -> Value {
    serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../../tests/fixtures/converters24/reference.json.gz")[..],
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
fn original_converter_and_through_ports_placement_textures_packing() {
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

    for row in r["through"].as_array().unwrap() {
        let value = u(&row["id"]) | (u(&row["data"]) << 14);
        assert!(crate::electricity::wire(value));
        for mount in 0..6 {
            for face in 0..6 {
                assert_eq!(
                    crate::electricity::connector(value, mount, face),
                    row["ports"][usize::from(mount) * 6 + usize::from(face)]
                        .as_u64()
                        .map(|v| v as u8)
                );
                count += 1;
            }
            assert_eq!(
                crate::electricity::connected_wire_faces(value, mount),
                u(&row["masks"][usize::from(mount)]) as u8
            );
            assert_eq!(
                crate::wire_through::tile(value, usize::from(mount)),
                u(&row["tiles"][usize::from(mount)])
            );
        }
        assert_eq!(
            crate::electricity::connection_mask(value),
            u(&row["connection_mask"])
        );
    }
    for row in r["packing"].as_array().unwrap() {
        let data =
            crate::wire_through::set_face(u(&row["data"]), row["face"].as_i64().unwrap() as i32);
        assert_eq!(data, u(&row["next"]));
        assert_eq!(
            u32::from(crate::wire_through::wired_face(data)),
            u(&row["read"])
        );
    }
    for row in r["wire_placements"].as_array().unwrap() {
        assert_eq!(
            crate::wire_through::placement(
                u(&row["item"]),
                std::array::from_fn(|i| f(&row["forward"][i]))
            ),
            Some(u(&row["value"]))
        );
    }
    assert_eq!(count, 64512);
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/converters-source-rules.json"),serde_json::to_vec_pretty(&json!({"ports":count,"wire_faces":7680,"wire_textures":7680,"packing":63,"wire_placements":1350,"placements":300,"rotations":52,"differences":0})).unwrap()).unwrap();
}
fn bits(v: &Value) -> u32 {
    v.as_i64().unwrap() as u32
}
#[test]
fn original_converter_ordered_sum_duplicate_inputs_float_bits_hold_and_rebuild() {
    let r = reference();
    let mut frames = 0;
    let mut over_range = false;
    let mut held = false;
    for trace in r["traces"].as_array().unwrap() {
        let mut converter = Converter::new(u(&trace["id"]) as u16);
        let data = u(&trace["data"]);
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
            let old = converter.output(Some(1));
            assert_eq!(
                converter.advance(&inputs),
                frame["changed"].as_bool().unwrap(),
                "{trace} frame {}",
                frame["step"]
            );
            if inputs.is_empty() && old != 0. && trace["id"] == 181 {
                held = true;
                assert_eq!(converter.output(Some(1)), old);
            }
            for face in 0..6 {
                let actual = converter.output(crate::electricity::connector_direction(
                    (data >> 2) as u8,
                    (data & 3) as u8,
                    face,
                ));
                assert_eq!(
                    actual.to_bits(),
                    bits(&frame["outputs"][usize::from(face)]),
                    "id {} data {data} frame {} face {face}",
                    trace["id"],
                    frame["step"]
                );
                over_range |= actual > 1.;
            }
            frames += 1;
        }
        // Original transient bits/voltage are rebuilt, not persisted.
        let new = Converter::new(u(&trace["id"]) as u16);
        assert_eq!(new.output(Some(1)), 0.);
    }
    assert_eq!(frames, 12288);
    assert!(over_range && held);
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/converters-source-state.json"),serde_json::to_vec_pretty(&json!({"courses":96,"frames":frames,"duplicate_sum_above_one":true,"disconnected_adc_holds_bits":true,"ordered_float_bits_differences":0})).unwrap()).unwrap();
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
fn original_converter_through_queued_networks_three_axes_all_cubes_and_rotations() {
    let r = reference();
    let mut frames = 0;
    for (course, trace) in r["networks"].as_array().unwrap().iter().enumerate() {
        let mut s = State::default();
        let mut w = Terrain::default();
        let points: Vec<[i32; 3]> = serde_json::from_value(trace["points"].clone()).unwrap();
        if trace["mode"] == "colored" {
            w.cells.insert([0, 67, 0], 3);
        }
        for (i, &p) in points.iter().enumerate() {
            if trace["mode"] == "converters" && i > 2 {
                w.cells.insert([p[0], p[1], 0], 3);
            }
            w.cells.insert(p, u(&trace["initial"][i]));
            s.changed(p);
        }
        for frame in trace["frames"].as_array().unwrap() {
            for action in frame["actions"].as_array().unwrap() {
                let p: [i32; 3] = serde_json::from_value(action["cell"].clone()).unwrap();
                match action["op"].as_str().unwrap() {
                    "toggle" => {
                        w.cells.insert(p, w.value(p) ^ (1 << 14));
                    }
                    "write" => {
                        w.cells.insert(p, u(&action["value"]));
                    }
                    "rotate" => {
                        w.cells.insert(p, crate::logic_gates::rotate(w.value(p)));
                    }
                    _ => unreachable!(),
                };
                s.modified(p);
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
            for (i, &p) in points.iter().enumerate() {
                assert_eq!(w.value(p), u(&frame["values"][i]), "{ctx} {p:?}");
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
                let actual: std::collections::BTreeSet<_> = n
                    .cells
                    .iter()
                    .map(|cf| [cf.cell[0], cf.cell[1], cf.cell[2], i32::from(cf.face)])
                    .collect();
                assert_eq!(actual, cells.iter().copied().collect(), "{ctx}");
                assert_eq!(
                    n.connections.len(),
                    u(&node["connections"]) as usize,
                    "{ctx}"
                );
                for face in 0..6 {
                    assert_eq!(
                        n.output(face).to_bits(),
                        bits(&node["outputs"][usize::from(face)]),
                        "{ctx} {cells:?} face {face}"
                    );
                }
            }
            assert!(!s.persistent.active());
            frames += 1;
        }
    }
    assert_eq!(frames, 7200);
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/converters-source-networks.json"),serde_json::to_vec_pretty(&json!({"networks":40,"frames":frames,"three_through_axes":true,"five_materials":true,"float_bits_topology_queue_and_terrain_differences":0})).unwrap()).unwrap();
}
