use super::*;
use crate::terrain::{Chunk, Terrain};
use crate::weapon_aim::{self, Phase};
use bevy::math::{IVec2, IVec3};
use serde_json::{Value, json};
fn f(v: &Value) -> f32 {
    v.as_f64().unwrap() as f32
}
fn v(v: &Value) -> Vec3 {
    Vec3::from_array(serde_json::from_value(v.clone()).unwrap())
}
fn check(a: &Value, b: &Value, label: &str) {
    match (a, b) {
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
                    "{label}: {a} {b}"
                );
            }
        }
        _ => assert_eq!(a, b, "{label}"),
    }
}
fn world(wall: bool) -> Terrain {
    let mut w = Terrain::new(42, true);
    for x in -2..=2 {
        for z in -2..=2 {
            w.chunks.insert(IVec2::new(x, z), Chunk::empty());
        }
    }
    for x in -16..=16 {
        for z in -16..=16 {
            w.edit(IVec3::new(x, 64, z), 3);
        }
    }
    if wall {
        for x in -1..=2 {
            for y in 65..=68 {
                w.edit(IVec3::new(x, y, 1), 3);
            }
        }
    }
    w
}
#[test]
fn original_22_throwable_families_all_924_aim_inventory_physics_audio_pose_random_frames() {
    let r: Value = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../../tests/fixtures/throwable24/reference.json.gz")[..],
    ))
    .unwrap();
    let (mut frames, mut shots, mut sounds) = (0, 0, 0);
    let mut maximum = 0f32;
    for t in r["traces"].as_array().unwrap() {
        let case = &t["case"];
        let name = case["name"].as_str().unwrap();
        let terrain = world(case["wall"] == true);
        let mut random = Random::new(case["seed"].as_i64().unwrap_or(42) as u32);
        let mut state = weapon_aim::State::default();
        let mut count = t["initial"]["count"].as_u64().unwrap() as u32;
        let mut value = t["initial"]["value"].as_u64().unwrap() as u32;
        let mut projectiles = Vec::new();
        let mut poke = 0f32;
        let mut sight = Vec3::ZERO;
        for row in t["frames"].as_array().unwrap() {
            let label = format!("{name}/{}", row["state"]);
            let c = weapon_aim::Context {
                time: row["time"].as_f64().unwrap(),
                dt: f(&r["dt"]),
                value,
                phase: match row["state"].as_str().unwrap() {
                    "InProgress" => Phase::InProgress,
                    "Cancelled" => Phase::Cancelled,
                    _ => Phase::Completed,
                },
                eye: v(&t["context"]["eye"]),
                direction: v(&t["context"]["direction"]),
                right: v(&t["context"]["right"]),
                up: v(&t["context"]["up"]),
                velocity: v(&t["context"]["velocity"]),
                strength: f(&t["context"]["strength"]),
                crouch: f(&t["context"]["crouch"]),
                immersion: f(&t["context"]["immersion"]),
            };
            let out = step(&mut state, &mut random, &c, count, true, true, |shot| {
                if let Some(position) = weapon_aim::launch_position(
                    shot.position,
                    shot.velocity,
                    f(&t["tip"]),
                    Some((v(&t["owner_bounds"][0]), v(&t["owner_bounds"][1]))),
                    |a, b| crate::raycast::segment(&terrain, a, b).is_some(),
                ) {
                    projectiles.push(json!({"value":shot.value,"position":position.to_array(),"velocity":shot.velocity.to_array(),"angular":shot.angular.to_array(),"stop":0,"incendiary":false,"owner":true,"trail":null}));
                    true
                } else {
                    false
                }
            });
            if case["creative"] != true {
                count = count.saturating_sub(out.remove);
                if count == 0 {
                    value = 0;
                }
            }
            if out.poke {
                poke = poke.max(0.0001);
            }
            let e = &row["snapshot"];
            assert_eq!(out.abort, e["abort"].as_bool().unwrap());
            assert_eq!(random.state(), e["random"].as_u64().unwrap(), "{label}");
            assert_eq!(
                (value, count),
                (
                    e["value"].as_u64().unwrap() as u32,
                    e["count"].as_u64().unwrap() as u32
                ),
                "{label}"
            );
            check(&json!(poke), &e["poke"], &label);
            let expected = e["projectiles"].as_array().unwrap();
            assert_eq!(projectiles.len(), expected.len(), "{label}");
            for (a, b) in projectiles.iter().zip(expected) {
                for k in ["value", "stop", "incendiary", "owner", "trail", "angular"] {
                    check(&a[k], &b[k], &format!("{label}/{k}"));
                }
                for k in ["position", "velocity"] {
                    for (a, b) in v(&a[k]).to_array().into_iter().zip(v(&b[k]).to_array()) {
                        maximum = maximum.max((a - b).abs());
                        assert!((a - b).abs() <= 0.00002, "{label}/{k}: {a} {b}");
                    }
                }
            }
            assert_eq!(
                projectiles.len() as u64,
                e["ranged_attacks"].as_u64().unwrap()
            );
            let pose = state.pose.unwrap_or(weapon_aim::Pose {
                hand: 0.,
                offset: Vec3::ZERO,
                rotation: Vec3::ZERO,
            });
            for (k, a) in [
                ("hand", json!(pose.hand)),
                ("offset", json!(pose.offset.to_array())),
                ("rotation", json!(pose.rotation.to_array())),
            ] {
                check(&a, &e[k], &label);
            }
            let first = out.first.unwrap_or((Vec3::ZERO, Vec3::ZERO));
            check(&json!(first.0.to_array()), &e["first_offset"], &label);
            check(&json!(first.1.to_array()), &e["first_rotation"], &label);
            assert_eq!(out.sights.is_some(), e["sights_visible"].as_bool().unwrap());
            if let Some(s) = out.sights {
                sight = s;
            }
            check(&json!(sight.to_array()), &e["sights_direction"], &label);
            let expected = e["sounds"].as_array().unwrap();
            assert_eq!(out.sounds.len(), expected.len(), "{label}");
            for (a, b) in out.sounds.iter().zip(expected) {
                let mut audio = crate::material_audio::State::new(0, 0);
                let sound = audio
                    .fixed(
                        a.name.into(),
                        a.volume,
                        a.pitch,
                        a.position.unwrap(),
                        a.minimum,
                        c.time,
                    )
                    .for_listeners(std::iter::once(Vec3::new(0.5, 66.62, 2.5)));
                for (k, a) in [
                    ("name", json!(sound.name)),
                    ("volume", json!(sound.volume)),
                    ("pitch", json!(sound.pitch)),
                    ("pan", json!(sound.pan)),
                ] {
                    check(&a, &b[k], &label);
                }
                assert_eq!(sound.at.to_bits(), b["at"].as_f64().unwrap().to_bits());
                sounds += 1;
            }
            frames += 1;
        }
        shots += projectiles.len();
    }
    assert_eq!(profiles().len(), 22);
    assert_eq!(frames, 924);
    std::fs::create_dir_all("validation").unwrap();
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/throwable-source-execution.json"),serde_json::to_vec_pretty(&json!({"families":profiles().len(),"traces":572,"frames":frames,"shots":shots,"sounds":sounds,"angular_random_pose_audio_exact":true,"launch_maximum_absolute_error":maximum})).unwrap()).unwrap();
}
