use super::*;
use serde_json::{Value, json};
use std::sync::OnceLock;
fn reference() -> &'static Value {
    static R: OnceLock<Value> = OnceLock::new();
    R.get_or_init(|| {
        serde_json::from_reader(flate2::read::GzDecoder::new(
            &include_bytes!("../../../tests/fixtures/eggs24/reference.json.gz")[..],
        ))
        .unwrap()
    })
}
#[test]
fn original_6000_projectile_egg_collisions_all_50_types_modes_flags_population_and_rng() {
    let r = reference();
    let mut spawned = 0;
    let mut laid = 0;
    let defs = crate::creatures::test_defs().unwrap();
    for row in r["hits"].as_array().unwrap() {
        let value = row["value"].as_u64().unwrap() as u32;
        let mut random = Random::new(row["seed"].as_u64().unwrap() as u32);
        assert_eq!(random.state(), row["before"].as_u64().unwrap());
        let hit = impact(
            &mut random,
            value,
            row["mode"] == 0,
            row["count"].as_u64().unwrap() as usize,
            defs.egg_types.len(),
        )
        .unwrap();
        assert_eq!(random.state(), row["after"].as_u64().unwrap(), "{row}");
        assert_eq!(row["result"], true);
        let added = row["added"].as_array().unwrap();
        match hit {
            Impact::Spawn { index, yaw } => {
                assert_eq!(added.len(), 1);
                assert_eq!(
                    defs.egg_types[index as usize].template,
                    added[0]["template"].as_str().unwrap()
                );
                assert_eq!(added[0]["position"], row["position"]);
                assert_eq!(added[0]["duration"], 0.25);
                let q = crate::creatures::motion::Rotation::yaw(yaw);
                let expected: [f32; 4] =
                    serde_json::from_value(added[0]["rotation"].clone()).unwrap();
                for (a, b) in q.0.into_iter().zip(expected) {
                    assert!((a - b).abs() < 0.0000002, "{row}: {a} {b}");
                }
                spawned += 1;
                if value >> 14 & 2 != 0 {
                    laid += 1;
                }
            }
            Impact::None | Impact::TooMany => assert!(added.is_empty(), "{row}"),
        }
    }
    assert_eq!(r["hits"].as_array().unwrap().len(), 6000);
    assert_eq!(spawned, 1600);
    assert_eq!(laid, 600);
    std::fs::create_dir_all("validation").unwrap();
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/eggs-impact-source-execution.json"),serde_json::to_vec_pretty(&json!({"hits":6000,"spawned":spawned,"laid_spawns":laid,"random_exact":true,"original_downstream_scope":"Body and Spawn only"})).unwrap()).unwrap();
}
#[test]
fn egg_packing_and_invalid_type_access_follow_original_short_circuits() {
    let defs = crate::creatures::test_defs().unwrap();
    assert_eq!(defs.egg_types.len(), 50);
    assert_eq!(defs.eggs.len(), 9);
    for t in &defs.egg_types {
        let value = laid_value(t.index);
        assert_eq!(value & 1023, 118);
        assert_eq!((value >> 14) & 0xfff0, t.index << 4);
        assert_eq!((value >> 14) & 15, 2);
        assert!(defs.bodies.contains_key(&t.template));
    }
    let invalid = 118 | (4095 << 18);
    let mut r = Random::new(42);
    let before = r.state();
    assert_eq!(
        impact(&mut r, invalid | (1 << 14), false, 0, defs.egg_types.len()),
        Ok(Impact::None)
    );
    assert_eq!(r.state(), before);
    assert_eq!(impact(&mut r, invalid, true, 45, defs.egg_types.len()), Ok(Impact::TooMany));
    assert_eq!(r.state(), before);
    assert!(impact(&mut r, invalid, true, 0, defs.egg_types.len()).is_err());
    assert_eq!(r.state(), before);
}

#[test]
fn eggs_original_all_2016_eight_way_selector_pairs() {
    let r = reference();
    let rows = r["selector"].as_array().unwrap();
    assert_eq!(rows.len(), 2016);
    for row in rows {
        let levels: [f32; 8] = std::array::from_fn(|i| row["levels"][i].as_f64().unwrap() as f32);
        assert_eq!(
            crate::herding::selected(row["alive"].as_bool().unwrap(), levels),
            row["selected"].as_u64().map(|v| v as usize)
        );
    }
}
