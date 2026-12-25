use sc_world::random_feed::*;
use bevy::math::Vec3;
use sc_core::noise::Random;
use sc_world::{creature_path::DirectPath, navigation::Target};
use serde_json::{Value, json};
use std::sync::OnceLock;
fn reference() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_reader(flate2::read::GzDecoder::new(
            &include_bytes!("../../tests/fixtures/random-feed24/reference.json.gz")[..],
        ))
        .unwrap()
    })
}
fn f(v: &Value) -> f32 {
    v.as_f64().unwrap() as f32
}
fn v(v: &Value) -> Vec3 {
    Vec3::from_array(serde_json::from_value(v.clone()).unwrap())
}
fn state(h: &State, p: &DirectPath) -> Value {
    let phase = h.phase.map(|p| match p {
        Phase::Inactive => "Inactive",
        Phase::Move => "Move",
        Phase::LookAround => "LookAround",
        Phase::Feed => "Feed",
    });
    json!({"phase":phase,"importance":h.importance,"random":h.random.state(),"feed_time":h.feed_time,"wait_time":h.wait_time,"feed_position":h.position.map(|v|v.to_array()),"destination":p.target.point.map(|v|v.to_array()),"speed":p.target.speed,"range":p.target.range,"max_positions":p.max_positions,"random_movements":p.random_movements,"ignore":p.target.ignore_height,"ray":p.target.ray,"changed":p.changed,"path_next":p.next,"feed":h.feed})
}
fn check(a: &Value, b: &Value, label: &str) {
    for key in [
        "phase",
        "random",
        "max_positions",
        "random_movements",
        "ignore",
        "ray",
        "changed",
        "feed",
    ] {
        assert_eq!(a[key], b[key], "{label}/{key}");
    }
    for key in ["importance", "feed_time", "wait_time", "speed", "range"] {
        assert_eq!(f(&a[key]).to_bits(), f(&b[key]).to_bits(), "{label}/{key}");
    }
    assert_eq!(
        a["path_next"].as_f64().unwrap().to_bits(),
        b["path_next"].as_f64().unwrap().to_bits(),
        "{label}/next"
    );
    for key in ["destination", "feed_position"] {
        let bits = |p: &Value| (!p.is_null()).then(|| v(p).to_array().map(f32::to_bits));
        assert_eq!(bits(&a[key]), bits(&b[key]), "{label}/{key}");
    }
}
#[test]
fn random_feed_original_profiles_and_all_seven_way_selector_pairs() {
    let r = reference();
    let defs = sc_world::creatures::test_defs().unwrap();
    assert_eq!(serde_json::to_value(&defs.random_feed).unwrap(), r["profiles"]);
    assert_eq!(defs.random_feed.len(), 3);
    assert!(defs.random_feed.values().all(|&v| v));
    assert!(!defs.random_feed.contains_key("Cow_Brown"));
    assert!(!defs.random_feed.contains_key("Wolf_Gray"));
    for row in r["selector"].as_array().unwrap() {
        assert_eq!(
            sc_world::herding::selected::<7>(
                row["alive"].as_bool().unwrap(),
                std::array::from_fn(|i| f(&row["levels"][i]))
            ),
            row["selected"].as_u64().map(|v| v as usize)
        );
    }
    assert_eq!(r["selector"].as_array().unwrap().len(), 1512);
}
#[test]
fn random_feed_original_all_state_path_pose_audio_and_float_random_frames() {
    let r = reference();
    let mut frames = 0;
    let mut outputs = 0;
    let mut seen = std::collections::BTreeSet::new();
    for t in r["traces"].as_array().unwrap() {
        let seed = t["seed"].as_u64().unwrap() as u32;
        let template = t["template"].as_str().unwrap();
        let mut h = State::new(seed);
        h.initialize();
        let mut path = DirectPath {
            changed: true,
            ..Default::default()
        };
        check(&state(&h, &path), &t["initial"], "load");
        let mut voice = None;
        let mut audio = sc_world::material_audio::State::new(seed + 6, seed + 5);
        for row in t["frames"].as_array().unwrap() {
            let label = format!(
                "{} seed{seed} auto{} frame{}",
                t["name"], t["auto"], row["tick"]
            );
            if row["clear"] == true {
                path.set(Target::default());
            }
            path.stuck = row["stuck"].as_bool().unwrap();
            if !row["feed_at"].is_null() {
                h.feed_at(v(&row["feed_at"]));
            }
            let c = Context {
                position: v(&row["position"]),
                forward: v(&row["forward"]),
                active: row["active"].as_bool().unwrap(),
                standing: row["standing"].as_bool().unwrap(),
                dt: f(&row["clock_dt"]),
                auto: t["auto"].as_bool().unwrap(),
            };
            let a = h.update(&mut path, &c, |x, z| {
                64 + if t["name"] == "heights" {
                    (x.abs() * 3 + z.abs()) % 5
                } else {
                    0
                }
            });
            let expected = &row["state"];
            check(&state(&h, &path), expected, &label);
            seen.insert(expected["phase"].as_str().unwrap().to_owned());
            assert_eq!(
                a.look_random,
                expected["look_random"].as_bool().unwrap(),
                "{label}/look"
            );
            let time = row["time"].as_f64().unwrap();
            let mut sounds = Vec::new();
            for call in a.sounds {
                match call {
                    Sound::Idle => {
                        if let Some((dir, pitch, minimum)) = sc_sim::creature_reactions::select_voice(
                            sc_world::creatures::test_defs().unwrap(),
                            &mut voice,
                            seed + 4,
                            template,
                            sc_sim::creature_reactions::VoiceCall::Idle,
                            time,
                        ) {
                            sounds.push(
                                audio
                                    .select_paths(
                                        &sc_world::creatures::test_defs().unwrap().behavior_directories[&dir],
                                        1.,
                                        pitch,
                                        c.position,
                                        minimum,
                                        time,
                                    )
                                    .unwrap(),
                            );
                        }
                    }
                    Sound::Footstep => {
                        let material = sc_world::footsteps::material(0, Some(3), 0., false, None);
                        let defs = sc_world::creatures::test_defs().unwrap();
                        let custom = defs
                            .quadrupeds
                            .get(template)
                            .and_then(|p| p.custom.get(material))
                            .map(String::as_str);
                        sounds.extend(
                            audio
                                .footstep_with_extra(
                                    sc_world::material_audio::Footstep {
                                        material,
                                        custom,
                                        wetness: None,
                                        position: c.position,
                                        loudness: 2.,
                                        clock: time,
                                    },
                                    &defs.quadruped_directories,
                                )
                                .1,
                        );
                    }
                }
            }
            assert_eq!(
                voice
                    .as_ref()
                    .map_or_else(|| Random::new(seed + 4).state(), |v| v.random.state()),
                expected["voice_random"].as_u64().unwrap(),
                "{label}/voice"
            );
            assert_eq!(
                audio.clips.state(),
                expected["clip_random"].as_u64().unwrap(),
                "{label}/clip"
            );
            assert_eq!(
                audio.pitch.state(),
                expected["pitch_random"].as_u64().unwrap(),
                "{label}/pitch"
            );
            assert_eq!(
                voice.as_ref().map_or(-1000., |v| v.last).to_bits(),
                expected["last_sound_time"].as_f64().unwrap().to_bits(),
                "{label}/last"
            );
            let expected_sounds = row["sounds"].as_array().unwrap();
            assert_eq!(sounds.len(), expected_sounds.len(), "{label}/sounds");
            for (sound, e) in sounds.iter().zip(expected_sounds) {
                let s = sound.for_listeners_with_delay(std::iter::once(c.position), false);
                assert_eq!(s.name, e["name"].as_str().unwrap(), "{label}");
                for (k, value) in [("volume", s.volume), ("pitch", s.pitch), ("pan", s.pan)] {
                    assert_eq!(value.to_bits(), f(&e[k]).to_bits(), "{label}/{k}");
                }
            }
            outputs += sounds.len();
            frames += 1;
        }
    }
    assert_eq!(frames, 57600);
    assert_eq!(seen.len(), 4);
    std::fs::write("validation/random-feed-source-state.json",serde_json::to_vec_pretty(&json!({"traces":80,"frames":frames,"sounds":outputs,"bit_differences":0,"phases":seen})).unwrap()).unwrap();
}
#[test]
fn random_feed_transient_state_and_delayed_current_target_semantics() {
    let mut a = State::new(42);
    a.initialize();
    a.feed_at(Vec3::new(4., 5., 6.));
    a.pending = vec![3., 2., -1.];
    assert_eq!(a.dispatch(1.999, None), 0);
    assert_eq!(a.pending.len(), 3);
    assert_eq!(a.dispatch(2., None), 1);
    assert_eq!(a.importance, 5.);
    assert_eq!(a.position, Some(Vec3::new(4., 5., 6.)));
    assert_eq!(a.dispatch(3., Some(Vec3::new(7., 8., 9.))), 1);
    assert_eq!(a.position, Some(Vec3::new(7., 8., 9.)));
    assert_eq!(a.pending, vec![-1.]);
    let saved = serde_json::to_value(&a).unwrap();
    assert_eq!(saved.as_object().unwrap().len(), 1);
    let b: State = serde_json::from_value(saved).unwrap();
    assert_eq!(b.random.state(), a.random.state());
    assert_eq!(b.phase, None);
    assert_eq!(b.position, None);
    assert!(b.pending.is_empty());
    assert!(!b.initialized);
}

#[test]
fn random_feed_original_chase_registration_and_subsystem_time_current_target_callbacks() {
    use sc_world::{
        creature_chase as chase,
        locomotion::BodyId,
        navigation::Pilot,
    };
    let body = |id, position: Vec3, health| chase::Body {
        id,
        position,
        velocity: Vec3::ZERO,
        min: position - Vec3::new(0.25, 0., 0.25),
        max: position + Vec3::new(0.25, 1.8, 0.25),
        eye: position + Vec3::Y * 1.6,
        rotation: Default::default(),
        category: 2,
        player: matches!(id, BodyId::Player(_)),
        added: true,
        health,
        immersion: 0.,
        parent: None,
        standing: None,
        hash: 0,
    };
    let me = body(BodyId::Creature(1), Vec3::new(0.5, 65., 0.5), 1.);
    let target = body(BodyId::Player(2), Vec3::new(0.5, 65., -4.5), 0.);
    let world = sc_validation::pathfinding_parity::world();
    let mut registrations = 0;
    let mut checks = 0;
    for t in reference()["delays"].as_array().unwrap() {
        let mut c = chase::State::new(42);
        c.attack(&target, 30., 30., true);
        let mut path = DirectPath {
            changed: true,
            ..Default::default()
        };
        let mut pilot = Pilot::default();
        for row in t["chase_frames"].as_array().unwrap() {
            c.active = true;
            let ctx = chase::Context {
                me: &me,
                bodies: std::slice::from_ref(&target),
                time: row["time"].as_f64().unwrap(),
                dt: f(&row["dt"]),
                light: 1.,
                mode: 2,
                fixed: true,
                hit_moment: false,
                feed_available: true,
                reach: 5.,
            };
            let a = c.update(
                &sc_world::creatures::test_defs().unwrap().chase["Cassowary"],
                &ctx,
                &mut path,
                &mut pilot,
                &world,
                |_, _, _| panic!("No declared hit moment"),
            );
            assert_eq!(c.phase.name(), row["phase"].as_str().unwrap());
            assert_eq!(c.random.state(), row["random"].as_u64().unwrap());
            assert_eq!(c.next.to_bits(), row["next"].as_f64().unwrap().to_bits());
            assert_eq!(c.remaining.to_bits(), f(&row["remaining"]).to_bits());
            assert_eq!(c.importance.to_bits(), f(&row["importance"]).to_bits());
            let due = row["due"].as_array().unwrap();
            assert_eq!(a.feed_at.is_some(), !due.is_empty());
            if let Some(time) = a.feed_at {
                assert_eq!(time.to_bits(), due[0].as_f64().unwrap().to_bits());
                registrations += 1;
            }
        }
        let mut feed = State::new(777);
        feed.initialize();
        let path = DirectPath {
            changed: true,
            ..Default::default()
        };
        check(&state(&feed, &path), &t["initial"], "callback initial");
        feed.pending.push(t["due"].as_f64().unwrap());
        for step in t["steps"].as_array().unwrap() {
            feed.dispatch(
                step["time"].as_f64().unwrap(),
                (!t["target_at_execution"].is_null()).then(|| v(&t["target_at_execution"])),
            );
            assert_eq!(
                feed.pending.len(),
                step["pending"].as_u64().unwrap() as usize
            );
            check(
                &state(&feed, &path),
                &step["state"],
                t["variant"].as_str().unwrap(),
            );
            checks += 1;
        }
    }
    assert_eq!(registrations, 4);
    assert_eq!(checks, 12);
}
