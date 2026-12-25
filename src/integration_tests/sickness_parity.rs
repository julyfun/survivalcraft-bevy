//! Sickness state transitions under the fixture's explicit update /
//! Puke.Simulate order. Particle geometry and a complete scheduler are separate.
use sc_core::noise::Random;
use sc_world::sickness::{Context, Effect, State, Statistics};
use serde::Deserialize;
#[derive(Deserialize)]
struct Message {
    text: String,
    blinking: bool,
}
#[derive(Deserialize)]
struct Pending {
    at: f64,
    method: String,
}
#[derive(Deserialize)]
struct Puke {
    duration: f32,
    stopped: bool,
}
#[derive(Deserialize)]
struct Snapshot {
    duration: f32,
    greenout_duration: f32,
    greenout: f32,
    overlay: f32,
    last_nausea: Option<f64>,
    last_puke: Option<f64>,
    last_message: Option<f64>,
    puking: bool,
    puke: Option<Puke>,
    health: f32,
    cause: Option<String>,
    look: [f32; 2],
    times_sick: u64,
    times_puked: u64,
    moan_time: f64,
    puke_sound_time: f64,
    sound_random: u64,
    messages: Vec<Message>,
    queue: Vec<Pending>,
}
#[derive(Deserialize)]
struct Frame {
    time: f64,
    clock: f64,
    mode: u8,
    mechanics: bool,
    dt: f32,
    pitch: f32,
    nausea: bool,
    after: Snapshot,
}
#[derive(Deserialize)]
struct Trace {
    name: String,
    health: f32,
    duration: f32,
    start: bool,
    sleeping: bool,
    initial: Snapshot,
    frames: Vec<Frame>,
    component_save_load: serde_json::Value,
}
#[derive(Deserialize)]
struct Source {
    format: String,
    notice: String,
    injury_cause: String,
    eat_sound: String,
    traces: Vec<Trace>,
    player_look_speed: f32,
}
#[test]
fn real_sickness_update_nausea_and_delayed_callbacks() {
    let source: Source = serde_json::from_slice(sc_core::test_fixtures::include_json!(
        "sickness24/reference.json"
    ))
    .unwrap();
    assert_eq!(source.format, "SICKNESS24/1");
    assert_eq!(source.notice, "You feel nauseous");
    assert_eq!(source.injury_cause, "Sickness");
    assert_eq!(source.eat_sound, "Audio/Creatures/HumanEat");
    assert_eq!(
        sc_world::creatures::test_defs().unwrap().player_look_speed,
        source.player_look_speed
    );
    let mut frames = 0;
    let mut injuries = 0;
    let mut notices = 0;
    let mut sounds = 0;
    for t in &source.traces {
        let mut state = State {
            duration: t.duration,
            ..Default::default()
        };
        let mut stats = Statistics::default();
        if t.start {
            state.start(&mut stats);
        }
        assert_eq!(state.duration.to_bits(), t.initial.duration.to_bits());
        assert_eq!(stats.sick, t.initial.times_sick);
        let mut health = t.health;
        let mut life = sc_world::health::State::default();
        let mut voice = (-1000., Random::new(42));
        for (i, f) in t.frames.iter().enumerate() {
            let at = format!("{} frame {}", t.name, i + 1);
            let c = Context {
                time: f.time,
                clock: f.clock,
                dt: f.dt,
                mode: f.mode,
                mechanics: f.mechanics,
                health,
                sleeping: t.sleeping,
                pitch: f.pitch,
            };
            let mut delayed_notices = 0;
            for e in state.delayed(f.time) {
                match e {
                    Effect::Injury(amount) => {
                        life.injure(&mut health, amount, false, false, &source.injury_cause);
                        injuries += 1;
                    }
                    Effect::Notice => {
                        delayed_notices += 1;
                        notices += 1;
                    }
                    _ => panic!("Unexpected delayed effect"),
                }
            }
            let c = Context { health, ..c };
            let mut effects = Vec::new();
            if f.nausea {
                effects.extend(state.nausea(&c, &mut stats));
            }
            effects.extend(state.update(&c, &mut stats));
            for e in effects {
                if state.voice_pitch(e, f.time, &mut voice).is_some() {
                    sounds += 1;
                }
            }
            state.simulate_puke(f.dt);
            let a = &f.after;
            for (name, value, expected) in [
                ("duration", state.duration, a.duration),
                (
                    "greenout_duration",
                    state.greenout_duration,
                    a.greenout_duration,
                ),
                ("greenout", state.greenout, a.greenout),
                ("overlay", state.overlay, a.overlay),
                ("health", health, a.health),
                ("look", state.look_order.unwrap_or(0.), a.look[1]),
            ] {
                assert_eq!(
                    value.to_bits(),
                    expected.to_bits(),
                    "{at}: {name}: {value} vs {expected}"
                );
            }
            assert_eq!(state.last_nausea, a.last_nausea, "{at}: last nausea");
            assert_eq!(state.last_puke, a.last_puke, "{at}: last puke");
            assert_eq!(state.last_message, a.last_message, "{at}: last message");
            assert_eq!(state.puke.is_some(), a.puking, "{at}: puking");
            if let Some(p) = &a.puke {
                let actual = state.puke.as_ref().unwrap();
                assert_eq!(
                    actual.duration.to_bits(),
                    p.duration.to_bits(),
                    "{at}: puke clock"
                );
                assert_eq!(actual.stopped, p.stopped);
            }
            assert_eq!(stats.sick, a.times_sick, "{at}: times sick");
            assert_eq!(stats.puked, a.times_puked, "{at}: times puked");
            assert_eq!(voice.0, a.moan_time, "{at}: moan time");
            assert_eq!(
                state.last_puke_sound.unwrap_or(-1000.),
                a.puke_sound_time,
                "{at}: puke sound time"
            );
            assert_eq!(voice.1.state(), a.sound_random, "{at}: sound RNG");
            assert_eq!(
                life.cause,
                a.cause.clone().unwrap_or_default(),
                "{at}: injury cause"
            );
            assert_eq!(delayed_notices, a.messages.len(), "{at}: messages");
            for m in &a.messages {
                assert_eq!(m.text, source.notice);
                assert!(m.blinking);
            }
            assert_eq!(
                state.pending.len(),
                a.queue.len(),
                "{at}: pending callbacks"
            );
            for (p, expected) in state.pending.iter().zip(&a.queue) {
                assert_eq!(p.at, expected.at, "{at}: callback time");
                assert_eq!(
                    if p.injury.is_some() {
                        "<NauseaEffect>b__0"
                    } else {
                        "<NauseaEffect>b__17_1"
                    },
                    expected.method,
                    "{at}: callback"
                );
            }
            assert!(state.valid());
            let view = state.view();
            assert_eq!(view.duration, state.duration);
            assert_eq!(state.sick(), view.duration > 0.);
            frames += 1;
        }
        // The original entity save only stores duration. All pointers, queued
        // callbacks and presentation state are reconstructed on load.
        let encoded = serde_json::to_value(&state).unwrap();
        assert_eq!(encoded.as_object().unwrap().len(), 1);
        let restored: State = serde_json::from_value(encoded).unwrap();
        assert_eq!(restored.duration, state.duration);
        assert!(
            restored.puke.is_none()
                && restored.pending.is_empty()
                && restored.last_nausea.is_none()
        );
        assert_eq!(restored.greenout, 0.);
        assert_eq!(
            t.component_save_load["keys"],
            serde_json::json!(["SicknessDuration"])
        );
        assert_eq!(
            t.component_save_load["duration"].as_f64().unwrap() as f32,
            restored.duration
        );
        assert_eq!(t.component_save_load["greenout"], 0.);
        assert_eq!(t.component_save_load["puking"], false);
        assert!(
            t.component_save_load["last_nausea"].is_null()
                && t.component_save_load["last_puke"].is_null()
                && t.component_save_load["last_message"].is_null()
        );
    }
    let report = serde_json::json!({"traces":source.traces.len(),"frames":frames,"delayed_injuries":injuries,"delayed_notices":notices,"actual_voice_events":sounds,"scalar_and_random_differences":0,"original_entity_save_duration_only":true,"particle_geometry_or_full_scheduler_claimed":false});
    std::fs::write(
        "validation/sickness-source-report.json",
        serde_json::to_string_pretty(&report).unwrap() + "\n",
    )
    .unwrap();
}
