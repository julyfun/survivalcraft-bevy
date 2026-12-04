//! Actual original terrain grids and ordered notification queues at each sample.
#[cfg(test)]
use crate::{
    catalog::Catalog,
    spread::Spread,
    terrain::{Chunk, Terrain},
};
#[cfg(test)]
use bevy::math::IVec2;
use bevy::math::IVec3;
#[cfg(test)]
use flate2::read::GzDecoder;
#[cfg(test)]
use serde::{Deserialize, Serialize};
#[cfg(test)]
use std::io::Read;
#[derive(Deserialize)]
#[cfg(test)]
struct Reference {
    format: String,
    version: String,
    dt: f32,
    fluid_blockers: Vec<bool>,
    cases: Vec<Case>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Case {
    name: String,
    ticks: usize,
    offset: i32,
    bounds: [i32; 6],
    sources: Vec<[i32; 4]>,
    boxes: Vec<[i32; 7]>,
    actions: Vec<[i32; 5]>,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Frame {
    tick: usize,
    time: f64,
    cells_gzip: String,
    water_pending: Vec<[i32; 3]>,
    magma_pending: Vec<[i32; 3]>,
    drops: Vec<crate::spread::WashDrop>,
}
#[derive(Serialize)]
#[cfg(test)]
pub struct Report {
    pub name: String,
    pub ticks: usize,
    pub snapshots: usize,
    cells: usize,
    cell_mismatches: usize,
    queue_mismatches: usize,
    drop_mismatches: usize,
    first_difference: Option<String>,
}
#[cfg(test)]
impl Report {
    #[cfg(test)]
    pub fn matches(&self) -> bool {
        self.cell_mismatches == 0 && self.queue_mismatches == 0 && self.drop_mismatches == 0
    }
}
#[cfg(test)]
fn decode(input: &str) -> Result<Vec<u8>, String> {
    let (mut bits, mut count) = (0u32, 0);
    let mut out = Vec::new();
    for b in input.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => 26 + b - b'a',
            b'0'..=b'9' => 52 + b - b'0',
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => return Err("Invalid base64 grid".into()),
        };
        bits = (bits << 6) | u32::from(v);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    let mut raw = Vec::new();
    GzDecoder::new(out.as_slice())
        .read_to_end(&mut raw)
        .map_err(|e| e.to_string())?;
    Ok(raw)
}
#[cfg(test)]
pub fn verify() -> Result<Vec<Report>, String> {
    let r: Reference =
        serde_json::from_slice(include_bytes!("../tests/fixtures/spread24/reference.json"))
            .map_err(|e| e.to_string())?;
    if r.format != "FS24/1" || r.version != "2.4.40.8" {
        return Err("Wrong original spread oracle".into());
    }
    let catalog = Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?;
    for (&id, b) in &catalog.blocks {
        if b.fluid_blocker != r.fluid_blockers[id as usize] {
            return Err(format!("Original fluid blocker {id} differs"));
        }
    }
    let mut reports = Vec::new();
    for c in r.cases {
        let mut world = Terrain::new(42, true);
        for cx in (c.offset - 16).div_euclid(16)..=(c.offset + 31).div_euclid(16) {
            for cz in -1..=0 {
                let mut chunk = Chunk::empty();
                for x in 0..16 {
                    for z in 0..16 {
                        for y in 60..=64 {
                            chunk.set(x, y, z, 3);
                        }
                    }
                }
                world.chunks.insert(IVec2::new(cx, cz), chunk);
            }
        }
        for [x0, y0, z0, x1, y1, z1, v] in c.boxes {
            for x in x0..=x1 {
                for y in y0..=y1 {
                    for z in z0..=z1 {
                        world.edit(IVec3::new(x + c.offset, y, z), v as u32);
                    }
                }
            }
        }
        let mut state = Spread::default();
        for [x, y, z, v] in c.sources {
            state.change(&mut world, IVec3::new(x + c.offset, y, z), v as u32);
        }
        state.process_modified(&mut world);
        let mut report = Report {
            name: c.name,
            ticks: c.ticks,
            snapshots: 0,
            cells: 0,
            cell_mismatches: 0,
            queue_mismatches: 0,
            drop_mismatches: 0,
            first_difference: None,
        };
        let mut frames = c.frames.into_iter().peekable();
        let mut time = 0.;
        for tick in 0..=c.ticks {
            if tick > 0 {
                time += f64::from(r.dt);
                for &[t, x, y, z, v] in &c.actions {
                    if t as usize == tick {
                        state.change(&mut world, IVec3::new(x + c.offset, y, z), v as u32);
                    }
                }
                state.update(&mut world, &catalog, time, r.dt);
            }
            if frames.peek().is_some_and(|f| f.tick == tick) {
                let f = frames.next().unwrap();
                report.snapshots += 1;
                if time != f.time {
                    return Err("Original sample clock differs".into());
                }
                let raw = decode(&f.cells_gzip)?;
                let [x0, y0, z0, x1, y1, z1] = c.bounds;
                let mut expected = raw.chunks_exact(4);
                for z in z0..=z1 {
                    for x in x0..=x1 {
                        for y in y0..=y1 {
                            let p = IVec3::new(x, y, z);
                            let actual = world.value(p);
                            let value = u32::from_le_bytes(
                                expected
                                    .next()
                                    .ok_or("Short original grid")?
                                    .try_into()
                                    .unwrap(),
                            );
                            report.cells += 1;
                            if actual != value {
                                report.cell_mismatches += 1;
                                if report.first_difference.is_none() {
                                    report.first_difference = Some(format!(
                                        "tick {tick} cell {p:?}: {actual:#x}/{value:#x}"
                                    ));
                                }
                            }
                        }
                    }
                }
                if expected.next().is_some() {
                    return Err("Long original grid".into());
                }
                for (kind, expected) in [f.water_pending, f.magma_pending].into_iter().enumerate() {
                    if state.pending(kind) != expected {
                        report.queue_mismatches += 1;
                        if report.first_difference.is_none() {
                            report.first_difference = Some(format!(
                                "tick {tick} queue {kind}: {:?}/{expected:?}",
                                state.pending(kind)
                            ));
                        }
                    }
                }
                if state.drops != f.drops {
                    report.drop_mismatches += 1;
                    if report.first_difference.is_none() {
                        report.first_difference =
                            Some(format!("tick {tick} drops {:?}/{:?}", state.drops, f.drops));
                    }
                }
            }
        }
        reports.push(report);
    }
    Ok(reports)
}
pub fn prepare_course(core: &mut crate::authority::Core) {
    crate::movement_parity::prepare_course(core);
    core.simulation.time_mut().elapsed = 0.;
    for x in -8..=26 {
        for z in -12..=12 {
            core.edit(IVec3::new(x, 64, z), 3);
            for y in 65..=74 {
                core.edit(IVec3::new(x, y, z), 0);
            }
        }
    }
    for x in [1, 11] {
        for y in 65..=68 {
            core.edit(IVec3::new(x, y, -5), 3);
        }
    }
    for z in -10..=-5 {
        for x in [0, 2] {
            core.edit(IVec3::new(x, 65, z), 3);
        }
    }
    core.edit(IVec3::new(1, 65, -5), 3);
    core.edit(IVec3::new(1, 65, -7), 3);
    for x in (-8..=24).step_by(4) {
        core.edit(IVec3::new(x, 64, -10), 73);
    }
    *core.simulation.spread_state_mut() = Default::default();
    core.edit(IVec3::new(1, 68, -4), 18);
    core.edit(IVec3::new(1, 65, -6), 18);
    core.edit(IVec3::new(11, 68, -4), 92);
    core.edit(IVec3::new(20, 65, -4), 92);
    core.edit(IVec3::new(20, 66, -4), 18);
    core.simulation
        .set_spawn_point([-4.5, 65. + crate::locomotion::EYE, -8.5]);
    let course_spawn = core.simulation.spawn_point();
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.configure_player(player_id, |a| {
            a.view.position = course_spawn;
            a.body = None;
        });
    }
}
#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "requires original imported block metadata"]
    fn original_spreading_grids_queues_and_drops() {
        let reports = super::verify().unwrap();
        std::fs::write(
            "validation/spread24-report.json",
            serde_json::to_vec_pretty(&reports).unwrap(),
        )
        .unwrap();
        let bad: Vec<_> = reports.iter().filter(|r| !r.matches()).collect();
        assert!(
            bad.is_empty(),
            "{}",
            serde_json::to_string_pretty(&bad).unwrap()
        );
    }
}
