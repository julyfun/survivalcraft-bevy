use bevy::math::{IVec2, IVec3, Vec3};
use sc_world::{
    block_debris::{Particle, Pool, Spec, light, ray},
    catalog::Catalog,
    terrain::{Chunk, Terrain, key},
};
use serde::Deserialize;

pub fn verify() -> Result<serde_json::Value, String> {
    #[derive(Deserialize)]
    struct Input {
        strength: f32,
        scale: f32,
        color: [u8; 4],
        slot: i32,
        seed: i32,
        lights: [u8; 6],
        boxes: Vec<[i32; 7]>,
        name: String,
    }
    #[derive(Deserialize)]
    struct Frame {
        tick: usize,
        dt: f32,
        finished: bool,
        particles: Option<Vec<Particle>>,
    }
    #[derive(Deserialize)]
    struct Case {
        input: Input,
        position: [f32; 3],
        light_intensity: f32,
        initial: Vec<Particle>,
        random: u64,
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Reference {
        cases: Vec<Case>,
    }
    let data: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        sc_core::test_fixtures::include_fixture_bytes!("blockdebris24/reference.json.gz"),
    ))
    .map_err(|e| e.to_string())?;
    let catalog = Catalog::load(&sc_core::test_fixtures::workspace_path("assets"))
        .map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut frames = 0;
    let mut particles = 0;
    for c in &data.cases {
        let mut terrain = Terrain::new(42, true);
        for x in -2..=1 {
            for z in -2..=1 {
                terrain.chunks.insert(IVec2::new(x, z), Chunk::empty());
            }
        }
        for (&id, b) in &catalog.blocks {
            terrain.collidable[id as usize] = b.collidable;
        }
        for &[x, y, z, xx, yy, zz, value] in &c.input.boxes {
            for x in x..=xx {
                for y in y..=yy {
                    for z in z..=zz {
                        terrain
                            .chunks
                            .get_mut(&key(IVec3::new(x, y, z)))
                            .ok_or_else(|| {
                                format!(
                                    "{}: fixture cell outside prepared chunks at {x},{y},{z}",
                                    c.input.name
                                )
                            })?
                            .set_value(x & 15, y, z & 15, value as u32);
                    }
                }
            }
        }
        let lighting = light(c.input.lights.into_iter().fold(0, u8::max), 0.5);
        let mut pool = Pool::new(
            c.input.seed as u32,
            Vec3::from_array(c.position),
            Spec {
                strength: c.input.strength,
                scale: c.input.scale,
                color: c.input.color,
                slot: c.input.slot,
            },
            lighting,
        );
        if lighting != c.light_intensity
            || pool.random.state() != c.random
            || pool.particles != c.initial
        {
            differences.push(format!(
                "{} constructor: {:?}",
                c.input.name,
                pool.particles.iter().zip(&c.initial).find(|(a, b)| a != b)
            ));
        }
        for f in &c.frames {
            frames += 1;
            let finished = pool.simulate(f.dt, |a, b| ray(&terrain, a, b));
            if let Some(expected) = &f.particles {
                particles += expected.len();
                if pool.particles != *expected && differences.len() < 20 {
                    differences.push(format!(
                        "{} frame {}: {:?}",
                        c.input.name,
                        f.tick,
                        pool.particles.iter().zip(expected).find(|(a, b)| a != b)
                    ));
                }
            }
            if finished != f.finished && differences.len() < 20 {
                differences.push(format!("{} finished {}", c.input.name, f.tick));
            }
        }
    }
    Ok(
        serde_json::json!({"cases":data.cases.len(),"frames":frames,"particle_states":particles,"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_block_fragments_constructor_and_trajectories() {
        let r = super::verify().unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
