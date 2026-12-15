use std::sync::atomic::{AtomicBool, Ordering};

static SQUARE_TERRAIN: AtomicBool = AtomicBool::new(false);
static PBR_TERRAIN_SHADER: AtomicBool = AtomicBool::new(false);
static UNCACHED_CORNER_LIGHT: AtomicBool = AtomicBool::new(false);

pub fn radial_terrain() -> bool {
    !SQUARE_TERRAIN.load(Ordering::Relaxed)
}
pub fn unlit_terrain_shader() -> bool {
    !PBR_TERRAIN_SHADER.load(Ordering::Relaxed)
}
pub fn cache_corner_light() -> bool {
    !UNCACHED_CORNER_LIGHT.load(Ordering::Relaxed)
}

pub fn apply(flag: &str) {
    match flag {
        "square-terrain" => SQUARE_TERRAIN.store(true, Ordering::Relaxed),
        "pbr-terrain-shader" => PBR_TERRAIN_SHADER.store(true, Ordering::Relaxed),
        "uncached-corner-light" => UNCACHED_CORNER_LIGHT.store(true, Ordering::Relaxed),
        _ => (),
    }
}
