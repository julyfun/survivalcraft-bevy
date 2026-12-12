use sc_world::lay_egg::*;
use bevy::math::{Vec2, Vec3};
use sc_world::{creature_path::DirectPath, navigation::Target};
use serde_json::{Value, json};
fn reference() -> &'static Value {
    static R: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    R.get_or_init(|| {
        serde_json::from_reader(flate2::read::GzDecoder::new(
            &include_bytes!("../../tests/fixtures/eggs24/reference.json.gz")[..],
        ))
        .unwrap()
    })
}
fn f(v: &Value) -> f32 {
    v.as_f64().unwrap() as f32
}
fn v(v: &Value) -> Vec3 {
    Vec3::from_array(serde_json::from_value(v.clone()).unwrap())
}
fn check(a: &Value, b: &Value, label: &str) {
    match (a, b) {
        (Value::Object(a), Value::Object(b)) => {
            assert_eq!(a.len(), b.len(), "{label}");
            for (k, a) in a {
                let b = &b[k];
                if ["next", "creation_time", "at"].contains(&k.as_str()) {
                    assert_eq!(
                        a.as_f64().unwrap().to_bits(),
                        b.as_f64().unwrap().to_bits(),
                        "{label}/{k}"
                    );
                } else {
                    check(a, b, &format!("{label}/{k}"));
                }
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{label}");
            for (a, b) in a.iter().zip(b) {
                check(a, b, label);
            }
        }
        (Value::Number(a), Value::Number(b)) => {
            if a.is_u64() && b.is_u64() {
                assert_eq!(a, b, "{label}");
            } else {
                assert_eq!(
                    (a.as_f64().unwrap() as f32).to_bits(),
                    (b.as_f64().unwrap() as f32).to_bits(),
                    "{label}"
                );
            }
        }
        _ => assert_eq!(a, b, "{label}"),
    }
}
fn state(s: &State, p: &DirectPath) -> Value {
    json!({"phase":s.phase.map(|p|format!("{p:?}")),"importance":s.importance,"random":s.random.state(),"dt":s.dt,"time":s.time,"destination":p.target.point.map(|v|v.to_array()),"speed":p.target.speed,"range":p.target.range,"max_positions":p.max_positions,"random_movements":p.random_movements,"ignore":p.target.ignore_height,"ray":p.target.ray,"changed":p.changed,"next":p.next})
}
#[test]
fn original_laying_all_loads_and_25920_state_path_pose_pickable_audio_frames() {
    let r = reference();
    let mut frames = 0;
    let mut laid = 0;
    for l in r["loads"].as_array().unwrap() {
        let name = l["template"].as_str().unwrap();
        assert_eq!(
            sc_world::eggs::data().profiles[name].to_bits(),
            f(&l["frequency"]).to_bits()
        );
        assert_eq!(
            sc_world::eggs::egg_type(name).map(|t| t.index),
            l["egg"].as_u64().map(|i| i as u32)
        );
        check(
            &state(
                &State::new(42),
                &DirectPath {
                    changed: true,
                    ..Default::default()
                },
            ),
            &l["state"],
            name,
        );
    }
    for t in r["traces"].as_array().unwrap() {
        let name = t["template"].as_str().unwrap();
        let seed = t["seed"].as_u64().unwrap() as u32;
        let mut s = State::new(seed);
        let mut p = DirectPath {
            changed: true,
            ..Default::default()
        };
        let mut audio = sc_world::material_audio::State::new(0, 0);
        for row in t["frames"].as_array().unwrap() {
            let label = format!("{name}/{}/{seed}/{}", t["name"], row["tick"]);
            if row["clear"] == true {
                p.set(Target::default());
            }
            p.stuck = row["stuck"].as_bool().unwrap();
            let c = Context {
                position: v(&row["position"]),
                forward: v(&row["forward"]),
                up: v(&row["up"]),
                right: v(&row["right"]),
                min: v(&row["bounds"][0]),
                max: v(&row["bounds"][1]),
                look: Vec2::from_array(serde_json::from_value(row["look"].clone()).unwrap()),
                clock: row["clock"].as_f64().unwrap(),
                dt: f(&row["dt"]),
                active: row["active"].as_bool().unwrap(),
                standing: row["standing"].as_bool().unwrap(),
            };
            let a = s.update(
                &mut p,
                &c,
                sc_world::eggs::data().profiles[name],
                sc_world::eggs::egg_type(name).map(|t| t.index),
                |x, z| {
                    64 + if t["name"] == "heights" {
                        (x.abs() * 3 + z.abs()) % 5
                    } else {
                        0
                    }
                },
            );
            check(&state(&s, &p), &row["state"], &label);
            check(
                &json!(a.look.unwrap_or(Vec2::ZERO).to_array()),
                &row["look_order"],
                &label,
            );
            let (mut items, mut sounds) = (Vec::new(), Vec::new());
            if let Some(e) = a.egg {
                laid += 1;
                items.push(json!({"value":e.value,"count":1,"position":e.position.to_array(),"velocity":e.velocity.to_array(),"creation_time":c.clock}));
                let sound = audio
                    .fixed("Audio/EggLaid".into(), 1., e.pitch, e.position, 2., c.clock)
                    .for_listeners(std::iter::once(c.position));
                sounds.push(json!({"name":sound.name,"volume":sound.volume,"pitch":sound.pitch,"pan":sound.pan,"at":sound.at}));
            }
            check(&json!(items), &row["items"], &label);
            check(&json!(sounds), &row["sounds"], &label);
            frames += 1;
        }
    }
    assert_eq!(frames, 25920);
    assert!(laid > 1000);
    std::fs::create_dir_all("validation").unwrap();
    std::fs::write("validation/eggs-source-execution.json",serde_json::to_vec_pretty(&json!({"frames":frames,"laid":laid,"loads":r["loads"].as_array().unwrap().len(),"bit_exact":true})).unwrap()).unwrap();
}
#[test]
fn laying_save_restarts_original_transient_state_without_discarding_random() {
    let mut s = State::new(42);
    s.random.unit();
    s.phase = Some(Phase::Lay);
    s.importance = 1.5;
    s.time = 3.;
    s.dt = 0.1;
    let saved = serde_json::to_value(&s).unwrap();
    assert_eq!(saved.as_object().unwrap().len(), 1);
    let re: State = serde_json::from_value(saved).unwrap();
    assert_eq!(re.random.state(), s.random.state());
    assert_eq!(re.phase, None);
    assert_eq!((re.importance, re.time, re.dt), (0., 0., 0.));
}

#[test]
fn laying_declared_scene_seed_uses_normal_frequency_without_live_state_injection() {
    let mut s = State::new(42 ^ sc_validation::eggs_course::BIRD as u32 ^ 0x4c415945);
    let mut p = DirectPath::default();
    let c = Context {
        position: Vec3::new(0.5, 65., -5.5),
        forward: Vec3::NEG_Z,
        right: Vec3::X,
        up: Vec3::Y,
        min: Vec3::ZERO,
        max: Vec3::ONE,
        look: Vec2::ZERO,
        clock: 50.,
        dt: 1. / 30.,
        active: false,
        standing: true,
    };
    s.update(&mut p, &c, 0.0025, Some(35), |_, _| 64);
    assert!(s.importance > 1.9, "{} {}", s.importance, s.random.state());
    assert_eq!(s.phase, Some(Phase::Inactive));
}
