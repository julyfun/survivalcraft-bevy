use sc_world::creatures::escape::*;
use sc_core::noise::Random;
use sc_world::{creatures::path::DirectPath, locomotion::BodyId, navigation::Target};
use sc_world::{
    catalog::Catalog,
    terrain::{Chunk, Terrain},
};
use bevy::math::{IVec2, Vec3};
use serde_json::{Value, json};
use std::sync::OnceLock;
fn source() -> &'static Value {
    static S: OnceLock<Value> = OnceLock::new();
    S.get_or_init(|| {
        serde_json::from_reader(flate2::read::GzDecoder::new(
            &include_bytes!("../../tests/fixtures/escape24/reference.json.gz")[..],
        ))
        .unwrap()
    })
}
fn v3(v: &Value) -> Vec3 {
    Vec3::from_array(serde_json::from_value(v.clone()).unwrap())
}
fn opt(v: &Value) -> Option<Vec3> {
    (!v.is_null()).then(|| v3(v))
}
fn f32(v: &Value) -> f32 {
    v.as_f64().unwrap() as f32
}
fn compare(a: &Value, b: &Value, label: &str, max: &mut f32) {
    let mut errors = Vec::new();
    sc_validation::creature_behavior_parity::compare(a, b, label, max, &mut errors);
    assert!(errors.is_empty(), "{label}: {errors:?}");
}
fn scene(name: &str) -> Terrain {
    let mut w = Terrain::new(42, true);
    w.replica = true;
    for (&id, b) in &Catalog::load(std::path::Path::new("assets"))
        .unwrap()
        .blocks
    {
        w.collidable[id as usize] = b.collidable;
        w.friction[id as usize] = b.friction;
    }
    for cx in -4..=4 {
        for cz in -4..=4 {
            let mut c = Chunk::empty();
            for x in 0i32..16 {
                for z in 0i32..16 {
                    let (wx, wz) = (cx * 16 + x, cz * 16 + z);
                    if name.starts_with("fly") {
                        let mut h = 64;
                        if name == "fly-heights" {
                            h += wx.abs() % 9
                        }
                        if name == "fly-ridge" && (4..=6).contains(&wx) {
                            h = 85
                        }
                        c.set(x, h, z, 3);
                    } else if name != "empty" {
                        let top = if name == "shallow" { 65 } else { 76 };
                        for y in 54..=top {
                            let mut value = 18;
                            if y == 54 || wx.abs() >= 24 || wz.abs() >= 24 {
                                value = 3
                            }
                            if name == "magma-wall" && (4..=5).contains(&wx) {
                                value = 92
                            }
                            if name == "slab-wall" && wx == 4 {
                                value = 53
                            }
                            c.set_value(x, y, z, value);
                        }
                    }
                }
            }
            w.chunks.insert(IVec2::new(cx, cz), c);
        }
    }
    w
}

#[test]
fn escape_original_templates_scores_and_exact_predator_categories() {
    assert_eq!(
        serde_json::from_str::<Value>(include_str!("../../data/escape24.json")).unwrap()["profiles"],
        source()["profiles"]
    );
    let defs = sc_world::creatures::test_defs().unwrap();
    assert_eq!(defs.escape["Seagull"].category, 16);
    assert_eq!(defs.escape["Bass_Freshwater"].category, 8);
    for (name, p) in &defs.combat {
        if let Some(q) = defs.escape.get(name) {
            assert_eq!(q.category, p.category, "{name}");
        }
    }
    let mut max = 0.;
    let mut count = 0;
    for r in source()["scores"].as_array().unwrap() {
        let value = if r["kind"] == "fly" {
            fly_score(
                v3(&r["current"]),
                v3(&r["safe"]),
                opt(&r["look"]),
                &[Threat {
                    position: v3(&r["threat"]),
                    category: r["category"].as_u64().unwrap() as u32,
                    mine: false,
                }],
            )
        } else {
            swim_score(
                v3(&r["current"]),
                v3(&r["safe"]),
                opt(&r["attacker"]),
                opt(&r["herd"]),
            )
        };
        compare(&json!(value), &r["value"], "score", &mut max);
        count += 1;
    }
    assert_eq!(count, 108);
    std::fs::write("validation/escape-scores-source.json",serde_json::to_vec_pretty(&json!({"profiles":77,"cases":count,"maximum_absolute_error":max,"predator_equality_not_bitmask":true,"swim_herd_segment_distance":true})).unwrap()).unwrap();
}
#[test]
fn escape_original_perches_water_boundaries_and_parent_random_sequence() {
    let mut max = 0.;
    let mut count = 0;
    for r in source()["destinations"].as_array().unwrap() {
        let world = scene(r["scene"].as_str().unwrap());
        let mut random = Random::new(r["seed"].as_u64().unwrap() as u32);
        let pos = v3(&r["position"]);
        let fly = r["kind"] == "fly";
        if !fly {
            let _ = float(&mut random, 10., 20.);
        }
        assert_eq!(random.state(), r["before"].as_u64().unwrap());
        let point = if fly {
            fly_destination(
                &world,
                pos,
                &[Threat {
                    position: v3(&r["attacker"]),
                    category: 2,
                    mine: false,
                }],
                &mut random,
            )
        } else {
            let size = v3(&r["size"]);
            let half = Vec3::new(size.x * 0.5, 0., size.z * 0.5);
            let min = pos - half;
            let max = pos + Vec3::new(half.x, size.y, half.z);
            swim_destination(
                &world,
                0.5 * (min + max),
                Some(v3(&r["attacker"])),
                None,
                &mut random,
            )
        };
        assert_eq!(random.state(), r["after"].as_u64().unwrap());
        compare(
            &json!(point.to_array()),
            &r["value"],
            "destination",
            &mut max,
        );
        count += 1;
    }
    assert_eq!(count, 36);
    std::fs::write("validation/escape-destinations-source.json",serde_json::to_vec_pretty(&json!({"cases":count,"maximum_absolute_error":max,"random_draws_exact":true,"empty_world_fallback":true})).unwrap()).unwrap();
}
fn sound(s: sc_world::material_audio::Sound) -> Value {
    json!({"name":s.name,"volume":s.volume,"pitch":s.pitch,"pan":s.pan,"at":s.at})
}
#[test]
fn escape_original_noise_collision_damage_timers_active_transitions_and_forgetting() {
    let mut max = 0.;
    let mut count = 0;
    let mut sounds = 0;
    let defs = sc_world::creatures::test_defs().unwrap();
    for trace in source()["traces"].as_array().unwrap() {
        let fly = trace["kind"] == "fly";
        let world = scene(trace["scene"].as_str().unwrap());
        let mut bird = Fly::new(42);
        let mut fish = Swim::new(42);
        let mut path = DirectPath::default();
        let mut voice = sc_world::creatures::behavior::Voice::new(46);
        let mut audio = sc_world::material_audio::State::new(0, 47);
        let pos = v3(&trace["position"]);
        let size = v3(&trace["size"]);
        let half = Vec3::new(size.x * 0.5, 0., size.z * 0.5);
        let center = 0.5 * ((pos - half) + (pos + Vec3::new(half.x, size.y, half.z)));
        let threats = [Threat {
            position: v3(&trace["threat"]),
            category: 2,
            mine: false,
        }];
        for row in trace["frames"].as_array().unwrap() {
            if row["forced_stuck"] == true {
                path.stuck = true;
            }
            if row["forced_unsafe"] == true {
                path.target.point = Some(pos);
            }
            if row["forced_arrival"] == true {
                path.set(Target::default());
            }
            let mut queue = Vec::new();
            let time = row["time"].as_f64().unwrap();
            if fly {
                if !row["loudness"].is_null() {
                    bird.hear(f32(&row["health"]), f32(&row["loudness"]));
                }
                if row["collision"] == true {
                    bird.collided(f32(&row["health"]));
                }
                let actions = bird.update(
                    &world,
                    &mut path,
                    &FlyContext {
                        position: pos,
                        forward: Vec3::NEG_Z,
                        health: f32(&row["health"]),
                        change: f32(&row["change"]),
                        time,
                        active: row["active"].as_bool().unwrap(),
                        threats: &threats,
                    },
                );
                if let Some(pitch) = actions.wings {
                    queue.push(sound(
                        audio
                            .select_paths(&defs.escape_wings, 0.8, pitch, pos, 3., time)
                            .unwrap(),
                    ));
                    let profile = &defs.fear["Seagull"];
                    if let Some((directory, pitch, minimum)) =
                        voice.call(&profile.pain, profile.pain_minimum, time)
                    {
                        queue.push(sound(
                            audio
                                .select_paths(
                                    &defs.fear_directories[directory],
                                    1.,
                                    pitch,
                                    pos,
                                    minimum,
                                    time,
                                )
                                .unwrap(),
                        ));
                    }
                }
            } else {
                if row["attacked"] == true {
                    fish.attacked(BodyId::Player(1), v3(&row["attacker_position"]));
                }
                fish.update(
                    &world,
                    &mut path,
                    &SwimContext {
                        position: pos,
                        center,
                        health: f32(&row["health"]),
                        change: f32(&row["change"]),
                        dt: f32(&trace["dt"]),
                        active: row["active"].as_bool().unwrap(),
                        attacker: Some(v3(&row["attacker_position"])),
                        herd: None,
                    },
                );
            }
            sounds += queue.len();
            let (state, importance, active, random, next, attacker, forget) = if fly {
                (
                    match bird.phase {
                        FlyPhase::Looking => "LookingForDanger",
                        FlyPhase::Danger => "DangerDetected",
                        FlyPhase::Running => "RunningAway",
                    },
                    bird.importance,
                    bird.active,
                    bird.random.state(),
                    bird.next,
                    false,
                    0.,
                )
            } else {
                (
                    if fish.phase == SwimPhase::Inactive {
                        "Inactive"
                    } else {
                        "SwimmingAway"
                    },
                    fish.importance,
                    fish.active,
                    fish.random.state(),
                    0.,
                    fish.attacker.is_some(),
                    fish.forget,
                )
            };
            let actual = json!({"state":state,"importance":importance,"active":active,"random":random,"next":next,"attacker":attacker,"forget":forget,"destination":path.target.point.map(|p|p.to_array()),"speed":path.target.speed,"range":path.target.range,"ignore":path.target.ignore_height,"ray":path.target.ray,"sound_random":voice.random.state(),"last_sound":voice.last,"clip_random":audio.clips.state(),"sounds":queue});
            compare(
                &actual,
                &row["state"],
                &format!("{} {} frame{}", trace["kind"], trace["case"], row["tick"]),
                &mut max,
            );
            count += 1;
        }
        let a: Fly = serde_json::from_value(serde_json::to_value(&bird).unwrap()).unwrap();
        assert_eq!(a.phase, FlyPhase::Looking);
        assert_eq!(a.random.state(), bird.random.state());
        assert_eq!(a.importance, 0.);
        let a: Swim = serde_json::from_value(serde_json::to_value(&fish).unwrap()).unwrap();
        assert_eq!(a.phase, SwimPhase::Inactive);
        assert_eq!(a.random.state(), fish.random.state());
        assert!(a.attacker.is_none());
    }
    assert_eq!(count, 18000);
    std::fs::write("validation/escape-state-source.json",serde_json::to_vec_pretty(&json!({"traces":24,"frames":count,"sound_requests":sounds,"maximum_absolute_error":max,"exact_random_timer_state_and_sound_order":true,"reload_resets_transients":true})).unwrap()).unwrap();
}
