//! Execute the same recorded prior-frame contexts as the original managed methods.
use crate::health::{Context, Effect, State};
use serde::Deserialize;
use std::{collections::BTreeMap, io::Read};
#[derive(Deserialize)]
struct Source {
    format: String,
    assemblies: BTreeMap<String, String>,
    traces: Vec<Trace>,
}
#[derive(Deserialize)]
struct Trace {
    name: String,
    template: String,
    initial: f32,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
struct Frame {
    context: Context,
    injury: bool,
    ignore: bool,
    state: Snapshot,
}
#[derive(Deserialize)]
struct Snapshot {
    health: f32,
    air: f32,
    change: f32,
    last: f32,
    was_standing: bool,
    red: f32,
    cause: Option<String>,
    death_time: Option<f64>,
    particles: usize,
    flash: f32,
    bar: f32,
    overlay: f32,
    despawn: bool,
    messages: Vec<String>,
}
pub fn verify() -> Result<serde_json::Value, String> {
    let profiles = crate::health::Profiles::load()?;
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("../tests/fixtures/health24/reference.json.gz")[..],
    )
    .read_to_end(&mut raw)
    .map_err(|e| e.to_string())?;
    let source: Source = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    if source.format != "HEALTH24/1"
        || source
            .assemblies
            .get("Survivalcraft.exe")
            .map(String::as_str)
            != Some("74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71")
    {
        return Err("Health reference identity".into());
    }
    let (mut frames, mut comparisons, mut deaths, mut particles) = (0, 0, 0, 0);
    let mut differences = Vec::new();
    for trace in &source.traces {
        let (mut health, mut air, mut state) = (trace.initial, 1., State::default());
        let mut count = 0;
        let mut despawn = false;
        for (i, f) in trace.frames.iter().enumerate() {
            if f.injury {
                state.injure(
                    &mut health,
                    0.1,
                    f.context.invulnerable,
                    f.ignore,
                    "test injury",
                );
            }
            let effects = state.update(
                &mut health,
                &mut air,
                profiles.get(&trace.template),
                &f.context,
            );
            if effects.contains(&Effect::Death) {
                count += 1;
                deaths += 1;
                particles += 20;
            }
            despawn |= effects.contains(&Effect::Despawn);
            let expected = &f.state;
            let actual = [
                health,
                air,
                state.change,
                state.last,
                state.red,
                state.flash as f32,
                if f.context.player { health } else { 0. },
                if f.context.player { state.red } else { 0. },
            ];
            let wanted = [
                expected.health,
                expected.air,
                expected.change,
                expected.last,
                expected.red,
                expected.flash,
                expected.bar,
                expected.overlay,
            ];
            comparisons += actual.len();
            frames += 1;
            let messages: Vec<_> = if effects.contains(&Effect::ComeBack) {
                vec!["Come back!".to_string()]
            } else {
                Vec::new()
            };
            if (actual
                .iter()
                .zip(wanted)
                .any(|(a, b)| a.to_bits() != b.to_bits())
                || state.was_standing != expected.was_standing
                || state.cause != expected.cause.clone().unwrap_or_default()
                || state.death_time != expected.death_time
                || count != expected.particles
                || despawn != expected.despawn
                || messages != expected.messages)
                && differences.len() < 24
            {
                differences.push(serde_json::json!({"case":trace.name,"frame":i+1,"actual":actual,"expected":wanted,"cause":[&state.cause,&expected.cause],"death_time":[state.death_time,expected.death_time],"particles":[count,expected.particles],"despawn":[despawn,expected.despawn],"messages":[messages,&expected.messages]}));
            }
        }
    }
    Ok(
        serde_json::json!({"cases":source.traces.len(),"frames":frames,"scalar_bit_comparisons":comparisons,"deaths":deaths,"original_kill_particles_constructed":particles,"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn actual_original_health_update() {
        let r = super::verify().unwrap();
        std::fs::write(
            "validation/health-source-report.json",
            serde_json::to_string_pretty(&r).unwrap(),
        )
        .unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
