use sc_world::animal_eating::*;
use bevy::math::Vec3;
use sc_core::noise::Random;
use sc_world::{creatures::path::DirectPath, navigation::Target, pickables::Pickable};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::OnceLock};
fn reference() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_reader(flate2::read::GzDecoder::new(
            &include_bytes!("../../tests/fixtures/eating24/reference.json.gz")[..],
        ))
        .unwrap()
    })
}
fn v(v: &Value) -> Vec3 {
    Vec3::from_array(serde_json::from_value(v.clone()).unwrap())
}
fn f(v: &Value) -> f32 {
    v.as_f64().unwrap() as f32
}
fn item(id: u64, value: u32, count: u32, position: Vec3) -> Pickable {
    Pickable {
        id,
        value,
        count,
        position: position.to_array(),
        velocity: [0.; 3],
        creation_time: 0.,
        fly_to: None,
        stuck: None,
        splash: true,
        animate_spawn: true,
        removed: false,
    }
}
fn indices(items: &[Pickable]) -> HashMap<u64, usize> {
    items.iter().enumerate().map(|(i, p)| (p.id, i)).collect()
}
fn state(h: &State, p: &DirectPath) -> Value {
    json!({"state":h.phase.name(),"importance":h.importance,"random":h.random.state(),"current":h.current,"cache":h.cache.ids().collect::<Vec<_>>(),"satiation":h.satiation,"eat_time":h.eat_time,"blocked_time":h.blocked_time,"blocked_count":h.blocked_count,"destination":p.target.point.map(|p|p.to_array()),"speed":p.target.speed,"range":p.target.range,"max_positions":p.max_positions,"random_movements":p.random_movements,"ignore":p.target.ignore_height,"ray":p.target.ray,"changed":p.changed,"path_next":p.next})
}
fn check(actual: &Value, expected: &Value, label: &str) {
    for k in [
        "state",
        "random",
        "current",
        "cache",
        "blocked_count",
        "max_positions",
        "random_movements",
        "ignore",
        "ray",
        "changed",
    ] {
        assert_eq!(actual[k], expected[k], "{label}/{k}");
    }
    for k in ["importance", "satiation", "blocked_time", "speed", "range"] {
        assert_eq!(
            f(&actual[k]).to_bits(),
            f(&expected[k]).to_bits(),
            "{label}/{k}"
        );
    }
    for k in ["eat_time", "path_next"] {
        assert_eq!(
            actual[k].as_f64().unwrap().to_bits(),
            expected[k].as_f64().unwrap().to_bits(),
            "{label}/{k}"
        );
    }
    let vector = |p: &Value| (!p.is_null()).then(|| v(p).to_array().map(f32::to_bits));
    assert_eq!(
        vector(&actual["destination"]),
        vector(&expected["destination"]),
        "{label}/destination"
    );
}
#[test]
fn original_animal_food_classes_all_profiles_and_six_way_selection() {
    let r = reference();
    assert_eq!(
        serde_json::from_str::<Value>(include_str!("../../data/animal-food24.json")).unwrap(),
        r["metadata"]
    );
    let defs = sc_world::creatures::test_defs().unwrap();
    assert_eq!(defs.animal_food.len(), 73);
    assert_eq!(food_types().len(), 1024);
    assert_eq!(
        defs.animal_food
            .keys()
            .filter(|k| defs.behavior[*k].walk && defs.behavior[*k].look)
            .count(),
        50
    );
    for row in r["selector"].as_array().unwrap() {
        assert_eq!(
            sc_world::herding::selected::<6>(
                row["alive"].as_bool().unwrap(),
                std::array::from_fn(|i| f(&row["levels"][i]))
            ),
            row["selected"].as_u64().map(|i| i as usize)
        );
    }
    assert_eq!(r["selector"].as_array().unwrap().len(), 1080);
}
#[test]
fn original_eating_added_removed_cache_slot_reuse_random_search_and_strict_radius() {
    let r = reference();
    let mut count = 0;
    for t in r["cache"].as_array().unwrap() {
        let mut h = State::new(t["seed"].as_u64().unwrap() as u32);
        let p = DirectPath {
            changed: true,
            ..Default::default()
        };
        let profile = &sc_world::creatures::test_defs().unwrap().animal_food[t["template"].as_str().unwrap()];
        let mut items = Vec::new();
        for (i, row) in t["events"].as_array().unwrap().iter().enumerate() {
            let step = &row["step"];
            let mut found = None;
            match step["op"].as_str().unwrap() {
                "add" => {
                    let id = step["id"].as_u64().unwrap();
                    let value = step["value"].as_u64().unwrap() as u32;
                    let at = v(&step["position"]);
                    items.push(item(id, value, step["count"].as_u64().unwrap() as u32, at));
                    h.added(id, value, at, Vec3::new(0.5, 65., 0.5), profile);
                }
                "remove" => {
                    let id = step["id"].as_u64().unwrap();
                    h.removed(id);
                    items.retain(|p| p.id != id);
                }
                "move" => {
                    let id = step["id"].as_u64().unwrap();
                    items.iter_mut().find(|p| p.id == id).unwrap().position =
                        v(&step["position"]).to_array();
                }
                "find" => {
                    let index = indices(&items);
                    found = h.find(
                        &Items {
                            all: &mut items,
                            index: &index,
                        },
                        profile,
                        Vec3::new(0.5, 65., 0.5),
                        step["time"].as_f64().unwrap(),
                    );
                }
                _ => panic!(),
            }
            let label = format!("{} seed{} event{i}", t["template"], t["seed"]);
            assert_eq!(found, row["found"].as_u64(), "{label}");
            check(&state(&h, &p), &row["state"], &label);
            assert_eq!(h.next_find, row["state"]["next_find"].as_f64().unwrap());
            assert_eq!(
                h.next_refresh,
                row["state"]["next_refresh"].as_f64().unwrap()
            );
            count += 1;
        }
    }
    assert_eq!(count, 228);
}
#[test]
fn original_eating_update_all_frames_timers_counts_paths_pose_requests_and_audio_rng() {
    let r = reference();
    let mut frames = 0;
    let mut outputs = 0;
    let defs = sc_world::creatures::test_defs().unwrap();
    for t in r["traces"].as_array().unwrap() {
        let seed = t["seed"].as_u64().unwrap() as u32;
        let template = t["template"].as_str().unwrap();
        let profile = &defs.animal_food[template];
        let mut h = State::new(seed);
        h.satiation = f(&t["initial_satiation"]);
        let rows = t["frames"].as_array().unwrap();
        let initial = &rows[0];
        let value = t["item_value"].as_u64().unwrap() as u32;
        let mut items = vec![item(
            1,
            value,
            initial["before_count"].as_u64().unwrap() as u32,
            v(&initial["food_position"]),
        )];
        h.added(
            1,
            value,
            Vec3::new(0.5, 65., -0.1),
            v(&initial["position"]),
            profile,
        );
        let mut detached = None;
        let mut path = DirectPath {
            changed: true,
            ..Default::default()
        };
        let mut voice = None;
        let mut audio = sc_world::material_audio::State::new(seed + 6, seed + 5);
        for row in rows {
            let label = format!("{} seed{seed} frame{}", t["name"], row["tick"]);
            if row["remove"] == true {
                h.removed(1);
                detached = items.pop();
            }
            let before = items.first_mut().or(detached.as_mut()).unwrap();
            before.position = v(&row["food_position"]).to_array();
            if row["marked"] == true {
                before.count = 0;
                before.removed = true;
            }
            assert_eq!(
                before.count,
                row["before_count"].as_u64().unwrap() as u32,
                "{label}"
            );
            assert_eq!(
                before.removed,
                row["before_removed"].as_bool().unwrap(),
                "{label}"
            );
            path.stuck = row["stuck"].as_bool().unwrap();
            if row["clear"] == true {
                path.set(Target::default());
            }
            let index = indices(&items);
            let c = Context {
                position: v(&row["position"]),
                eye: v(&row["eye"]),
                time: row["time"].as_f64().unwrap(),
                dt: f(&row["clock_dt"]),
                active: row["active"].as_bool().unwrap(),
                periodic: row["periodic"].as_bool().unwrap(),
            };
            let a = h.update(
                &mut path,
                &mut Items {
                    all: &mut items,
                    index: &index,
                },
                profile,
                &c,
            );
            let expected = &row["state"];
            check(&state(&h, &path), expected, &label);
            assert_eq!(
                h.next_find.to_bits(),
                expected["next_find_absolute"].as_f64().unwrap().to_bits(),
                "{label}/next_find"
            );
            assert_eq!(
                h.next_refresh.to_bits(),
                expected["next_refresh_absolute"]
                    .as_f64()
                    .unwrap()
                    .to_bits(),
                "{label}/next_refresh"
            );
            let after = items.first().or(detached.as_ref()).unwrap();
            assert_eq!(
                after.count,
                row["after_count"].as_u64().unwrap() as u32,
                "{label}"
            );
            assert_eq!(
                after.removed,
                row["after_removed"].as_bool().unwrap(),
                "{label}"
            );
            assert_eq!(
                a.look_at.map(|p| p.to_array().map(f32::to_bits)),
                (!expected["look_at"].is_null())
                    .then(|| v(&expected["look_at"]).to_array().map(f32::to_bits)),
                "{label}/look_at"
            );
            assert_eq!(
                a.look_random,
                expected["look_random"].as_bool().unwrap(),
                "{label}"
            );
            assert_eq!(h.feed, expected["feed"].as_bool().unwrap(), "{label}/feed");
            let mut sounds = Vec::new();
            for call in a.sounds {
                match call {
                    Sound::IdleRecent => {
                        if let Some((dir, pitch, minimum)) = sc_sim::creature_reactions::select_voice(
                            defs,
                            &mut voice,
                            seed + 4,
                            template,
                            sc_sim::creature_reactions::VoiceCall::IdleRecent,
                            c.time,
                        ) {
                            let paths = &defs.behavior_directories[&dir];
                            sounds.push(
                                audio
                                    .select_paths(paths, 1., pitch, c.position, minimum, c.time)
                                    .unwrap(),
                            );
                        }
                    }
                    Sound::Footstep => {
                        let material = sc_world::footsteps::material(0, Some(3), 0., false, None);
                        let custom = defs.quadrupeds[template]
                            .custom
                            .get(material)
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
                                        clock: c.time,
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
                "{label}/voice_random"
            );
            assert_eq!(
                audio.clips.state(),
                expected["clip_random"].as_u64().unwrap(),
                "{label}/clip_random"
            );
            assert_eq!(
                audio.pitch.state(),
                expected["pitch_random"].as_u64().unwrap(),
                "{label}/pitch_random"
            );
            assert_eq!(
                voice.as_ref().map_or(-1000., |v| v.last).to_bits(),
                row["last_sound_time"].as_f64().unwrap().to_bits(),
                "{label}/last_sound"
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
            frames += 1;
            outputs += sounds.len();
        }
    }
    assert_eq!(frames, 34560);
    std::fs::write(
        "validation/eating-source-state.json",
        serde_json::to_vec_pretty(
            &json!({"traces":48,"frames":frames,"sounds":outputs,"bit_differences":0}),
        )
        .unwrap(),
    )
    .unwrap();
}
#[test]
fn animal_eating_serializes_random_only_and_preserves_deferred_zero_count_semantics() {
    let mut h = State::new(42);
    h.satiation = 2.;
    h.importance = 7.;
    h.current = Some(1);
    h.eat_time = -1.;
    h.phase = Phase::Eat;
    let saved = serde_json::to_value(&h).unwrap();
    assert_eq!(saved.as_object().unwrap().len(), 1);
    let loaded: State = serde_json::from_value(saved).unwrap();
    assert_eq!(loaded.satiation, 0.);
    assert_eq!(loaded.current, None);
    assert_eq!(loaded.phase, Phase::Inactive);
    assert_eq!(loaded.random.state(), h.random.state());
    let mut items = vec![item(1, 19, 0, Vec3::new(0.5, 65., -0.1))];
    items[0].removed = true;
    let index = indices(&items);
    let mut path = DirectPath::default();
    let a = h.update(
        &mut path,
        &mut Items {
            all: &mut items,
            index: &index,
        },
        &sc_world::creatures::test_defs().unwrap().animal_food["Cow_Brown"],
        &Context {
            position: Vec3::new(0.5, 65., 0.5),
            eye: Vec3::new(0.5, 66.33, -0.085),
            time: 100.,
            dt: 1. / 30.,
            active: true,
            periodic: false,
        },
    );
    assert!(a.consumed);
    assert_eq!(items[0].count, 0);
    assert!(items[0].removed);
    assert!(h.satiation > 2.9);
    h.removed(1);
    assert_eq!(h.current, None);
}
