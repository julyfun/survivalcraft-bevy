//! Navigation pilot and terrain-safety fixture validation.
use sc_world::{
    locomotion::BodyId,
    navigation::{self, BodyInfo, Context, Orders, Pilot, Target},
    terrain::Terrain,
};
use sc_core::noise::Random;
use bevy::math::{IVec2, IVec3, Vec2, Vec3};
use serde::Deserialize;
use std::io::Read;
#[derive(Deserialize)]
struct Source {
    format: String,
    traces: Vec<Trace>,
    safety: Vec<Safe>,
}
#[derive(Deserialize)]
struct Trace {
    case: Case,
    profile: String,
    loaded_speeds: [f32; 3],
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
struct Case {
    name: String,
    dest: Option<[f32; 3]>,
    speed: Option<f32>,
    range: Option<f32>,
    #[serde(default)]
    ray: bool,
    #[serde(default)]
    wall: bool,
    neighbor: Option<[f32; 3]>,
    #[serde(default)]
    dont: bool,
}
#[derive(Deserialize)]
struct Frame {
    time: f64,
    position: [f32; 3],
    forward: [f32; 3],
    standing: Option<u32>,
    immersion: f32,
    collision: [f32; 3],
    retarget: Option<[f32; 3]>,
    orders: ExpectedOrders,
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
impl ExpectedOrders {
    fn value(&self) -> Orders {
        Orders {
            walk: self.walk.map(Vec2::from_array),
            fly: self.fly.map(Vec3::from_array),
            swim: self.swim.map(Vec3::from_array),
            turn: Vec2::from_array(self.turn),
            jump: self.jump,
        }
    }
}
#[derive(Deserialize)]
struct Expected {
    destination: Option<[f32; 3]>,
    stuck: bool,
    next: f64,
    last_check: f64,
    count: i32,
    above: Option<f64>,
    last_position: Option<[f32; 3]>,
    bodies_next: f64,
    near: Vec<u64>,
    random: u64,
    smooth: bool,
}
#[derive(Deserialize)]
struct Safe {
    value: u32,
    depth: i32,
    risk: bool,
    position: [f32; 3],
    direction: [f32; 3],
    safe: bool,
}
pub fn world() -> Terrain {
    let mut w = Terrain::new(42, true);
    for id in 0..1024 {
        w.collidable[id] = navigation::block(id as u32).collidable;
        w.friction[id] = navigation::block(id as u32).friction;
        w.no_smooth_rise[id] = navigation::block(id as u32).no_smooth;
    }
    for x in -1..=1 {
        for z in -1..=1 {
            w.ensure(IVec2::new(x, z));
        }
    }
    for x in -16..32 {
        for z in -16..32 {
            w.edit(IVec3::new(x, 64, z), 3);
        }
    }
    w
}
pub fn verify() -> Result<serde_json::Value, String> {
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(
        &sc_core::test_fixtures::include_fixture_bytes!("navigation24/pilot.json.gz")[..],
    )
    .read_to_end(&mut raw)
    .map_err(|e| e.to_string())?;
    let source: Source = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    if source.format != "NAVIGATION24/1" {
        return Err("Original navigation identity".into());
    }
    let mut differences = Vec::new();
    let mut frames = 0;
    let mut maximum = 0_f32;
    let profiles = sc_world::body_profile::load(sc_world::body_profile::reference_xml()?)?;
    for t in &source.traces {
        let mut world = world();
        if t.case.wall {
            world.edit(IVec3::new(0, 65, 0), 3);
        }
        let profile = &navigation::data().profiles[&t.profile];
        let loaded = profile.loaded_speeds(&mut Random::new(43));
        if loaded != t.loaded_speeds {
            differences.push(format!("{} loaded speed", t.case.name));
        }
        let mut pilot = Pilot::default();
        let mut random = Random::new(42);
        let mut smooth = true;
        let initial = Vec3::new(0.5, 65., 0.5);
        pilot.set(
            Target {
                point: t.case.dest.map(Vec3::from_array),
                speed: t.case.speed.unwrap_or(0.3),
                range: t.case.range.unwrap_or(1.),
                ray: t.case.ray,
                dont: t.case.dont.then_some(BodyId::Creature(1)),
                ..Default::default()
            },
            initial,
        );
        let mut bodies = vec![BodyInfo {
            id: BodyId::Creature(0),
            position: initial,
            width: profiles[&t.profile].size[0],
        }];
        if let Some(p) = t.case.neighbor {
            bodies.push(BodyInfo {
                id: BodyId::Creature(1),
                position: Vec3::from_array(p),
                width: 0.5,
            });
        }
        let mut space = sc_world::body_space::BodySpace::default();
        for b in &bodies {
            space.update(b.id, b.position);
        }
        let bodies: Vec<_> = space
            .nearby(initial)
            .into_iter()
            .map(|id| {
                bodies
                    .iter()
                    .find(|b| b.id == id)
                    .cloned()
                    .ok_or("Unknown navigation fixture body")
            })
            .collect::<Result<_, _>>()?;
        for (i, f) in t.frames.iter().enumerate() {
            let me = bodies
                .iter()
                .find(|b| b.id == BodyId::Creature(0))
                .ok_or("Missing navigation fixture focus body")?
                .clone();
            if let Some(p) = f.retarget {
                pilot.set(
                    Target {
                        point: Some(Vec3::from_array(p)),
                        speed: 0.3,
                        range: 1.,
                        ..Default::default()
                    },
                    me.position,
                );
            }
            let c = Context {
                time: f.time,
                me,
                forward: Vec3::from_array(f.forward),
                collision: Vec3::from_array(f.collision),
                standing: f.standing.is_some(),
                immersion: f.immersion,
                walk: loaded[0],
                fly: loaded[1],
                swim: loaded[2],
                air_walk: profile.in_air_walk_factor,
                bodies: &bodies,
            };
            let orders = pilot.update(&mut random, &c, &world, &mut smooth, &Orders::default());
            let expected = f.orders.value();
            let error = orders
                .walk
                .zip(expected.walk)
                .map_or(0., |(a, b)| (a - b).abs().max_element())
                .max(
                    orders
                        .fly
                        .zip(expected.fly)
                        .map_or(0., |(a, b)| (a - b).abs().max_element()),
                )
                .max(
                    orders
                        .swim
                        .zip(expected.swim)
                        .map_or(0., |(a, b)| (a - b).abs().max_element()),
                )
                .max((orders.turn - expected.turn).abs().max_element())
                .max((orders.jump - expected.jump).abs());
            maximum = maximum.max(error);
            let near: Vec<_> = pilot
                .nearby
                .iter()
                .map(|b| match b.id {
                    BodyId::Creature(id) => id,
                    _ => unreachable!(),
                })
                .collect();
            let e = &f.state;
            if (error > 0.000002
                || orders.walk.is_some() != expected.walk.is_some()
                || orders.fly.is_some() != expected.fly.is_some()
                || orders.swim.is_some() != expected.swim.is_some()
                || pilot.target.point.map(|v| v.to_array()) != e.destination
                || pilot.stuck != e.stuck
                || pilot.next != e.next
                || pilot.last_check != e.last_check
                || pilot.count != e.count
                || pilot.above != e.above
                || pilot.last_position.map(|v| v.to_array()) != e.last_position
                || pilot.bodies_next != e.bodies_next
                || near != e.near
                || random.state() != e.random
                || smooth != e.smooth)
                && differences.len() < 20
            {
                differences.push(format!("{} frame {}: order error {error}, actual {:?}; expected walk {:?}, next {} / {}, count {} / {}, nearby {:?}/{:?}",t.case.name,i+1,orders,expected.walk,pilot.next,e.next,pilot.count,e.count,near,e.near));
            }
            if f.position != [0.5, 65., 0.5] {
                return Err("Stationary source context mismatch".into());
            }
            frames += 1;
        }
    }
    for (i, c) in source.safety.iter().enumerate() {
        let mut w = world();
        for x in -3..=3 {
            for z in -3..=3 {
                for y in 56..=66 {
                    w.edit(IVec3::new(x, y, z), 0);
                }
                w.edit(IVec3::new(x, 65 - c.depth, z), c.value);
            }
        }
        if navigation::safe(
            &w,
            Vec3::from_array(c.position),
            Vec3::from_array(c.direction),
            c.risk,
        ) != c.safe
            && differences.len() < 20
        {
            differences.push(format!("terrain safety {i}"));
        }
    }
    Ok(
        serde_json::json!({"traces":source.traces.len(),"frames":frames,"terrain_safety_queries":source.safety.len(),"maximum_order_error":maximum,"differences":differences}),
    )
}

pub fn verify_autojump() -> Result<serde_json::Value, String> {
    #[derive(Deserialize)]
    struct Source {
        format: String,
        traces: Vec<Trace>,
    }
    #[derive(Deserialize)]
    struct Trace {
        case: Case,
        position: [f32; 3],
        cells: Vec<[i32; 4]>,
        strength: f32,
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Case {
        name: String,
        walk: Option<[f32; 2]>,
        collision: [f32; 2],
        #[serde(default)]
        body: bool,
        #[serde(default)]
        disabled: bool,
        #[serde(default)]
        crouch: f32,
        #[serde(default)]
        jump: f32,
    }
    #[derive(Deserialize)]
    struct Frame {
        time: f64,
        jump: f32,
        last: f64,
        collided: bool,
    }
    let source: Source = serde_json::from_slice(sc_core::test_fixtures::include_json!(
        "navigation24/autojump.json"
    ))
    .map_err(|e| e.to_string())?;
    if source.format != "AUTOJUMP24/1" {
        return Err("Original AutoJump identity".into());
    }
    let mut differences = Vec::new();
    let mut frames = 0;
    let mut jumps = 0;
    for t in &source.traces {
        let mut w = world();
        for c in &t.cells {
            w.edit(IVec3::new(c[0], c[1], c[2]), c[3] as u32);
        }
        let mut state = navigation::AutoJump::default();
        for (i, f) in t.frames.iter().enumerate() {
            state.collided = t.case.body;
            let got = state.update(
                &w,
                &navigation::JumpContext {
                    time: f.time,
                    position: Vec3::from_array(t.position),
                    right: Vec3::X,
                    forward: Vec3::NEG_Z,
                    collision: Vec3::new(t.case.collision[0], 0., t.case.collision[1]),
                    last_walk: t.case.walk.map(Vec2::from_array),
                    crouch: t.case.crouch,
                    enabled: !t.case.disabled,
                    strength: t.strength,
                    jump: t.case.jump,
                },
            );
            if (got != f.jump || state.last != f.last || state.collided != f.collided)
                && differences.len() < 20
            {
                differences.push(format!(
                    "{} frame {}: jump {} / {}, last {} / {}",
                    t.case.name,
                    i + 1,
                    got,
                    f.jump,
                    state.last,
                    f.last
                ));
            }
            if got > t.case.jump {
                jumps += 1;
            }
            frames += 1;
        }
    }
    Ok(
        serde_json::json!({"traces":source.traces.len(),"frames":frames,"jumps_above_existing_order":jumps,"differences":differences}),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn reference_pilot_scheduling_avoidance_and_terrain_safety() {
        let r = super::verify().unwrap();
        std::fs::write(
            sc_core::test_fixtures::workspace_path("validation/navigation-pilot-source-report.json"),
            serde_json::to_string_pretty(&r).unwrap(),
        )
        .unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
    #[test]
    fn reference_autojump_gates_strength_and_cooldown() {
        let r = super::verify_autojump().unwrap();
        std::fs::write(
            sc_core::test_fixtures::workspace_path("validation/navigation-autojump-source-report.json"),
            serde_json::to_string_pretty(&r).unwrap(),
        )
        .unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
