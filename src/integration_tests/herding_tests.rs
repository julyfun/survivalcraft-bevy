use sc_world::herding::*;
use bevy::math::{Vec2, Vec3};
use sc_world::{creature_path::DirectPath, navigation::Target};
use serde_json::{Value, json};
fn reference() -> Value {
    serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../tests/fixtures/herding24/reference.json.gz")[..],
    ))
    .unwrap()
}
fn v3(v: &Value) -> Vec3 {
    Vec3::from_array(serde_json::from_value(v.clone()).unwrap())
}
fn v2(v: &Value) -> Vec2 {
    Vec2::from_array(serde_json::from_value(v.clone()).unwrap())
}
fn f(v: &Value) -> f32 {
    v.as_f64().unwrap() as f32
}
fn bits(v: Vec3) -> [u32; 3] {
    v.to_array().map(f32::to_bits)
}
#[test]
fn original_herding_metadata_centers_strict_sphere_alive_names_and_ordered_float_sum() {
    let defs = sc_world::creatures::test_defs().unwrap();
    let r = reference();
    for (name, p) in r["profiles"].as_object().unwrap() {
        let original = &defs.fear[name];
        assert_eq!(original.herd, p["name"].as_str().unwrap());
        assert_eq!(original.herd_range, f(&p["range"]));
        assert_eq!(
            defs.milking[name].herd.as_ref().unwrap().name,
            original.herd
        );
        assert!(defs.navigation.contains_key(name));
    }
    for row in r["centers"].as_array().unwrap() {
        let result = center(
            row["group"].as_str().unwrap(),
            f(&row["range"]),
            v3(&row["position"]),
            row["members"]
                .as_array()
                .unwrap()
                .iter()
                .map(|m| (v3(&m["position"]), f(&m["health"]), m["group"].as_str())),
        );
        assert_eq!(
            result.map(bits),
            (!row["center"].is_null()).then(|| bits(v3(&row["center"]))),
            "{row}"
        );
    }
    assert_eq!(r["centers"].as_array().unwrap().len(), 35);
}
#[test]
fn original_herding_periodic_phases_and_all_five_way_selector_weights() {
    let r = reference();
    let times = [
        -1.,
        -0.0000001,
        0.,
        0.0000001,
        0.03125,
        0.5,
        0.9999999,
        1.,
        1.0000001,
        2.,
        100.,
        100.9999999,
    ];
    for row in r["periodic"].as_array().unwrap() {
        let offset = f64::from(row["phase"].as_u64().unwrap() as f32 / 256.);
        for (i, time) in times.into_iter().enumerate() {
            assert_eq!(
                sc_world::vitals::periodic(time, f(&row["dt"]), 1., offset),
                row["flags"][i].as_bool().unwrap()
            );
        }
    }
    for row in r["selector"].as_array().unwrap() {
        assert_eq!(
            selected::<5>(
                row["alive"].as_bool().unwrap(),
                std::array::from_fn(|i| f(&row["levels"][i]))
            ),
            row["selected"].as_u64().map(|i| i as usize),
            "{row}"
        );
    }
    assert_eq!(r["selector"].as_array().unwrap().len(), 15552);
}
#[test]
fn original_herding_state_path_look_idle_voice_rng_and_stuck_reentry_all_frames() {
    let defs = sc_world::creatures::test_defs().unwrap();
    let r = reference();
    let mut count = 0;
    let mut sounds_count = 0;
    for trace in r["traces"].as_array().unwrap() {
        let seed = trace["seed"].as_u64().unwrap() as u32;
        let mut h = State::new(seed);
        let mut path = DirectPath::default();
        path.set(Target::default());
        let mut actual_order = Vec2::ZERO;
        let mut voice = None;
        let mut audio = sc_world::material_audio::State::new(42, seed + 5);
        for row in trace["frames"].as_array().unwrap() {
            let at = format!("{} / seed{} / frame{}", trace["name"], seed, row["tick"]);
            path.stuck = row["stuck"].as_bool().unwrap();
            if row["clear"] == true {
                path.set(Target::default());
            }
            let center = (!row["center"].is_null()).then(|| v3(&row["center"]));
            let calls = h.update(
                &mut path,
                &Context {
                    active: row["active"].as_bool().unwrap(),
                    periodic: row["periodic"].as_bool().unwrap(),
                    dt: f(&row["dt"]),
                    position: v3(&trace["position"]),
                    look: v2(&row["look_angles"]),
                },
                || center,
            );
            if let Some(order) = h.look_order {
                actual_order = order;
            }
            let time = 100. + row["elapsed"].as_f64().unwrap();
            let mut sounds = Vec::new();
            for _ in 0..calls {
                if let Some((dir, pitch, minimum)) = sc_sim::creature_reactions::select_voice(
                    defs,
                    &mut voice,
                    seed + 4,
                    "Cow_Brown",
                    sc_sim::creature_reactions::VoiceCall::Idle,
                    time,
                ) {
                    let paths = &defs.behavior_directories[&dir];
                    let sound = audio
                        .select_paths(paths, 1., pitch, v3(&trace["position"]), minimum, time)
                        .unwrap()
                        .for_listeners_with_delay(std::iter::once(v3(&trace["position"])), false);
                    sounds.push(json!({"name":sound.name,"volume":sound.volume,"pitch":sound.pitch,"pan":sound.pan}));
                }
            }
            assert_eq!(
                h.phase.map(|p| match p {
                    Phase::Inactive => "Inactive",
                    Phase::Herd => "Herd",
                }),
                row["state"].as_str(),
                "{at}"
            );
            assert_eq!(
                h.importance.to_bits(),
                f(&row["importance"]).to_bits(),
                "{at}"
            );
            assert_eq!(h.random.state(), row["random"].as_u64().unwrap(), "{at}");
            assert_eq!(
                h.look.to_array().map(f32::to_bits),
                v2(&row["look"]).to_array().map(f32::to_bits),
                "{at}"
            );
            assert_eq!(
                actual_order.to_array().map(f32::to_bits),
                v2(&row["look_order"]).to_array().map(f32::to_bits),
                "{at}"
            );
            assert_eq!(
                path.target.point.map(bits),
                (!row["destination"].is_null()).then(|| bits(v3(&row["destination"]))),
                "{at}"
            );
            assert_eq!(
                path.target.speed.to_bits(),
                f(&row["speed"]).to_bits(),
                "{at}"
            );
            assert_eq!(
                path.target.range.to_bits(),
                f(&row["range"]).to_bits(),
                "{at}"
            );
            assert_eq!(
                path.max_positions,
                row["max_positions"].as_u64().unwrap() as usize,
                "{at}"
            );
            assert_eq!(
                path.random_movements,
                row["random_movements"].as_bool().unwrap(),
                "{at}"
            );
            assert_eq!(
                path.target.ignore_height,
                row["ignore"].as_bool().unwrap(),
                "{at}"
            );
            assert_eq!(path.target.ray, row["ray"].as_bool().unwrap(), "{at}");
            assert_eq!(path.changed, row["changed"].as_bool().unwrap(), "{at}");
            assert_eq!(path.next, row["next"].as_f64().unwrap(), "{at}");
            let voice_state = voice.as_ref().map_or_else(
                || sc_core::noise::Random::new(seed + 4).state(),
                |v| v.random.state(),
            );
            assert_eq!(voice_state, row["voice_random"].as_u64().unwrap(), "{at}");
            assert_eq!(
                audio.clips.state(),
                row["clip_random"].as_u64().unwrap(),
                "{at}"
            );
            let last = voice
                .as_ref()
                .filter(|v| v.last >= 100.)
                .map(|v| v.last - 100.);
            assert_eq!(last, row["last_sound_elapsed"].as_f64(), "{at}");
            assert_eq!(
                sounds.len(),
                row["sounds"].as_array().unwrap().len(),
                "{at}"
            );
            for (a, b) in sounds.iter().zip(row["sounds"].as_array().unwrap()) {
                assert_eq!(a["name"], b["name"], "{at}");
                for k in ["volume", "pitch", "pan"] {
                    assert_eq!(f(&a[k]).to_bits(), f(&b[k]).to_bits(), "{at}/{k}");
                }
            }
            sounds_count += sounds.len();
            count += 1;
        }
    }
    assert_eq!(count, 8640);
    std::fs::write("validation/herding-source-report.json",serde_json::to_vec_pretty(&json!({"profiles":41,"center_cases":35,"periodic_flags":3072,"selector_cases":15552,"traces":36,"frames":count,"sounds":sounds_count,"bit_differences":0})).unwrap()).unwrap();
}
#[test]
fn herding_center_queries_are_lazy_and_reload_resets_transient_goals() {
    let mut h = State::new(42);
    let mut path = DirectPath::default();
    let mut queries = 0;
    let mut c = Context {
        active: false,
        periodic: false,
        dt: 1. / 30.,
        position: Vec3::ZERO,
        look: Vec2::ZERO,
    };
    for _ in 0..300 {
        h.update(&mut path, &c, || {
            queries += 1;
            Some(Vec3::X * 25.)
        });
    }
    assert_eq!(queries, 0);
    c.periodic = true;
    h.update(&mut path, &c, || {
        queries += 1;
        Some(Vec3::X * 25.)
    });
    assert_eq!(queries, 1);
    c.active = true;
    c.periodic = false;
    h.update(&mut path, &c, || {
        queries += 1;
        Some(Vec3::X * 25.)
    });
    assert_eq!(queries, 2);
    for _ in 0..300 {
        h.update(&mut path, &c, || {
            queries += 1;
            Some(Vec3::X * 25.)
        });
    }
    assert_eq!(queries, 2);
    let json = serde_json::to_value(&h).unwrap();
    assert_eq!(json.as_object().unwrap().len(), 1);
    let restored: State = serde_json::from_value(json).unwrap();
    assert_eq!(restored.random.state(), h.random.state());
    assert_eq!(restored.phase, None);
    assert_eq!(restored.importance, 0.);
    assert_eq!(restored.look, Vec2::ZERO);
    assert_eq!(restored.look_order, None);
}
