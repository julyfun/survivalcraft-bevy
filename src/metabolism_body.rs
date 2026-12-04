//! Original food/stamina → locomotion → physical body, using observed source clocks.
use crate::{
    level::{self, Inputs},
    locomotion::{Body, Control},
    metabolism::{Context, State},
    terrain::{Chunk, Terrain},
};
use bevy::math::{IVec2, IVec3};
use serde::Deserialize;
#[derive(Deserialize)]
struct Source {
    format: String,
    assemblies: std::collections::BTreeMap<String, String>,
    chunks: Vec<[i32; 2]>,
    blocks: Vec<Rule>,
    traces: Vec<Trace>,
}
#[derive(Deserialize)]
struct Rule {
    id: usize,
    collidable: bool,
    friction: f32,
    no_smooth_rise: bool,
}
#[derive(Deserialize)]
struct Trace {
    name: String,
    dt: f32,
    start: [f32; 3],
    water: bool,
    initial_stamina: f32,
    initial_density: f32,
    layers: [Vec<u32>; 4],
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
struct Frame {
    tick: u32,
    time: f64,
    walk: [f32; 2],
    requested_jump: bool,
    jump_order: f32,
    toggle_crouch: bool,
    eye_height: f32,
    factors: [f32; 3],
    vitals: Vitals,
    clock: Clock,
    driven: [f32; 3],
    position: [f32; 3],
    velocity: [f32; 3],
    density: f32,
    immersion: f32,
    depth: f32,
    standing: Option<u32>,
    crouch: f32,
}
#[derive(Deserialize)]
struct Vitals {
    food: f32,
    stamina: f32,
    random: u64,
}
#[derive(Deserialize)]
struct Clock {
    before: f64,
    after: f64,
}
#[cfg(test)]
pub fn initial_walk_distance() -> Result<f32, String> {
    let r = load()?;
    let t = r
        .traces
        .iter()
        .find(|t| t.name == "walk-flat")
        .ok_or("Missing initial walk")?;
    Ok(t.frames.last().unwrap().position[0] - t.frames[0].position[0])
}
fn load() -> Result<Source, String> {
    serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../tests/fixtures/metabolism24/body.json.gz")[..],
    ))
    .map_err(|e| e.to_string())
}
pub fn verify() -> Result<serde_json::Value, String> {
    let r = load()?;
    if r.format != "METABOLISM-BODY24/1"
        || r.assemblies.get("Survivalcraft.exe").map(String::as_str)
            != Some("74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71")
    {
        return Err("Wrong metabolism/body source".into());
    }
    let mut differences = Vec::new();
    let mut reports = Vec::new();
    let mut total = 0;
    for t in &r.traces {
        let mut world = Terrain::new(42, true);
        world.collidable.fill(false);
        for v in &r.blocks {
            world.collidable[v.id] = v.collidable;
            world.friction[v.id] = v.friction;
            world.no_smooth_rise[v.id] = v.no_smooth_rise;
        }
        for key in &r.chunks {
            let mut chunk = Chunk::empty();
            for x in 0..16 {
                for z in 0..16 {
                    chunk.set(x, 64, z, 3);
                }
            }
            world.chunks.insert(IVec2::from_array(*key), chunk);
        }
        if t.water {
            for x in 0..=12 {
                for z in 0..=12 {
                    for y in 65..=68 {
                        world.edit(IVec3::new(x, y, z), 18);
                    }
                }
            }
        }
        let mut clothes = crate::clothing::State::new(42);
        for (s, values) in t.layers.iter().enumerate() {
            clothes.set(s, values.clone());
        }
        let mut state = State::new(0.9, 42, t.initial_density);
        state.stamina = t.initial_stamina;
        state.last_stamina = t.initial_stamina;
        let mut body = Body {
            position: t.start,
            standing: if t.water { None } else { Some(3) },
            profile: *crate::body_parity::reference_profiles()?
                .get("Player")
                .ok_or("Missing reference Player body")?,
            ..Default::default()
        };
        body.profile.density = t.initial_density;
        let mut food = 0.9;
        let mut fluids = crate::fluids::Fluids::default();
        let mut maximum = 0f32;
        let mut min_stamina = 1f32;
        for f in &t.frames {
            let factors = level::calculate(Inputs {
                stamina: state.stamina,
                clothing: clothes.movement_factor(),
                ..Default::default()
            });
            let context = Context {
                time: f.time,
                clock: (f.clock.before + f.clock.after) / 2.,
                dt: t.dt,
                eye_height: body.eye_with_yaw(0.).y - body.position[1],
                immersion_depth: body.immersion_depth,
                immersion_factor: body.immersion_factor,
                standing: body.standing.is_some(),
                ..Default::default()
            };
            state.update(&mut food, &context, factors);
            body.profile.density = state.density;
            let input = Control {
                speed_factor: factors.speed,
                axes: [f.walk[0], 0., -f.walk[1]],
                jump: f.requested_jump || state.auto_jump,
                toggle_crouch: f.toggle_crouch,
                game_time: f.time,
                ..Default::default()
            };
            body.drive(&world, &input, t.dt);
            let driven = body.velocity;
            let multiplier = if body.crouch > 0. { 0.66 } else { 1. };
            state.last_walk = [f.walk[0] * multiplier, f.walk[1] * multiplier];
            state.last_jump = if input.jump { 1. } else { 0. };
            body.integrate(&world, &input, t.dt, &mut [], &mut fluids, f.time);
            let error = body
                .position
                .into_iter()
                .zip(f.position)
                .chain(body.velocity.into_iter().zip(f.velocity))
                .chain(driven.into_iter().zip(f.driven))
                .chain([
                    (body.profile.density, f.density),
                    (body.immersion_depth, f.depth),
                    (body.immersion_factor, f.immersion),
                    (body.crouch, f.crouch),
                    (context.eye_height, f.eye_height),
                ])
                .map(|(a, b)| (a - b).abs())
                .fold(0., f32::max);
            maximum = maximum.max(error);
            min_stamina = min_stamina.min(state.stamina);
            let mismatch = error > 0.00003
                || food.to_bits() != f.vitals.food.to_bits()
                || state.stamina.to_bits() != f.vitals.stamina.to_bits()
                || state.random.state() != f.vitals.random
                || body.standing != f.standing
                || state.last_jump != f.jump_order
                || [factors.strength, factors.speed, factors.hunger] != f.factors;
            if mismatch && differences.len() < 24 {
                differences.push(serde_json::json!({"case":t.name,"tick":f.tick,"error":error,"position":[body.position,f.position],"driven":[driven,f.driven],"food":[food,f.vitals.food],"stamina":[state.stamina,f.vitals.stamina],"density":[state.density,f.density],"random":[state.random.state(),f.vitals.random],"eye":[context.eye_height,f.eye_height]}));
            }
            total += 1;
        }
        reports.push(serde_json::json!({"name":t.name,"frames":t.frames.len(),"maximum_body_error":maximum,"minimum_stamina":min_stamina,"final_stamina":state.stamina,"final_position":body.position,"final_density":state.density,"final_food":food}));
    }
    Ok(
        serde_json::json!({"frames":total,"cases":reports,"clock":"original recorded wall-clock call midpoints; deterministic server uses authoritative tick/HZ instead", "differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_metabolism_drives_real_locomotion_and_body() {
        let r = super::verify().unwrap();
        std::fs::write(
            "validation/metabolism-body-report.json",
            serde_json::to_string_pretty(&r).unwrap(),
        )
        .unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
