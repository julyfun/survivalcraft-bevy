//! Client-side motion and glyph geometry for floating damage numbers.
use crate::Vertex;
use bevy::math::Vec3;
use sc_core::builtin::Json;
use sc_i18n::bitmap_ui::Font;
use sc_world::{hit_values::Emission, navigation};

pub struct Particle {
    pub position: Vec3,
    pub velocity: Vec3,
    pub text: String,
    pub ttl: f32,
    pub color: [u8; 4],
    pub active: bool,
}
impl Particle {
    pub fn new(e: Emission) -> Self {
        Self {
            position: Vec3::from_array(e.position),
            velocity: Vec3::from_array(e.velocity),
            text: e.text,
            ttl: 0.9,
            color: [255; 4],
            active: true,
        }
    }
    pub fn simulate(&mut self, dt: f32) -> bool {
        let dt = dt.clamp(0., 0.1);
        let drag = f64::from(0.1_f32).powf(f64::from(dt)) as f32;
        let was_active = self.active;
        if self.active {
            self.ttl -= dt;
            if self.ttl > 0. {
                self.velocity += Vec3::new(0., 0.5, 0.) * dt;
                self.velocity *= drag;
                self.position += self.velocity * dt;
                self.color = [(255. * (2. * self.ttl).clamp(0., 1.)) as u8; 4];
            } else {
                self.active = false;
            }
        }
        !was_active
    }
}

pub fn font() -> Result<&'static Font, &'static str> {
    static FONT: Json<Font> = Json::new(
        "hit value font",
        include_bytes!("../../../data/hit-font24.json"),
    )
    .checked(|font| {
        if !font.glyphs.iter().any(|glyph| glyph.code == font.fallback) {
            return Err("missing fallback glyph");
        }
        Ok(())
    });
    FONT.get()
}

pub fn vertices(particles: &[Particle], camera: Vec3, view: Vec3) -> Vec<Vertex> {
    let mut output = Vec::new();
    let Ok(font) = font() else {
        return output;
    };
    let right = navigation::normalize(view.cross(Vec3::Y));
    let down = -navigation::normalize(right.cross(view));
    for p in particles.iter().filter(|p| p.active) {
        let distance = navigation::sqrt(navigation::dot(camera - p.position, camera - p.position));
        let visibility =
            (3. * (distance - 0.2)).clamp(0., 1.) * (0.2 * (20. - distance)).clamp(0., 1.);
        if visibility <= 0. {
            continue;
        }
        let scale = 0.006 * navigation::sqrt(distance);
        let color = p.color.map(|v| (f32::from(v) * visibility) as u8);
        let text: Vec<_> = p.text.chars().collect();
        let r0 = right * scale;
        let d0 = down * scale;
        let Some(size) = font.measure_line(
            &text,
            [
                navigation::sqrt(navigation::dot(r0, r0)),
                navigation::sqrt(navigation::dot(d0, d0)),
            ],
        ) else {
            continue;
        };
        let mut cursor = p.position
            + (-size[0] / 2.) * navigation::normalize(r0)
            + (-size[1] / 2.) * navigation::normalize(d0);
        let r = r0 * font.scale;
        let d = d0 * font.scale;
        for (i, &c) in text.iter().enumerate() {
            let Some(g) = font.glyph(c) else { continue };
            if g.uv1 != g.uv2 {
                let width = r * (g.uv2[0] - g.uv1[0]) * font.texture_width as f32;
                let height = d * (g.uv2[1] - g.uv1[1]) * font.texture_height as f32;
                let start = cursor + (r * g.offset[0] + d * g.offset[1]);
                let points = [start, start + width, start + width + height, start + height];
                for (point, uv) in points.into_iter().zip([
                    g.uv1,
                    [g.uv2[0], g.uv1[1]],
                    g.uv2,
                    [g.uv1[0], g.uv2[1]],
                ]) {
                    output.push(Vertex {
                        p: point.to_array(),
                        uv,
                        color,
                    });
                }
            }
            cursor += r * (g.width - font.kerning(c, text.get(i + 1).copied()) + font.spacing[0]);
        }
    }
    output
}
