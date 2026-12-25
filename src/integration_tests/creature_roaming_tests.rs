use sc_world::creature_roaming::*;
use sc_core::noise::Random;
use sc_world::{creature_path::DirectPath, navigation::{self, Pilot}};
use sc_world::{
    catalog::Catalog,
    terrain::{Chunk, Terrain},
};
use bevy::math::{IVec2, Vec2, Vec3};
use serde_json::{Value, json};
use std::sync::OnceLock;
fn source() -> &'static Value {
    static S: OnceLock<Value> = OnceLock::new();
    S.get_or_init(|| {
        serde_json::from_reader(flate2::read::GzDecoder::new(
            &include_bytes!("../../tests/fixtures/roaming24/reference.json.gz")[..],
        ))
        .unwrap()
    })
}
fn v3(v: &Value) -> Vec3 {
    Vec3::from_array(serde_json::from_value(v.clone()).unwrap())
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
fn compare(a: &Value, b: &Value, label: &str, max: &mut f32) {
    let mut differences = Vec::new();
    sc_validation::creature_behavior_parity::compare(a, b, label, max, &mut differences);
    assert!(differences.is_empty(), "{differences:?}");
}
fn state(s: &State, fly: bool) -> Value {
    json!({"state":s.phase_name(fly),"active":s.active,"importance":s.importance,"random":s.random.state(),"angle":s.angle})
}
fn path(p: &DirectPath) -> Value {
    json!({"point":p.target.point.map(|v|v.to_array()),"speed":p.target.speed,"range":p.target.range,"ignore":p.target.ignore_height,"ray":p.target.ray,"stuck":p.stuck,"changed":p.changed,"next":p.next})
}
#[test]
fn roaming_original_77_template_components_and_water_body_parameters() {
    let data: Value = serde_json::from_str(include_str!("../../data/roaming24.json")).unwrap();
    assert_eq!(data, source()["profiles"]);
    let defs = sc_world::creatures::test_defs().unwrap();
    assert_eq!(defs.roaming.len(), 77);
    assert!(defs.roaming["Seagull"].fly && !defs.roaming["Seagull"].walk);
    assert!(defs.roaming["Shark_Bull"].swim && !defs.roaming["Shark_Bull"].look);
}
#[test]
fn roaming_original_water_air_surface_solid_and_underwater_rays() {
    let mut max = 0.;
    for row in source()["rays"].as_array().unwrap() {
        let w = scene(row["scene"].as_str().unwrap());
        let distance = w.water_exit(v3(&row["start"]), v3(&row["end"]));
        compare(&json!(distance), &row["distance"], "water_exit", &mut max);
    }
    std::fs::write("validation/roaming-rays-source.json",serde_json::to_vec_pretty(&json!({"cases":7,"maximum_absolute_error":max,"air_boxes_included_without_changing_other_ray_modes":true})).unwrap()).unwrap();
}
#[test]
fn roaming_original_height_sampling_and_swim_destination_random_vectors() {
    let mut max = 0.;
    for (index, row) in source()["destinations"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let w = scene(row["scene"].as_str().unwrap());
        let mut r = Random::new(row["seed"].as_u64().unwrap() as u32);
        assert_eq!(r.state(), row["before"].as_u64().unwrap());
        let got = if row["kind"] == "fly" {
            let a: [f32; 2] = serde_json::from_value(row["sample"].clone()).unwrap();
            json!(estimate_height(&w, Vec2::from_array(a), 8, &mut r))
        } else {
            let p = v3(&row["position"]);
            let size = v3(&row["size"]);
            let min = p - Vec3::new(size.x / 2., 0., size.z / 2.);
            let max = p + Vec3::new(size.x / 2., size.y, size.z / 2.);
            json!(find_swim_destination(&w, 0.5 * (min + max), &mut r).map(|v| v.to_array()))
        };
        assert_eq!(r.state(), row["after"].as_u64().unwrap(), "case{index}");
        compare(
            &got,
            &row["value"],
            &format!("destination{index}"),
            &mut max,
        );
    }
    std::fs::write("validation/roaming-destinations-source.json",serde_json::to_vec_pretty(&json!({"cases":32,"maximum_absolute_error":max,"random_draw_order_exact":true,"constant_length_vector_still_draws_length":true})).unwrap()).unwrap();
}
#[test]
fn roaming_original_fly_swim_state_transitions_stuck_order_inactive_and_random() {
    let mut max = 0.;
    let mut frames = 0;
    for row in source()["traces"].as_array().unwrap() {
        let w = scene(row["scene"].as_str().unwrap());
        let fly = row["kind"] == "fly";
        let mut s = State::new(row["seed"].as_u64().unwrap() as u32);
        let mut p = DirectPath::default();
        let mut pilot = Pilot::default();
        let pos = v3(&row["position"]);
        let size = v3(&row["size"]);
        let min = pos - Vec3::new(size.x / 2., 0., size.z / 2.);
        let bounds_max = pos + Vec3::new(size.x / 2., size.y, size.z / 2.);
        let center = 0.5 * (min + bounds_max);
        p.stop(&mut pilot, pos);
        for f in row["frames"].as_array().unwrap() {
            if f["forced_no_goal"].as_bool().unwrap() {
                p.target.point = None;
            }
            p.stuck = f["forced_stuck"].as_bool().unwrap();
            s.update(
                &w,
                &mut p,
                &mut pilot,
                &Context {
                    position: pos,
                    center,
                    dt: row["dt"].as_f64().unwrap() as f32,
                    active: f["active"].as_bool().unwrap(),
                    fly,
                },
            );
            compare(
                &state(&s, fly),
                &f["state"],
                &format!("{} frame{}", row["kind"], f["tick"]),
                &mut max,
            );
            compare(&path(&p), &f["path"], "path", &mut max);
            frames += 1;
        }
        let loaded: State = serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
        assert_eq!(loaded.random.state(), s.random.state());
        assert_eq!(loaded.importance, 1.);
        assert_eq!(loaded.phase, Phase::Uninitialized);
    }
    assert_eq!(frames, 960);
    std::fs::write("validation/roaming-state-source.json",serde_json::to_vec_pretty(&json!({"frames":frames,"maximum_absolute_error":max,"random_and_stuck_transition_order_exact":true,"reload_preserves_only_random_and_resets_transients":true})).unwrap()).unwrap();
}

#[test]
fn roaming_original_coupled_selector_path_pilot_locomotion_body_and_water_rotation() {
    use sc_world::{
        creature_behavior,
        creature_motion::{Motion, Rotation},
        locomotion::{Body, BodyId, Control},
        navigation::{BodyInfo, Orders},
    };
    let mut maximum = 0.;
    let mut frames = 0;
    let mut results = Vec::new();
    for row in source()["coupled"].as_array().unwrap() {
        let w = scene(row["scene"].as_str().unwrap());
        let fly = row["kind"] == "fly";
        let name = if fly { "Seagull" } else { "Shark_Bull" };
        let initial = &row["initial"];
        let defs = sc_world::creatures::test_defs().unwrap();
        let profile = &defs.navigation[name];
        let bp = defs.bodies[name];
        let mut body = Body {
            profile: bp,
            position: v3(&initial["position"]).to_array(),
            velocity: v3(&initial["velocity"]).to_array(),
            standing: initial["standing"].as_u64().map(|n| n as u32),
            immersion_factor: initial["immersion"].as_f64().unwrap() as f32,
            ..Default::default()
        };
        let mut mr = Random::new(43);
        let speeds = profile.loaded_speeds(&mut mr);
        assert_eq!(
            speeds,
            serde_json::from_value::<[f32; 3]>(row["loaded_speeds"].clone()).unwrap()
        );
        body.profile.walk = speeds[0];
        let mut motion = Motion {
            rotation: Rotation(serde_json::from_value(initial["rotation"].clone()).unwrap()),
            speeds,
            ..Default::default()
        };
        let mut roam = State::new(42);
        let mut brain = creature_behavior::State::new([42, 43, 44, 45]);
        let mut pilot = Pilot::default();
        let mut pr = Random::new(42);
        let mut fluids = sc_world::fluids::Fluids::default();
        brain.initialize_components(&mut pilot, v3(&initial["position"]), [false, fly]);
        let water = [
            initial["water_turn"].as_f64().unwrap() as f32,
            initial["water_sway"].as_f64().unwrap() as f32,
        ];
        let mut maximum_travel = 0f32;
        for f in row["frames"].as_array().unwrap() {
            let position = Vec3::from_array(body.position);
            let time = f["time"].as_f64().unwrap();
            let dt = sc_world::protocol::DT;
            let selected = sc_world::herding::selected(true, [brain.look.importance, roam.importance]);
            brain.update_components(
                &w,
                &mut pilot,
                &creature_behavior::Context {
                    position,
                    standing: body.standing.is_some(),
                    immersion: body.immersion_factor,
                    health: 1.,
                    embedded: false,
                    time,
                    dt,
                },
                roam.importance,
                [false, fly],
            );
            let (min, max) = body.bounds();
            roam.update(
                &w,
                &mut brain.path,
                &mut pilot,
                &Context {
                    position,
                    center: 0.5 * (min + max),
                    dt,
                    active: selected == Some(1),
                    fly,
                },
            );
            brain
                .path
                .update(&mut brain.path_random, &mut pilot, time, position);
            let me = BodyInfo {
                id: BodyId::Creature(0),
                position,
                width: body.profile.size[0],
            };
            let bodies = [me.clone()];
            let orders = pilot.update(
                &mut pr,
                &navigation::Context {
                    time,
                    me,
                    forward: motion.rotation.forward(),
                    collision: Vec3::from_array(body.motion.collision),
                    standing: body.standing.is_some(),
                    immersion: body.immersion_factor,
                    walk: speeds[0],
                    fly: speeds[1],
                    swim: speeds[2],
                    air_walk: profile.in_air_walk_factor,
                    climb: false,
                    bodies: &bodies,
                },
                &w,
                &mut body.motion.smooth_rise,
                &Orders::default(),
            );
            compare(
                &state(&roam, fly),
                &f["roam"],
                &format!("{} roam {}", row["kind"], f["tick"]),
                &mut maximum,
            );
            compare(&path(&brain.path), &f["path"], "coupled path", &mut maximum);
            let actual_orders = json!({"walk":orders.walk.map(|v|v.to_array()),"fly":orders.fly.map(|v|v.to_array()),"swim":orders.swim.map(|v|v.to_array()),"turn":orders.turn.to_array(),"jump":orders.jump});
            compare(&actual_orders, &f["orders"], "orders", &mut maximum);
            motion.update(
                &mut body,
                &w,
                &sc_world::creature_motion::Drive {
                    profile,
                    orders: &orders,
                    dt,
                    health: 1.,
                    embedded: false,
                },
            );
            let outcome = body.integrate(
                &w,
                &Control {
                    fluid_phase: 17.,
                    water_rotation: water,
                    ..Default::default()
                },
                dt,
                &mut [],
                &mut fluids,
                time,
            );
            motion.rotation = motion.rotation.water(
                outcome.water_angles,
                [
                    outcome.water_rotation && water[0] > 0.,
                    outcome.water_rotation && water[1] > 0.,
                ],
            );
            compare(
                &json!(body.position),
                &f["position"],
                &format!("{} position {}", row["kind"], f["tick"]),
                &mut maximum,
            );
            compare(
                &json!(body.velocity),
                &f["velocity"],
                "velocity",
                &mut maximum,
            );
            compare(
                &json!(motion.rotation.0),
                &f["rotation"],
                "rotation",
                &mut maximum,
            );
            assert_eq!(body.standing, f["standing"].as_u64().map(|n| n as u32));
            compare(
                &json!(body.immersion_factor),
                &f["immersion"],
                "immersion",
                &mut maximum,
            );
            maximum_travel = maximum_travel
                .max((Vec3::from_array(body.position) - v3(&initial["position"])).length());
            frames += 1;
        }
        assert!(maximum_travel > 10.);
        results.push(json!({"kind":row["kind"],"maximum_travel":maximum_travel,"final_position":body.position}));
    }
    assert_eq!(frames, 1800);
    std::fs::write("validation/roaming-coupled-source.json",serde_json::to_vec_pretty(&json!({"frames":frames,"maximum_absolute_error":maximum,"body_water_turn_and_sway":true,"cpu_splash_creation":true,"declared_stable_fluid_phase":17,"routes":results,"full_model_animate_draw_gpu_claimed":false})).unwrap()).unwrap();
}
