//! Compare terrain A-star and smoothed route fixture outputs.
use crate::creature_behavior_parity::compare;
use sc_world::pathfinding::{self, Search};
use bevy::math::IVec3;
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::Read;
#[derive(Deserialize)]
struct Source {
    routes: Vec<Route>,
}
#[derive(Deserialize)]
struct Route {
    case: Case,
    cells: Vec<[i32; 4]>,
    raw: Value,
    result: Value,
}
#[derive(Deserialize)]
struct Case {
    name: String,
    #[serde(flatten)]
    search: Search,
}
fn result(r: &pathfinding::Result) -> Value {
    json!({"completed":r.completed,"progress":r.progress,"cost":r.cost,"checked":r.checked,"path":r.path.iter().map(bevy::math::Vec3::to_array).collect::<Vec<_>>()})
}
pub fn world() -> sc_world::terrain::Terrain {
    let mut world = crate::navigation_parity::world();
    // The fixture scene allocates empty chunks, then installs only y=64.
    // Generated flat-world stone underneath would incorrectly bridge a gap.
    for chunk in world.chunks.values_mut() {
        *chunk = sc_world::terrain::Chunk::empty();
        for x in 0..16 {
            for z in 0..16 {
                chunk.set(x, 64, z, 3);
            }
        }
    }
    world
}
pub fn verify() -> Result<Value, String> {
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(
        &sc_core::test_fixtures::include_fixture_bytes!("pathfinding24/reference.json.gz")[..],
    )
    .read_to_end(&mut raw)
    .map_err(|e| e.to_string())?;
    let source: Source = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut maximum = 0.;
    let mut checked = 0;
    let mut waypoints = 0;
    for (i, route) in source.routes.iter().enumerate() {
        let mut world = world();
        for c in &route.cells {
            world.edit(IVec3::new(c[0], c[1], c[2]), c[3] as u32);
        }
        let r = pathfinding::raw_search(&world, &route.case.search);
        compare(
            &result(&r),
            &route.raw,
            &format!("{} {i} raw", route.case.name),
            &mut maximum,
            &mut differences,
        );
        let r = pathfinding::search(&world, &route.case.search);
        compare(
            &result(&r),
            &route.result,
            &format!("{} {i} result", route.case.name),
            &mut maximum,
            &mut differences,
        );
        checked += r.checked;
        waypoints += r.path.len();
    }
    let report = json!({"routes":source.routes.len(),"positions_checked":checked,"smoothed_waypoints":waypoints,"maximum_error":maximum,"differences":differences});
    std::fs::write(
        sc_core::test_fixtures::workspace_path("validation/pathfinding-source-report.json"),
        serde_json::to_string_pretty(&report).map_err(|error| error.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(report)
}
#[cfg(test)]
mod tests {
    #[test]
    fn reference_terrain_astar_and_smoothing() {
        let r = super::verify().unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
