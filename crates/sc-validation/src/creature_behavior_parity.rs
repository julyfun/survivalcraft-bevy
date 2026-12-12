//! Compare against reference creature behavior fixtures, including RNG and state clocks.
use sc_world::{
    creature_behavior::{self as behavior, Context as BehaviorContext, State, Voice},
    creature_motion::{Drive, Motion, Rotation},
    locomotion::{Body, BodyId, Control},
    material_audio,
    navigation::{self, AutoJump, BodyInfo, Context, JumpContext, Orders, Pilot},
};
use sc_core::noise::Random;
use bevy::math::{IVec3, Vec3};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::Read;
#[derive(Deserialize)]
struct Source {
    format: String,
    destinations: Vec<Destination>,
    traces: Vec<Trace>,
}
#[derive(Deserialize)]
struct Destination {
    terrain: String,
    seed: u32,
    position: [f32; 3],
    cells: Vec<[i32; 4]>,
    before: u64,
    after: u64,
    destination: [f32; 3],
}
#[derive(Deserialize)]
struct Trace {
    case: Case,
    initial: Initial,
    loaded_speeds: [f32; 3],
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
struct Case {
    name: String,
    seed: u32,
    template: String,
    #[serde(default)]
    coupled: bool,
    #[serde(default)]
    air: bool,
    #[serde(default)]
    water: bool,
}
#[derive(Deserialize)]
struct Initial {
    position: [f32; 3],
    velocity: [f32; 3],
    rotation: [f32; 4],
    standing: Option<u32>,
}
#[derive(Deserialize)]
struct Frame {
    tick: u32,
    time: f64,
    health: f32,
    state: Value,
    pilot: Value,
    look_random_order: bool,
    look: [f32; 2],
    look_order: [f32; 2],
    position: [f32; 3],
    velocity: [f32; 3],
    rotation: [f32; 4],
    sounds: Value,
}
pub fn compare(
    actual: &Value,
    expected: &Value,
    path: &str,
    max: &mut f32,
    differences: &mut Vec<String>,
) {
    match (actual, expected) {
        (Value::Object(a), Value::Object(b)) => {
            for (key, value) in b {
                compare(
                    a.get(key).unwrap_or(&Value::Null),
                    value,
                    &format!("{path}.{key}"),
                    max,
                    differences,
                );
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (i, (av, bv)) in a.iter().zip(b).enumerate() {
                compare(av, bv, &format!("{path}[{i}]"), max, differences);
            }
        }
        (Value::Number(a), Value::Number(b)) => {
            let exact = if a.is_u64() && b.is_u64() {
                a.as_u64() == b.as_u64()
            } else if path.ends_with(".next")
                || path.ends_with(".last_sound")
                || path.ends_with(".last_check")
                || path.ends_with(".bodies_next")
                || path.ends_with(".at")
                || path.ends_with(".last_search")
                || path.ends_with(".path_next")
                || path.ends_with(".miner_last")
            {
                a.as_f64() == b.as_f64()
            } else {
                a.as_f64().zip(b.as_f64()).is_some_and(|(a, b)| {
                    let error = (a as f32 - b as f32).abs();
                    *max = max.max(error);
                    error <= 0.00003
                })
            };
            if !exact && differences.len() < 20 {
                differences.push(format!("{path}: {a} / {b}"));
            }
        }
        _ => {
            if actual != expected && differences.len() < 20 {
                differences.push(format!("{path}: {actual} / {expected}"));
            }
        }
    }
}
fn state(s: &State, v: &Voice, clips: u64) -> Value {
    let p = &s.path;
    json!({"walk":{"active":s.walk.active,"state":if s.walk.running{"Walk"}else{"Inactive"},"importance":s.walk.importance,"random":s.walk_random.state()},
    "look":{"active":s.look.active,"state":if s.look.running{"LookAround"}else{"Inactive"},"importance":s.look.importance,"remaining":s.look.remaining,"random":s.look_random.state()},
    "path":{"state":p.state.name(),"destination":p.target.point.map(|v| v.to_array()),"speed":p.target.speed,"range":p.target.range,"ignore":p.target.ignore_height,"ray":p.target.ray,"stuck":p.stuck,"changed":p.changed,"next":p.next,"congestion":p.congestion,"random":s.path_random.state()},
    "random_look":s.random_look_point.to_array(),"model_random":s.model_random.state(),"sound_random":v.random.state(),"last_sound":v.last,"clip_random":clips})
}
fn pilot_state(p: &Pilot, r: &Random, smooth: bool) -> Value {
    json!({"destination":p.target.point.map(|v| v.to_array()),"stuck":p.stuck,"next":p.next,"last_check":p.last_check,"count":p.count,"above":p.above,"last_position":p.last_position.map(|v| v.to_array()),"bodies_next":p.bodies_next,"near":p.nearby.iter().map(|_|0).collect::<Vec<_>>(),"random":r.state(),"smooth":smooth})
}
pub fn verify() -> Result<Value, String> {
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(
        &sc_core::test_fixtures::include_fixture_bytes!("behavior24/reference.json.gz")[..],
    )
    .read_to_end(&mut raw)
    .map_err(|e| e.to_string())?;
    let source: Source = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    if source.format != "BEHAVIOR24/1" {
        return Err("Wrong behavior fixture".into());
    }
    let profiles = sc_world::body_profile::load(sc_world::body_profile::reference_xml()?)?;
    let mut differences = Vec::new();
    let mut max = 0_f32;
    let mut frames = 0;
    let mut coupled_frames = 0;
    let mut queued = 0;
    let mut look_frames = 0;
    let mut walk_frames = 0;
    for c in &source.destinations {
        let mut w = crate::navigation_parity::world();
        for v in &c.cells {
            w.edit(IVec3::new(v[0], v[1], v[2]), v[3] as u32);
        }
        let mut random = Random::new(c.seed);
        random.unit();
        assert_eq!(random.state(), c.before);
        let actual = behavior::find_destination(&w, Vec3::from_array(c.position), &mut random);
        compare(
            &json!(actual.to_array()),
            &json!(c.destination),
            &format!("destination {} {}", c.terrain, c.seed),
            &mut max,
            &mut differences,
        );
        if random.state() != c.after {
            differences.push(format!("{} {} destination RNG", c.terrain, c.seed));
        }
    }
    for t in &source.traces {
        let w = crate::navigation_parity::world();
        let p = &navigation::data().profiles[&t.case.template];
        let voice_profile = &behavior::data().profiles[&t.case.template];
        let seed = t.case.seed;
        let mut s = State::new([seed, seed + 1, seed + 2, seed + 3]);
        let mut voice = Voice::new(seed + 4);
        let mut audio = material_audio::State::new(0, seed + 5);
        let speeds = p.loaded_speeds(&mut Random::new(seed + 1));
        if speeds != t.loaded_speeds {
            differences.push(format!("{} speeds", t.case.name));
        }
        let mut motion = Motion {
            rotation: Rotation(t.initial.rotation),
            speeds,
            ..Default::default()
        };
        let mut body = Body {
            profile: profiles[&t.case.template],
            position: t.initial.position,
            velocity: t.initial.velocity,
            standing: t.initial.standing,
            ..Default::default()
        };
        body.profile.walk = speeds[0];
        let mut pilot = Pilot::default();
        let mut pilot_random = Random::new(seed);
        let mut auto = AutoJump::default();
        let mut fluids = sc_world::fluids::Fluids::default();
        for f in &t.frames {
            if !t.case.coupled {
                body.standing = (!t.case.air).then_some(3);
                body.immersion_factor = if t.case.water { 0.8 } else { 0. };
            }
            let position = Vec3::from_array(body.position);
            let idle = s.update(
                &w,
                &mut pilot,
                &BehaviorContext {
                    position,
                    standing: body.standing.is_some(),
                    immersion: body.immersion_factor,
                    health: f.health,
                    embedded: false,
                    time: f.time,
                    dt: sc_world::protocol::DT,
                },
            );
            let mut sounds = Vec::new();
            for _ in 0..idle {
                if let Some((directory, pitch, minimum)) = voice.idle(voice_profile, false, f.time)
                    && let Some(sound) = audio.select_paths(
                        &behavior::data().directories[directory],
                        1.,
                        pitch,
                        position,
                        minimum,
                        f.time,
                    )
                {
                    sounds.push(json!({"name":sound.name,"volume":sound.volume,"pitch":sound.pitch,"pan":sound.pan,"at":sound.at}));
                }
            }
            let me = BodyInfo {
                id: BodyId::Creature(0),
                position,
                width: body.profile.size[0],
            };
            let bodies = [me.clone()];
            let mut orders = pilot.update(
                &mut pilot_random,
                &Context {
                    time: f.time,
                    me,
                    forward: motion.rotation.forward(),
                    collision: Vec3::from_array(body.motion.collision),
                    standing: body.standing.is_some(),
                    immersion: body.immersion_factor,
                    walk: speeds[0],
                    fly: speeds[1],
                    swim: speeds[2],
                    air_walk: p.in_air_walk_factor,
                    bodies: &bodies,
                },
                &w,
                &mut body.motion.smooth_rise,
                &Orders::default(),
            );
            if t.case.coupled {
                orders.jump = auto.update(
                    &w,
                    &JumpContext {
                        time: f.time,
                        position,
                        right: motion.rotation.right(),
                        forward: motion.rotation.forward(),
                        collision: Vec3::from_array(body.motion.collision),
                        last_walk: motion.last_walk,
                        crouch: body.crouch,
                        enabled: p.auto_jump,
                        strength: p.jump_strength,
                        jump: orders.jump,
                    },
                );
                motion.update(
                    &mut body,
                    &w,
                    &Drive {
                        profile: p,
                        orders: &orders,
                        dt: sc_world::protocol::DT,
                        health: f.health,
                        embedded: false,
                    },
                );
                body.integrate(
                    &w,
                    &Control::default(),
                    sc_world::protocol::DT,
                    &mut [],
                    &mut fluids,
                    f.time,
                );
                coupled_frames += 1;
            }
            let random_order = s.look_random_order;
            s.update_look(
                Vec3::from_array(body.position),
                Vec3::from_array(body.profile.size),
                &mut motion,
                sc_world::protocol::DT,
            );
            let label = format!("{} frame {}", t.case.name, f.tick);
            compare(
                &state(&s, &voice, audio.clips.state()),
                &f.state,
                &format!("{label}.state"),
                &mut max,
                &mut differences,
            );
            compare(
                &pilot_state(&pilot, &pilot_random, body.motion.smooth_rise),
                &f.pilot,
                &format!("{label}.pilot"),
                &mut max,
                &mut differences,
            );
            compare(
                &json!({"look_random_order":random_order,"look":motion.look.to_array(),"look_order":motion.look_order.to_array(),"position":body.position,"velocity":body.velocity,"rotation":motion.rotation.0,"sounds":sounds}),
                &json!({"look_random_order":f.look_random_order,"look":f.look,"look_order":f.look_order,"position":f.position,"velocity":f.velocity,"rotation":f.rotation,"sounds":f.sounds}),
                &label,
                &mut max,
                &mut differences,
            );
            frames += 1;
            queued += sounds.len();
            look_frames += usize::from(s.look.running);
            walk_frames += usize::from(s.walk.running);
        }
    }
    let voices = verify_voices()?;
    if voices["differences"] != json!([]) {
        differences.push("Creature voice differences".into());
    }
    let report = json!({"destination_cases":source.destinations.len(),"traces":source.traces.len(),"frames":frames,"coupled_frames":coupled_frames,"look_state_frames":look_frames,"walk_state_frames":walk_frames,"queued_idle_sounds":queued,"maximum_error":max,"voices":voices,"differences":differences});
    std::fs::write(
        sc_core::test_fixtures::workspace_path("validation/behavior-source-report.json"),
        serde_json::to_string_pretty(&report).map_err(|error| error.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(report)
}
pub fn verify_voices() -> Result<Value, String> {
    #[derive(Deserialize)]
    struct Source {
        traces: Vec<Trace>,
    }
    #[derive(Deserialize)]
    struct Trace {
        template: String,
        seed: u32,
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Frame {
        time: f64,
        skip: bool,
        random: u64,
        last: f64,
        clips: u64,
        sounds: Value,
    }
    let source: Source = serde_json::from_slice(sc_core::test_fixtures::include_json!(
        "behavior24/voices.json"
    ))
    .map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut maximum = 0.;
    let mut calls = 0;
    let mut queued = 0;
    for t in &source.traces {
        let p = &behavior::data().profiles[&t.template];
        let mut voice = Voice::new(t.seed);
        let mut audio = material_audio::State::new(0, t.seed + 17);
        for (i, f) in t.frames.iter().enumerate() {
            let mut sounds = Vec::new();
            if let Some((directory, pitch, minimum)) = voice.idle(p, f.skip, f.time)
                && let Some(s) = audio.select_paths(
                    &behavior::data().directories[directory],
                    1.,
                    pitch,
                    Vec3::new(0.5, 65., 0.5),
                    minimum,
                    f.time,
                )
            {
                sounds.push(
                    json!({"name":s.name,"volume":s.volume,"pitch":s.pitch,"pan":s.pan,"at":s.at}),
                );
            }
            compare(
                &json!(sounds),
                &f.sounds,
                &format!("{} seed {} voice {i}", t.template, t.seed),
                &mut maximum,
                &mut differences,
            );
            if (voice.random.state() != f.random
                || voice.last != f.last
                || audio.clips.state() != f.clips)
                && differences.len() < 20
            {
                differences.push(format!("{} seed {} voice {i} RNG/time", t.template, t.seed));
            }
            calls += 1;
            queued += sounds.len();
        }
    }
    Ok(
        json!({"traces":source.traces.len(),"calls":calls,"queued_sounds":queued,"maximum_error":maximum,"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn reference_walk_look_direct_path_random_look_and_body() {
        let r = super::verify().unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
