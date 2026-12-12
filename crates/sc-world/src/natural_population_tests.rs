use super::*;
use crate::{
    natural_groups,
    natural_spawn::{Habitat, Terrain},
};
use serde_json::{Value, json};
#[derive(Clone)]
struct Live {
    id: u64,
    d: Descriptor,
    despawn: Option<f64>,
}
struct W {
    time: f64,
    age: f64,
    cameras: Vec<[f32; 3]>,
    players: Vec<[f32; 3]>,
    live: Vec<Live>,
    next: u64,
}
impl Terrain for W {
    fn ready(&self, k: [i32; 2]) -> bool {
        (-5..=5).contains(&k[0]) && (-5..=5).contains(&k[1]) && (k != [0, 0] || self.time >= 5.)
    }
    fn cell(&self, _: [i32; 3]) -> u32 {
        unreachable!()
    }
    fn light(&self, _: [i32; 3]) -> u8 {
        unreachable!()
    }
    fn sky_value(&self) -> u8 {
        15
    }
    fn habitat(&self, _: [i32; 3]) -> Habitat {
        unreachable!()
    }
}
impl natural_groups::World for W {
    fn count_template(&self, name: &str) -> usize {
        self.live.iter().filter(|e| e.d.template == name).count()
    }
    fn create(&mut self, name: &str, position: [f32; 3], constant: bool, r: &mut Random) -> bool {
        let _yaw = r.unit() * std::f32::consts::TAU;
        let id = self.next;
        self.next += 1;
        self.live.push(Live {
            id,
            d: Descriptor {
                template: name.into(),
                position,
                constant,
            },
            despawn: None,
        });
        true
    }
}
impl World for W {
    fn age(&self) -> f64 {
        self.age
    }
    fn cameras(&self) -> Vec<[f32; 3]> {
        self.cameras.clone()
    }
    fn players(&self) -> Vec<[f32; 3]> {
        self.players.clone()
    }
    fn count(&self, constant: bool, area: Option<([f32; 2], [f32; 2])>) -> usize {
        self.live
            .iter()
            .filter(|e| {
                e.d.constant == constant && area.is_none_or(|(a, b)| inside(e.d.position, a, b))
            })
            .count()
    }
    fn spawns(&self) -> Vec<Spawn> {
        self.live
            .iter()
            .filter(|e| e.despawn.is_none())
            .map(|e| Spawn {
                id: e.id,
                descriptor: e.d.clone(),
            })
            .collect()
    }
    fn despawn(&mut self, id: u64) {
        self.live.iter_mut().find(|e| e.id == id).unwrap().despawn = Some(self.age);
    }
}
fn source() -> Value {
    serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../../tests/fixtures/spawn-manager24/reference.json.gz")[..],
    ))
    .unwrap()
}
fn descriptor(row: &Value) -> Descriptor {
    Descriptor {
        template: row["template"].as_str().unwrap().into(),
        position: serde_json::from_value(row["position"].clone()).unwrap(),
        constant: row["constant"].as_bool().unwrap(),
    }
}
type LiveRow = (String, [u32; 3], bool, Option<f64>);
fn live_rows(w: &W) -> Vec<LiveRow> {
    let mut rows: Vec<_> = w
        .live
        .iter()
        .map(|e| {
            (
                e.d.template.clone(),
                e.d.position.map(f32::to_bits),
                e.d.constant,
                e.despawn,
            )
        })
        .collect();
    rows.sort_by(|a, b| a.partial_cmp(b).unwrap());
    rows
}
#[test]
fn natural_population_original_manager_timers_events_distance_fade_recreation_and_discard() {
    let r = source();
    let mut s = State::new(42);
    s.respawn_random = Random::new(42);
    for (key, visited) in [
        ([20, 20], Some(-76699.)),
        ([21, 21], Some(-76699.00001)),
        ([22, 22], None),
    ] {
        s.chunks.insert(
            key,
            Chunk {
                visited,
                ..Default::default()
            },
        );
    }
    let mut w = W {
        time: 0.,
        age: 100.,
        cameras: Vec::new(),
        players: Vec::new(),
        live: vec![
            Live {
                id: 1,
                d: Descriptor {
                    template: "Cow_Brown".into(),
                    position: [60.5, 65., 0.5],
                    constant: false,
                },
                despawn: None,
            },
            Live {
                id: 2,
                d: Descriptor {
                    template: "Cow_Brown".into(),
                    position: [60.500004, 65., 0.5],
                    constant: true,
                },
                despawn: None,
            },
        ],
        next: 3,
    };
    for frame in r["frames"].as_array().unwrap() {
        w.time = frame["time"].as_f64().unwrap();
        w.age = frame["age"].as_f64().unwrap();
        w.cameras = serde_json::from_value(frame["cameras"].clone()).unwrap();
        w.players = serde_json::from_value(frame["players"].clone()).unwrap();
        w.live.retain(|e| e.despawn.is_none_or(|t| w.age < t + 2.));
        let (new, spawn) = (s.new_chunks.len(), s.spawn_chunks.len());
        s.manager(&mut w, frame["time"].as_f64().unwrap());
        let expected = &frame["state"];
        let next: [f64; 4] = serde_json::from_value(expected["next"].clone()).unwrap();
        assert_eq!(s.next, next, "time{}", w.time);
        assert_eq!(
            s.respawn_random.state(),
            expected["random"].as_u64().unwrap()
        );
        let events = frame["events"].as_array().unwrap();
        let all: Vec<[i32; 2]> = events
            .iter()
            .map(|e| serde_json::from_value(e["key"].clone()).unwrap())
            .collect();
        let first: Vec<[i32; 2]> = events
            .iter()
            .filter(|e| !e["spawned"].as_bool().unwrap())
            .map(|e| serde_json::from_value(e["key"].clone()).unwrap())
            .collect();
        assert!(events.iter().all(|e| e["stored"] == 0));
        assert_eq!(&s.spawn_chunks[spawn..], &all);
        assert_eq!(&s.new_chunks[new..], &first);
        let chunks = expected["chunks"].as_array().unwrap();
        assert_eq!(s.chunks.len(), chunks.len());
        for row in chunks {
            let key: [i32; 2] = serde_json::from_value(row["key"].clone()).unwrap();
            let c = &s.chunks[&key];
            assert_eq!(c.spawned, row["spawned"].as_bool().unwrap());
            assert_eq!(c.visited, row["visited"].as_f64());
            let stored: Vec<_> = row["stored"]
                .as_array()
                .unwrap()
                .iter()
                .map(descriptor)
                .collect();
            assert_eq!(c.stored, stored, "stored time{} key{key:?}", w.time);
            assert_eq!(encode(&c.stored), row["data"].as_str().unwrap());
        }
        let mut live: Vec<_> = expected["live"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                let d = descriptor(e);
                (
                    d.template,
                    d.position.map(f32::to_bits),
                    d.constant,
                    e["despawn"].as_f64(),
                )
            })
            .collect();
        live.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(live_rows(&w), live, "live time{}", w.time);
    }
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/natural-population-manager-source.json"),serde_json::to_vec_pretty(&json!({"frames":15,"timers_events_live_and_stored_entities_exact":true,"strict_48_60_76800_boundaries":true,"duplicate_camera_events_preserved":true,"reference_fade_removal":true,"manager_only_not_whole_ai":true})).unwrap()).unwrap();
}
#[test]
fn natural_population_original_spawn_strings_and_checked_snapshot() {
    let r = source();
    for row in r["parses"].as_array().unwrap() {
        let decoded = decode(row["text"].as_str().unwrap());
        assert_eq!(decoded.is_err(), !row["error"].is_null());
        if let Ok(decoded) = decoded {
            let expected: Vec<_> = row["decoded"]
                .as_array()
                .unwrap()
                .iter()
                .map(descriptor)
                .collect();
            assert_eq!(decoded, expected);
            assert_eq!(encode(&decoded), row["encoded"].as_str().unwrap());
        }
    }
    let mut state = State::new(42);
    state.chunks.insert(
        [0, 0],
        Chunk {
            spawned: true,
            visited: Some(100.),
            stored: vec![Descriptor {
                template: "Cow_Brown".into(),
                position: [0.05, 65.15, -0.05],
                constant: true,
            }],
        },
    );
    state.chunks.insert([1, 0], Chunk::default());
    let saved = state.save();
    assert_eq!(saved.chunks.len(), 1);
    let loaded = State::load(saved.clone()).unwrap();
    assert_eq!(loaded.next, [1.; 4]);
    assert_eq!(loaded.chunks[&[0, 0]].stored[0].position, [0., 65.2, -0.]);
    assert_eq!(loaded.random.state(), state.random.state());
    let mut duplicate = saved.clone();
    duplicate.chunks.push(duplicate.chunks[0].clone());
    assert!(State::load(duplicate).is_err());
    let mut invalid = saved;
    invalid.chunks[0].visited = f64::NAN;
    assert!(State::load(invalid).is_err());
    assert!(decode("Duck,NaN,1,2;").is_err());
}
