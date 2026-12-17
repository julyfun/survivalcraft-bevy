//! Read-only replay of world settings and mode-dependent mining rules.
use serde_json::{Value, json};
pub fn verify() -> Result<Value, String> {
    let mining = sc_world::miner::Profiles::load()?;
    use sc_world::world_rules::{Mode, Rules};
    let r: Value = serde_json::from_slice(sc_core::test_fixtures::include_json!(
        "modes24/reference.json"
    ))
    .map_err(|e| e.to_string())?;
    if r["format"] != "MODES24/1" {
        return Err("Modes reference identity".into());
    }
    let mut differences = Vec::new();
    for (i, mode) in Mode::ALL.into_iter().enumerate() {
        if r["modes"][i] != json!([mode.name(), i]) {
            differences.push(format!("Enum {i}"));
        }
    }
    for row in r["names"].as_array().unwrap() {
        let name = row["name"].as_str().ok_or("Missing world name")?;
        if row["valid"] == true && !sc_world::world_rules::valid_name(name) {
            differences.push(format!("World name {row}"));
        }
    }
    // Original samples omit the additional settings stored by this engine.
    let matches_sample = |rules: &Rules, sample: &Value| {
        let saved = serde_json::to_value(rules).unwrap();
        sample.as_object().unwrap().iter().all(|(key, value)| saved.get(key) == Some(value))
            && serde_json::from_value::<Rules>(sample.clone()).is_ok_and(|decoded| decoded == *rules)
    };
    for row in r["roundtrips"].as_array().unwrap() {
        let rules: Rules = serde_json::from_value(row.clone()).map_err(|e| e.to_string())?;
        if !rules.valid() || !matches_sample(&rules, row) {
            differences.push("Rules roundtrip".into());
        }
    }
    let defaults = Rules {
        original_serialization_version: String::new(),
        ..Default::default()
    };
    if !matches_sample(&defaults, &r["constructor"]) {
        differences.push("Constructor defaults".into());
    }
    let loaded = Rules {
        mode: Mode::Challenging,
        name: "Test".into(),
        ..defaults
    };
    if !matches_sample(&loaded, &r["load_defaults"]) {
        differences.push("Load defaults".into());
    }
    let mut maximum = 0f32;
    for row in r["dig"].as_array().unwrap() {
        let mode = row[0].as_u64().unwrap();
        let target = &mining.all()[&(row[1].as_u64().unwrap() as u16)];
        let tool = &mining.all()[&(row[2].as_u64().unwrap() as u16)];
        let actual = sc_world::miner::dig_time(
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
    fn extended_rules_keep_defaults_and_custom_settings_on_reload() {
        use sc_world::{server_management::DEFAULT_MAX_ONLINE_PLAYERS, world_rules::Rules};
        let mut rules: Rules = serde_json::from_str("{}").unwrap();
        assert!(rules.supernatural);
        assert_eq!(rules.max_players, DEFAULT_MAX_ONLINE_PLAYERS);
        rules.supernatural = false;
        rules.max_players = 2048;
        let saved = serde_json::to_vec(&rules).unwrap();
        assert_eq!(serde_json::from_slice::<Rules>(&saved).unwrap(), rules);
    }

    #[test]
    fn original_settings_names_and_six_mode_miner_rules() {
        assert_eq!(
            super::verify().unwrap()["differences"],
            serde_json::json!([])
        );
    }
}
