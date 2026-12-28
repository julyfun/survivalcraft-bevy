use sc_world::miner::{Action, Profiles, State, dig_time};
use serde::Deserialize;

pub fn verify() -> Result<serde_json::Value, String> {
    let metadata = Profiles::load()?;
    #[derive(Deserialize)]
    struct Frame {
        tick: u64,
        time: f64,
        dt: f32,
        dig: bool,
        poke: bool,
        restart: bool,
        target: [i32; 3],
        phase: f32,
        last_phase: f32,
        progress: f32,
        raw_progress: f32,
        dig_time: f32,
        start: f64,
        last_frame: u64,
        cell: Option<[i32; 3]>,
        result: bool,
        created_counts: Vec<usize>,
    }
    #[derive(Deserialize)]
    struct Case {
        name: String,
        mode: String,
        touch: bool,
        initial_value: u16,
        initial_tool: u16,
        creative_time: f32,
        strength: f32,
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Reference {
        cases: Vec<Case>,
    }
    let source: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        sc_core::test_fixtures::include_fixture_bytes!("miner24/reference.json.gz"),
    ))
    .map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut frames = 0;
    let mut taps = 0;
    let mut completed = 0;
    for case in &source.cases {
        let mut s = State::default();
        let creative = case.mode == "Creative";
        let block = &metadata.all()[&case.initial_value];
        let tool = &metadata.all()[&case.initial_tool];
        let power = block
            .method
            .checked_sub(1)
            .and_then(|n| tool.power.get(n as usize))
            .copied()
            .unwrap_or(0.);
        let time = dig_time(
            block.resilience.unwrap_or(f32::INFINITY),
            power,
            case.strength,
            creative,
            case.mode == "Adventure",
        );
        for f in &case.frames {
            s.update(f.dt, f.tick, creative, case.creative_time);
            if f.poke {
                s.poke(f.restart)
            }
            let action = if f.dig {
                s.dig(
                    f.target,
                    f.time,
                    f.tick,
                    time,
                    true,
                    creative && !case.touch,
                )
            } else {
                Action::None
            };
            taps += usize::from(action == Action::Tap);
            completed += usize::from(action == Action::Break);
            if s.phase != f.phase
                || s.last_phase != f.last_phase
                || s.visible_progress() != f.progress
                || s.progress != f.raw_progress
                || s.visible_time(f.time) != f.dig_time
                || s.start != f.start
                || s.last_frame != f.last_frame
                || s.cell != f.cell
                || (action == Action::Break) != f.result
                || if action == Action::Tap {
                    f.created_counts != [17]
                } else {
                    !f.created_counts.is_empty()
                }
            {
                differences.push(format!("{} frame {}: {:?}", case.name, f.tick, s));
            }
            frames += 1;
        }
    }
    Ok(
        serde_json::json!({"cases":source.cases.len(),"frames":frames,"taps":taps,"completed":completed,"registered_profiles":metadata.all().len(),"differences":differences}),
    )
}
pub fn verify_dig_time() -> Result<serde_json::Value, String> {
    let metadata = Profiles::load()?;
    #[derive(Deserialize)]
    struct Grid {
        mode: String,
        strength: f32,
        times: Vec<Option<f32>>,
    }
    #[derive(Deserialize)]
    struct Level {
        mode: String,
        mechanics: bool,
        level: f32,
        sufficient: Vec<bool>,
    }
    #[derive(Deserialize)]
    struct Reference {
        ids: Vec<u16>,
        grids: Vec<Grid>,
        levels: Vec<Level>,
    }
    let source: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        sc_core::test_fixtures::include_fixture_bytes!("miner24/digtime.json.gz"),
    ))
    .map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut times = 0;
    let mut levels = 0;
    for grid in &source.grids {
        assert_eq!(grid.times.len(), source.ids.len() * source.ids.len());
        for (a, &target) in source.ids.iter().enumerate() {
            for (b, &tool) in source.ids.iter().enumerate() {
                let p = &metadata.all()[&target];
                let t = &metadata.all()[&tool];
                let power = p
                    .method
                    .checked_sub(1)
                    .and_then(|n| t.power.get(n as usize))
                    .copied()
                    .unwrap_or(0.);
                let actual = dig_time(
                    p.resilience.unwrap_or(f32::INFINITY),
                    power,
                    grid.strength,
                    grid.mode == "Creative",
                    grid.mode == "Adventure",
                );
                let expected = grid.times[a * source.ids.len() + b].unwrap_or(f32::INFINITY);
                if actual != expected {
                    differences.push(format!(
                        "{} strength {} target {target} tool {tool}: {actual} != {expected}",
                        grid.mode, grid.strength
                    ));
                }
                times += 1;
            }
        }
    }
    for sample in &source.levels {
        for (&tool, &expected) in source.ids.iter().zip(&sample.sufficient) {
            if metadata.sufficient(
                tool,
                sample.level,
                sample.mode == "Creative",
                sample.mechanics,
            ) != expected
            {
                differences.push(format!("level {} tool {tool}", sample.level));
            }
            levels += 1;
        }
    }
    Ok(serde_json::json!({"dig_times":times,"level_checks":levels,"differences":differences}))
}
#[cfg(test)]
mod tests {
    #[test]
    fn reference_update_dig_poke_and_fragment_cadence() {
        let r = super::verify().unwrap();
        assert!(r["differences"].as_array().unwrap().is_empty(), "{r}");
    }
    #[test]
    fn reference_all_registered_dig_times_and_tool_levels() {
        let r = super::verify_dig_time().unwrap();
        assert!(r["differences"].as_array().unwrap().is_empty(), "{r}");
    }
}
