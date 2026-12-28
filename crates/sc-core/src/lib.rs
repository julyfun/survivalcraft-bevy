//! Engine-independent primitives shared across game systems and tools.

pub const WORLD_HEIGHT: i32 = 16_384;

pub fn is_valid_y(y: i32) -> bool {
    (0..WORLD_HEIGHT).contains(&y)
}

/// Whether (time - dt, time] crosses a period boundary relative to offset.
pub fn periodic(time: f64, dt: f32, period: f64, offset: f64) -> bool {
    let time = time - offset;
    let boundary = (time / period).floor() * period;
    time >= boundary && time - f64::from(dt) < boundary
}

pub mod builtin;
pub mod noise;
pub mod save;
pub mod test_fixtures;
#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
pub mod web_bridge;
