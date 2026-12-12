//! Replay reference creative operations, including catalog disposal and nonduplicable tools.
use sc_world::inventory::Inventory;
use serde::{Deserialize, Serialize};
use serde_json::Value;
#[derive(Deserialize)]
struct Reference {
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
struct Frame {
    op: Vec<Value>,
    result: Value,
    error: Option<String>,
    slots: Vec<[u32; 2]>,
}
#[derive(Serialize)]
pub struct Report {
    pub entries: usize,
    pub operations: usize,
    pub differences: Vec<String>,
}
impl Report {
    pub fn matches(&self) -> bool {
        self.differences.is_empty()
    }
}
pub fn verify() -> Result<Report, String> {
    let data: Reference = serde_json::from_slice(sc_core::test_fixtures::include_json!(
        "creative24/reference.json"
    ))
    .map_err(|e| e.to_string())?;
    let mut inventory = Inventory::creative();
    let mut report = Report {
        entries: sc_world::creative::catalog().entries.len(),
        operations: data.frames.len(),
        differences: Vec::new(),
    };
    for (i, f) in data.frames.into_iter().enumerate() {
        let n = |i: usize| f.op[i].as_i64().unwrap() as u32;
        let result = match f.op[0].as_str().unwrap() {
            "add" => Value::from(inventory.add_slot(n(1) as usize, n(2), n(3))),
            "remove" => Value::from(inventory.remove_slot(n(1) as usize, n(2))),
            "capacity" => Value::from(inventory.capacity(n(1) as usize, n(2))),
            "move" => Value::from(inventory.move_items(n(1) as usize, n(2) as usize, n(3))),
            "drag" => Value::from(inventory.drag(n(1) as usize, n(2) as usize, n(3) != 0)),
            _ => return Err("Unknown creative operation".into()),
        };
        let slots: Vec<_> = (0..26)
            .map(|i| {
                let s = inventory.slot(i);
                [s.value, s.count]
            })
            .collect();
        if (result != f.result || f.error.is_some() || slots != f.slots)
            && report.differences.len() < 8
        {
            report.differences.push(format!(
                "operation {i} {:?}: result {result}/{}, slots {slots:?}/{:?}",
                f.op, f.result, f.slots
            ));
        }
    }
    Ok(report)
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_creative_inventory_operations() {
        let r = super::verify().unwrap();
        assert!(r.matches(), "{}", serde_json::to_string_pretty(&r).unwrap());
        std::fs::write(
            "validation/creative24-reference-report.json",
            serde_json::to_vec_pretty(&r).unwrap(),
        )
        .unwrap();
    }
}
