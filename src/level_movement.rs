//! Fixed-context original factors driving real original locomotion/body traces.
use crate::{
    level,
    locomotion::{Body, Control},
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
    cases: Vec<Case>,
}
#[derive(Deserialize)]
struct Rule {
    id: usize,
    collidable: bool,
    friction: f32,
    no_smooth_rise: bool,
}
#[derive(Deserialize)]
struct Case {
    name: String,
    scene: String,
    female: bool,
    level: f32,
    stamina: f32,
    diseases: u8,
    layers: [Vec<u32>; 4],
    factors: [f32; 4],
    start: [f32; 3],
    pitch: f32,
    dt: f32,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
struct Frame {
    tick: u32,
    time: f64,
    walk: [f32; 2],
    jump: bool,
    driven: [f32; 3],
    position: [f32; 3],
    velocity: [f32; 3],
    standing: Option<u32>,
    ladder: Option<u32>,
    immersion: f32,
}
pub fn verify() -> Result<serde_json::Value, String> {
    let r: Source = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../tests/fixtures/level24/movement.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    if r.format != "LEVEL-MOVEMENT24/1"
        || r.assemblies.get("Survivalcraft.exe").map(String::as_str)
            != Some("74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71")
    {
        return Err("Wrong original level/body source".into());
    }
    let mut reports = Vec::new();
    let mut differences = Vec::new();
    let mut total = 0;
    for c in &r.cases {
        let mut world = Terrain::new(42, true);
        world.collidable.fill(false);
        for rule in &r.blocks {
            world.collidable[rule.id] = rule.collidable;
            world.friction[rule.id] = rule.friction;
            world.no_smooth_rise[rule.id] = rule.no_smooth_rise;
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
        if c.scene == "one-metre" {
            for x in 2..=12 {
                for z in 0..=2 {
                    world.edit(IVec3::new(x, 65, z), 3);
                }
            }
        }
        if c.scene == "water-look" {
            for x in 0..=12 {
                for z in 0..=12 {
                    for y in 65..=68 {
                        world.edit(IVec3::new(x, y, z), 18);
                    }
                }
            }
        }
        if c.scene == "ladder-jump" {
            for y in 65..=72 {
                world.edit(IVec3::new(0, y, 0), 59);
                world.edit(IVec3::new(0, y, -1), 3);
            }
        }
        let mut clothes = crate::clothing::State::new(42);
        for (s, vs) in c.layers.iter().enumerate() {
            clothes.set(s, vs.clone());
        }
        let factors = level::calculate(level::Inputs {
            female: c.female,
            level: c.level,
            stamina: c.stamina,
            clothing: clothes.movement_factor(),
            sick: c.diseases & 1 != 0,
            puking: c.diseases & 2 != 0,
            flu: c.diseases & 4 != 0,
            coughing: c.diseases & 8 != 0,
            ..Default::default()
        });
        if factors.speed != c.factors[2] {
            return Err(format!("{} speed factor mismatch", c.name));
        }
        let mut body = Body {
            position: c.start,
            standing: if matches!(c.scene.as_str(), "water-look" | "ladder-jump") {
                None
            } else {
                Some(3)
            },
            profile: *crate::body_parity::reference_profiles()?
                .get("Player")
                .ok_or("Missing reference Player body")?,
            ..Default::default()
        };
        let mut fluids = crate::fluids::Fluids::default();
        let mut maximum = 0f32;
        let mut peak = c.start[1];
        let mut climbed = false;
        let mut first_jump = None;
        for f in &c.frames {
            let input = Control {
                speed_factor: factors.speed,
                axes: [f.walk[0], 0., -f.walk[1]],
                pitch: c.pitch,
                jump: f.jump,
                game_time: f.time,
                ..Default::default()
            };
            body.drive(&world, &input, c.dt);
            let driven = body.velocity;
            if f.jump && first_jump.is_none() {
                first_jump = Some(driven);
            }
            body.integrate(&world, &input, c.dt, &mut [], &mut fluids, f.time);
            let error = body
                .position
                .into_iter()
                .zip(f.position)
                .chain(body.velocity.into_iter().zip(f.velocity))
                .chain(driven.into_iter().zip(f.driven))
                .map(|(a, b)| (a - b).abs())
                .fold(0., f32::max)
                .max((body.immersion_factor - f.immersion).abs());
            maximum = maximum.max(error);
            peak = peak.max(body.position[1]);
            climbed |= c.scene == "one-metre"
                && body.position[0] >= 2.
                && (body.position[1] - 66.).abs() < 0.00002
                && body.standing.is_some();
            if (error > 0.00002 || body.standing != f.standing || body.motion.ladder != f.ladder)
                && differences.len() < 20
            {
                differences.push(serde_json::json!({"case":c.name,"tick":f.tick,"error":error,"actual_position":body.position,"expected_position":f.position,"driven":driven,"expected_driven":f.driven,"actual_ladder":body.motion.ladder,"expected_ladder":f.ladder}));
            }
            total += 1;
        }
        reports.push(serde_json::json!({"name":c.name,"frames":c.frames.len(),"speed_factor":factors.speed,"maximum_error":maximum,"peak_feet_y":peak,"climbed_one_metre":climbed,"first_jump_driven_velocity":first_jump}));
    }
    Ok(
        serde_json::json!({"cases":reports,"frames":total,"tolerance":0.00002,"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_level_factors_drive_walk_water_jump_and_ladders() {
        let r = super::verify().unwrap();
        std::fs::write(
            "validation/level-movement-report.json",
            serde_json::to_string_pretty(&r).unwrap(),
        )
        .unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
