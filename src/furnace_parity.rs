//! Differential replay of the original packaged furnace methods, including every tick.
#[cfg(test)]
use crate::{
    catalog::{Catalog, Recipe},
    furnace::{Fuel, Furnace},
    inventory::Slot,
};
#[cfg(test)]
use serde::{Deserialize, Serialize};
#[cfg(test)]
use serde_json::Value;
#[cfg(test)]
use std::io::Read;
#[derive(Deserialize)]
#[cfg(test)]
struct Data {
    cases: Vec<Case>,
    #[serde(default)]
    probes: Vec<Probe>,
    capacities: Vec<Capacity>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Capacity {
    value: u32,
    slots: Vec<u32>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Case {
    name: String,
    size: u8,
    initial: State,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Frame {
    op: Vec<Value>,
    result: Value,
    error: Option<String>,
    state: State,
}
#[derive(Deserialize)]
#[cfg(test)]
struct State {
    slots: Vec<[u32; 2]>,
    raw: Vec<[u32; 2]>,
    fire: f32,
    heat: f32,
    progress: f32,
    recipe: Option<Summary>,
    update: bool,
    cell: u32,
    explosions: Vec<Explosion>,
}
#[derive(Debug, Deserialize, PartialEq)]
#[cfg(test)]
struct Explosion {
    pressure: f32,
    incendiary: bool,
}
#[derive(Debug, Deserialize, PartialEq)]
#[cfg(test)]
struct Summary {
    result: u32,
    count: u32,
    remains: u32,
    remains_count: u32,
    heat: f32,
    level: f32,
}
#[cfg(test)]
impl From<&Recipe> for Summary {
    fn from(r: &Recipe) -> Self {
        let (remains, remains_count) = r.remains.unwrap_or_default();
        Self {
            result: r.result,
            count: r.count,
            remains,
            remains_count,
            heat: r.heat,
            level: r.level,
        }
    }
}
#[derive(Deserialize)]
#[cfg(test)]
struct Probe {
    grid: [u32; 9],
    heat: f32,
    level: f32,
    expected: Option<Summary>,
}
#[derive(Serialize)]
#[cfg(test)]
pub struct Report {
    pub cases: usize,
    pub operations: usize,
    pub probes: usize,
    pub capacity_items: usize,
    pub differences: Vec<String>,
}
#[cfg(test)]
impl Report {
    #[cfg(test)]
    pub fn matches(&self) -> bool {
        self.differences.is_empty()
    }
}
#[cfg(test)]
pub fn verify() -> Result<Report, String> {
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("../tests/fixtures/furnace24/reference.json.gz")[..],
    )
    .read_to_end(&mut bytes)
    .map_err(|e| e.to_string())?;
    let data: Data = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let cat = Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?;
    let mut report = Report {
        cases: data.cases.len(),
        operations: 0,
        probes: data.probes.len(),
        capacity_items: data.capacities.len(),
        differences: Vec::new(),
    };
    let empty = Furnace::default();
    if !empty.valid() {
        return Err("Default furnace failed validation".into());
    }
    for c in data.capacities {
        let actual: Vec<_> = (0..c.slots.len())
            .map(|i| empty.capacity(i, c.value))
            .collect();
        if actual != c.slots && report.differences.len() < 16 {
            report.differences.push(format!(
                "value {} slot capacities {actual:?}/{:?}",
                c.value, c.slots
            ));
        }
    }
    for (i, p) in data.probes.into_iter().enumerate() {
        let r = cat.matching_recipe(&p.grid.map(|v| (v != 0).then_some(v)), p.heat, p.level);
        if r.as_ref().map(Summary::from) != p.expected && report.differences.len() < 16 {
            report.differences.push(format!(
                "matching probe {i}: {:?} != {:?}",
                r.as_ref().map(Summary::from),
                p.expected
            ));
        }
    }
    for case in data.cases {
        let mut furnace = Furnace::new(case.size, 0, 42);
        furnace.slots = case
            .initial
            .raw
            .iter()
            .map(|&[value, count]| Slot { value, count })
            .collect();
        furnace.fire = case.initial.fire;
        furnace.heat = case.initial.heat;
        let mut cell = case.initial.cell;
        let mut explosions = Vec::new();
        for (i, f) in case.frames.into_iter().enumerate() {
            report.operations += 1;
            let number = |i: usize| f.op[i].as_u64().unwrap() as u32;
            let mut error = false;
            let result = match f.op[0].as_str().unwrap() {
                "tick" => {
                    if let Some(Fuel {
                        pressure,
                        incendiary,
                        ..
                    }) = furnace
                        .tick(&cat, 1., f.op[1].as_f64().unwrap() as f32)
                        .explosion
                    {
                        explosions.push(Explosion {
                            pressure,
                            incendiary,
                        });
                    }
                    cell = (cell & !0x3fff) | if furnace.heat > 0. { 65 } else { 64 };
                    Value::Null
                }
                "add" => {
                    error = !furnace.add(number(1) as usize, number(2), number(3));
                    if error {
                        Value::Null
                    } else {
                        Value::Bool(true)
                    }
                }
                "remove" => Value::from(furnace.remove(number(1) as usize, number(2))),
                "reload" => {
                    furnace = Furnace::load(furnace.save());
                    Value::Bool(true)
                }
                "drop" => {
                    furnace.drop_all();
                    Value::Bool(true)
                }
                name => return Err(format!("Unknown furnace oracle operation {name}")),
            };
            let slots: Vec<_> = (0..furnace.slots.len())
                .map(|j| {
                    let s = furnace.slot(j);
                    [s.value, s.count]
                })
                .collect();
            let raw: Vec<_> = furnace.slots.iter().map(|s| [s.value, s.count]).collect();
            let recipe = furnace.matched.as_ref().map(Summary::from);
            let s = f.state;
            if (error != f.error.is_some()
                || result != f.result
                || slots != s.slots
                || raw != s.raw
                || furnace.fire != s.fire
                || furnace.heat != s.heat
                || furnace.progress != s.progress
                || recipe != s.recipe
                || furnace.update_recipe != s.update
                || cell != s.cell
                || explosions != s.explosions)
                && report.differences.len() < 16
            {
                report.differences.push(format!("{} frame {i} {:?}: error {error}/{:?}, return {result}/{}, slots {slots:?}/{:?}, raw {raw:?}/{:?}, fire {:?}/{:?}, heat {:?}/{:?}, progress {:?}/{:?}, recipe {recipe:?}/{:?}, update {}/{}, cell {cell}/{}, explosions {explosions:?}/{:?}",case.name,f.op,f.error,f.result,s.slots,s.raw,furnace.fire,s.fire,furnace.heat,s.heat,furnace.progress,s.progress,s.recipe,furnace.update_recipe,s.update,s.cell,s.explosions));
            }
        }
    }
    Ok(report)
}
/// Separate save namespace; opening still uses the real observed-target input path.
pub fn prepare_course(core: &mut crate::authority::Core) -> Result<(), String> {
    use bevy::math::IVec3;
    crate::crafting_parity::prepare_course(core)?;
    core.simulation.time_mut().elapsed = 0.;
    core.edit(IVec3::new(0, 65, 1), 64);
    core.simulation.clear_tables();
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |actor| {
            actor.view.inventory = crate::inventory::Inventory::default();
            for (i, value, count) in [
                (0, 249, 4),
                (1, 22, 3),
                (2, 7, 4),
                (3, 208, 1),
                (4, 129 | (1 << 14), 1),
                (5, 128, 1),
                (6, 64, 1),
                (10, 91, 1),
                (11, 118 | (2 << 14), 1),
            ] {
                if !actor.view.inventory.add_slot(i, value, count) {
                    return Err("Invalid furnace course starter items".into());
                }
            }

            Ok::<(), String>(())
        })??;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "requires original imported block metadata"]
    fn original_furnace_ticks_slots_dynamic_recipes_and_reload() {
        let report = super::verify().unwrap();
        std::fs::write(
            "validation/furnace24-reference-report.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
        assert!(report.matches(), "{:?}", report.differences);
    }
}
