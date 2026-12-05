//! Read-only original floating hit-value particle initial conditions.
use crate::{combat, noise::Random};
use bevy::math::Vec3;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Emission {
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub text: String,
    pub at: f64,
}
impl Emission {
    pub fn new(position: Vec3, velocity: Vec3, text: String, at: f64, random: &mut Random) -> Self {
        Self {
            position: position.to_array(),
            velocity: (velocity
                + combat::vector3(random, 0.75) * Vec3::new(1., 0., 1.)
                + 0.5 * Vec3::Y)
                .to_array(),
            text,
            at,
        }
    }
}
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
#[derive(Deserialize)]
pub struct Glyph {
    pub code: String,
    pub uv1: [f32; 2],
    pub uv2: [f32; 2],
    pub offset: [f32; 2],
    pub width: f32,
}
#[derive(Deserialize)]
pub struct Font {
    pub texture_width: u32,
    pub texture_height: u32,
    pub height: f32,
    pub spacing: [f32; 2],
    pub scale: f32,
    pub fallback: String,
    pub glyphs: Vec<Glyph>,
    pub kernings: Vec<[i32; 3]>,
}
pub fn font() -> Result<&'static Font, String> {
    static FONT: std::sync::OnceLock<Result<Font, String>> = std::sync::OnceLock::new();
    FONT.get_or_init(|| {
        let font: Font = serde_json::from_str(include_str!("data/hit-font24.json"))
            .map_err(|error| format!("Invalid hit value font: {error}"))?;
        if !font.glyphs.iter().any(|glyph| glyph.code == font.fallback) {
            return Err("Hit value font is missing its fallback glyph".into());
        }
        Ok(font)
    })
    .as_ref()
    .map_err(Clone::clone)
}
impl Font {
    pub(crate) fn glyph(&self, c: char) -> Option<&Glyph> {
        self.glyphs
            .iter()
            .find(|g| g.code.starts_with(c))
            .or_else(|| self.glyphs.iter().find(|g| g.code == self.fallback))
    }
    pub(crate) fn kerning(&self, c: char, next: Option<char>) -> f32 {
        next.and_then(|n| {
            self.kernings
                .iter()
                .find(|p| p[0] == c as i32 && p[1] == n as i32)
        })
        .map_or(0., |p| p[2] as i16 as f32)
    }
    fn measure(&self, text: &[char], scale: [f32; 2]) -> Option<[f32; 2]> {
        let mut width = 0.;
        for (i, &c) in text.iter().enumerate() {
            width +=
                self.glyph(c)?.width - self.kerning(c, text.get(i + 1).copied()) + self.spacing[0];
        }
        Some([
            width * (scale[0] * self.scale),
            (self.height + self.spacing[1]) * (scale[1] * self.scale),
        ])
    }
}
#[cfg(feature = "client")]
pub fn vertices(
    particles: &[Particle],
    camera: Vec3,
    view: Vec3,
) -> Vec<crate::sky_parity::Vertex> {
    let mut output = Vec::new();
    let Ok(font) = font() else {
        return output;
    };
    let right = crate::navigation::normalize(view.cross(Vec3::Y));
    let down = -crate::navigation::normalize(right.cross(view));
    for p in particles.iter().filter(|p| p.active) {
        let distance = crate::navigation::sqrt(crate::navigation::dot(
            camera - p.position,
            camera - p.position,
        ));
        let visibility =
            (3. * (distance - 0.2)).clamp(0., 1.) * (0.2 * (20. - distance)).clamp(0., 1.);
        if visibility <= 0. {
            continue;
        }
        let scale = 0.006 * crate::navigation::sqrt(distance);
        let color = p.color.map(|v| (f32::from(v) * visibility) as u8);
        let text: Vec<_> = p.text.chars().collect();
        let r0 = right * scale;
        let d0 = down * scale;
        let Some(size) = font.measure(
            &text,
            [
                crate::navigation::sqrt(crate::navigation::dot(r0, r0)),
                crate::navigation::sqrt(crate::navigation::dot(d0, d0)),
            ],
        ) else {
            continue;
        };
        let mut cursor = p.position
            + (-size[0] / 2.) * crate::navigation::normalize(r0)
            + (-size[1] / 2.) * crate::navigation::normalize(d0);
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
                    output.push(crate::sky_parity::Vertex {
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
