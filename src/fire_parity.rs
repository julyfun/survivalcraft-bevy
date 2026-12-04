//! Retained actual original fire subsystem calls, including actual terrain notifications.
#[cfg(test)]
use crate::fire::{Data, State, World};
use bevy::math::IVec3;
#[cfg(test)]
use serde::{Deserialize, Serialize};
#[cfg(test)]
use std::collections::BTreeMap;
#[derive(Deserialize)]
#[cfg(test)]
struct Reference {
    probabilities: Vec<(i32, i32, i32, f32)>,
    cases: Vec<Case>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Case {
    name: String,
    ticks: usize,
    dt: f32,
    boxes: Vec<[i32; 7]>,
    actions: Vec<Action>,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Action {
    tick: usize,
    kind: String,
    point: [i32; 3],
    expand: Option<f32>,
    value: Option<u32>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Frame {
    tick: usize,
    time: f64,
    fires: Vec<Data>,
    burn: Vec<(i32, i32, i32, f32)>,
    expand: Vec<(i32, i32, i32, f32)>,
    copy: Vec<[i32; 3]>,
    index: usize,
    remainder: f32,
    last_time: f64,
    last_duration: f32,
    random: u64,
    cells: Vec<[i32; 4]>,
}
#[derive(Default, Serialize)]
#[cfg(test)]
pub struct Report {
    pub cases: usize,
    pub ticks: usize,
    pub snapshots: usize,
    pub fire_states: usize,
    pub differences: Vec<String>,
}
#[derive(Default)]
#[cfg(test)]
struct Grid(BTreeMap<[i32; 3], u32>);
#[cfg(test)]
impl World for Grid {
    fn value(&self, p: IVec3) -> u32 {
        self.0.get(&p.to_array()).copied().unwrap_or(0)
    }
    fn change(&mut self, p: IVec3, v: u32) -> bool {
        if !(0..256).contains(&p.y) || p.x.div_euclid(16).abs() > 1 || p.z.div_euclid(16).abs() > 1
        {
            return false;
        }
        let v = v & !0x3c00;
        if self.value(p) & !0x3c00 == v {
            return false;
        }
        if v == 0 {
            self.0.remove(&p.to_array());
        } else {
            self.0.insert(p.to_array(), v);
        }
        true
    }
}
#[cfg(test)]
pub fn verify() -> Result<Report, String> {
    use std::io::Read;
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        include_bytes!("../tests/fixtures/fire24/reference.json.gz").as_slice(),
    )
    .read_to_string(&mut raw)
    .map_err(|e| e.to_string())?;
    let reference: Reference = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    if reference
        .probabilities
        .iter()
        .map(|&(x, y, z, p)| (IVec3::new(x, y, z), p))
        .collect::<Vec<_>>()
        != crate::fire::expansion()
    {
        return Err("Wrong original expansion stencil".into());
    }
    let mut report = Report::default();
    for case in reference.cases {
        report.cases += 1;
        report.ticks += case.ticks;
        let mut world = Grid::default();
        for [x0, y0, z0, x1, y1, z1, v] in case.boxes {
            for x in x0..=x1 {
                for y in y0..=y1 {
                    for z in z0..=z1 {
                        world.0.insert([x, y, z], v as u32);
                    }
                }
            }
        }
        let profiles = crate::fire::Profiles::load()?;
        let mut state = State::new(42);
        let mut time = 0.;
        let mut next = case.frames.iter().peekable();
        for tick in 0..=case.ticks {
            for a in case.actions.iter().filter(|a| a.tick == tick) {
                let p = IVec3::from_array(a.point);
                if a.kind == "ignite" {
                    state.ignite(&profiles, &mut world, p, a.expand.unwrap());
                } else if world.change(p, a.value.unwrap()) {
                    state.changed(&profiles, &world, p);
                }
            }
            if tick > 0 {
                time += f64::from(case.dt);
                state.update(&profiles, &mut world, time, case.dt);
            }
            state.process_modified(&profiles, &mut world);
            if next.peek().is_some_and(|f| f.tick == tick) {
                let f = next.next().unwrap();
                report.snapshots += 1;
                report.fire_states += f.fires.len();
                let fires: Vec<_> = state.cells().cloned().collect();
                let pairs = |v: &[(i32, i32, i32, f32)]| {
                    v.iter()
                        .map(|&(x, y, z, e)| ([x, y, z], e))
                        .collect::<Vec<_>>()
                };
                let cells: BTreeMap<_, _> = f
                    .cells
                    .iter()
                    .map(|&[x, y, z, v]| ([x, y, z], v as u32))
                    .collect();
                let checks = [
                    ("time", time == f.time),
                    ("fires", fires == f.fires),
                    ("burn", state.burn == pairs(&f.burn)),
                    ("expand", state.expand == pairs(&f.expand)),
                    ("copy", state.copy == f.copy),
                    ("index", state.index == f.index),
                    ("remainder", state.remainder == f.remainder),
                    ("last_time", state.last_time == f.last_time),
                    ("last_duration", state.last_duration == f.last_duration),
                    ("RNG", state.random.state() == f.random),
                    ("terrain", world.0 == cells),
                ];
                for (name, ok) in checks {
                    if !ok && report.differences.len() < 12 {
                        report
                            .differences
                            .push(format!("{} tick {} {}", case.name, tick, name));
                    }
                }
            }
        }
    }
    Ok(report)
}
pub fn prepare_course(core: &mut crate::authority::Core) -> Result<(), String> {
    crate::furnace_parity::prepare_course(core)?;
    core.blast = crate::blast::State::new(core.config.seed);
    core.import_blast_runtime()?;
    core.simulation.clear_fuses();
    core.pending_explosions.clear();
    core.simulation.clear_creatures();
    core.simulation.clear_furnaces();
    core.simulation.clear_tables();
    for x in -6..=6 {
        for z in -6..=8 {
            core.edit(IVec3::new(x, 64, z), 1);
        }
    }
    core.edit(IVec3::new(0, 65, 1), 9);
    core.edit(IVec3::new(-1, 65, 1), 12);
    core.edit(IVec3::new(1, 65, 1), 27);
    let mut slots = crate::crafting_table::Table::new(3, core.revision, 42);
    crate::crafting_table::Container::add(&mut slots, 0, 249, 3, &core.catalog, 1.);
    core.simulation
        .set_table([1, 65, 1], slots)
        .unwrap_or_else(|error| core.simulation_error = Some(error));
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |a| {
            a.view.inventory = crate::inventory::Inventory::default();
            for (i, v, n) in [(0, 108, 8), (1, 9, 8), (2, 91, 1), (3, 21, 8)] {
                if !a.view.inventory.add_slot(i, v, n) {
                    return Err("Invalid fire course starter capacity".into());
                }
            }
            a.view.selected = 0;

            Ok::<(), String>(())
        })??;
    }
    core.save()
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_fire_scanning_burn_expansion_and_notifications() {
        let r = super::verify().unwrap();
        std::fs::write(
            "validation/fire24-reference-report.json",
            serde_json::to_vec_pretty(&r).unwrap(),
        )
        .unwrap();
        assert!(r.differences.is_empty(), "{:?}", r.differences);
    }
}
