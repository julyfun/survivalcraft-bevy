#[cfg(test)]
use crate::{catalog::Catalog, catalog::Recipe, crafting_table::Stores, inventory::Slot};
use crate::{crafting_table::Table, inventory::Inventory};
#[cfg(test)]
use serde::{Deserialize, Serialize};
#[cfg(test)]
use serde_json::Value;
#[derive(Deserialize)]
#[cfg(test)]
struct Data {
    probes: Vec<Probe>,
    cases: Vec<Case>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Probe {
    recipe: usize,
    grid: [i32; 9],
    heat: f32,
    level: f32,
    expected: Option<Summary>,
}
#[derive(Debug, PartialEq, Deserialize)]
#[cfg(test)]
struct Summary {
    result: i32,
    count: u32,
    remains: i32,
    remains_count: u32,
    heat: f32,
    level: f32,
    message: Option<String>,
}
#[cfg(test)]
impl From<Recipe> for Summary {
    fn from(r: Recipe) -> Self {
        let (remains, remains_count) = r.remains.unwrap_or_default();
        Self {
            result: r.result as i32,
            count: r.count,
            remains: remains as i32,
            remains_count,
            heat: r.heat,
            level: r.level,
            message: r.message,
        }
    }
}
#[derive(Deserialize)]
#[cfg(test)]
struct Initial {
    bag: Vec<[u32; 2]>,
    table: Vec<[u32; 2]>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Case {
    name: String,
    size: u8,
    initial: Initial,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Frame {
    op: Vec<Value>,
    result: Value,
    error: Option<String>,
    bag: Vec<[u32; 2]>,
    table: Vec<[u32; 2]>,
    drops: Vec<Drop>,
    random_state: u64,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Drop {
    value: u32,
    count: u32,
    velocity: [f32; 3],
}
#[derive(Serialize)]
#[cfg(test)]
pub struct Report {
    pub recipes: usize,
    pub probes: usize,
    pub cases: usize,
    pub operations: usize,
    pub max_drop_velocity_error: f32,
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
    let data: Data =
        serde_json::from_str(include_str!("../tests/fixtures/crafting24/reference.json"))
            .map_err(|e| e.to_string())?;
    let catalog = Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?;
    let mut report = Report {
        recipes: catalog.recipes.len(),
        probes: data.probes.len(),
        cases: data.cases.len(),
        operations: 0,
        max_drop_velocity_error: 0.,
        differences: Vec::new(),
    };
    for (i, p) in data.probes.into_iter().enumerate() {
        let grid = p.grid.map(|v| (v != 0).then_some(v as u32));
        let result = catalog
            .matching_recipe(&grid, p.heat, p.level)
            .map(Summary::from);
        if result != p.expected && report.differences.len() < 12 {
            report.differences.push(format!(
                "recipe {} probe {i} grid {:?} heat {} level {}: {result:?}/{:?}",
                p.recipe, p.grid, p.heat, p.level, p.expected
            ));
        }
    }
    for case in data.cases {
        let mut table = Table::new(case.size, 0, 42);
        table.slots = case
            .initial
            .table
            .into_iter()
            .map(|[value, count]| Slot { value, count })
            .collect();
        table.refresh(&catalog, 1.);
        let mut bag = Inventory::default();
        bag.slots = case
            .initial
            .bag
            .into_iter()
            .map(|[value, count]| Slot { value, count })
            .collect();
        let mut drops = Vec::new();
        for (i, f) in case.frames.into_iter().enumerate() {
            let number = |i: usize| f.op[i].as_u64().unwrap() as usize;
            let address = |which: &str, index: usize, table: &Table| {
                if which == "bag" {
                    index
                } else {
                    table.address(index)
                }
            };
            let mut error = false;
            let result = match f.op[0].as_str().unwrap() {
                "drop" => {
                    drops.extend(table.drop_all(&catalog));
                    Value::Bool(true)
                }
                "drag" | "move" => {
                    let from = address(f.op[1].as_str().unwrap(), number(2), &table);
                    let to = address(f.op[3].as_str().unwrap(), number(4), &table);
                    Value::Bool(
                        Stores {
                            bag: &mut bag,
                            table: &mut table,
                            catalog: &catalog,
                            level: 1.,
                        }
                        .transfer(
                            from,
                            to,
                            number(5) != 0,
                            f.op[0] == "move",
                        ),
                    )
                }
                "remove" => Value::from(if f.op[1] == "bag" {
                    bag.remove_slot(number(2), number(3) as u32)
                } else {
                    table.remove(number(2), number(3) as u32, &catalog, 1.)
                }),
                "add" => {
                    let ok = if f.op[1] == "bag" {
                        bag.add_slot(number(2), number(3) as u32, number(4) as u32)
                    } else {
                        table.add(number(2), number(3) as u32, number(4) as u32, &catalog, 1.)
                    };
                    error = !ok;
                    if ok { Value::Bool(true) } else { Value::Null }
                }
                _ => return Err("Unknown original table operation".into()),
            };
            let actual_bag: Vec<_> = (0..26)
                .map(|i| {
                    let s = bag.slot(i);
                    [s.value, s.count]
                })
                .collect();
            let actual_table: Vec<_> = (0..table.slots.len())
                .map(|i| {
                    let s = table.slot(i);
                    [s.value, s.count]
                })
                .collect();
            let mut drop_error = drops.len() != f.drops.len();
            for ((s, v), expected) in drops.iter().zip(&f.drops) {
                let delta = v
                    .iter()
                    .zip(expected.velocity)
                    .map(|(a, b)| (a - b).abs())
                    .fold(0., f32::max);
                report.max_drop_velocity_error = report.max_drop_velocity_error.max(delta);
                drop_error |=
                    s.value != expected.value || s.count != expected.count || delta > 0.00002;
            }
            if (result != f.result
                || error != f.error.is_some()
                || actual_bag != f.bag
                || actual_table != f.table
                || drop_error
                || table.random_state() != f.random_state)
                && report.differences.len() < 12
            {
                report.differences.push(format!("{} operation {i} {:?}: result {result}/{}, error {error}/{:?}, bag {actual_bag:?}/{:?}, table {actual_table:?}/{:?}, drop_error {drop_error}, RNG {}/{}",case.name,f.op,f.result,f.error,f.bag,f.table,table.random_state(),f.random_state));
            }
            report.operations += 1;
        }
    }
    Ok(report)
}
pub fn prepare_course(core: &mut crate::authority::Core) -> Result<(), String> {
    use bevy::math::IVec3;
    crate::movement_parity::prepare_course(core);
    for x in -6..=6 {
        for z in -6..=8 {
            core.edit(IVec3::new(x, 64, z), 3);
            for y in 65..=73 {
                core.edit(IVec3::new(x, y, z), 0);
            }
        }
    }
    core.simulation.clear_tables();
    core.edit(IVec3::new(0, 65, 1), 27);
    core.simulation
        .set_spawn_point([0.5, 65. + crate::locomotion::EYE, 4.5]);
    if core.simulation.player_count() == 0 {
        let (id, _) = core.join("Player".into(), None)?;
        core.disconnect(id);
        core.local_owner = Some(id);
    }
    let course_spawn = core.simulation.spawn_point();
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |a| {
            a.view.position = course_spawn;
            a.view.yaw = 0.;
            a.view.pitch = -0.3;
            a.view.selected = 0;
            a.body = None;
            a.open_bench = None;
            a.view.inventory = Inventory::default();
            a.view.personal_crafting = Table::new(2, a.view.id, 42);
            for (i, v, n) in [
                (0, 9, 5),
                (1, 21, 37),
                (2, 3, 12),
                (3, 90, 1),
                (4, 91, 1),
                (5, 93, 1),
                (10, 9, 3),
            ] {
                assert!(a.view.inventory.add_slot(i, v, n));
            }
        })?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "requires original imported block metadata"]
    fn original_crafting_recipes_table_transfers_and_drops() {
        let report = super::verify().unwrap();
        std::fs::write(
            "validation/crafting24-reference-report.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
        assert!(report.matches(), "{:?}", report.differences);
    }
}
