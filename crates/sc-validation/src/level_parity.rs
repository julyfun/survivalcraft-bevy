//! Level factor regression checks, including floating-point boundaries.
use sc_core::level::{self, Inputs};
use serde::Deserialize;
type FactorRow = (u8, f32, f32, u8, u8, [Option<f32>; 4]);
#[derive(Deserialize)]
struct Source {
    format: String,
    rows: Vec<FactorRow>,
    garments: Vec<Garment>,
    dig: Vec<(f32, u16, u16, Option<f32>)>,
}
#[derive(Deserialize)]
struct Garment {
    female: bool,
    level: f32,
    stamina: f32,
    layers: [Vec<u32>; 4],
    factors: [Option<f32>; 4],
}
pub fn verify() -> Result<serde_json::Value, String> {
    let mining = sc_world::miner::Profiles::load()?;
    let source: Source = serde_json::from_reader(flate2::read::GzDecoder::new(
        &sc_core::test_fixtures::include_fixture_bytes!("level24/reference.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    if source.format != "LEVEL24/1" {
        return Err("Wrong original level source".into());
    }
    let mut differences = Vec::new();
    let mut comparisons = 0;
    let mut check = |name: String, i: Inputs, expected: [Option<f32>; 4]| {
        let f = level::calculate(i);
        for (column, (actual, expected)) in [f.strength, f.resilience, f.speed, f.hunger]
            .into_iter()
            .zip(expected)
            .enumerate()
        {
            comparisons += 1;
            let matches =
                expected.map_or(actual == f32::INFINITY, |v| actual.to_bits() == v.to_bits());
            if !matches && differences.len() < 25 {
                differences.push(serde_json::json!({"case":name,"column":column,"actual":actual,"expected":expected}));
            }
        }
    };
    for (n, &(female, level, stamina, mode, diseases, expected)) in source.rows.iter().enumerate() {
        check(
            format!("grid/{n}"),
            Inputs {
                female: female != 0,
                level,
                stamina,
                mode,
                sick: diseases & 1 != 0,
                puking: diseases & 2 != 0,
                flu: diseases & 4 != 0,
                coughing: diseases & 8 != 0,
                ..Default::default()
            },
            expected,
        );
    }
    for (n, g) in source.garments.iter().enumerate() {
        let mut clothes = sc_world::clothing::State::new(42);
        for (slot, layer) in g.layers.iter().enumerate() {
            clothes.set(slot, layer.clone());
        }
        check(
            format!("clothing/{n}"),
            Inputs {
                female: g.female,
                level: g.level,
                stamina: g.stamina,
                clothing: clothes.movement_factor(),
                ..Default::default()
            },
            g.factors,
        );
    }
    for &(lv, target, tool, expected) in &source.dig {
        let p = &mining.all()[&target];
        let t = &mining.all()[&tool];
        let power = p
            .method
            .checked_sub(1)
            .and_then(|m| t.power.get(m as usize))
            .copied()
            .unwrap_or(0.);
        let actual = sc_world::miner::dig_time(
            p.resilience.unwrap_or(f32::INFINITY),
            power,
            level::calculate(Inputs {
                level: lv,
                ..Default::default()
            })
            .strength,
            false,
            false,
        );
        if expected.map_or(actual != f32::INFINITY, |v| actual.to_bits() != v.to_bits()) {
            differences.push(serde_json::json!({"dig_level":lv,"target":target,"tool":tool,"actual":actual,"expected":expected}));
        }
    }
    Ok(
        serde_json::json!({"grid_rows":source.rows.len(),"garment_rows":source.garments.len(),"dig_comparisons":source.dig.len(),
        "factor_comparisons":comparisons,"comparison":"exact f32 bits; positive infinity explicitly checked", "differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_level_factors_and_every_garment() {
        let report = super::verify().unwrap();
        std::fs::write(
            sc_core::test_fixtures::workspace_path("validation/level-source-report.json"),
            serde_json::to_string_pretty(&report).unwrap(),
        )
        .unwrap();
        assert_eq!(report["differences"], serde_json::json!([]), "{report}");
    }
}
