//! Original horizontal, non-blending half-bar queue. Geometry and colors are
//! explicit, so UI rendering and platform input remain outside the scalar rule.
#[cfg(test)]
use bevy::math::Vec2;
#[cfg(test)]
pub struct Quad {
    pub position: [Vec2; 4],
    pub uv: [Vec2; 4],
    pub color: [u8; 4],
}
#[cfg(test)]
pub fn halves(
    value: f32,
    count: u32,
    size: Vec2,
    origin: Vec2,
    uv: [Vec2; 2],
    lit: [u8; 4],
    unlit: [u8; 4],
) -> Vec<Quad> {
    let value = value.clamp(0., 1.);
    let middle = uv[0].x + (uv[1].x - uv[0].x) * 0.5;
    (0..count * 2)
        .map(|i| {
            let left = i % 2 == 0;
            let x = (i / 2) as f32 * size.x + if left { 0. } else { 0.5 * size.x };
            let p = Vec2::new(x, 0.);
            let positions = [
                p,
                p + Vec2::Y * size.y,
                p + Vec2::new(size.x * 0.5, size.y),
                p + Vec2::X * (size.x * 0.5),
            ]
            .map(|p| p + origin);
            let a = if left { uv[0].x } else { middle };
            let b = if left { middle } else { uv[1].x };
            Quad {
                position: positions,
                uv: [
                    Vec2::new(a, uv[0].y),
                    Vec2::new(a, uv[1].y),
                    Vec2::new(b, uv[1].y),
                    Vec2::new(b, uv[0].y),
                ],
                color: if self::lit(value, count, i) {
                    lit
                } else {
                    unlit
                },
            }
        })
        .collect()
}

pub fn lit(value: f32, count: u32, index: u32) -> bool {
    ((value.clamp(0., 1.) - (0.5 * index as f32) / count as f32) * count as f32)
        .clamp(0., 1.)
        .ceil()
        > 0.
}
