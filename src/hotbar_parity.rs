//! Execute source visibility traces, widget measurements and actual source root-layout results.
use serde_json::{Value, json};
pub fn verify() -> Result<Value, String> {
    use crate::{hotbar, inventory::Inventory};
    let source: Value =
        serde_json::from_str(include_str!("../tests/fixtures/hotbar24/reference.json"))
            .map_err(|e| e.to_string())?;
    if source["format"] != "HOTBAR24/1"
        || source["assemblies"]["Survivalcraft.exe"]
            != "74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71"
    {
        return Err("Hotbar reference identity".into());
    }
    let mut differences = Vec::new();
    let mut frames = 0;
    let mut maximum = 0f32;
    let skins: Value =
        serde_json::from_str(include_str!("data/hotbar-skin24.json")).map_err(|e| e.to_string())?;
    if skins[0] != source["skin"] {
        differences.push("Source short-slot skin asset".into());
    }
    for case in source["traces"].as_array().unwrap() {
        let creative = case["creative"].as_bool().unwrap();
        let mut inv = if creative {
            Inventory::creative()
        } else {
            Inventory::default()
        };
        inv.add_slot(7, 9, 5);
        inv.add_slot(8, 3 | (1 << 14), 2);
        inv.add_slot(9, 29, 1);
        let mut active = 9;
        let mut drops = Vec::new();
        for frame in case["frames"].as_array().unwrap() {
            let op = &frame["op"];
            let value = op[1].as_i64().unwrap() as i32;
            if op[0] == "visible" {
                for slot in inv.set_visible(value, &mut active, case["frame"].as_bool().unwrap()) {
                    drops.push(json!({"value":slot.value,"count":slot.count,"position":[1.5,65.5,0.5],"velocity":hotbar::forward(case["yaw"].as_f64().unwrap() as f32),"creation":123.5}));
                }
            } else {
                active = hotbar::selected(value, inv.visible);
            }
            let state = &frame["state"];
            let slots: Vec<_> = (0..26)
                .map(|i| {
                    let s = inv.slot(i);
                    json!([s.value, s.count])
                })
                .collect();
            let capacity: Vec<_> = (0..26).map(|i| inv.capacity(i, 9)).collect();
            if state["active"] != active
                || state["visible"] != inv.visible
                || state["slots"] != json!(slots)
                || state["capacity"] != json!(capacity)
            {
                differences.push(format!("Trace {creative} frame {frames}"));
            }
            let expected = state["drops"].as_array().unwrap();
            if expected.len() != drops.len() {
                differences.push(format!("Drops frame {frames}"));
            } else {
                for (a, b) in drops.iter().zip(expected) {
                    for field in ["value", "count", "position", "creation"] {
                        if a[field] != b[field] {
                            differences.push(format!("Drop {field}"));
                        }
                    }
                    for i in 0..3 {
                        let delta = (a["velocity"][i].as_f64().unwrap() as f32
                            - b["velocity"][i].as_f64().unwrap() as f32)
                            .abs();
                        maximum = maximum.max(delta);
                        if delta != 0. {
                            differences.push("Drop forward".into());
                        }
                    }
                }
            }
            frames += 1;
        }
    }
    for row in source["measure"].as_array().unwrap() {
        if crate::ui_layout::visible(
            row["width"].as_f64().unwrap() as f32,
            row["creative"].as_bool().unwrap(),
        ) != row["visible"].as_u64().unwrap() as u8
        {
            differences.push("Widget capacity".into());
        }
        for (i, cell) in row["cells"].as_array().unwrap().iter().enumerate() {
            if cell["index"] != i
                || cell["size"] != json!([72., 72.])
                || cell["bevel"] != json!([108, 103, 92, 153])
                || cell["center"] != json!([59, 56, 50, 84])
            {
                differences.push("Widget cell".into());
            }
        }
    }
    for row in source["layout"].as_array().unwrap() {
        let (scale, size) = crate::ui_layout::root(
            row["viewport"][0].as_f64().unwrap() as f32,
            row["viewport"][1].as_f64().unwrap() as f32,
            row["ui_scale"].as_f64().unwrap() as f32,
        );
        for (actual, expected) in [
            (scale, row["scale"][0].as_f64().unwrap() as f32),
            (size.x, row["actual"][0].as_f64().unwrap() as f32),
            (size.y, row["actual"][1].as_f64().unwrap() as f32),
        ] {
            let d = (actual - expected).abs();
            maximum = maximum.max(d);
            if d != 0. {
                differences.push(format!("Root layout {row}: {actual}"));
            }
        }
    }
    let r = json!({"setter_frames":frames,"widget_measurements":source["measure"].as_array().unwrap().len(),"root_layouts":source["layout"].as_array().unwrap().len(),"maximum_error":maximum,"differences":differences});
    std::fs::write(
        "validation/hotbar-source-report.json",
        serde_json::to_string_pretty(&r).unwrap() + "\n",
    )
    .map_err(|e| e.to_string())?;
    Ok(r)
}
#[cfg(test)]
mod tests {
    #[test]
    fn actual_source_hotbar_setters_widget_and_root_layout() {
        assert_eq!(
            super::verify().unwrap()["differences"],
            serde_json::json!([])
        );
    }
}
