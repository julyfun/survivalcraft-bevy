//! Bitmap font metrics retained for comparisons against the original game's UI.
use bevy::prelude::*;
use serde::Deserialize;
use std::sync::OnceLock;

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
impl Font {
    pub fn glyph(&self, c: char) -> Option<&Glyph> {
        self.glyphs
            .iter()
            .find(|g| g.code.starts_with(c))
            .or_else(|| self.glyphs.iter().find(|g| g.code == self.fallback))
    }
    pub fn kerning(&self, c: char, next: Option<char>) -> f32 {
        next.and_then(|n| {
            self.kernings
                .iter()
                .find(|p| p[0] == c as i32 && p[1] == n as i32)
        })
        .map_or(0., |p| p[2] as i16 as f32)
    }
    pub fn measure_line(&self, text: &[char], scale: [f32; 2]) -> Option<[f32; 2]> {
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

#[derive(Deserialize)]
pub struct Face {
    #[serde(default)]
    pub underlined: bool,
    pub size: u8,
    pub font: Font,
    pub alpha_rle: Vec<[u32; 2]>,
}
fn faces() -> Result<&'static [Face], &'static String> {
    static DATA: OnceLock<Result<Vec<Face>, String>> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut faces = Vec::new();
        for (name, source) in [
            ("UI", include_str!("../../../data/ui-fonts24.json")),
            ("sleep", include_str!("../../../data/sleep-fonts24.json")),
            ("vital stats", include_str!("../../../data/vital-stats-fonts24.json")),
        ] {
            let decoded: Vec<Face> = serde_json::from_str(source)
                .map_err(|error| format!("Cannot load {name} bitmap fonts: {error}"))?;
            for face in &decoded {
                let size = u64::from(face.font.texture_width) * u64::from(face.font.texture_height);
                if size == 0
                    || size > u64::from(u32::MAX / 4)
                    || face.alpha_rle.iter().any(|&[_, alpha]| alpha > 255)
                    || face
                        .alpha_rle
                        .iter()
                        .map(|&[count, _]| u64::from(count))
                        .sum::<u64>()
                        != size
                {
                    return Err(format!("Invalid bitmap font atlas for {name}"));
                }
            }
            faces.extend(decoded);
        }
        if faces.len() < 2 {
            return Err("Missing fallback bitmap font".into());
        }
        Ok(faces)
    })
    .as_deref()
}

#[expect(clippy::unwrap_used, reason = "test helper for embedded font atlas")]
pub fn face(size: u8) -> &'static Face {
    face_for(size, false).unwrap()
}

pub fn face_for(size: u8, underlined: bool) -> Option<&'static Face> {
    let faces = faces().ok()?;
    faces
        .iter()
        .find(|f| f.size == size && f.underlined == underlined)
        .or(faces.get(1))
}
pub fn measure(font: &Font, text: &str, scale: f32, spacing: Vec2) -> Vec2 {
    let chars: Vec<_> = text.chars().collect();
    let spacing = spacing + Vec2::from_array(font.spacing);
    let line = font.height + spacing.y;
    let mut p = Vec2::new(0., line);
    let mut maximum = p;
    for (i, &c) in chars.iter().enumerate() {
        match c {
            '\n' => {
                p.x = 0.;
                p.y += line;
                maximum.y = maximum.y.max(p.y);
            }
            '\r' | '\u{200b}' => {}
            _ => {
                let c = if c == '\u{a0}' { ' ' } else { c };
                let Some(glyph) = font.glyph(c) else { continue };
                p.x += glyph.width - font.kerning(c, chars.get(i + 1).copied()) + spacing.x;
                maximum.x = maximum.x.max(p.x);
            }
        }
    }
    maximum * (scale * font.scale)
}
#[derive(Clone, Debug)]
pub struct Quad {
    pub position: Vec2,
    pub size: Vec2,
    pub uv: Rect,
}
pub fn quads(
    font: &Font,
    text: &str,
    origin: Vec2,
    scale: f32,
    spacing: Vec2,
    anchor: u8,
) -> Vec<Quad> {
    let spacing = spacing + Vec2::from_array(font.spacing);
    let s = scale * font.scale;
    let full = measure(font, text, scale, spacing - Vec2::from_array(font.spacing));
    let y = if anchor & 2 != 0 {
        -full.y / 2.
    } else if anchor & 8 != 0 {
        -full.y
    } else {
        0.
    };
    let base = origin + Vec2::Y * y + 0.5 * s * spacing;
    let chars: Vec<_> = text.chars().collect();
    let mut start = 0;
    let mut line = 0;
    let mut out = Vec::new();
    for end in 0..=chars.len() {
        if end == chars.len() || chars[end] == '\n' {
            let segment: String = chars[start..end].iter().collect();
            let width = measure(
                font,
                &segment,
                scale,
                spacing - Vec2::from_array(font.spacing),
            )
            .x;
            let x = if anchor & 1 != 0 {
                -width / 2.
            } else if anchor & 4 != 0 {
                -width
            } else {
                0.
            };
            let mut cursor = base + Vec2::new(x, line as f32 * (font.height + spacing.y) * s);
            if anchor & 16 == 0 {
                cursor = Vec2::new(cursor.x.round_ties_even(), cursor.y.round_ties_even());
            }
            for i in start..end {
                let c = chars[i];
                if c == '\r' || c == '\u{200b}' {
                    continue;
                }
                let c = if c == '\u{a0}' { ' ' } else { c };
                let Some(g) = font.glyph(c) else { continue };
                if g.uv1 != g.uv2 {
                    let size = Vec2::new(
                        (s * (g.uv2[0] - g.uv1[0])) * font.texture_width as f32,
                        (s * (g.uv2[1] - g.uv1[1])) * font.texture_height as f32,
                    );
                    out.push(Quad {
                        position: cursor + s * Vec2::from_array(g.offset),
                        size,
                        uv: Rect::from_corners(Vec2::from_array(g.uv1), Vec2::from_array(g.uv2)),
                    });
                }
                cursor.x += s * (g.width - font.kerning(c, chars.get(i + 1).copied()) + spacing.x);
            }
            line += 1;
            start = end + 1;
        }
    }
    out
}
pub fn wrap_ascii(font: &Font, text: &str, width: f32, scale: f32, spacing: Vec2) -> String {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut remaining = paragraph.trim_end().to_owned();
        if remaining.is_empty() {
            lines.push(String::new());
            continue;
        }
        while !remaining.is_empty() {
            let chars: Vec<_> = remaining.chars().collect();
            let mut used = 0.;
            let mut fit = chars.len();
            for (i, &c) in chars.iter().enumerate() {
                if matches!(c, '\r' | '\u{200b}') {
                    continue;
                }
                let c = if c == '\u{a0}' { ' ' } else { c };
                let kern = chars
                    .get(i + 1)
                    .map_or(0., |next| font.kerning(c, Some(*next)));
                let Some(glyph) = font.glyph(c) else { continue };
                used += (glyph.width - kern + font.spacing[0] + spacing.x) * scale * font.scale;
                if used > width + 0.1 {
                    fit = i;
                    break;
                }
            }
            fit = fit.max(1);
            if fit < chars.len() {
                let mut at = fit as isize - 2;
                while at >= 0
                    && !chars[at as usize].is_whitespace()
                    && !(chars[at as usize].is_ascii_punctuation()
                        && !matches!(
                            chars[at as usize],
                            '$' | '+' | '<' | '=' | '>' | '^' | '`' | '|' | '~'
                        ))
                {
                    at -= 1;
                }
                if at < 0 {
                    at = fit as isize - 1;
                }
                fit = at as usize + 1;
            }
            let line: String = chars[..fit].iter().collect();
            lines.push(if fit == chars.len() {
                line
            } else {
                line.trim_end().to_owned()
            });
            remaining = chars[fit..]
                .iter()
                .collect::<String>()
                .trim_start()
                .to_owned();
        }
    }
    lines.join("\n")
}

/// Label layout sums each complete line, with no trailing vertical spacing.
/// Keep that accumulation order; scaling a large total changes f32 rounding.
pub fn wrapped_size(font: &Font, text: &str, scale: f32, spacing: Vec2) -> Vec2 {
    let lines: Vec<_> = text.split('\n').collect();
    let mut size = Vec2::ZERO;
    for (i, line) in lines.iter().enumerate() {
        size.x = size.x.max(measure(font, line, scale, spacing).x);
        size.y += if i + 1 < lines.len() {
            (font.height + font.spacing[1] + spacing.y) * scale * font.scale
        } else {
            font.height * scale * font.scale
        };
    }
    size
}
