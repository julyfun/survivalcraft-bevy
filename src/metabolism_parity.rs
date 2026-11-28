//! Actual food/stamina calls; original wall-clock observations are bounded separately.
use crate::{
    level::{self, Inputs},
    metabolism::{self, Context, Effect, State},
    noise,
};
use serde::Deserialize;
use std::collections::BTreeMap;
#[derive(Deserialize)]
struct Source {
    format: String,
    assemblies: BTreeMap<String, String>,
    traces: Vec<Trace>,
}
#[derive(Deserialize)]
struct Trace {
    name: String,
    dt: f32,
    initial_food: f32,
    initial_stamina: f32,
    level: f32,
    female: bool,
    sick: bool,
    flu: bool,
    mechanics: bool,
    sleeping: bool,
    digging: bool,
    eye_height: f32,
    layers: [Vec<u32>; 4],
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
struct Frame {
    time: f64,
    mode: u8,
    walk: [f32; 2],
    jump: f32,
    depth: f32,
    immersion: f32,
    standing: bool,
    factors: [f32; 3],
    state: Snapshot,
}
#[derive(Deserialize)]
struct Snapshot {
    food: f32,
    stamina: f32,
    last_food: f32,
    last_stamina: f32,
    jump: f32,
    random: u64,
    health: f32,
    food_flash: f32,
    food_bar: f32,
    messages: Vec<Message>,
    queued: Vec<String>,
    satiation: BTreeMap<u16, f32>,
    playing: bool,
}
#[derive(Deserialize, PartialEq)]
struct Message {
    text: String,
    blinking: bool,
}
#[derive(Deserialize)]
struct Clocks {
    format: String,
    traces: Vec<ClockTrace>,
}
#[derive(Deserialize)]
struct ClockTrace {
    name: String,
    frames: Vec<Clock>,
}
#[derive(Deserialize)]
struct Clock {
    before: f64,
    after: f64,
    density_before: f32,
    modifier_before: f32,
    density_after: f32,
    modifier_after: f32,
    volume_before: f32,
    pitch_before: f32,
    volume: f32,
    pitch: f32,
}
fn noise_range(before: f64, after: f64, scale: f64, offset: f64) -> (f32, f32) {
    let begin = metabolism::remainder(scale * before + offset) as f32;
    let end = metabolism::remainder(scale * after + offset) as f32;
    let intervals = if end < begin {
        vec![(begin, 1000.), (0., end)]
    } else {
        vec![(begin, end)]
    };
    let mut values = Vec::new();
    for (a, b) in intervals {
        values.push(noise::noise1(a));
        values.push(noise::noise1(b));
        for i in a.ceil() as i32..=b.floor() as i32 {
            values.push(noise::noise1(i as f32));
        }
    }
    (
        values.iter().copied().fold(f32::INFINITY, f32::min),
        values.iter().copied().fold(f32::NEG_INFINITY, f32::max),
    )
}
pub fn verify() -> Result<serde_json::Value, String> {
    let source: Source = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../tests/fixtures/metabolism24/reference.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    let clocks: Clocks = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../tests/fixtures/metabolism24/clock-probe.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    if source.format != "METABOLISM24/1"
        || clocks.format != "METABOLISM-CLOCK24/1"
        || source
            .assemblies
            .get("Survivalcraft.exe")
            .map(String::as_str)
            != Some("74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71")
    {
        return Err("Wrong metabolism source".into());
    }
    let mut differences = Vec::new();
    let mut frames = 0;
    let mut sounds = 0;
    let mut injuries = 0;
    let mut auto_jumps = 0;
    let mut scalar_checks = 0;
    let mut clock_max = 0f64;
    let mut volume_error = 0f32;
    let mut pitch_error = 0f32;
    let mut density_ambiguous = 0;
    let mut midpoint_density_mismatches = 0;
    for t in &source.traces {
        let clock = clocks
            .traces
            .iter()
            .find(|c| c.name == t.name)
            .ok_or("Missing clock trace")?;
        if clock.frames.len() != t.frames.len() {
            return Err("Clock/frame count differs".into());
        }
        let mut clothes = crate::clothing::State::new(42);
        for (s, values) in t.layers.iter().enumerate() {
            clothes.set(s, values.clone());
        }
        let mut state = State::new(t.initial_food, 42, clothes.density);
        state.stamina = t.initial_stamina;
        state.last_stamina = t.initial_stamina;
        state.satiation =
            BTreeMap::from([(2, 0.0001), (3, 0.00041666668), (9, 0.0004167), (131, 0.1)]);
        let mut food = t.initial_food;
        let mut health = 1f32;
        let mut flash = 0f32;
        for (index, (f, c)) in t.frames.iter().zip(&clock.frames).enumerate() {
            let mut mismatch = false;
            state.last_walk = f.walk;
            state.last_jump = f.jump;
            let factors = level::calculate(Inputs {
                female: t.female,
                level: t.level,
                stamina: state.stamina,
                clothing: clothes.movement_factor(),
                sick: t.sick,
                flu: t.flu,
                mode: f.mode,
                ..Default::default()
            });
            for (a, b) in [factors.strength, factors.speed, factors.hunger]
                .into_iter()
                .zip(f.factors)
            {
                scalar_checks += 1;
                mismatch |= a.to_bits() != b.to_bits();
            }
            if c.after < c.before || c.after - c.before > 1. {
                return Err("Invalid source clock window".into());
            }
            clock_max = clock_max.max(c.after - c.before);
            let context = Context {
                time: f.time,
                clock: (c.before + c.after) / 2.,
                dt: t.dt,
                mode: f.mode,
                mechanics: t.mechanics,
                eye_height: t.eye_height,
                immersion_depth: f.depth,
                immersion_factor: f.immersion,
                standing: f.standing,
                sleeping: t.sleeping,
                sick: t.sick,
                flu: t.flu,
                female: t.female,
                digging: t.digging,
            };
            let effects = state.update(&mut food, &context, factors);
            let mut messages = Vec::new();
            let mut queued = Vec::new();
            for e in effects {
                match e {
                    Effect::Notice { text, notify } => {
                        messages.push(Message {
                            text: text.into(),
                            blinking: true,
                        });
                        if notify {
                            queued.push("Audio/UI/Message".to_owned());
                            sounds += 1;
                        }
                    }
                    Effect::Injury { amount, .. } => {
                        health = (health - amount).clamp(0., 1.);
                        injuries += 1;
                    }
                    Effect::FoodFlash => {
                        flash = flash.max(10.);
                    }
                }
            }
            let expected = &f.state;
            for (a, b) in [
                (food, expected.food),
                (state.stamina, expected.stamina),
                (state.last_food, expected.last_food),
                (state.last_stamina, expected.last_stamina),
                (if state.auto_jump { 1. } else { 0. }, expected.jump),
                (health, expected.health),
                (flash, expected.food_flash),
                (food, expected.food_bar),
            ] {
                scalar_checks += 1;
                mismatch |= a.to_bits() != b.to_bits();
            }
            mismatch |= state.random.state() != expected.random
                || state.satiation != expected.satiation
                || state.breath.playing != expected.playing
                || messages != expected.messages
                || queued != expected.queued;
            if state.auto_jump {
                auto_jumps += 1;
            }
            let enabled = f.mode >= 2 && t.mechanics;
            let pant = (2. * (0.5 - expected.stamina)).clamp(0., 1.);
            if enabled && f.depth <= t.eye_height && pant > 0. {
                let (v0, v1) = noise_range(c.before, c.after, 3., 100.);
                let (p0, p1) = noise_range(c.before, c.after, 3., 200.);
                let volume0 = metabolism::breath_parameters(expected.stamina, t.female, v0, p0).0;
                let volume1 = metabolism::breath_parameters(expected.stamina, t.female, v1, p0).0;
                let pitch0 = metabolism::breath_parameters(expected.stamina, t.female, v0, p0).1;
                let pitch1 = metabolism::breath_parameters(expected.stamina, t.female, v0, p1).1;
                let ve = (volume0.min(volume1) - c.volume)
                    .max(c.volume - volume0.max(volume1))
                    .max(0.);
                let pe = (pitch0.min(pitch1) - c.pitch)
                    .max(c.pitch - pitch0.max(pitch1))
                    .max(0.);
                volume_error = volume_error.max(ve);
                pitch_error = pitch_error.max(pe);
                mismatch |= ve > 0.000001 || pe > 0.000001;
            } else {
                mismatch |= c.volume.to_bits() != c.volume_before.to_bits()
                    || c.pitch.to_bits() != c.pitch_before.to_bits();
            }
            let chance = (3. * (0.33 - expected.stamina)).clamp(0., 1.);
            let (n0, n1) = noise_range(c.before, c.after, 1., 0.);
            let allow_heavy = enabled && chance > 0. && n0 < chance;
            let allow_light = !enabled || chance <= 0. || n1 >= chance;
            if allow_heavy && allow_light {
                density_ambiguous += 1;
            }
            mismatch |= if c.modifier_after == 0.6 {
                !allow_heavy
            } else if c.modifier_after == 0. {
                !allow_light
            } else {
                true
            };
            let expected_density = if c.modifier_after != c.modifier_before {
                c.density_before + (c.modifier_after - c.modifier_before)
            } else {
                c.density_before
            };
            mismatch |= c.density_after.to_bits() != expected_density.to_bits();
            if (state.density - c.density_after).abs() > 0.000002 {
                midpoint_density_mismatches += 1;
                mismatch |= !(allow_heavy && allow_light);
            }
            if mismatch && differences.len() < 24 {
                differences.push(serde_json::json!({"case":t.name,"frame":index+1,"food":[food,expected.food],"stamina":[state.stamina,expected.stamina],"random":[state.random.state(),expected.random],"health":[health,expected.health],"satiation_actual":state.satiation,"satiation_expected":expected.satiation,"queue_actual":queued,"queue_expected":expected.queued,"clock_volume_error":volume_error,"clock_pitch_error":pitch_error,"density":[state.density,c.density_after]}));
            }
            frames += 1;
        }
    }
    Ok(
        serde_json::json!({"cases":source.traces.len(),"frames":frames,"scalar_bit_comparisons":scalar_checks,"notification_sounds":sounds,"injuries":injuries,"automatic_water_jump_orders":auto_jumps,"clock_probe":{"scope":"unmodified actual RealTime bounded around actual method; continuous noise range + 1e-6 float rounding allowance; no device waveform claim","maximum_observed_call_window_seconds":clock_max,"maximum_volume_outside_range":volume_error,"maximum_pitch_outside_range":pitch_error,"ambiguous_density_windows":density_ambiguous,"midpoint_density_mismatches":midpoint_density_mismatches},"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn actual_original_food_stamina_and_bounded_wall_clock() {
        let r = super::verify().unwrap();
        std::fs::write(
            "validation/metabolism-source-report.json",
            serde_json::to_string_pretty(&r).unwrap(),
        )
        .unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
