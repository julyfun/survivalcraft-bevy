//! Original six-context drawing replay, including absent creative-catalog states.
use super::*;
pub fn verify(path: &std::path::Path) -> Result<serde_json::Value, String> {
    verify_bytes(&std::fs::read(path).map_err(|e| e.to_string())?)
}

fn verify_bytes(bytes: &[u8]) -> Result<serde_json::Value, String> {
    let source: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if source["format"] != "DB24/2" {
        return Err("Original pumpkin drawing identity".into());
    }
    let rows = source["draws"]
        .as_array()
        .ok_or("Missing original pumpkin captures")?;
    let (mut captures, mut vertices, mut max_error) = (0, 0, 0_f32);
    let mut differences = Vec::new();
    for row in rows {
        let value = row["value"]
            .as_u64()
            .ok_or("Missing packed pumpkin value")? as u32;
        if !matches!(value & 1023, 131 | 244) {
            return Err("Non-pumpkin in source captures".into());
        }
        let m = model(value).ok_or_else(|| format!("Missing pumpkin drawing state {value}"))?;
        for (i, mode) in ["ui", "first", "third", "world", "world_turned", "projected"]
            .into_iter()
            .enumerate()
        {
            let b = &row[mode];
            if b.as_array().is_none_or(|b| b.len() != 1) {
                return Err("Expected one original pumpkin batch".into());
            }
            let b = &b[0];
            let g = m.store.get(m.geometry[i]);
            let original = b["vertices"]
                .as_array()
                .ok_or("Missing original pumpkin vertices")?;
            let indices: Vec<u32> =
                serde_json::from_value(b["indices"].clone()).map_err(|e| e.to_string())?;
            let mut wrong = g.vertices.len() != original.len()
                || g.indices != indices
                || b["texture"] != g.texture;
            for (actual, expected) in g.vertices.iter().zip(original) {
                vertices += 1;
                for (j, a) in actual.position.into_iter().chain(actual.uv).enumerate() {
                    let error = (a - expected[j]
                        .as_f64()
                        .ok_or("Invalid original vertex scalar")?
                        as f32)
                        .abs();
                    max_error = max_error.max(error);
                    wrong |= !a.is_finite() || error > 0.000003;
                }
                for (j, color) in actual.color.into_iter().enumerate() {
                    wrong |= expected[j + 5] != color;
                }
            }
            captures += 1;
            if wrong && differences.len() < 20 {
                differences.push(format!(
                    "Pumpkin {value} {mode}: mesh, texture or color differs"
                ));
            }
        }
        let metadata: Vec<f32> = m
            .icon_view
            .into_iter()
            .chain(m.icon_offset)
            .chain([m.icon_scale, m.first_person_scale])
            .chain(m.first_person_rotation)
            .chain(m.first_person_offset)
            .collect();
        let expected: [&str; 6] = [
            "icon_view",
            "icon_offset",
            "icon_scale",
            "first_person_scale",
            "first_person_rotation",
            "first_person_offset",
        ];
        let original: Vec<f32> = expected
            .into_iter()
            .flat_map(|key| {
                row[key]
                    .as_array()
                    .map_or(std::slice::from_ref(&row[key]), Vec::as_slice)
            })
            .map(|value| {
                value
                    .as_f64()
                    .map(|value| value as f32)
                    .ok_or("Invalid original pumpkin presentation scalar")
            })
            .collect::<Result<_, _>>()?;
        if metadata.len() != original.len()
            || metadata
                .into_iter()
                .zip(original)
                .any(|(a, b)| (a - b).abs() > 0.000003)
            || Some(m.billboard) != row["billboard"].as_bool()
        {
            differences.push(format!("Pumpkin {value} presentation metadata differs"));
        }
    }
    if rows.is_empty() {
        return Err("No original pumpkin drawing captures".into());
    }
    Ok(
        serde_json::json!({"values":rows.len(),"drawing_contexts":captures,"vertices":vertices,"maximum_vertex_error":max_error,"differences":differences}),
    )
}
#[cfg(test)]
#[test]
fn original_pumpkin_draw_all_contexts_include_mature_alive_intermediate_and_seedling() {
    let report = verify_bytes(sc_core::test_fixtures::include_json!(
        "pumpkin-draw24/reference.json"
    ))
    .unwrap();
    assert_eq!(report["values"], 4);
    assert_eq!(report["differences"], serde_json::json!([]), "{report:#}");
}
