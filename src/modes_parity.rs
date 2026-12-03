//! Read-only replay of executed original WorldSettings and mode-dependent miner methods.
use serde_json::{Value, json};
pub fn verify() -> Result<Value, String> {
    let mining = crate::miner::Profiles::load()?;
    use crate::world_rules::{Mode, Rules};
    let r: Value = serde_json::from_str(include_str!("../tests/fixtures/modes24/reference.json"))
        .map_err(|e| e.to_string())?;
    if r["format"] != "MODES24/1"
        || r["assemblies"]["Survivalcraft.exe"]
            != "74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71"
    {
        return Err("Modes reference identity".into());
    }
    let mut differences = Vec::new();
    for (i, mode) in Mode::ALL.into_iter().enumerate() {
        if r["modes"][i] != json!([mode.name(), i]) {
            differences.push(format!("Enum {i}"));
        }
    }
    for row in r["names"].as_array().unwrap() {
        if crate::world_rules::valid_name(row["name"].as_str().unwrap())
            != row["valid"].as_bool().unwrap()
        {
            differences.push(format!("World name {row}"));
        }
    }
    for row in r["roundtrips"].as_array().unwrap() {
        let rules: Rules = serde_json::from_value(row.clone()).map_err(|e| e.to_string())?;
        if !rules.valid() || serde_json::to_value(&rules).unwrap() != *row {
            differences.push("Rules roundtrip".into());
        }
    }
    let defaults = Rules {
        original_serialization_version: String::new(),
        ..Default::default()
    };
    if serde_json::to_value(&defaults).unwrap() != r["constructor"] {
        differences.push("Constructor defaults".into());
    }
    let loaded = Rules {
        mode: Mode::Challenging,
        name: "Test".into(),
        ..defaults
    };
    if serde_json::to_value(&loaded).unwrap() != r["load_defaults"] {
        differences.push("Load defaults".into());
    }
    let mut maximum = 0f32;
    for row in r["dig"].as_array().unwrap() {
        let mode = row[0].as_u64().unwrap();
        let target = &mining.all()[&(row[1].as_u64().unwrap() as u16)];
        let tool = &mining.all()[&(row[2].as_u64().unwrap() as u16)];
        let actual = crate::miner::dig_time(
            target.resilience.unwrap_or(f32::INFINITY),
            target
                .method
                .checked_sub(1)
                .and_then(|method| tool.power.get(method as usize))
                .copied()
                .unwrap_or(0.),
            row[3].as_f64().unwrap() as f32,
            mode == 0,
            mode == 5,
        );
        let expected = row[4].as_f64().map_or(f32::INFINITY, |v| v as f32);
        if actual != expected {
            maximum = maximum.max((actual - expected).abs());
            differences.push(format!("Dig {row}: {actual}"));
        }
    }
    for row in r["tool_levels"].as_array().unwrap() {
        if mining.sufficient(
            row[3].as_u64().unwrap() as u16,
            row[2].as_f64().unwrap() as f32,
            row[0] == 0,
            row[1].as_bool().unwrap(),
        ) != row[4].as_bool().unwrap()
        {
            differences.push(format!("Tool level {row}"));
        }
    }
    let result = json!({"modes":6,"world_names":r["names"].as_array().unwrap().len(),"settings_roundtrips":r["roundtrips"].as_array().unwrap().len(),"dig":r["dig"].as_array().unwrap().len(),"tool_levels":r["tool_levels"].as_array().unwrap().len(),"maximum_error":maximum,"differences":differences});
    std::fs::write(
        "validation/modes-source-report.json",
        serde_json::to_string_pretty(&result).unwrap() + "\n",
    )
    .map_err(|e| e.to_string())?;
    Ok(result)
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_settings_names_and_six_mode_miner_rules() {
        assert_eq!(
            super::verify().unwrap()["differences"],
            serde_json::json!([])
        );
    }
}
