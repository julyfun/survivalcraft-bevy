//! Original two-layer atlas animation. Only eighteen fluid tiles and their
//! independent mips change; UI/icon source images and terrain meshes stay intact.
use bevy::prelude::*;
#[derive(Clone, Copy, Debug, Default)]
struct Layer {
    order: bool,
    offsets: [[f32; 2]; 2],
}
#[derive(Clone, Copy, Debug)]
pub struct Quad {
    pub slot: [i32; 2],
    pub min: [f32; 2],
    pub max: [f32; 2],
    pub alpha: u8,
}
#[derive(Resource)]
pub struct Animation {
    layers: [Layer; 2],
    random: crate::noise::Random,
    previous: f64,
    authority: Option<f64>,
    received: f64,
    drawn: Option<f64>,
    pub updates: u64,
}
impl Default for Animation {
    fn default() -> Self {
        Self::new(42)
    }
}
impl Animation {
    fn new(seed: u32) -> Self {
        Self {
            layers: [Layer::default(); 2],
            random: crate::noise::Random::new(seed),
            previous: 0.,
            authority: None,
            received: 0.,
            drawn: None,
            updates: 0,
        }
    }
    pub fn quads(&mut self, time: f64, dt: f32) -> Vec<Quad> {
        let mut out = Vec::with_capacity(36);
        for (index, slot) in [[13, 11], [13, 8]].into_iter().enumerate() {
            let rate = if index == 0 { 1. } else { 0.5 };
            let t = rate * time;
            let old = rate * (time - f64::from(dt));
            let remainder = |v: f64, period: f64| v - (v / period).floor() * period;
            let state = &mut self.layers[index];
            if remainder(t, 2.) >= 1. && remainder(old, 2.) < 1. {
                state.order = true;
                state.offsets[1] = [self.random.unit(), self.random.unit()];
            } else if remainder(t + 1., 2.) >= 1. && remainder(old + 1., 2.) < 1. {
                state.order = false;
                state.offsets[0] = [self.random.unit(), self.random.unit()];
            }
            let weights = [
                (255. * (remainder(t, 2.) as f32).min(1.)) as u8,
                (255. * (remainder(t + 1., 2.) as f32).min(1.)) as u8,
            ];
            let flow = if index == 0 { 1.75f32 } else { 0.4f32 };
            let diagonal = flow / (2f64.sqrt() as f32);
            let a = (remainder(f64::from(flow) * time, 1.) as f32 * 16.).floor() / 16.;
            let b = 1. - a;
            let c = (remainder(f64::from(diagonal) * time, 1.) as f32 * 16.).floor() / 16.;
            let d = 1. - c;
            for (dx, dy, u, v) in [
                (0, 0, 0., 0.),
                (-1, 0, a, 0.),
                (1, 0, b, 0.),
                (0, -1, 0., a),
                (0, 1, 0., b),
                (-1, 1, c, d),
                (1, 1, d, d),
                (-1, -1, c, c),
                (1, -1, d, c),
            ] {
                for which in if state.order { [0, 1] } else { [1, 0] } {
                    let offset = state.offsets[which];
                    let min = [
                        (u + slot[0] as f32 - offset[0]) / 16.,
                        (v + slot[1] as f32 - offset[1]) / 16.,
                    ];
                    let max = [
                        (u + 1. + slot[0] as f32 - offset[0]) / 16.,
                        (v + 1. + slot[1] as f32 - offset[1]) / 16.,
                    ];
                    out.push(Quad {
                        slot: [slot[0] + dx, slot[1] + dy],
                        min,
                        max,
                        alpha: weights[which],
                    });
                }
            }
        }
        out
    }
}
pub fn paint(source: &[u8], bytes: &mut [u8], side: usize, quads: &[Quad], levels: u32) {
    let tile = side / 16;
    // Restore just these regions before applying original premultiplied blends.
    for pair in quads.chunks_exact(2) {
        let q = pair[0];
        let x = q.slot[0] as usize * tile;
        let y = q.slot[1] as usize * tile;
        for row in y..y + tile {
            let i = (row * side + x) * 4;
            bytes[i..i + tile * 4].copy_from_slice(&source[i..i + tile * 4]);
        }
        for q in pair {
            let weight = f32::from(q.alpha) / 255.;
            for j in 0..tile {
                for i in 0..tile {
                    let u = q.min[0] + (q.max[0] - q.min[0]) * (i as f32 + 0.5) / tile as f32;
                    let v = q.min[1] + (q.max[1] - q.min[1]) * (j as f32 + 0.5) / tile as f32;
                    let sx = (u * side as f32).floor().clamp(0., (side - 1) as f32) as usize;
                    let sy = (v * side as f32).floor().clamp(0., (side - 1) as f32) as usize;
                    let from = (sy * side + sx) * 4;
                    let at = ((y + j) * side + x + i) * 4;
                    let inverse = 1. - f32::from(source[from + 3]) / 255. * weight;
                    for channel in 0..4 {
                        bytes[at + channel] = (f32::from(source[from + channel]) * weight
                            + f32::from(bytes[at + channel]) * inverse)
                            .round()
                            .clamp(0., 255.) as u8;
                    }
                }
            }
        }
    }
    let mut previous = 0;
    let mut width = side;
    let mut next = side * side * 4;
    for _ in 1..levels {
        let small = width / 2;
        let tile = small / 16;
        for pair in quads.chunks_exact(2) {
            let x = pair[0].slot[0] as usize * tile;
            let y = pair[0].slot[1] as usize * tile;
            for j in y..y + tile {
                for i in x..x + tile {
                    for c in 0..4 {
                        let p = previous + (2 * j * width + 2 * i) * 4 + c;
                        let sum = u32::from(bytes[p])
                            + u32::from(bytes[p + 4])
                            + u32::from(bytes[p + width * 4])
                            + u32::from(bytes[p + width * 4 + 4]);
                        bytes[next + (j * small + i) * 4 + c] = ((sum + 2) / 4) as u8;
                    }
                }
            }
        }
        previous = next;
        next += small * small * 4;
        width = small;
    }
}
pub fn update(
    mut animation: ResMut<Animation>,
    game: Res<crate::Session>,
    time: Res<Time<Real>>,
    atlas: Res<crate::world_texture::WorldAtlas>,
    mut images: ResMut<Assets<Image>>,
) {
    if !game.started {
        *animation = Animation::default();
        return;
    }
    let now = time.elapsed_secs_f64();
    if animation.authority != Some(game.game_time) {
        if animation.authority.is_some_and(|t| game.game_time < t) {
            *animation = Animation::default();
        }
        animation.authority = Some(game.game_time);
        animation.received = now;
    }
    let t = game.game_time + (now - animation.received).min(f64::from(crate::protocol::DT));
    if animation.drawn.is_some_and(|old| t - old < 1. / 60.) {
        return;
    }
    let Some(source) = images.get(&atlas.source) else {
        return;
    };
    let Some(pixels) = source.data.as_ref() else {
        return;
    };
    let side = source.texture_descriptor.size.width as usize;
    if side < 32 {
        return;
    }
    let source = pixels.clone();
    let Some(mut image) = images.get_mut(&atlas.image) else {
        return;
    };
    if image.texture_descriptor.size.width as usize != side {
        return;
    }
    let levels = image.texture_descriptor.mip_level_count;
    let Some(bytes) = image.data.as_mut() else {
        return;
    };
    let dt = (t - animation.previous).max(0.) as f32;
    let quads = animation.quads(t, dt);
    animation.previous = t;
    paint(&source, bytes, side, &quads, levels);
    animation.drawn = Some(t);
    animation.updates += 1;
}
