use crate::{
    footsteps::Motion,
    terrain::{Chunk, Terrain},
};
#[test]
fn presentation_eye_offset_is_removed_once_before_authority_and_inputs() {
    use bevy::{ecs::system::RunSystemOnce, prelude::*};
    let mut world = World::new();
    let mut player = crate::Player::default();
    player.bob.offset = 0.06;
    let e = world.spawn((player, Transform::from_xyz(0., 1.6, 0.))).id();
    world.run_system_once(crate::walk_bob::restore).unwrap();
    assert!((world.get::<Transform>(e).unwrap().translation.y - 1.54).abs() < 0.000001);
    assert_eq!(world.get::<crate::Player>(e).unwrap().bob.offset, 0.);
    world.run_system_once(crate::walk_bob::restore).unwrap();
    assert!((world.get::<Transform>(e).unwrap().translation.y - 1.54).abs() < 0.000001);
}
use bevy::math::{IVec2, IVec3, Vec3};
fn reference() -> serde_json::Value {
    serde_json::from_str(include_str!("../tests/fixtures/presentation24.json")).unwrap()
}
fn vector(v: &serde_json::Value) -> Vec3 {
    Vec3::from_array(serde_json::from_value(v.clone()).unwrap())
}
#[test]
fn original_corner_lights_shadows_and_chunk_seams() {
    let source = reference();
    for c in source["shadow_cases"].as_array().unwrap() {
        assert_eq!(
            crate::vertex_light::shadow(c[0].as_i64().unwrap() as u32),
            c[1].as_i64().unwrap() as i32,
            "{c}"
        );
    }
    for c in source["vertices"].as_array().unwrap() {
        let p = vector(&c["point"]).as_ivec3();
        let mut world = Terrain::new(42, true);
        for x in -1..=1 {
            for z in -1..=1 {
                let mut chunk = Chunk::empty();
                chunk.light = Some(vec![0; 65536].into_boxed_slice());
                world.chunks.insert(IVec2::new(x, z), chunk);
            }
        }
        for edit in c["edits"].as_array().unwrap() {
            let q = p + IVec3::new(
                edit[0].as_i64().unwrap() as i32,
                edit[1].as_i64().unwrap() as i32,
                edit[2].as_i64().unwrap() as i32,
            );
            let value = edit[3].as_u64().unwrap() as u32;
            world.edit(q, value & !0x3c00);
            world
                .chunks
                .get_mut(&crate::terrain::key(q))
                .unwrap()
                .light
                .as_mut()
                .unwrap()[(q.y + 256 * ((q.x & 15) + 16 * (q.z & 15))) as usize] =
                (value >> 10 & 15) as u8;
        }
        assert_eq!(
            crate::vertex_light::level(&world, p, c["face"].as_u64().unwrap() as usize),
            c["level"].as_u64().unwrap() as u8,
            "{c}"
        );
    }
}
#[test]
fn original_human_eye_walking_stopping_platform_ladder_and_flight() {
    let source = reference();
    assert_eq!(source["walk_animation_speed"], 0.48);
    assert_eq!(source["walk_bob_height"], 0.05);
    for t in source["traces"].as_array().unwrap() {
        let samples = t["samples"].as_array().unwrap();
        let mut bob = crate::walk_bob::State::default();
        for tick in 1..=120 {
            let v = if t["name"] == "stop" && tick > 60 {
                Vec3::ZERO
            } else {
                vector(&samples[0]["velocity"])
            };
            bob.advance(Motion {
                velocity: v,
                standing_velocity: vector(&samples[0]["platform"]),
                ladder: t["ladder"].as_bool().unwrap(),
                flying: t["flying"].as_bool().unwrap(),
                slip: t["slip"].as_f64().map(|s| s as f32),
                speed: 0.48,
                dt: t["dt"].as_f64().unwrap() as f32,
            });
            if let Some(s) = samples.iter().find(|s| s["tick"] == tick) {
                assert!(
                    (bob.phase.movement - s["phase"].as_f64().unwrap() as f32).abs() < 0.000002,
                    "{} tick{tick} phase",
                    t["name"]
                );
                assert!(
                    (bob.height - s["bob"].as_f64().unwrap() as f32).abs() < 0.000002,
                    "{} tick{tick} bob",
                    t["name"]
                );
                assert!(
                    (65. + crate::locomotion::EYE + 2. * bob.height - vector(&s["eye"]).y).abs()
                        < 0.00001,
                    "{} tick{tick} eye",
                    t["name"]
                );
            }
        }
    }
}
#[test]
fn original_torch_and_lantern_emitters_animate_and_remove_immediately() {
    use crate::world_fire_effects::{Emitters, Kind};
    for c in reference()["torches"].as_array().unwrap() {
        let value = c["value"].as_u64().unwrap() as u32;
        let kind = if value & 1023 == 31 {
            Kind::Torch(value >> 14)
        } else {
            Kind::Lantern
        };
        let cells = std::collections::BTreeMap::from([([0, 65, 0], kind)]);
        let mut emitters = Emitters::default();
        emitters.sync(&cells);
        let e = &mut emitters.items[0];
        assert_eq!(e.pool.position, vector(&c["position"]));
        assert_eq!(e.pool.size, c["size"].as_f64().unwrap() as f32);
        assert_eq!(e.pool.distance, 32.);
        for _ in 0..120 {
            e.pool.draw(Vec3::new(0.5, 66., 3.), Vec3::NEG_Z);
            assert!(!e.pool.simulate(1. / 60.));
        }
        assert!(e.pool.particles.iter().any(|p| p.active && p.slot > 0));
        let serial = e.serial;
        emitters.sync(&cells);
        assert_eq!(emitters.items.len(), 1);
        assert_eq!(emitters.items[0].serial, serial);
        emitters.sync(&Default::default());
        assert!(emitters.items.is_empty());
    }
}
#[test]
fn source_level_15_actual_distance_matches_shared_authority_physics() {
    let source: serde_json::Value =
        serde_json::from_str(include_str!("../tests/fixtures/level-speed24.json")).unwrap();
    let mut world = Terrain::new(42, true);
    for x in -2..=2 {
        for z in -2..=2 {
            world.ensure(IVec2::new(x, z));
        }
    }
    // The original trace uses stone, rather than flat world's soil/grass friction.
    for x in -32..48 {
        for z in -32..48 {
            world.edit(IVec3::new(x, 64, z), 3);
        }
    }
    for c in source["cases"].as_array().unwrap() {
        let factor = crate::level::calculate(crate::level::Inputs {
            level: c["level"].as_f64().unwrap() as f32,
            stamina: c["stamina"].as_f64().unwrap() as f32,
            ..Default::default()
        })
        .speed;
        assert_eq!(factor, c["speed"].as_f64().unwrap() as f32);
        let mut body = crate::locomotion::Body {
            position: [0.5, 65., 0.5],
            standing: Some(3),
            ..Default::default()
        };
        for tick in 1..=180 {
            body.step(
                &world,
                &crate::locomotion::Control {
                    axes: [0., 0., -1.],
                    speed_factor: factor,
                    ..Default::default()
                },
                crate::protocol::DT,
            );
            if let Some(f) = c["frames"]
                .as_array()
                .unwrap()
                .iter()
                .find(|f| f["tick"] == tick)
            {
                assert!(
                    Vec3::from_array(body.position).distance(vector(&f["position"])) < 0.0001,
                    "{} tick{tick} position {:?} vs {}",
                    c["name"],
                    body.position,
                    f["position"]
                );
                assert!(
                    Vec3::from_array(body.velocity).distance(vector(&f["velocity"])) < 0.00001,
                    "{} tick{tick} velocity",
                    c["name"]
                );
            }
        }
    }
}
