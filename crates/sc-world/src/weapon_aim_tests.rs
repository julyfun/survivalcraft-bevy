use super::*;
use crate::terrain::{Chunk, Terrain};
use bevy::math::{IVec2, IVec3};
use serde_json::{Value, json};
use std::io::Read;

fn source() -> Value {
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("../../../tests/fixtures/weapon-aim24/reference.json.gz")[..],
    )
    .read_to_end(&mut bytes)
    .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}
fn f(v: &Value) -> f32 {
    v.as_f64().unwrap_or(0.) as f32
}
fn vector(v: &Value) -> Vec3 {
    Vec3::new(f(&v[0]), f(&v[1]), f(&v[2]))
}
fn world(wall: bool) -> Terrain {
    let mut world = Terrain::new(42, true);
    for x in -2..=2 {
        for z in -2..=2 {
            world.chunks.insert(IVec2::new(x, z), Chunk::empty());
        }
    }
    for x in -16..=16 {
        for z in -16..=16 {
            world.edit(IVec3::new(x, 64, z), 3);
        }
    }
    if wall {
        for x in -1..=2 {
            for y in 65..=68 {
                world.edit(IVec3::new(x, y, 1), 3);
            }
        }
    }
    world
}
fn close(a: Vec3, expected: &Value, context: &str, maximum: &mut f32, unequal: &mut usize) {
    let b = vector(expected);
    let error = (a - b).abs().max_element();
    *maximum = maximum.max(error);
    *unequal += a
        .to_array()
        .iter()
        .zip(b.to_array())
        .filter(|(a, b)| a.to_bits() != b.to_bits())
        .count();
    assert!(
        error <= 0.00002,
        "{context}: {a:?} != {b:?} (error {error})"
    );
}
fn notice(n: Notice) -> &'static str {
    match n {
        Notice::LoadArrow => "Load an arrow first",
        Notice::DrawCrossbow => "Draw the crossbow first",
        Notice::LoadBolt => "Load a bolt first",
        Notice::LoadPowder => "Load gunpowder first",
        Notice::BlindShot => "No bullet, blind shot fired",
        Notice::RequiresLevel { .. } | Notice::PvpDisabled => unreachable!("controller notice"),
    }
}
#[test]
fn original_weapon_aim_calls_inventory_random_audio_sights_and_launches() {
    let source = source();
    let (mut frames, mut shots, mut sound_count, mut compared_vectors, mut unequal, mut maximum) =
        (0, 0, 0, 0, 0, 0f32);
    for trace in source["traces"].as_array().unwrap() {
        let case = &trace["case"];
        let name = case["name"].as_str().unwrap();
        assert_eq!(
            f(&case["crouch"]),
            f(&trace["context"]["crouch"]),
            "{name} effective crouch"
        );
        assert_eq!(
            f(&case["immersion"]),
            f(&trace["context"]["immersion"]),
            "{name} effective immersion"
        );
        assert_eq!(
            f(&case["strength"]),
            f(&trace["context"]["strength"]),
            "{name} effective strength"
        );
        let mut value = crate::weapon_editor::legacy_musket(case["value"].as_u64().unwrap() as u32);
        let mut count = trace["initial"]["count"].as_u64().unwrap() as u32;
        let mut state = State::default();
        let mut random = Random::new(case["seed"].as_i64().unwrap_or(42) as u32);
        let terrain = world(case["wall"].as_bool().unwrap_or(false));
        let owner = Some((
            vector(&trace["owner_bounds"][0]),
            vector(&trace["owner_bounds"][1]),
        ));
        let mut projectiles = Vec::new();
        let mut messages = Vec::new();
        let mut particles = Vec::new();
        let mut impulse = Vec3::ZERO;
        let mut last_sights = Vec3::ZERO;
        for frame in trace["frames"].as_array().unwrap() {
            let c = Context {
                time: frame["time"].as_f64().unwrap(),
                dt: f(&source["dt"]),
                value,
                phase: match frame["state"].as_str().unwrap() {
                    "InProgress" => Phase::InProgress,
                    "Cancelled" => Phase::Cancelled,
                    "Completed" => Phase::Completed,
                    _ => unreachable!(),
                },
                eye: vector(&trace["context"]["eye"]),
                right: vector(&trace["context"]["right"]),
                up: vector(&trace["context"]["up"]),
                direction: Vec3::NEG_Z,
                velocity: vector(&trace["context"]["velocity"]),
                crouch: f(&trace["context"]["crouch"]),
                strength: f(&trace["context"]["strength"]),
                immersion: f(&trace["context"]["immersion"]),
            };
            let out = state.step(&mut random, &c, |shot| {
                // ProjectileTipOffset is a field of the block, independent of packed data.
                let source_tip = source["launches"]
                    .as_array().unwrap().iter()
                    .find(|r| r["value"].as_u64().unwrap() as u32 & 1023 == shot.value & 1023)
                    .map(|r| f(&r["tip"])).unwrap();
                if let Some(position) = launch_position(
                    shot.position, shot.velocity, source_tip, owner,
                    |a, b| crate::raycast::segment(&terrain, a, b).is_some(),
                ) {
                    let fire = shot.value & 1023 == 192 && (shot.value >> 14) & 15 == 4;
                    projectiles.push(json!({
                        "value": shot.value, "position": position.to_array(),
                        "velocity": shot.velocity.to_array(), "angular": [0., 0., 0.],
                        "stop": u8::from(shot.disappear || fire), "incendiary": fire, "owner": true,
                        "trail": if fire { json!({"size": 0.5, "duration": f32::MAX}) } else { Value::Null }
                    }));
                    true
                } else { false }
            });
            value = out.value;
            if let Some(wear) = out.wear
                && !case["creative"].as_bool().unwrap_or(false)
            {
                value = crate::item_damage::damage(value, wear);
                if value == 0 {
                    count = 0;
                }
            }
            let expected = &frame["snapshot"];
            let expected_val =
                crate::weapon_editor::legacy_musket(expected["value"].as_u64().unwrap() as u32);
            assert_eq!(
                (value, count),
                (expected_val, expected["count"].as_u64().unwrap() as u32),
                "{name} {frame}"
            );
            assert_eq!(out.abort, expected["abort"].as_bool().unwrap(), "{name}");
            assert_eq!(state.start, expected["aim_start"].as_f64(), "{name}");
            assert_eq!(
                random.state(),
                expected["random"].as_u64().unwrap(),
                "{name}"
            );
            if let Some(n) = out.notice {
                messages.push(notice(n));
            }
            assert_eq!(json!(messages), expected["messages"], "{name}");
            let expected_shots = expected["projectiles"].as_array().unwrap();
            assert_eq!(projectiles.len(), expected_shots.len(), "{name}");
            for (a, b) in projectiles.iter().zip(expected_shots) {
                for key in ["value", "angular", "stop", "incendiary", "owner"] {
                    assert_eq!(a[key], b[key], "{name} {key}");
                }
                assert_eq!(a["trail"].is_null(), b["trail"].is_null(), "{name}");
                if !a["trail"].is_null() {
                    for key in ["size", "duration"] {
                        assert_eq!(
                            f(&a["trail"][key]).to_bits(),
                            f(&b["trail"][key]).to_bits(),
                            "{name} trail {key}"
                        );
                    }
                }
                for key in ["position", "velocity"] {
                    close(vector(&a[key]), &b[key], name, &mut maximum, &mut unequal);
                    compared_vectors += 1;
                }
            }
            let expected_sounds = expected["sounds"].as_array().unwrap();
            assert_eq!(out.sounds.len(), expected_sounds.len(), "{name}");
            for (a, b) in out.sounds.iter().zip(expected_sounds) {
                assert_eq!(a.name, b["name"].as_str().unwrap(), "{name}");
                assert_eq!(a.pitch.to_bits(), f(&b["pitch"]).to_bits(), "{name}");
                let distance = a.position.map_or(0., |p| {
                    crate::navigation::sqrt(crate::navigation::dot(p - c.eye, p - c.eye))
                });
                let volume = if a.position.is_some() {
                    crate::material_audio::attenuation(distance, a.minimum, 2.)
                } else {
                    1.
                };
                assert_eq!(volume.to_bits(), f(&b["volume"]).to_bits(), "{name}");
                let delay = a
                    .delay
                    .unwrap_or_else(|| crate::material_audio::delay(distance));
                assert!(
                    (c.time + f64::from(delay) - b["at"].as_f64().unwrap()).abs() < 0.0000001,
                    "{name}"
                );
                assert_eq!(b["pan"], 0.);
                sound_count += 1;
            }
            let pose = state.pose.unwrap_or(Pose {
                hand: 0.,
                offset: Vec3::ZERO,
                rotation: Vec3::ZERO,
            });
            assert_eq!(
                pose.hand.to_bits(),
                f(&expected["hand"]).to_bits(),
                "{name}"
            );
            close(
                pose.offset,
                &expected["offset"],
                name,
                &mut maximum,
                &mut unequal,
            );
            close(
                pose.rotation,
                &expected["rotation"],
                name,
                &mut maximum,
                &mut unequal,
            );
            assert_eq!(
                out.sights.is_some(),
                expected["sights_visible"].as_bool().unwrap(),
                "{name}"
            );
            if let Some(sights) = out.sights {
                last_sights = sights;
            }
            close(
                last_sights,
                &expected["sights_direction"],
                name,
                &mut maximum,
                &mut unequal,
            );
            let (first_offset, first_rotation) = out.first.unwrap_or((Vec3::ZERO, Vec3::ZERO));
            close(
                first_offset,
                &expected["first_offset"],
                name,
                &mut maximum,
                &mut unequal,
            );
            close(
                first_rotation,
                &expected["first_rotation"],
                name,
                &mut maximum,
                &mut unequal,
            );
            impulse += out.impulse;
            close(
                impulse,
                &expected["impulse"],
                name,
                &mut maximum,
                &mut unequal,
            );
            compared_vectors += 6;
            if out.smoke.is_some() {
                particles.push("GunSmokeParticleSystem");
                assert!(out.noise.is_some());
            } else {
                assert!(out.noise.is_none());
            }
            assert_eq!(json!(particles), expected["particles"], "{name}");
            assert_eq!(
                projectiles.len() as u64,
                expected["ranged_attacks"].as_u64().unwrap(),
                "{name}"
            );
            frames += 1;
        }
        shots += projectiles.len();
    }
    let report = json!({"traces":source["traces"].as_array().unwrap().len(),"frames":frames,"projectiles":shots,"sounds":sound_count,"compared_vectors":compared_vectors,"nonidentical_float_components":unequal,"maximum_absolute_error":maximum,"runtime_connected":false});
    std::fs::write(
        sc_core::test_fixtures::workspace_path("validation/weapon-aim-source-report.json"),
        format!("{}\n", serde_json::to_string_pretty(&report).unwrap()),
    )
    .unwrap();
}

#[test]
fn original_fire_projectile_owner_muzzle_tip_terrain_and_fire_arrow() {
    let source = source();
    let (mut maximum, mut unequal, mut accepted, mut rejected) = (0f32, 0, 0, 0);
    for row in source["launches"].as_array().unwrap() {
        let terrain = world(row["wall"].as_bool().unwrap());
        let bounds = if row["bounds"].is_null() {
            None
        } else {
            Some((vector(&row["bounds"][0]), vector(&row["bounds"][1])))
        };
        let actual = launch_position(
            vector(&row["position"]),
            vector(&row["velocity"]),
            f(&row["tip"]),
            bounds,
            |a, b| crate::raycast::segment(&terrain, a, b).is_some(),
        );
        assert_eq!(actual.is_none(), row["result"].is_null(), "{row}");
        if let Some(position) = actual {
            accepted += 1;
            close(
                position,
                &row["result"]["position"],
                &row.to_string(),
                &mut maximum,
                &mut unequal,
            );
        } else {
            rejected += 1;
        }
    }
    assert!(accepted > 0 && rejected > 0);
    let report = json!({"cases":source["launches"].as_array().unwrap().len(),"accepted":accepted,"rejected":rejected,"nonidentical_float_components":unequal,"maximum_absolute_error":maximum,"runtime_connected":false});
    std::fs::write(
        sc_core::test_fixtures::workspace_path("validation/weapon-launch-source-report.json"),
        format!("{}\n", serde_json::to_string_pretty(&report).unwrap()),
    )
    .unwrap();
}
