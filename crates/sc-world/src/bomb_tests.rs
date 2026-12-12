use super::*;
use serde_json::{Value, json};
#[test]
fn original_bomb_registration_and_periodic_strict_five_second_expiry_all_120_boundaries() {
    let r: Value = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../../tests/fixtures/bomb24/reference.json.gz")[..],
    ))
    .unwrap();
    let mut explosions = 0;
    for row in r["rows"].as_array().unwrap() {
        let mut p = Projectile {
            id: 1,
            value: row["value"].as_u64().unwrap() as u32,
            position: [-1.1, 65.8, 3.3],
            velocity: [0.; 3],
            rotation: [0.; 3],
            angular: [0.; 3],
            water: false,
            last_noise: 0.,
            creation_time: 100.,
            removed: false,
            no_chunk: false,
            incendiary: false,
            stop: 0,
            trail: None,
            owner: None,
        };
        let is = supported(p.value);
        if is {
            register(&mut p);
        }
        assert_eq!(is as u64, row["registered"].as_u64().unwrap());
        assert_eq!(u64::from(p.stop), row["stop"].as_u64().unwrap());
        let trail = p
            .trail
            .as_ref()
            .map(|t| json!({"size":t.size,"duration":t.duration,"offset":t.offset}));
        let expected = &row["trail"];
        assert_eq!(trail.is_none(), expected.is_null());
        if let Some(a) = trail {
            for k in ["size", "duration"] {
                assert_eq!(
                    (a[k].as_f64().unwrap() as f32).to_bits(),
                    (expected[k].as_f64().unwrap() as f32).to_bits()
                );
            }
            for i in 0..3 {
                assert_eq!(
                    (a["offset"][i].as_f64().unwrap() as f32).to_bits(),
                    (expected["offset"][i].as_f64().unwrap() as f32).to_bits()
                );
            }
        }
        let now = row["time"].as_f64().unwrap();
        let dt = row["dt"].as_f64().unwrap() as f32;
        let removed =
            crate::spread::periodic(now, dt, 0.1) && expired(&p, row["elapsed"].as_f64().unwrap());
        assert_eq!(removed, row["removed"].as_bool().unwrap(), "{row}");
        let queue = row["explosions"].as_array().unwrap();
        assert_eq!(queue.len(), usize::from(removed));
        if removed {
            explosions += 1;
            let props = crate::explosions::properties(p.value);
            assert_eq!(queue[0]["cell"], json!([-2, 65, 3]));
            assert_eq!(
                props.pressure[0],
                queue[0]["pressure"].as_f64().unwrap() as f32
            );
            assert_eq!(props.incendiary, queue[0]["incendiary"].as_bool().unwrap());
            assert_eq!(queue[0]["silent"], false);
        }
    }
    assert_eq!(r["rows"].as_array().unwrap().len(), 120);
    assert!(explosions > 0);
    std::fs::create_dir_all("validation").unwrap();
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/bomb-source-execution.json"),serde_json::to_vec_pretty(&json!({"boundaries":120,"explosions":explosions,"source_registration_expiry_requests_exact":true})).unwrap()).unwrap();
}
