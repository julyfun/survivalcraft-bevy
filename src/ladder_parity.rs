//! Replay actual original locomotion, body/model phases and ladder constructors.
use crate::{
    body_profile::BodyProfile,
    locomotion::{Body, Control},
    material_audio,
    terrain::{Chunk, Terrain},
};
use bevy::math::{IVec2, IVec3, Vec3};
use serde::Deserialize;
use std::collections::BTreeMap;
#[derive(Deserialize)]
struct Profile {
    body: BTreeMap<String, String>,
    locomotion: BTreeMap<String, String>,
}
fn profile(source: &Profile) -> BodyProfile {
    let b = &source.body;
    let l = &source.locomotion;
    let number = |map: &BTreeMap<String, String>, key: &str| map[key].parse::<f32>().unwrap();
    let v = |key: &str| {
        b[key]
            .split(',')
            .map(|s| s.parse::<f32>().unwrap())
            .collect::<Vec<_>>()
    };
    let size = v("BoxSize");
    let air = v("AirDrag");
    let water = v("WaterDrag");
    BodyProfile {
        size: [size[0], size[1], size[2]],
        mass: number(b, "Mass"),
        rise: number(b, "MaxSmoothRiseHeight"),
        can_crouch: b["CanCrouch"] == "True",
        can_embed_in_ice: b.get("CanEmbedInIce").is_some_and(|v| v == "True"),
        walk: number(l, "WalkSpeed"),
        jump: number(l, "JumpSpeed"),
        ladder: number(l, "LadderSpeed"),
        acceleration: number(l, "AccelerationFactor"),
        air_walk: number(l, "InAirWalkFactor"),
        min_friction: number(l, "MinFrictionFactor"),
        air_drag: [air[0], air[1]],
        density: number(b, "Density"),
        water_drag: [water[0], water[1]],
    }
}
#[derive(Deserialize, PartialEq, Debug)]
struct Record {
    name: String,
    volume: f32,
    pitch: f32,
    pan: f32,
    at: f64,
}
fn play(
    audio: &mut material_audio::State,
    world: &Terrain,
    body: &Body,
    ladder: Option<u32>,
    loudness: f32,
    time: f64,
) -> (bool, Vec<Record>) {
    let p = Vec3::from_array(body.position);
    let material = crate::footsteps::material(
        world.value((p + Vec3::Y * 0.1).floor().as_ivec3()),
        body.standing,
        body.immersion_depth,
        body.immersion_fluid == Some(18),
        ladder,
    );
    let (accepted, sounds) = audio.footstep(material_audio::Footstep {
        material,
        custom: None,
        wetness: None,
        position: p,
        loudness,
        clock: time,
    });
    (
        accepted,
        sounds
            .into_iter()
            .map(|s| {
                let s = s.for_listeners(std::iter::once(Vec3::new(0.5, 66.5, 0.5)));
                Record {
                    name: s.name,
                    volume: s.volume,
                    pitch: s.pitch,
                    pan: s.pan,
                    at: s.at,
                }
            })
            .collect(),
    )
}
fn close(a: [f32; 3], b: [f32; 3]) -> bool {
    a.into_iter().zip(b).all(|(a, b)| (a - b).abs() <= 0.000002)
}
pub fn verify() -> Result<serde_json::Value, String> {
    #[derive(Deserialize)]
    struct Placement {
        item: i32,
        face: usize,
        value: u32,
    }
    #[derive(Deserialize)]
    struct Frame {
        tick: u32,
        time: f64,
        cell: u32,
        standing: Option<u32>,
        position: [f32; 3],
        input_velocity: [f32; 3],
        collision: [f32; 3],
        yaw: f32,
        jump: bool,
        flying: bool,
        friction: f32,
        velocity: [f32; 3],
        ladder: Option<u32>,
        activation: f64,
        slip: Option<f32>,
        stun: f32,
        gravity: bool,
        ground_drag: bool,
        water_drag: bool,
        sounds: Vec<Record>,
    }
    #[derive(Deserialize)]
    struct Case {
        name: String,
        initial_activation: f64,
        initial_stun: f32,
        speed: f32,
        walk: [f32; 2],
        dt: f32,
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Reference {
        profile: Profile,
        shapes: Vec<crate::shapes::BlockShape>,
        placements: Vec<Placement>,
        cases: Vec<Case>,
    }
    let r: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../tests/fixtures/ladders24/reference.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut frames = 0;
    let mut sounds = 0;
    let mut vertices = 0;
    for b in &r.shapes {
        if crate::ladders::block(b.id) != Some(b) {
            differences.push(format!("shape {}", b.id));
        }
        vertices += b.variants.iter().map(|v| v.vertices.len()).sum::<usize>();
    }
    for p in &r.placements {
        if crate::shapes::placement(p.item as u32, 3, p.face, 0.5, Vec3::NEG_Z) != (p.value, false)
        {
            differences.push(format!("placement {} face {}", p.item, p.face));
        }
    }
    for c in &r.cases {
        let mut world = Terrain::new(42, true);
        world.chunks.insert(IVec2::ZERO, Chunk::empty());
        let mut body = Body {
            profile: profile(&r.profile),
            stun_time: c.initial_stun,
            ..Default::default()
        };
        body.profile.ladder = c.speed;
        body.motion.activation = c.initial_activation;
        let mut audio = material_audio::State::new(42, 59);
        for f in &c.frames {
            body.position = f.position;
            body.velocity = f.input_velocity;
            body.standing = f.standing;
            body.motion.collision = f.collision;
            if let Some(v) = f.standing {
                world.friction[(v & 1023) as usize] = f.friction;
            }
            world.edit(IVec3::new(0, 65, 0), f.cell);
            body.drive(
                &world,
                &Control {
                    axes: [c.walk[0], 0., -c.walk[1]],
                    yaw: f.yaw,
                    jump: f.jump,
                    flying: f.flying,
                    horizontal_flight: false,
                    game_time: f.time,
                    ..Default::default()
                },
                c.dt,
            );
            let mut actual = Vec::new();
            for footfall in &body.motion.footfalls {
                actual.extend(
                    play(
                        &mut audio,
                        &world,
                        &body,
                        footfall.ladder,
                        footfall.loudness,
                        f.time,
                    )
                    .1,
                );
            }
            let mismatch = !close(body.velocity, f.velocity)
                || body.motion.ladder != f.ladder
                || body.motion.activation != f.activation
                || body.motion.slip != f.slip
                || body.stun_time != f.stun
                || body.motion.gravity != f.gravity
                || body.motion.ground_drag != f.ground_drag
                || body.motion.water_drag != f.water_drag
                || actual != f.sounds;
            if mismatch && differences.len() < 30 {
                differences.push(format!("{} frame {} actual velocity {:?} expected {:?}; motion {:?}; sounds {:?} vs {:?}",c.name,f.tick,body.velocity,f.velocity,body.motion,actual,f.sounds));
            }
            frames += 1;
            sounds += actual.len();
        }
    }
    let body = verify_body()?;
    Ok(
        serde_json::json!({"kinematic_cases":r.cases.len(),"kinematic_frames":frames,"kinematic_sounds":sounds,"shape_vertices":vertices,"placements":r.placements.len(),"differences":differences,"body":body}),
    )
}
pub fn verify_body() -> Result<serde_json::Value, String> {
    #[derive(Deserialize)]
    struct Rule {
        id: usize,
        collidable: bool,
        friction: f32,
        no_smooth_rise: bool,
    }
    #[derive(Deserialize)]
    struct Frame {
        tick: u32,
        time: f64,
        walk: f32,
        jump: bool,
        yaw: f32,
        flying: bool,
        remove_ladders: bool,
        driven_velocity: [f32; 3],
        position: [f32; 3],
        velocity: [f32; 3],
        standing: Option<u32>,
        collision: [f32; 3],
        stopped: f32,
        ladder: Option<u32>,
        activation: f64,
        phase: f32,
        gravity: bool,
        sounds: Vec<Record>,
    }
    #[derive(Deserialize)]
    struct Trace {
        name: String,
        id: u32,
        dt: f32,
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Reference {
        profile: Profile,
        blocks: Vec<Rule>,
        traces: Vec<Trace>,
    }
    let r: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../tests/fixtures/ladders24/body.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut frames = 0;
    let mut sounds = 0;
    let mut maximum_error = 0f32;
    for t in &r.traces {
        let mut world = Terrain::new(42, true);
        world.collidable.fill(false);
        for rule in &r.blocks {
            world.collidable[rule.id] = rule.collidable;
            world.friction[rule.id] = rule.friction;
            world.no_smooth_rise[rule.id] = rule.no_smooth_rise;
        }
        for x in -1..=1 {
            for z in -1..=1 {
                world.chunks.insert(IVec2::new(x, z), Chunk::empty());
            }
        }
        for x in -16..32 {
            for z in -16..32 {
                world.edit(IVec3::new(x, 64, z), 3);
            }
        }
        for y in 65..=69 {
            world.edit(IVec3::new(0, y, 0), t.id);
            world.edit(IVec3::new(0, y, -1), 3);
        }
        for z in -3..=-1 {
            world.edit(IVec3::new(0, 69, z), 3);
        }
        let mut body = Body {
            position: [0.5, 65., 1.1],
            standing: Some(3),
            profile: profile(&r.profile),
            ..Default::default()
        };
        let mut audio = material_audio::State::new(42, 59);
        let mut phase = crate::footsteps::Phase::default();
        let mut fluids = crate::fluids::Fluids::default();
        for f in &t.frames {
            if f.remove_ladders {
                for y in 65..=69 {
                    world.edit(IVec3::new(0, y, 0), 0);
                }
            }
            let input = Control {
                axes: [0., 0., -f.walk],
                yaw: f.yaw,
                jump: f.jump,
                flying: f.flying,
                horizontal_flight: false,
                game_time: f.time,
                ..Default::default()
            };
            body.drive(&world, &input, t.dt);
            let driven = body.velocity;
            let mut actual = Vec::new();
            for footfall in &body.motion.footfalls {
                actual.extend(
                    play(
                        &mut audio,
                        &world,
                        &body,
                        footfall.ladder,
                        footfall.loudness,
                        f.time,
                    )
                    .1,
                );
            }
            body.integrate(&world, &input, t.dt, &mut [], &mut fluids, f.time);
            if phase.advance(crate::footsteps::Motion {
                velocity: Vec3::from_array(body.velocity),
                standing_velocity: Vec3::from_array(body.standing_velocity),
                ladder: body.motion.ladder.is_some(),
                flying: f.flying,
                slip: body.motion.slip,
                speed: 0.48,
                dt: t.dt,
            }) {
                let (accepted, output) =
                    play(&mut audio, &world, &body, body.motion.ladder, 1., f.time);
                phase.completed(accepted);
                actual.extend(output);
            }
            let error = body
                .position
                .into_iter()
                .zip(f.position)
                .chain(body.velocity.into_iter().zip(f.velocity))
                .map(|(a, b)| (a - b).abs())
                .fold(0., f32::max);
            maximum_error = maximum_error.max(error);
            let mismatch = !close(driven, f.driven_velocity)
                || !close(body.position, f.position)
                || !close(body.velocity, f.velocity)
                || body.standing != f.standing
                || !close(body.motion.collision, f.collision)
                || body.motion.stopped != f.stopped
                || body.motion.ladder != f.ladder
                || body.motion.activation != f.activation
                || phase.phase != f.phase
                || body.motion.gravity != f.gravity
                || actual != f.sounds;
            if mismatch && differences.len() < 30 {
                differences.push(format!("{} frame {} position {:?} vs {:?}; velocity {:?} vs {:?}; collision {:?} vs {:?}; stopped {} vs {}; phase {} vs {}; ladder {:?} vs {:?}; sounds {:?} vs {:?}",t.name,f.tick,body.position,f.position,body.velocity,f.velocity,body.motion.collision,f.collision,body.motion.stopped,f.stopped,phase.phase,f.phase,body.motion.ladder,f.ladder,actual,f.sounds));
            }
            frames += 1;
            sounds += actual.len();
        }
    }
    Ok(
        serde_json::json!({"traces":r.traces.len(),"frames":frames,"sounds":sounds,"max_position_velocity_error":maximum_error,"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_ladder_locomotion_body_and_model() {
        let report = super::verify().unwrap();
        assert_eq!(report["differences"], serde_json::json!([]), "{report}");
        assert_eq!(
            report["body"]["differences"],
            serde_json::json!([]),
            "{report}"
        );
    }
}
