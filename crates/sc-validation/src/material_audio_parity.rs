use sc_world::material_audio::pitch_multiplier;
use serde::Deserialize;

pub fn verify_pitch() -> Result<serde_json::Value, String> {
    #[derive(Deserialize)]
    struct Sample {
        pitch: f32,
        speed: f32,
    }
    #[derive(Deserialize)]
    struct Reference {
        samples: Vec<Sample>,
    }
    let reference: Reference = serde_json::from_slice(sc_core::test_fixtures::include_json!(
        "materialaudio24/pitch.json"
    ))
    .map_err(|e| e.to_string())?;
    let differences: Vec<_> = reference
        .samples
        .iter()
        .enumerate()
        .filter(|(_, s)| pitch_multiplier(s.pitch) != s.speed)
        .map(|(i, _)| i)
        .collect();
    Ok(serde_json::json!({"samples":reference.samples.len(),"differences":differences}))
}

#[cfg(test)]
mod tests {
    #[test]
    fn reference_pitch_conversion() {
        let r = super::verify_pitch().unwrap();
        assert!(r["differences"].as_array().unwrap().is_empty(), "{r}");
    }
}
