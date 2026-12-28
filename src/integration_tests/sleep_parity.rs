//! Dependency-controlled sleep fixture replay; not a full-game scheduler replay.
use sc_core::noise::Random;
use sc_world::sleep::{self, Context, Effect, Fatigue, FatigueContext, Message, Notice, State, Statistics};
use serde_json::Value;

fn source() -> Value {
    serde_json::from_reader(flate2::read::GzDecoder::new(
        include_bytes!("../../tests/fixtures/sleep24/reference.json.gz").as_slice(),
    ))
    .unwrap()
}
fn f(v: &Value) -> f32 {
    v.as_f64().unwrap() as f32
}
fn d(v: &Value) -> f64 {
    v.as_f64().unwrap()
}
fn b(v: &Value) -> bool {
    v.as_bool().unwrap()
}
fn a(v: &Value) -> [f32; 3] {
    std::array::from_fn(|i| f(&v[i]))
}
fn float(actual: f32, expected: &Value, name: &str) {
    assert_eq!(
        actual.to_bits(),
        f(expected).to_bits(),
        "{name}: {actual} != {expected}"
    );
}
fn text(m: Message) -> &'static str {
    match m {
        Message::Sleep => "Zzz...",
        Message::Faint => "Aaa...",
        Message::Wake => "Tap to wake up early",
        Message::Unconscious => "You fell unconscious from lack of sleep",
    }
}
fn notice(n: Notice) -> &'static str {
    match n {
        Notice::DryLand => "You must be on dry land",
        Notice::Uncomfortable => "Too uncomfortable to sleep",
        Notice::NotTired => "You are not tired enough",
        Notice::TooWet => "You are too wet",
        Notice::Shelter => "You need a better shelter",
        Notice::Faint => "You will faint, go to sleep!",
        Notice::Falling => "You are falling over, sleep",
        Notice::VeryTired => "You are very tired, sleep",
        Notice::Tired => "You are tired, take a nap",
        Notice::Exhausted => "Can't go no more",
        Notice::WetWake => "Brrr, wet!",
        Notice::EarlyWake => "Ehh... what time is it?",
    }
}
fn snapshot(state: &State, fatigue: &Fatigue, stats: &Statistics, spawn: [f32; 3], v: &Value) {
    float(fatigue.rest, &v["rest"], "rest");
    float(fatigue.last, &v["last_rest"], "last rest");
    assert_eq!(serde_json::to_value(state.start).unwrap(), v["start"]);
    assert_eq!(state.manual, b(&v["manual"]));
    assert_eq!(state.sleeping(), b(&v["sleeping"]));
    for (value, key) in [
        (state.factor, "factor"),
        (state.min_wetness, "min_wetness"),
        (state.message_factor, "message_factor"),
        (fatigue.blackout, "blackout"),
        (fatigue.blackout_duration, "blackout_duration"),
    ] {
        float(value, &v[key], key);
    }
    assert_eq!(spawn, a(&v["spawn"]));
    assert_eq!(stats.went, v["went"].as_u64().unwrap());
    assert_eq!(stats.slept, d(&v["slept"]));
    let pending = v["pending"].as_array().unwrap();
    assert_eq!(state.pending.len(), pending.len());
    for (ours, original) in state.pending.iter().zip(pending) {
        assert_eq!(ours.at, d(&original["at"]));
    }
}
#[test]
fn sleep_fatigue_replays_reference_fixture() {
    let source = source();
    assert_eq!(source["format"], "SLEEP24/1");
    let mut frame_count = 0;
    let mut voice_count = 0;
    let mut notice_count = 0;
    for trace in source["traces"].as_array().unwrap() {
        let name = trace["name"].as_str().unwrap();
        let initial = &trace["initial"];
        let mut state = State::default();
        let mut stats = Statistics::default();
        if b(&initial["sleeping"]) {
            state.sleep(d(&initial["start"]), b(&initial["manual"]), &mut stats);
        }
        let mut fatigue = Fatigue::new(f(&initial["rest"]));
        fatigue.last_attack = trace["last_attack"].as_f64();
        let mut random = Random::new(42);
        let mut voice = Random::new(42);
        let mut clips = Random::new(42);
        let mut last_voice = d(&initial["moan_time"]);
        let mut spawn = [-1., 22., -3.];
        let position = [0.5, 65., 0.5];
        snapshot(&state, &fatigue, &stats, spawn, initial);
        for (index, frame) in trace["frames"].as_array().unwrap().iter().enumerate() {
            let context = format!("{name} frame {}", index + 1);
            let time = d(&frame["time"]);
            let dt = f(&frame["dt"]);
            let mut effects = state.delayed(time);
            if b(&frame["repeat"]) {
                state.sleep(d(&frame["age"]), false, &mut stats);
            }
            if b(&frame["wake"]) {
                state.wake(position, &mut spawn);
            }
            if b(&frame["attack"]) {
                // This fixture exercises the attack-wake callback registered on load.
                // Separate fatigue-suppression load hook is not installed.
                state.attacked(fatigue.rest, position, &mut spawn);
            }
            let (mut overlay, fatigue_effects) = fatigue.update(
                &mut state,
                &mut random,
                &mut stats,
                &FatigueContext {
                    time,
                    dt,
                    age: d(&frame["age"]),
                    creative: trace["mode"] == 0,
                    mechanics: b(&trace["mechanics"]),
                    immersion: f(&trace["immersion"]),
                },
            );
            effects.extend(fatigue_effects);
            let (sleep_overlay, cleared) = state.update(
                &Context {
                    time,
                    age: d(&frame["age"]),
                    age_delta: dt,
                    frame: f(&frame["frame"]),
                    health: f(&frame["health"]),
                    health_change: f(&frame["change"]),
                    rest: fatigue.rest,
                    wetness: f(&frame["wetness"]),
                    creative: trace["mode"] == 0,
                    day: f(&frame["day"]),
                    day_start: f(&trace["day_start"]),
                    dusk_start: f(&trace["dusk_start"]),
                    input: b(&frame["input"]),
                    dialog: b(&frame["dialog"]),
                    position,
                },
                &mut stats,
                &mut spawn,
            );
            overlay.merge(sleep_overlay);
            let expected = &frame["after"];
            snapshot(&state, &fatigue, &stats, spawn, expected);
            assert_eq!(
                random.state(),
                expected["random"].as_u64().unwrap(),
                "{context}"
            );
            assert_eq!(
                b(&frame["input"]) && !cleared,
                b(&expected["input_any"]),
                "{context}"
            );
            float(overlay.blackout, &expected["overlay"], &context);
            float(
                overlay.floating_factor,
                &expected["floating_factor"],
                &context,
            );
            float(
                overlay.message_factor,
                &expected["overlay_message_factor"],
                &context,
            );
            assert_eq!(
                serde_json::to_value(overlay.floating.map(text)).unwrap(),
                expected["floating"],
                "{context}"
            );
            assert_eq!(
                serde_json::to_value(overlay.message.map(text)).unwrap(),
                expected["message"],
                "{context}"
            );
            let mut messages = Vec::new();
            let mut queued = Vec::new();
            for effect in effects {
                match effect {
                    Effect::Notice { reason, notify } => {
                        messages.push(serde_json::json!({"text":notice(reason),"blinking":true}));
                        if notify {
                            queued.push("Audio/UI/Message".to_owned());
                        }
                        notice_count += 1;
                    }
                    Effect::Moan if time > last_voice + 1. => {
                        last_voice = time;
                        let _pitch = -0.1 + 0.2 * voice.unit();
                        let paths = sc_world::feeding_audio::paths("Audio/Creatures/MaleMoan")
                            .unwrap()
                            .unwrap();
                        queued.push(paths[clips.range(0, paths.len() as i32 - 1) as usize].clone());
                        voice_count += 1;
                    }
                    Effect::Moan => {}
                }
            }
            assert_eq!(
                messages,
                expected["messages"].as_array().unwrap().as_slice(),
                "{context}"
            );
            assert_eq!(
                serde_json::to_value(queued).unwrap(),
                expected["queued"],
                "{context}"
            );
            assert_eq!(
                voice.state(),
                expected["moan_random"].as_u64().unwrap(),
                "{context}"
            );
            assert_eq!(last_voice, d(&expected["moan_time"]), "{context}");
            frame_count += 1;
        }
        let saved = &trace["component_save_load"];
        assert_eq!(
            saved["keys"],
            serde_json::json!(["AllowManualWakeUp", "SleepStartTime"])
        );
        assert_eq!(state.start.unwrap_or(0.), d(&saved["start"]));
        assert_eq!(state.manual, b(&saved["manual"]));
        let encoded = serde_json::to_value(&state).unwrap();
        assert_eq!(encoded.as_object().unwrap().len(), 2);
        let mut loaded: State = serde_json::from_value(encoded).unwrap();
        loaded.restore();
        assert_eq!(loaded.sleeping(), b(&saved["sleeping"]));
        float(loaded.factor, &saved["factor"], name);
        float(loaded.min_wetness, &saved["min_wetness"], name);
        float(loaded.message_factor, &saved["message_factor"], name);
        assert!(loaded.pending.is_empty());
    }
    std::fs::write("validation/sleep-component-source-report.json", serde_json::to_string_pretty(&serde_json::json!({"traces":source["traces"].as_array().unwrap().len(),"frames":frame_count,"voice_calls":voice_count,"notices":notice_count,"scalar_bit_differences":0,"rng_differences":0,"runtime_integration_claimed":false})).unwrap()+"\n").unwrap();
}

#[test]
fn sleep_eligibility_replays_original_terrain_rays() {
    use bevy::math::{IVec2, IVec3, Vec3};
    let source = source();
    let suitability: Vec<f32> = serde_json::from_value(source["suitability"].clone()).unwrap();
    assert_eq!(suitability.len(), 1024);
    for case in source["eligibility"].as_array().unwrap() {
        let mut world = sc_world::terrain::Terrain::new(42, true);
        for x in -1..=1 {
            for z in -1..=1 {
                world
                    .chunks
                    .insert(IVec2::new(x, z), sc_world::terrain::Chunk::empty());
            }
        }
        for (i, value) in case["roof"].as_array().unwrap().iter().enumerate() {
            let (x, z) = (i as i32 / 3 - 1, i as i32 % 3 - 1);
            let chunk = world
                .chunks
                .get_mut(&sc_world::terrain::key(IVec3::new(x, 68, z)))
                .unwrap();
            chunk.set_value(x & 15, 68, z & 15, value.as_u64().unwrap() as u32);
        }
        let position = Vec3::from_array(a(&case["position"]));
        let result = sleep::can_sleep(
            case["standing"]
                .as_u64()
                .map(|value| suitability[(value & 1023) as usize]),
            f(&case["depth"]),
            f(&case["rest"]),
            f(&case["wetness"]),
            |x, z| {
                let start = position + Vec3::new(x as f32, 1., z as f32);
                sc_world::raycast::segment_matching(
                    &world,
                    start,
                    Vec3::new(start.x, 255., start.z),
                    |v| v & 1023 != 0,
                )
                .is_some()
            },
        );
        assert_eq!(result.is_ok(), b(&case["allowed"]), "{}", case["name"]);
        assert_eq!(
            result.err().map(notice).unwrap_or(""),
            case["reason"].as_str().unwrap(),
            "{}",
            case["name"]
        );
    }
}

#[test]
fn sleep_time_policy_and_strict_wake_boundaries_match_original() {
    let source = source();
    for case in source["time_policy"].as_array().unwrap() {
        let players: Vec<_> = case["players"]
            .as_array()
            .unwrap()
            .iter()
            .map(|kind| {
                let kind = kind.as_str().unwrap();
                (
                    if kind == "dead" { 0. } else { 1. },
                    if kind.starts_with("sleep") { 1. } else { 0. },
                    kind.contains("menu"),
                )
            })
            .collect();
        let mut policy = sleep::TimePolicy::new();
        for frame in case["sequence"].as_array().unwrap() {
            policy.next(f(&frame["frame"]), &players);
            assert_eq!(policy.time, d(&frame["time"]));
            float(policy.delta, &frame["delta"], "delta");
            float(policy.previous, &frame["previous"], "previous");
            float(policy.factor, &frame["factor"], "factor");
            assert_eq!(policy.fixed, frame["fixed"].as_f64().map(|v| v as f32));
            assert_eq!(
                u64::from(policy.updates),
                frame["updates"].as_u64().unwrap()
            );
        }
    }
    for case in source["boundaries"].as_array().unwrap() {
        let mut state = State::default();
        let mut stats = Statistics::default();
        state.sleep(100., b(&case["manual"]), &mut stats);
        let mut spawn = [-1., 22., -3.];
        let (overlay, cleared) = state.update(
            &Context {
                time: d(&case["seconds"]),
                age: 100. + d(&case["seconds"]),
                age_delta: 0.,
                frame: 1. / 30.,
                health: 1.,
                health_change: 0.,
                rest: 1.,
                wetness: 0.,
                creative: false,
                day: f(&case["day"]),
                day_start: 0.3,
                dusk_start: 0.7,
                input: true,
                dialog: false,
                position: [0.5, 65., 0.5],
            },
            &mut stats,
            &mut spawn,
        );
        let expected = &case["after"];
        snapshot(&state, &Fatigue::new(1.), &stats, spawn, expected);
        assert_eq!(!cleared, b(&expected["input_any"]));
        float(overlay.blackout, &expected["overlay"], "boundary");
    }
}

#[test]
fn remembered_player_spawn_search_matches_original() {
    let source = source();
    for case in source["spawn"].as_array().unwrap() {
        let boxes: Vec<[i32; 7]> = serde_json::from_value(case["boxes"].clone()).unwrap();
        let others = if case["other"].is_null() {
            Vec::new()
        } else {
            vec![a(&case["other"])]
        };
        let found = sc_sim::player_spawn::find(a(&case["point"]), &others, |p| {
            let value = boxes
                .iter()
                .rev()
                .find(|v| (0..3).all(|i| p[i] >= v[i] && p[i] <= v[i + 3]))
                .map_or(0, |v| v[6] as u32);
            let prop = sc_world::thermal::properties(value);
            (prop.transparent, prop.collidable)
        });
        assert_eq!(found, a(&case["result"]), "{}", case["name"]);
    }
}

#[test]
fn torch_collision_and_terrain_rays_match_original_model() {
    use bevy::math::{IVec2, Vec3};
    let source = source();
    let mut count = 0;
    for variant in source["torch"].as_array().unwrap() {
        let value = 31 | ((variant["data"].as_u64().unwrap() as u32) << 14);
        let expected: Vec<[f32; 6]> = serde_json::from_value(variant["boxes"].clone()).unwrap();
        assert_eq!(sc_world::shapes::torch::boxes(value).unwrap(), expected);
        let mut world = sc_world::terrain::Terrain::new(42, true);
        let mut chunk = sc_world::terrain::Chunk::empty();
        chunk.set_value(0, 65, 0, value);
        world.chunks.insert(IVec2::ZERO, chunk);
        for ray in variant["rays"].as_array().unwrap() {
            let start = Vec3::from_array(a(&ray["start"])) + Vec3::Y * 65.;
            let end = start + Vec3::from_array(a(&ray["direction"])) * 3.;
            let hit = sc_world::raycast::segment_matching(&world, start, end, |v| v & 1023 != 0);
            assert_eq!(
                hit.is_some(),
                !ray["distance"].is_null(),
                "torch {value} ray {ray}"
            );
            if let Some(hit) = hit {
                float(hit.distance, &ray["distance"], "torch ray distance");
            }
            count += 1;
        }
    }
    assert_eq!(count, 270);
    assert!(sc_world::shapes::torch::boxes(3).is_none());
    assert!(sc_world::shapes::torch::boxes(31 | (5 << 14)).unwrap().is_empty());
}
