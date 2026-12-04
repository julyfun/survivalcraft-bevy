//! Original due-time, audibility and per-name congestion rules; device playback stays outside.
use crate::material_audio::Sound;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Congestion {
    pub last_update: f64,
    pub last_played: f64,
    pub last_volume: f32,
    pub value: f32,
}
impl Congestion {
    pub fn allow(&mut self, volume: f32, clock: f64) -> bool {
        let elapsed = if self.last_update > 0. {
            (clock - self.last_update) as f32
        } else {
            0.
        };
        self.value = (self.value - 10. * elapsed).max(0.);
        self.last_update = clock;
        // Preserve the original >= 0 condition, including backward-clock behavior.
        if self.value <= 6.
            && (self.last_played == 0.
                || volume > self.last_volume
                || clock - self.last_played >= 0.)
        {
            self.last_played = clock;
            self.last_volume = volume;
            self.value += 1.;
            true
        } else {
            false
        }
    }
}
#[derive(Default)]
pub struct Queue {
    pub sounds: Vec<Sound>,
    pub next: f64,
    pub congestions: BTreeMap<String, Congestion>,
}
impl Queue {
    pub fn push(&mut self, sound: Sound) {
        self.next = self.next.min(sound.at);
        self.sounds.push(sound);
    }
    pub fn update(
        &mut self,
        game_time: f64,
        settings: f32,
        normal_time: bool,
        mut clock: impl FnMut(&str) -> f64,
    ) -> Vec<Sound> {
        if game_time < self.next {
            return Vec::new();
        }
        self.next = f64::MAX;
        let mut played = Vec::new();
        for sound in std::mem::take(&mut self.sounds) {
            if game_time >= sound.at {
                if normal_time
                    && sound.volume * settings > 0.05 * settings
                    && self
                        .congestions
                        .entry(sound.name.clone())
                        .or_default()
                        .allow(sound.volume, clock(&sound.name))
                {
                    played.push(sound);
                }
            } else {
                self.next = self.next.min(sound.at);
                self.sounds.push(sound);
            }
        }
        played
    }
}
pub fn verify() -> Result<serde_json::Value, String> {
    #[derive(Clone, Deserialize, Serialize, PartialEq)]
    struct Record {
        name: String,
        volume: f32,
        pitch: f32,
        pan: f32,
        at: f64,
    }
    impl Record {
        fn sound(&self, id: u64) -> Sound {
            Sound {
                id,
                name: self.name.clone(),
                volume: self.volume,
                pitch: self.pitch,
                pan: self.pan,
                at: self.at,
                position: [0.; 3],
                minimum: 0.,
            }
        }
    }
    #[derive(Deserialize)]
    struct Frame {
        game_time: f64,
        settings: f32,
        factor: f32,
        fixed: bool,
        added: Vec<Record>,
        queued: Vec<Record>,
        next: Option<f64>,
        congestions: BTreeMap<String, Congestion>,
    }
    #[derive(Deserialize)]
    struct Trace {
        name: String,
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Call {
        before: Congestion,
        volume: f32,
        clock: f64,
        accepted: bool,
        after: Congestion,
    }
    #[derive(Deserialize)]
    struct Calls {
        name: String,
        frames: Vec<Call>,
    }
    #[derive(Deserialize)]
    struct Reference {
        traces: Vec<Trace>,
        congestion: Vec<Calls>,
    }
    let source: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../tests/fixtures/materialaudio24/queue-runtime.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut frames = 0;
    let mut calls = 0;
    for trace in &source.traces {
        let mut q = Queue::default();
        let mut id = 1;
        for f in &trace.frames {
            for r in &f.added {
                q.push(r.sound(id));
                id += 1;
            }
            let mut missing_clock = None;
            q.update(
                f.game_time,
                f.settings,
                f.factor == 1. && !f.fixed,
                |name| {
                    if let Some(congestion) = f.congestions.get(name) {
                        congestion.last_update
                    } else {
                        missing_clock = Some(name.to_owned());
                        0.
                    }
                },
            );
            if let Some(name) = missing_clock {
                return Err(format!(
                    "{} frame {frames}: missing captured clock for {name}",
                    trace.name
                ));
            }
            let actual: Vec<_> = q
                .sounds
                .iter()
                .map(|s| Record {
                    name: s.name.clone(),
                    volume: s.volume,
                    pitch: s.pitch,
                    pan: s.pan,
                    at: s.at,
                })
                .collect();
            if actual != f.queued
                || q.next != f.next.unwrap_or(f64::MAX)
                || q.congestions != f.congestions
            {
                differences.push(format!("{} frame {}", trace.name, frames));
            }
            frames += 1;
        }
    }
    for trace in &source.congestion {
        for (i, f) in trace.frames.iter().enumerate() {
            let mut c = f.before.clone();
            let yes = c.allow(f.volume, f.clock);
            if yes != f.accepted || c != f.after {
                differences.push(format!("{} call {i}", trace.name));
            }
            calls += 1;
        }
    }
    Ok(
        serde_json::json!({"queue_traces":source.traces.len(),"queue_frames":frames,"congestion_calls":calls,"differences":differences,"clock_inputs":"observed actual original Engine.Time reads"}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn actual_original_queue_and_observed_clock_congestion() {
        let r = super::verify().unwrap();
        assert!(r["differences"].as_array().unwrap().is_empty(), "{r}");
    }
}
