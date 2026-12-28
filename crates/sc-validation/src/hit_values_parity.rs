use bevy::math::Vec3;
use sc_core::noise::Random;
use sc_render::{
    Vertex,
    hit_particles::{self, Particle},
};
use sc_world::hit_values::Emission;
use serde::Deserialize;
use serde_json::{Value, json};
#[derive(Deserialize)]
struct Source {
    font: Font,
    traces: Vec<Trace>,
}
#[derive(Deserialize)]
struct Font {
    width: u32,
    height: u32,
    glyph_height: f32,
    spacing: [f32; 2],
    scale: f32,
    glyphs: Vec<Glyph>,
}
#[derive(Deserialize)]
struct Glyph {
    code: String,
    uv1: [f32; 2],
    uv2: [f32; 2],
    offset: [f32; 2],
    width: f32,
}
#[derive(Deserialize)]
struct Trace {
    case: Case,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
struct Case {
    name: String,
    text: String,
    camera: [f32; 3],
}
#[derive(Deserialize)]
struct Frame {
    dt: f32,
    ended: bool,
    active: bool,
    ttl: f32,
    position: [f32; 3],
    velocity: [f32; 3],
    color: [u8; 4],
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
}
pub fn verify() -> Result<Value, String> {
    let source: Source = serde_json::from_slice(sc_core::test_fixtures::include_json!(
        "combat24/hit-values.json"
    ))
    .map_err(|e| e.to_string())?;
    let font = hit_particles::font()?;
    let mut differences = Vec::new();
    let mut frames = 0;
    let mut vertices = 0;
    let mut maximum = 0_f32;
    let mut maximum_mesh = 0_f32;
    if font.texture_width != source.font.width
        || font.texture_height != source.font.height
        || font.height != source.font.glyph_height
        || font.spacing != source.font.spacing
        || font.scale != source.font.scale
    {
        differences.push("Original font dimensions/scale".into());
    }
    for g in &source.font.glyphs {
        let a = font
            .glyphs
            .iter()
            .find(|p| p.code == g.code)
            .ok_or_else(|| format!("Missing original font glyph {}", g.code))?;
        if a.uv1 != g.uv1 || a.uv2 != g.uv2 || a.offset != g.offset || a.width != g.width {
            differences.push(format!("Original font glyph {}", g.code));
        }
    }
    for t in &source.traces {
        let emission = Emission::new(
            Vec3::new(0.5, 66., 0.5),
            Vec3::NEG_Z,
            t.case.text.clone(),
            0.,
            &mut Random::new(123),
        );
        let mut pool = [Particle::new(emission)];
        for (i, f) in t.frames.iter().enumerate() {
            let ended = pool[0].simulate(f.dt);
            let p = &pool[0];
            let error = (p.ttl - f.ttl)
                .abs()
                .max(
                    (p.position - Vec3::from_array(f.position))
                        .abs()
                        .max_element(),
                )
                .max(
                    (p.velocity - Vec3::from_array(f.velocity))
                        .abs()
                        .max_element(),
                );
            maximum = maximum.max(error);
            if (ended != f.ended || p.active != f.active || p.color != f.color || error > 0.000002)
                && differences.len() < 20
            {
                differences.push(format!(
                    "{} frame {i} particle error {error} color {:?}/{:?}",
                    t.case.name, p.color, f.color
                ));
            }
            let v = hit_particles::vertices(&pool, Vec3::from_array(t.case.camera), Vec3::NEG_Z);
            let indices: Vec<u32> = (0..v.len() as u32 / 4)
                .flat_map(|i| [4 * i, 4 * i + 1, 4 * i + 2, 4 * i + 2, 4 * i + 3, 4 * i])
                .collect();
            let mut error = 0_f32;
            let mut colors = true;
            for (a, b) in v.iter().zip(&f.vertices) {
                error = error.max(
                    (Vec3::from_array(a.p) - Vec3::from_array(b.p))
                        .abs()
                        .max_element(),
                );
                colors &= a.color == b.color && a.uv == b.uv;
            }
            maximum_mesh = maximum_mesh.max(error);
            if (v.len() != f.vertices.len() || indices != f.indices || error > 0.000008 || !colors)
                && differences.len() < 20
            {
                differences.push(format!(
                    "{} frame {i} mesh {} / {} error {error} colors/uv {colors}",
                    t.case.name,
                    v.len(),
                    f.vertices.len()
                ));
            }
            frames += 1;
            vertices += v.len();
        }
    }
    let r = json!({"traces":source.traces.len(),"frames":frames,"vertices":vertices,"font_glyphs":source.font.glyphs.len(),"maximum_particle_error":maximum,"maximum_vertex_error":maximum_mesh,"differences":differences});
    std::fs::write(
        sc_core::test_fixtures::workspace_path("validation/combat-hit-values-source-report.json"),
        serde_json::to_string_pretty(&r).map_err(|error| error.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(r)
}
#[cfg(test)]
mod tests {
    #[test]
    fn reference_hit_value_simulation_font_and_draw() {
        let r = super::verify().unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
