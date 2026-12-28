//! Original Pathfinding state/queue outputs under declared worker scheduling.
use sc_world::{
    creatures::path::{Context, DirectPath},
    navigation::{Pilot, Target},
    pathfinding::{Result, Scheduler, Search},
};
use sc_core::noise::Random;
use bevy::math::{IVec3, Vec3};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::Read;
#[derive(Deserialize)]
struct Source {
    traces: Vec<Trace>,
}
#[derive(Deserialize)]
struct Trace {
    case: Case,
    cells: Vec<[i32; 4]>,
    position: [f32; 3],
    size: [f32; 3],
    walk: f32,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
struct Case {
    name: String,
    budget: usize,
    random: bool,
    #[serde(default)]
    full: bool,
}
#[derive(Deserialize)]
struct Frame {
    tick: u32,
    time: f64,
    set: bool,
    force_stuck: bool,
    pilot_stop: bool,
    stop: bool,
    worker: bool,
    state: Value,
}
pub fn verify() -> std::result::Result<Value, String> {
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(
        sc_core::test_fixtures::include_fixture_bytes!("pathfinding24/states.json.gz"),
    )
    .read_to_end(&mut raw)
    .map_err(|e| e.to_string())?;
    let source: Source = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let mut maximum = 0.;
    let mut differences = Vec::new();
    let mut frames = 0;
    let mut completions = 0;
    let mut rejections = 0;
    let mut phases = std::collections::BTreeMap::<String, usize>::new();
    for t in &source.traces {
        let mut world = crate::pathfinding_parity::world();
        for c in &t.cells {
            world.edit(IVec3::new(c[0], c[1], c[2]), c[3] as u32);
        }
        let position = Vec3::from_array(t.position);
        let size = Vec3::from_array(t.size);
        let mut path = DirectPath::default();
        let mut pilot = Pilot::default();
        path.stop(&mut pilot, position);
        let mut random = Random::new(44);
        let mut scheduler = Scheduler::default();
        if t.case.full {
            for id in 100..110 {
                scheduler.queue(
                    id,
                    Search {
                        start: Vec3::new(0.5, 65.01, 0.5),
                        end: Vec3::new(8.5, 65.01, 0.5),
                        size,
                        range: 1.,
                        budget: 500,
                        ignore: false,
                        climb: false,
                    },
                    &mut Result::default(),
                );
            }
        }
        for f in &t.frames {
            if f.set {
                path.set_search(
                    Target {
                        point: Some(Vec3::new(if f.tick == 1 { 8.5 } else { 12.5 }, 65.01, 0.5)),
                        speed: 1.,
                        range: 1.5,
                        ray: true,
                        ..Default::default()
                    },
                    t.case.budget,
                    t.case.random,
                );
            }
            if f.force_stuck {
                pilot.stuck = true;
            }
            if f.pilot_stop {
                pilot.stop(position);
            }
            if f.stop {
                path.stop(&mut pilot, position);
            }
            let worker = if t.case.full {
                None
            } else {
                scheduler.poll(&world, f.time)
            };
            let completed = worker.is_some();
            if let Some((id, result)) = worker {
                assert_eq!(id, 1);
                path.result = result;
            }
            if completed != f.worker {
                differences.push(format!("{} {} worker mismatch", t.case.name, f.tick));
            }
            path.update_with_search(
                &mut random,
                &mut pilot,
                &Context {
                    time: f.time,
                    position,
                    walk: t.walk,
                    size,
                    auto_interact: 0.,
                    climb: false,
                },
                |q, r| scheduler.queue(1, q, r),
            );
            let r = &path.result;
            let p = &pilot.target;
            let target = &path.target;
            let value = json!({"phase":path.state.name(),"destination":target.point.map(|v|v.to_array()),"speed":target.speed,"range":target.range,"max_positions":path.max_positions,"random_movements":path.random_movements,"ignore":target.ignore_height,"ray":target.ray,"stuck":path.stuck,"changed":path.changed,"next":path.next,"congestion":path.congestion,"last_destination":path.last_destination.map(|v|v.to_array()),"last_search":path.last_search,"moves":path.random_count,"random":random.state(),"result":{"completed":r.completed,"progress":r.progress,"cost":r.cost,"checked":r.checked,"path":r.path.iter().map(bevy::math::Vec3::to_array).collect::<Vec<_>>()},"pilot_destination":p.point.map(|v|v.to_array()),"pilot_speed":p.speed,"pilot_range":p.range,"pilot_ignore":p.ignore_height,"pilot_ray":p.ray,"pilot_risk":p.risk,"pilot_stuck":pilot.stuck,"queued":scheduler.len()});
            crate::creature_behavior_parity::compare(
                &value,
                &f.state,
                &format!("{} {}", t.case.name, f.tick),
                &mut maximum,
                &mut differences,
            );
            *phases.entry(path.state.name().to_string()).or_default() += 1;
            frames += 1;
        }
        completions += scheduler.completed;
        rejections += scheduler.rejected;
    }
    let report = json!({"traces":source.traces.len(),"frames":frames,"search_completions":completions,"queue_rejections":rejections,"phase_frames":phases,"maximum_error":maximum,"differences":differences});
    std::fs::write(
        sc_core::test_fixtures::workspace_path("validation/path-states-source-report.json"),
        serde_json::to_string_pretty(&report).map_err(|error| error.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(report)
}
#[cfg(test)]
mod tests {
    #[test]
    fn reference_path_states_and_queue() {
        let r = super::verify().unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
