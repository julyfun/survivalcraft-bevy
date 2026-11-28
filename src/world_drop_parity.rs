//! Literal source ViewWidget drop/removal traces, source perspective and unprojection arithmetic.
use crate::{
    inventory::{Inventory, Slot},
    perspective,
};
use serde_json::{Value, json};
pub fn verify() -> Result<Value, String> {
    let source: Value =
        serde_json::from_str(include_str!("../tests/fixtures/worlddrop24/reference.json"))
            .map_err(|e| e.to_string())?;
    if source["format"] != "WORLDDROP24/1"
        || source["assemblies"]["Survivalcraft.exe"]
            != "74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71"
    {
        return Err("World drop reference identity".into());
    }
    let cat =
        crate::catalog::Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut maximum = 0f32;
    let mut frames = 0;
    {
        let mut check = |actual: f32, expected: f32, label: &str| {
            let error = (actual - expected).abs();
            maximum = maximum.max(error);
            if error != 0. {
                differences.push(format!("{label}: {actual} != {expected}"));
            }
        };
        for row in source["projection"].as_array().unwrap() {
            let m = perspective::projection(
                row["viewport"][0].as_f64().unwrap() as f32,
                row["viewport"][1].as_f64().unwrap() as f32,
                row["view_angle"].as_f64().unwrap() as f32,
            );
            for (i, index) in [0, 5, 10, 11, 14].into_iter().enumerate() {
                check(
                    m[index],
                    row["matrix"][i].as_f64().unwrap() as f32,
                    "Projection",
                );
            }
        }
        for row in source["rays"].as_array().unwrap() {
            let v3 = |field: &str| std::array::from_fn(|i| row[field][i].as_f64().unwrap() as f32);
            let v2 = |field: &str| std::array::from_fn(|i| row[field][i].as_f64().unwrap() as f32);
            let actual = perspective::ray(
                v3("eye"),
                v3("forward"),
                v3("up"),
                v2("viewport"),
                v2("point"),
                1.,
            );
            for (i, value) in actual.into_iter().enumerate() {
                check(
                    value,
                    row["direction"][i].as_f64().unwrap() as f32,
                    "Posed camera ray",
                );
            }
        }
        // Collect floating comparisons separately so structural mismatches remain direct.
        for case in source["cases"].as_array().unwrap() {
            for frame in case["frames"].as_array().unwrap() {
                let delta = std::array::from_fn(|i| frame["delta"][i].as_f64().unwrap() as f32);
                let direction = perspective::normalize(delta);
                let ray = perspective::ray(
                    [0.5, 66.54875, 0.5],
                    [0., 0., -1.],
                    [0., 1., 0.],
                    [1180., 720.],
                    std::array::from_fn(|i| frame["point"][i].as_f64().unwrap() as f32),
                    1.,
                );
                for i in 0..3 {
                    check(ray[i], direction[i], "Unproject ray");
                }
                if let Some(drop) = frame["drops"].as_array().unwrap().first() {
                    let velocity = crate::world_drop::velocity(direction);
                    for i in 0..3 {
                        check(
                            velocity[i],
                            drop["velocity"][i].as_f64().unwrap() as f32,
                            "View drop velocity",
                        );
                    }
                }
            }
        }
    }
    for case in source["cases"].as_array().unwrap() {
        let kind = case["kind"].as_str().unwrap();
        let slot = case["slot"].as_u64().unwrap() as usize;
        let initial = &case["frames"][0]["before"];
        let slots: Vec<Slot> = initial
            .as_array()
            .unwrap()
            .iter()
            .map(|r| Slot {
                value: r[0].as_u64().unwrap() as u32,
                count: r[1].as_u64().unwrap() as u32,
            })
            .collect();
        let mut bag = if kind == "creative" {
            Inventory::creative()
        } else {
            Inventory::default()
        };
        for (i, s) in slots.iter().take(26).enumerate() {
            bag.add_slot(i, s.value, s.count);
        }
        let mut table = crate::crafting_table::Table::new(2, 0, 42);
        let mut furnace = crate::furnace::Furnace::new(2, 0, 42);
        let mut chest = crate::chest::Chest::new(0, 42);
        let mut clothing = crate::clothing::State::new(42);
        clothing.set(1, vec![203 | (37 << 14), 203 | (1 << 14)]);
        match kind {
            "table" => {
                table.slots = slots;
                table.refresh(&cat, 1.);
            }
            "furnace" => furnace.slots = slots,
            "chest" => chest.slots = slots.try_into().unwrap(),
            _ => {}
        }
        for frame in case["frames"].as_array().unwrap() {
            let s = match kind {
                "table" => table.slot(slot),
                "furnace" => furnace.slot(slot),
                "chest" => chest.slot(slot),
                "clothing" => clothing.slot(slot),
                _ => bag.slot(slot),
            };
            let count = crate::world_drop::count(
                s.count,
                case["single"].as_bool().unwrap(),
                case["split"].as_bool().unwrap(),
            );
            let removed = match kind {
                "table" => table.remove(slot, count, &cat, 1.),
                "furnace" => furnace.remove(slot, count),
                "chest" => chest.remove(slot, count),
                "clothing" => clothing.remove(slot, count),
                _ => bag.remove_slot(slot, count),
            };
            let actual = if removed > 0 {
                json!([[s.value, removed]])
            } else {
                json!([])
            };
            let expected: Vec<_> = frame["drops"]
                .as_array()
                .unwrap()
                .iter()
                .map(|d| json!([d["value"], d["count"]]))
                .collect();
            if actual != json!(expected) {
                differences.push(format!("{kind} dropped count"));
            }
            let after: Vec<_> = (0..initial.as_array().unwrap().len())
                .map(|i| {
                    let s = match kind {
                        "table" => table.slot(i),
                        "furnace" => furnace.slot(i),
                        "chest" => chest.slot(i),
                        "clothing" => clothing.slot(i),
                        _ => bag.slot(i),
                    };
                    json!([s.value, s.count])
                })
                .collect();
            if json!(after) != frame["after"] {
                differences.push(format!("{kind} source state"));
            }
            frames += 1;
        }
    }
    let report = json!({"frames":frames,"projection_matrices":source["projection"].as_array().unwrap().len(),"posed_camera_rays":source["rays"].as_array().unwrap().len(),"maximum_error":maximum,"differences":differences});
    std::fs::write(
        "validation/world-drop-source-report.json",
        serde_json::to_string_pretty(&report).unwrap() + "\n",
    )
    .map_err(|e| e.to_string())?;
    Ok(report)
}
#[cfg(test)]
mod tests {
    #[test]
    fn actual_source_view_drop_inventory_removal_and_projection() {
        assert_eq!(
            super::verify().unwrap()["differences"],
            serde_json::json!([])
        );
    }
}
