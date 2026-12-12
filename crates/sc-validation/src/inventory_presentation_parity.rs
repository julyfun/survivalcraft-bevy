//! UI font queue and inventory geometry parity checks.
use sc_i18n::bitmap_ui;
use crate::creature_behavior_parity::compare;
use bevy::math::{Vec2, Vec4};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::Read;
#[derive(Deserialize)]
struct Source {
    fonts: Vec<Font>,
    texts: Vec<Text>,
    bevels: Vec<Value>,
}
#[derive(Deserialize)]
struct Font {
    #[serde(default)]
    underlined: bool,
    size: u8,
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
    blank: bool,
}
#[derive(Deserialize)]
struct Text {
    #[serde(default)]
    underlined: bool,
    font: u8,
    text: String,
    scale: f32,
    anchor: u8,
    origin: [f32; 2],
    measure: [f32; 2],
    vertices: Vec<Vec<f32>>,
    indices: Vec<usize>,
}
pub fn verify() -> Result<Value, String> {
    verify_source(
        sc_core::test_fixtures::include_fixture_bytes!("inventory-presentation24/reference.json.gz"),
        "validation/inventory-presentation-source-report.json",
    )
}
pub fn verify_source(bytes: &[u8], report: &str) -> Result<Value, String> {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(bytes)
        .read_to_string(&mut raw)
        .map_err(|e| e.to_string())?;
    let source: Source = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut maximum = 0_f32;
    let mut vertices = 0;
    let mut glyphs = 0;
    for font in &source.fonts {
        let face = bitmap_ui::face_for(font.size, font.underlined)
            .ok_or("Missing bitmap font for inventory fixture")?;
        let f = &face.font;
        compare(
            &json!([
                f.texture_width as f32,
                f.texture_height as f32,
                f.height,
                f.spacing[0],
                f.spacing[1],
                f.scale
            ]),
            &json!([
                font.width as f32,
                font.height as f32,
                font.glyph_height,
                font.spacing[0],
                font.spacing[1],
                font.scale
            ]),
            &format!("font{}", font.size),
            &mut maximum,
            &mut differences,
        );
        for g in &font.glyphs {
            glyphs += 1;
            let x = g
                .code
                .chars()
                .next()
                .and_then(|c| f.glyph(c))
                .ok_or_else(|| {
                    format!("Missing inventory glyph {} for size {}", g.code, font.size)
                })?;
            compare(
                &json!([
                    x.uv1,
                    x.uv2,
                    x.offset,
                    [x.width, if x.uv1 == x.uv2 { 1. } else { 0. }]
                ]),
                &json!([
                    g.uv1,
                    g.uv2,
                    g.offset,
                    [g.width, if g.blank { 1. } else { 0. }]
                ]),
                &format!("glyph{}:{}", font.size, g.code),
                &mut maximum,
                &mut differences,
            );
        }
    }
    for (i, t) in source.texts.iter().enumerate() {
        let f = &bitmap_ui::face_for(t.font, t.underlined)
            .ok_or("Missing bitmap font for inventory text")?
            .font;
        let measured = bitmap_ui::measure(f, &t.text, t.scale, Vec2::ZERO);
        compare(
            &json!(measured.to_array()),
            &json!(t.measure),
            &format!("text{i}.measure"),
            &mut maximum,
            &mut differences,
        );
        let qs = bitmap_ui::quads(
            f,
            &t.text,
            Vec2::from_array(t.origin),
            t.scale,
            Vec2::ZERO,
            t.anchor,
        );
        let mut vs = Vec::new();
        let mut indices = Vec::new();
        for q in qs {
            let n = vs.len();
            for (pos, uv) in [
                (q.position, q.uv.min),
                (
                    q.position + Vec2::X * q.size.x,
                    Vec2::new(q.uv.max.x, q.uv.min.y),
                ),
                (q.position + q.size, q.uv.max),
                (
                    q.position + Vec2::Y * q.size.y,
                    Vec2::new(q.uv.min.x, q.uv.max.y),
                ),
            ] {
                let v = Vec4::new(pos.x, pos.y, uv.x, uv.y);
                vs.push([v.x, v.y, v.z, v.w, 255., 255., 255., 255.]);
            }
            indices.extend([n, n + 1, n + 2, n + 2, n + 3, n]);
        }
        vertices += vs.len();
        compare(
            &json!(vs),
            &json!(t.vertices),
            &format!("text{i}.vertices"),
            &mut maximum,
            &mut differences,
        );
        compare(
            &json!(indices),
            &json!(t.indices),
            &format!("text{i}.indices"),
            &mut maximum,
            &mut differences,
        );
    }
    let r = json!({"fonts":source.fonts.len(),"glyphs":glyphs,"text_cases":source.texts.len(),"font_vertices":vertices,"source_bevel_assets":source.bevels.len(),"maximum_error":maximum,"differences":differences});
    std::fs::write(
        sc_core::test_fixtures::workspace_path(report),
        serde_json::to_string_pretty(&r).map_err(|error| error.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(r)
}
#[cfg(test)]
mod tests {
    #[test]
    fn reference_inventory_font_and_draw_geometry() {
        let r = super::verify().unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
