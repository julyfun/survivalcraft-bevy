//! Execute the port against unchanged original RunAway method outputs.
use crate::{
    creature_behavior::{DirectPath, Voice},
    creature_fear::{self as fear, Attacker, Context, State},
    locomotion::BodyId,
    material_audio,
    noise::Random,
};
use bevy::math::{IVec3, Vec3};
use serde_json::{Value, json};
use std::io::Read;
fn number(v: &Value) -> f32 {
    v.as_f64().unwrap() as f32
}
fn vector(v: &Value) -> Vec3 {
    Vec3::new(number(&v[0]), number(&v[1]), number(&v[2]))
}
fn optional(v: &Value) -> Option<Vec3> {
    (!v.is_null()).then(|| vector(v))
}
pub fn verify() -> Result<Value, String> {
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(&include_bytes!("../tests/fixtures/fear24/reference.json.gz")[..])
        .read_to_end(&mut raw)
        .map_err(|e| e.to_string())?;
    let source: Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    assert_eq!(source["format"], "FEAR24/1");
    let mut differences = Vec::new();
    let mut maximum = 0.;
    let mut frames = 0;
    let mut sounds = 0;
    for (i, s) in source["scores"].as_array().unwrap().iter().enumerate() {
        let value = fear::score(
            vector(&s["position"]),
            vector(&s["safe"]),
            optional(&s["attacker"]),
            optional(&s["herd"]),
            optional(&s["noise"]),
            s["contents"].as_u64().unwrap() as u16,
        );
        crate::creature_behavior_parity::compare(
            &json!(value),
            &s["score"],
            &format!("score{i}"),
            &mut maximum,
            &mut differences,
        );
    }
    for (i, s) in source["destinations"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let mut world = crate::navigation_parity::world();
        for cell in s["cells"].as_array().unwrap() {
            let position = IVec3::new(
                cell[0].as_i64().unwrap() as i32,
                cell[1].as_i64().unwrap() as i32,
                cell[2].as_i64().unwrap() as i32,
            );
            // Original SetCellValueFast does not allocate missing terrain chunks.
            if world.chunks.contains_key(&crate::terrain::key(position)) {
                world.edit(position, cell[3].as_u64().unwrap() as u32);
            }
        }
        let mut random = Random::new(s["seed"].as_u64().unwrap() as u32);
        if !s["attacker"].is_null() {
            crate::combat::float(&mut random, 10., 20.);
        }
        assert_eq!(random.state(), s["before"].as_u64().unwrap());
        let result = fear::find_safe_place(
            &world,
            vector(&s["position"]),
            optional(&s["attacker"]),
            None,
            optional(&s["noise"]),
            &mut random,
        );
        crate::creature_behavior_parity::compare(
            &json!(result.to_array()),
            &s["destination"],
            &format!("destination{i}"),
            &mut maximum,
            &mut differences,
        );
        crate::creature_behavior_parity::compare(
            &json!(random.state()),
            &s["after"],
            &format!("random{i}"),
            &mut maximum,
            &mut differences,
        );
    }
    let world = crate::navigation_parity::world();
    let profile = &fear::data().profiles["Cow"];
    for trace in source["traces"].as_array().unwrap() {
        let seed = trace["case"]["seed"].as_u64().unwrap() as u32;
        let mut state = State::new(seed);
        let mut path = DirectPath::default();
        let mut voice = Voice::new(seed + 4);
        let mut audio = material_audio::State::new(0, seed + 5);
        for f in trace["frames"].as_array().unwrap() {
            let time = f["time"].as_f64().unwrap();
            state.active = f["active"].as_bool().unwrap();
            if f["attacked"] == true {
                state.attacked(BodyId::Player(1), vector(&f["attacker_position"]));
            }
            if !f["loudness"].is_null() {
                state.hear(Vec3::new(9., 65., 9.), number(&f["loudness"]));
            }
            path.stuck = f["path_stuck"].as_bool().unwrap();
            if f["tick"] == 25 && trace["case"]["name"] == "path-arrival" {
                path.set(Default::default());
            }
            let pain = state.update(
                &world,
                &mut path,
                &Context {
                    position: Vec3::new(0.5, 65., 0.5),
                    health: number(&f["health"]),
                    change: number(&f["change"]),
                    dt: 1. / 30.,
                    attacker: Some(Attacker {
                        position: vector(&f["attacker_position"]),
                        added: f["attacker_added"].as_bool().unwrap(),
                        health: if f["attacker_alive"] == true { 1. } else { 0. },
                    }),
                    herd: None,
                },
            );
            let mut queued = Vec::new();
            if pain
                && let Some((directory, pitch, minimum)) =
                    voice.call(&profile.pain, profile.pain_minimum, time)
            {
                let sound = audio
                    .select_paths(
                        &fear::data().directories[directory],
                        1.,
                        pitch,
                        Vec3::new(0.5, 65., 0.5),
                        minimum,
                        time,
                    )
                    .unwrap();
                queued.push(json!({"name":sound.name,"volume":sound.volume,"pitch":sound.pitch,"pan":sound.pan,"at":sound.at}));
                sounds += 1;
            }
            let p = &path.target;
            let actual = json!({"state":if state.running{"RunningAway"}else{"Inactive"},"importance":state.importance,"attacker":state.attacker.is_some(),"forget":state.forget,"noise":state.heard,"noise_position":state.noise.map(|p|p.to_array()),"random":state.random.state(),"destination":p.point.map(|p|p.to_array()),"speed":p.speed,"range":p.range,"ignore":p.ignore_height,"ray":p.ray,"sound_random":voice.random.state(),"last_sound":voice.last,"clip_random":audio.clips.state(),"sounds":queued});
            crate::creature_behavior_parity::compare(
                &actual,
                &f["state"],
                &format!("{} frame{}", trace["case"]["name"], f["tick"]),
                &mut maximum,
                &mut differences,
            );
            frames += 1;
        }
    }
    let report = json!({"scores":source["scores"].as_array().unwrap().len(),"destinations":source["destinations"].as_array().unwrap().len(),"traces":source["traces"].as_array().unwrap().len(),"frames":frames,"pain_sounds":sounds,"maximum_error":maximum,"differences":differences});
    std::fs::write(
        "validation/fear-source-report.json",
        serde_json::to_string_pretty(&report).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    Ok(report)
}
#[cfg(test)]
mod tests {
    #[test]
    fn actual_original_runaway_and_safe_place() {
        let report = super::verify().unwrap();
        assert_eq!(report["differences"], serde_json::json!([]), "{report}");
    }
}
