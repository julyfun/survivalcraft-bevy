//! Original cached shaft height and terrain ray adapter; independent of rendering.
use sc_world::{
    creature_roaming::World,
    lighting,
    terrain::Terrain,
};
use bevy::math::Vec3;
pub struct Environment<'a> {
    pub terrain: &'a Terrain,
    pub light: &'a lighting::State,
}
fn water_exit(terrain: &Terrain, start: Vec3, end: Vec3) -> Option<f32> {
    sc_world::raycast::segment_matching_with_air(terrain, start, end, |v| {
        !sc_world::natural_spawn::material(v).water
    })
    .map(|h| h.distance)
}
impl World for Environment<'_> {
    fn height(&self, x: i32, z: i32) -> i32 {
        self.light.chunks.get(&[x >> 4, z >> 4]).map_or(0, |c| {
            (c.shafts[((x & 15) + 16 * (z & 15)) as usize] & 255) as i32
        })
    }
    fn water_exit(&self, start: Vec3, end: Vec3) -> Option<f32> {
        water_exit(self.terrain, start, end)
    }
}
impl sc_world::creature_escape::World for Environment<'_> {
    fn perch(&self, x: i32, z: i32) -> Option<f32> {
        perch(self.terrain, x, z)
    }
}
fn perch(terrain: &Terrain, x: i32, z: i32) -> Option<f32> {
    (0..=255)
        .rev()
        .find(|&y| {
            let v = terrain.get(bevy::math::IVec3::new(x, y, z));
            terrain.collidable[v as usize] || v == 18
        })
        .map(|y| y as f32 + 1.1)
}
#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::IVec2;
    #[test]
    fn roaming_original_height_cache_retains_old_height_until_shaft_update() {
        let r: serde_json::Value = serde_json::from_reader(flate2::read::GzDecoder::new(
            &sc_core::test_fixtures::include_fixture_bytes!("roaming24/reference.json.gz")[..],
        ))
        .unwrap();
        let mut terrain = Terrain::new(42, true);
        let mut c = sc_world::terrain::Chunk::empty();
        c.set(0, 64, 0, 3);
        terrain.chunks.insert(IVec2::ZERO, c);
        let mut light = lighting::State::default();
        light.ensure([0, 0]);
        light.chunks.get_mut(&[0, 0]).unwrap().shafts[0] = 64;
        let a = Environment {
            terrain: &terrain,
            light: &light,
        }
        .height(0, 0);
        terrain
            .chunks
            .get_mut(&IVec2::ZERO)
            .unwrap()
            .set(0, 95, 0, 3);
        assert_eq!(terrain.top_height(0, 0), 95);
        let b = Environment {
            terrain: &terrain,
            light: &light,
        }
        .height(0, 0);
        light.chunks.get_mut(&[0, 0]).unwrap().shafts[0] = 95;
        let c = Environment {
            terrain: &terrain,
            light: &light,
        }
        .height(0, 0);
        assert_eq!(serde_json::json!([a, b, c]), r["height_cache"]);
        std::fs::write(sc_core::test_fixtures::workspace_path("validation/roaming-height-cache-source.json"),serde_json::to_vec_pretty(&serde_json::json!({"original_heights":[a,b,c],"cell_edit_does_not_bypass_original_shaft_cache":true,"production_adapter_uses_derived_light_shafts":true})).unwrap()).unwrap();
    }
}
