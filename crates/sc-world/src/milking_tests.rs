use super::*;
use serde_json::{Value, json};
pub(super) fn reference() -> Value {
    serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../../tests/fixtures/milking24/reference.json.gz")[..],
    ))
    .unwrap()
}
#[test]
fn original_milk_clock_negative_zero_boundaries_and_serialized_reload() {
    let r = reference();
    assert_eq!(
        serde_json::from_str::<Value>(include_str!("../../../data/milking24.json")).unwrap(),
        r["profiles"]
    );
    let defs = crate::creatures::test_defs().unwrap();
    let mut frames = 0;
    for trace in r["traces"].as_array().unwrap() {
        let udder = defs.milking[trace["template"].as_str().unwrap()]
            .udder
            .as_ref()
            .unwrap();
        let mut s = State {
            last: f64::from_bits(trace["initial_bits"].as_i64().unwrap() as u64),
        };
        for f in trace["frames"].as_array().unwrap() {
            let time = f["time"].as_f64().unwrap();
            assert_eq!(s.ready(udder, time), f["before"].as_bool().unwrap());
            if f["attempt"] == true {
                assert_eq!(s.milk(udder, time), f["success"].as_bool().unwrap());
            }
            assert_eq!(s.ready(udder, time), f["after"].as_bool().unwrap());
            assert_eq!(s.last.to_bits(), f["last_bits"].as_i64().unwrap() as u64);
            s = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
            assert_eq!(s.ready(udder, time), f["reload"].as_bool().unwrap());
            frames += 1;
        }
    }
    assert_eq!(frames, 144);
}
#[test]
fn original_herd_recruitment_target_center_strict_radius_dead_busy_and_empty_name() {
    let r = reference();
    let mut candidates = 0;
    for course in r["herds"].as_array().unwrap() {
        let group = course["group"].as_str().unwrap();
        let target: [f32; 3] = serde_json::from_value(course["target_position"].clone()).unwrap();
        for (c, result) in course["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .zip(course["results"].as_array().unwrap())
        {
            let at: [f32; 3] = serde_json::from_value(c["position"].clone()).unwrap();
            let herd = Herd {
                name: c["group"].as_str().unwrap().into(),
                auto_help: c["auto"].as_bool().unwrap(),
            };
            let yes = recruit(
                group,
                &herd,
                c["has_chase"].as_bool().unwrap(),
                c["busy"].as_bool().unwrap(),
                std::array::from_fn(|i| at[i] - target[i]),
            );
            assert_eq!(yes, result["target"] == "milker", "{course} / {c}");
            if yes {
                assert_eq!(result["range"], 20.);
                assert_eq!(
                    result["time"],
                    if course["milk"] == true { 20. } else { 30. }
                );
                assert_eq!(result["persistent"], course["milk"]);
                assert_eq!(result["importance"], 200.);
            }
            candidates += 1;
        }
    }
    assert_eq!(candidates, 80);
    std::fs::write(
        sc_core::test_fixtures::workspace_path("validation/milking-source-rules.json"),
        serde_json::to_vec_pretty(
            &json!({"profiles":77,"clock_frames":144,"herd_candidates":candidates,"differences":0}),
        )
        .unwrap(),
    )
    .unwrap();
}
