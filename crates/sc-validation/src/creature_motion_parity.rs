//! Actual source creature locomotion and coupled one-metre obstacle trajectories.
use sc_world::{
    creatures::motion::{Drive, Motion, Rotation},
    locomotion::{Body, BodyId, Control},
    navigation::{AutoJump, BodyInfo, Context, JumpContext, Orders, Pilot, Target},
};
use sc_core::noise::Random;
use bevy::math::{IVec3, Vec2, Vec3};
use serde::Deserialize;
use std::io::Read;
#[derive(Deserialize)]
struct Source {
    format: String,
    traces: Vec<Trace>,
    coupled: Vec<Coupled>,
}
#[derive(Deserialize)]
struct Trace {
    case: Case,
    template: String,
    initial: Expected,
    loaded_speeds: [f32; 3],
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
struct Case {
    name: String,
    walk: Option<[f32; 2]>,
    fly: Option<[f32; 3]>,
    swim: Option<[f32; 3]>,
    #[serde(default)]
    turn: f32,
    look: Option<[f32; 2]>,
    #[serde(default)]
    immersion: f32,
    standing: Option<u32>,
    #[serde(default)]
    jump: f32,
    #[serde(default)]
    stun: f32,
    #[serde(default)]
    dead: bool,
}
#[derive(Deserialize)]
struct Frame {
    tick: u32,
    time: f64,
    state: Expected,
}
#[derive(Deserialize)]
struct Coupled {
    case: CoupledCase,
    dest: [f32; 3],
    cells: Vec<[i32; 4]>,
    initial: Expected,
    loaded_speeds: [f32; 3],
    frames: Vec<CoupledFrame>,
}
#[derive(Deserialize)]
struct CoupledCase {
    name: String,
    template: String,
}
#[derive(Deserialize)]
struct CoupledFrame {
    tick: u32,
    time: f64,
    orders: ExpectedOrders,
    pilot: serde_json::Value,
    autojump: f64,
    state: Expected,
}
#[derive(Deserialize)]
struct ExpectedOrders {
    walk: Option<[f32; 2]>,
    fly: Option<[f32; 3]>,
    swim: Option<[f32; 3]>,
    turn: [f32; 2],
    jump: f32,
}
#[derive(Deserialize)]
struct Expected {
    position: [f32; 3],
    velocity: [f32; 3],
    rotation: [f32; 4],
    right: [f32; 3],
    forward: [f32; 3],
    look: [f32; 2],
    look_order: [f32; 2],
    last_walk: Option<[f32; 2]>,
    last_turn: [f32; 2],
    last_jump: f32,
    stun: f32,
    slip: Option<f32>,
    burst: f32,
    gravity: bool,
    ground_drag: bool,
    water_drag: bool,
    standing: Option<u32>,
    collision: [f32; 3],
    smooth: bool,
}
fn difference(m: &Motion, b: &Body, e: &Expected) -> (f32, bool) {
    let actual = b
        .position
        .iter()
        .chain(&b.velocity)
        .copied()
        .chain(m.rotation.0)
        .chain(m.rotation.right().to_array())
        .chain(m.rotation.forward().to_array())
        .chain(m.look.to_array())
        .chain(m.look_order.to_array())
        .chain(m.last_turn.to_array())
        .chain([m.last_jump, b.stun_time, m.burst])
        .chain(b.motion.collision);
    let expected = e
        .position
        .iter()
        .chain(&e.velocity)
        .copied()
        .chain(e.rotation)
        .chain(e.right)
        .chain(e.forward)
        .chain(e.look)
        .chain(e.look_order)
        .chain(e.last_turn)
        .chain([e.last_jump, e.stun, e.burst])
        .chain(e.collision);
    let error = actual
        .zip(expected)
        .map(|(a, b)| (a - b).abs())
        .fold(0., f32::max)
        .max(
            m.last_walk
                .zip(e.last_walk)
                .map_or(0., |(a, b)| (a - Vec2::from_array(b)).abs().max_element()),
        )
        .max(b.motion.slip.zip(e.slip).map_or(0., |(a, b)| (a - b).abs()));
    let same = m.last_walk.is_some() == e.last_walk.is_some()
        && b.motion.slip.is_some() == e.slip.is_some()
        && b.motion.gravity == e.gravity
        && b.motion.ground_drag == e.ground_drag
        && b.motion.water_drag == e.water_drag
        && b.standing == e.standing
        && b.motion.smooth_rise == e.smooth;
    (error, same)
}
pub fn verify() -> Result<serde_json::Value, String> {
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(
        sc_core::test_fixtures::include_fixture_bytes!("navigation24/motion.json.gz"),
    )
    .read_to_end(&mut raw)
    .map_err(|e| e.to_string())?;
    let source: Source = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    if source.format != "CREATURE-MOTION24/1" {
        return Err("Original creature motion identity".into());
    }
    let defs = sc_world::creatures::test_defs()?;
    let mut differences = Vec::new();
    let mut maximum = 0_f32;
    let mut maximum_coupled = 0_f32;
    let mut frames = 0;
    let mut coupled_frames = 0;
    let mut routes = Vec::new();
    for t in &source.traces {
        let p = &defs.navigation[&t.template];
        let world = crate::navigation_parity::world();
        let speeds = p.loaded_speeds(&mut Random::new(43));
        let mut m = Motion {
            rotation: Rotation(t.initial.rotation),
            speeds,
            ..Default::default()
        };
        let mut b = Body {
            profile: defs.bodies[&t.template],
            position: t.initial.position,
            velocity: t.initial.velocity,
            stun_time: t.case.stun,
            ..Default::default()
        };
        if speeds != t.loaded_speeds {
            differences.push(format!("{} loaded speeds", t.case.name));
        }
        for f in &t.frames {
            b.standing = Some(t.case.standing.unwrap_or(3));
            b.immersion_factor = t.case.immersion;
            m.look = Vec2::from_array(t.case.look.unwrap_or([0.; 2]));
            m.look_order = Vec2::ZERO;
            let orders = Orders {
                walk: t.case.walk.map(Vec2::from_array),
                fly: t.case.fly.map(Vec3::from_array),
                swim: t.case.swim.map(Vec3::from_array),
                turn: Vec2::new(t.case.turn, 0.),
                jump: if f.tick == 10 { t.case.jump } else { 0. },
                climb: None,
            };
            m.update(
                &mut b,
                &world,
                &Drive {
                    profile: p,
                    orders: &orders,
                    dt: sc_world::protocol::DT,
                    health: if t.case.dead { 0. } else { 1. },
                    embedded: false,
                },
            );
            let (error, same) = difference(&m, &b, &f.state);
            maximum = maximum.max(error);
            if (error > 0.000004 || !same) && differences.len() < 20 {
                differences.push(format!("{} frame {} error {error}, flags {same}, velocity {:?}/{:?}, rotation {:?}/{:?}",t.case.name,f.tick,b.velocity,f.state.velocity,m.rotation.0,f.state.rotation));
            }
            let _ = f.time;
            frames += 1;
        }
    }
    for t in &source.coupled {
        let p = &defs.navigation[&t.case.template];
        let mut world = crate::navigation_parity::world();
        for c in &t.cells {
            world.edit(IVec3::new(c[0], c[1], c[2]), c[3] as u32);
        }
        let speeds = p.loaded_speeds(&mut Random::new(43));
        if speeds != t.loaded_speeds {
            differences.push(format!("{} loaded speeds", t.case.name));
        }
        let mut m = Motion {
            rotation: Rotation(t.initial.rotation),
            speeds,
            ..Default::default()
        };
        let mut b = Body {
            profile: defs.bodies[&t.case.template],
            position: t.initial.position,
            velocity: t.initial.velocity,
            standing: t.initial.standing,
            ..Default::default()
        };
        b.profile.walk = speeds[0];
        let mut pilot = Pilot::default();
        let mut random = Random::new(42);
        let mut auto = AutoJump::default();
        let mut fluids = sc_world::fluids::Fluids::default();
        pilot.set(
            Target {
                point: Some(Vec3::from_array(t.dest)),
                speed: 0.3,
                range: 1.,
                ignore_height: true,
                ..Default::default()
            },
            Vec3::from_array(b.position),
        );
        let mut peak = b.position[1];
        let mut jumps = 0;
        for f in &t.frames {
            let me = BodyInfo {
                id: BodyId::Creature(0),
                position: Vec3::from_array(b.position),
                width: b.profile.size[0],
            };
            let body_list = [me.clone()];
            let c = Context {
                time: f.time,
                me,
                forward: m.rotation.forward(),
                collision: Vec3::from_array(b.motion.collision),
                standing: b.standing.is_some(),
                immersion: b.immersion_factor,
                walk: speeds[0],
                fly: speeds[1],
                swim: speeds[2],
                air_walk: p.in_air_walk_factor,
                climb: false,
                bodies: &body_list,
            };
            let mut orders = pilot.update(
                &mut random,
                &c,
                &world,
                &mut b.motion.smooth_rise,
                &Orders::default(),
            );
            orders.jump = auto.update(
                &world,
                &JumpContext {
                    time: f.time,
                    position: Vec3::from_array(b.position),
                    right: m.rotation.right(),
                    forward: m.rotation.forward(),
                    collision: Vec3::from_array(b.motion.collision),
                    last_walk: m.last_walk,
                    crouch: b.crouch,
                    enabled: p.auto_jump,
                    strength: p.jump_strength,
                    jump: orders.jump,
                },
            );
            if orders.jump > 0. {
                jumps += 1;
            }
            let expected_orders = Orders {
                walk: f.orders.walk.map(Vec2::from_array),
                fly: f.orders.fly.map(Vec3::from_array),
                swim: f.orders.swim.map(Vec3::from_array),
                turn: Vec2::from_array(f.orders.turn),
                jump: f.orders.jump,
                climb: None,
            };
            m.update(
                &mut b,
                &world,
                &Drive {
                    profile: p,
                    orders: &orders,
                    dt: sc_world::protocol::DT,
                    health: 1.,
                    embedded: false,
                },
            );
            b.integrate(
                &world,
                &Control::default(),
                sc_world::protocol::DT,
                &mut [],
                &mut fluids,
                f.time,
            );
            peak = peak.max(b.position[1]);
            let (error, same) = difference(&m, &b, &f.state);
            maximum_coupled = maximum_coupled.max(error);
            let order_error = orders
                .walk
                .zip(expected_orders.walk)
                .map_or(0., |(a, b)| (a - b).abs().max_element())
                .max((orders.turn - expected_orders.turn).abs().max_element())
                .max((orders.jump - expected_orders.jump).abs());
            if (error > 0.00003
                || !same
                || auto.last != f.autojump
                || Some(pilot.stuck) != f.pilot["stuck"].as_bool()
                || orders.walk.is_some() != expected_orders.walk.is_some()
                || order_error > 0.000002)
                && differences.len() < 20
            {
                differences.push(format!("{} frame {} error {error}, flags {same}, orders {order_error}, position {:?}/{:?}, velocity {:?}/{:?}",t.case.name,f.tick,b.position,f.state.position,b.velocity,f.state.velocity));
            }
            coupled_frames += 1;
        }
        routes.push(serde_json::json!({"case":t.case.name,"peak_feet_y":peak,"final_position":b.position,"jump_frames":jumps}));
    }
    Ok(
        serde_json::json!({"motion_traces":source.traces.len(),"motion_frames":frames,"coupled_traces":source.coupled.len(),"coupled_frames":coupled_frames,"maximum_motion_error":maximum,"maximum_coupled_error":maximum_coupled,"routes":routes,"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_creature_locomotion_and_pilot_autojump_body_one_metre() {
        let r = super::verify().unwrap();
        std::fs::write(
            sc_core::test_fixtures::workspace_path("validation/navigation-motion-source-report.json"),
            serde_json::to_string_pretty(&r).unwrap(),
        )
        .unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
