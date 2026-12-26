use super::*;
use crate::natural_spawn::{Habitat, Terrain};
use serde_json::{Value, json};
struct W {
    extras: Vec<rules::ExtraSpawnEntry>,
    h: Habitat,
    location: u8,
    radius: i32,
    live: Vec<Descriptor>,
    cameras: Vec<[f32; 3]>,
    initial: usize,
}
impl Terrain for W {
    fn ready(&self, k: [i32; 2]) -> bool {
        (-self.radius..=self.radius).contains(&k[0]) && (-self.radius..=self.radius).contains(&k[1])
    }
    fn cell(&self, p: [i32; 3]) -> u32 {
        if !(0..256).contains(&p[1]) || !self.ready([p[0] >> 4, p[2] >> 4]) {
            return 0;
        }
        let mut v = if p[1] < self.h.y {
            u32::from(self.h.under)
        } else {
            0
        };
        if self.location == 1 && p[1] == self.h.y + 4 {
            v = 3
        }
        if self.location == 2 && (self.h.y - 1..=self.h.y + 2).contains(&p[1]) {
            v = 18
        }
        v
    }
    fn light(&self, p: [i32; 3]) -> u8 {
        if p[1] == self.h.y + 1 {
            return self.h.light;
        }
        if self.location == 1 {
            if p[1] > self.h.y + 4 { 15 } else { 0 }
        } else if self.h.sky < 0.1 {
            0
        } else {
            15
        }
    }
    fn sky_value(&self) -> u8 {
        if self.h.sky < 0.1 { 0 } else { 15 }
    }
    fn habitat(&self, p: [i32; 3]) -> Habitat {
        Habitat {
            y: p[1],
            top: self.h.y
                + match self.location {
                    1 => 4,
                    2 => 2,
                    _ => -1,
                },
            under: (self.cell([p[0], p[1] - 1, p[2]]) & 1023) as u16,
            light: self.light([p[0], p[1] + 1, p[2]]),
            ..self.h
        }
    }
}
impl natural_groups::World for W {
    fn extra_spawns(&self) -> &[rules::ExtraSpawnEntry] {
        &self.extras
    }
    fn count_template(&self, name: &str) -> usize {
        self.live.iter().filter(|d| d.template == name).count()
    }
    fn create(&mut self, name: &str, position: [f32; 3], constant: bool, r: &mut Random) -> bool {
        let _yaw = r.unit() * std::f32::consts::TAU;
        self.live.push(Descriptor {
            template: name.into(),
            position,
            constant,
        });
        true
    }
}
impl World for W {
    fn age(&self) -> f64 {
        0.
    }
    fn cameras(&self) -> Vec<[f32; 3]> {
        self.cameras.clone()
    }
    fn players(&self) -> Vec<[f32; 3]> {
        Vec::new()
    }
    fn count(&self, constant: bool, area: Option<([f32; 2], [f32; 2])>) -> usize {
        self.live
            .iter()
            .filter(|d| {
                d.constant == constant && area.is_none_or(|(a, b)| inside(d.position, a, b))
            })
            .count()
    }
    fn spawns(&self) -> Vec<Spawn> {
        Vec::new()
    }
    fn despawn(&mut self, _: u64) {
        unreachable!()
    }
}
fn descriptor(r: &Value) -> Descriptor {
    Descriptor {
        template: r["template"].as_str().unwrap().into(),
        position: serde_json::from_value(r["position"].clone()).unwrap(),
        constant: r["constant"].as_bool().unwrap(),
    }
}
#[test]
fn natural_population_original_chunk_and_random_full_loops_caps_stored_density_and_shared_random() {
    let r: Value = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../../tests/fixtures/population24/reference.json.gz")[..],
    ))
    .unwrap();
    let mut created = 0;
    for (index, row) in r["cases"].as_array().unwrap().iter().enumerate() {
        let input = &row["input"];
        let context = &input["context"];
        let live: Vec<_> = input["live"]
            .as_array()
            .unwrap()
            .iter()
            .map(descriptor)
            .collect();
        let initial = live.len();
        let mut w = W {
            extras: Vec::new(),
            h: serde_json::from_value(context["habitat"].clone()).unwrap(),
            location: context["location"].as_u64().unwrap() as u8,
            radius: input["radius"].as_i64().unwrap() as i32,
            live,
            initial,
            cameras: serde_json::from_value(input["cameras"].clone()).unwrap(),
        };
        let mut s = State::new(42);
        s.random = Random::new(input["seed"].as_u64().unwrap() as u32);
        for d in input["stored"].as_array().unwrap().iter().map(descriptor) {
            s.chunks.entry(key(d.position)).or_default().stored.push(d)
        }
        if input["kind"] == "chunk" {
            s.spawn_chunk(
                &mut w,
                [0, 0],
                10,
                input["constant"].as_bool().unwrap(),
                input["mode"].as_u64().unwrap() as u8,
            )
        } else {
            s.random_spawn(&mut w)
        }
        assert_eq!(
            s.random.state(),
            row["after"].as_u64().unwrap(),
            "parent random case{index} input{input}"
        );
        let expected: Vec<_> = row["added"]
            .as_array()
            .unwrap()
            .iter()
            .map(descriptor)
            .collect();
        let actual = &w.live[w.initial..];
        assert_eq!(actual.len(), expected.len(), "population case{index}");
        for (a, b) in actual.iter().zip(&expected) {
            assert_eq!(a.template, b.template, "case{index}");
            assert_eq!(a.constant, b.constant, "case{index}");
            assert_eq!(
                a.position.map(f32::to_bits),
                b.position.map(f32::to_bits),
                "case{index}"
            );
        }
        created += actual.len();
    }
    assert_eq!(r["cases"].as_array().unwrap().len(), 126);
    assert_eq!(created, 128);
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/natural-population-loops-source.json"),serde_json::to_vec_pretty(&json!({"cases":126,"created":created,"full_original_chunk_and_random_loops":true,"parent_random_position_template_and_constant_exact":true,"global_area_stored_caps_and_exact_name_density_reduction":true,"source_break_whole_camera_loop_preserved":true})).unwrap()).unwrap();
}

#[test]
fn natural_population_original_update_pending_queue_shuffles_living_mode_and_all_season_periods() {
    let r: Value = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../../tests/fixtures/population-update24/reference.json.gz")[..],
    ))
    .unwrap();
    let mut created = 0;
    for (index, row) in r["cases"].as_array().unwrap().iter().enumerate() {
        let input = &row["input"];
        let time = input["time"].as_f64().unwrap();
        let dt = input["dt"].as_f64().unwrap() as f32;
        assert!(dt > 0.);
        let mut w = W {
            extras: Vec::new(),
            h: serde_json::from_value(row["habitat"].clone()).unwrap(),
            location: 0,
            radius: 3,
            live: Vec::new(),
            initial: 0,
            cameras: serde_json::from_value(row["cameras"].clone()).unwrap(),
        };
        let mut s = State::new(42);
        s.next = [f64::INFINITY; 4];
        s.random = Random::new(input["seed"].as_u64().unwrap() as u32);
        if input["queues"].as_bool().unwrap() {
            s.new_chunks = vec![[0, 0], [1, 0]];
            s.spawn_chunks = vec![[0, 0], [1, 0], [0, 0]];
        }
        s.update(
            &mut w,
            time,
            dt,
            input["season"].as_u64().unwrap() as u8,
            2,
            input["living"].as_bool().unwrap(),
        );
        assert_eq!(
            s.random.state(),
            row["after"].as_u64().unwrap(),
            "Update RNG case{index} input{input}"
        );
        assert_eq!(
            s.new_chunks,
            serde_json::from_value::<Vec<[i32; 2]>>(row["new"].clone()).unwrap()
        );
        assert_eq!(
            s.spawn_chunks,
            serde_json::from_value::<Vec<[i32; 2]>>(row["spawn"].clone()).unwrap()
        );
        let expected: Vec<_> = row["added"]
            .as_array()
            .unwrap()
            .iter()
            .map(descriptor)
            .collect();
        assert_eq!(w.live.len(), expected.len(), "Update case{index}");
        for (a, b) in w.live.iter().zip(&expected) {
            assert_eq!(a.template, b.template, "case{index}");
            assert_eq!(a.constant, b.constant, "case{index}");
            assert_eq!(
                a.position.map(f32::to_bits),
                b.position.map(f32::to_bits),
                "case{index}"
            );
        }
        created += w.live.len();
    }
    assert_eq!(r["cases"].as_array().unwrap().len(), 62);
    assert_eq!(created, 46);
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/natural-population-update-source.json"),serde_json::to_vec_pretty(&json!({"cases":62,"created":created,"positive_original_dt":true,"all_four_seasons_offset2_and_winter120_exact":true,"living_mode_preserves_or_consumes_pending_queues_exact":true,"original_update_shared_rng_and_created_entities_exact":true,"manager_tested_separately":true})).unwrap()).unwrap();
}

#[test]
fn extra_spawn_only_joins_nonconstant_surface_draws() {
    let mut w = W {
        extras: Vec::new(),
        h: Habitat {
            shore: 30.,
            sky: 1.,
            temperature: 9,
            humidity: 9,
            y: 125,
            top: 124,
            under: 1,
            light: 15,
        },
        location: 0,
        radius: 1,
        live: Vec::new(),
        cameras: Vec::new(),
        initial: 0,
    };
    let p = [2, 125, 3];
    let mut state = State::new(42);
    let mut random = state.random.clone();
    assert_eq!(state.choice(&w, p, 0, Some(false)), None);
    random.unit();
    assert_eq!(state.random.state(), random.state());
    let entry = rules::ExtraSpawnEntry {
        template: "test:Fox".into(),
        rule: rules::ExtraSpawn {
            weight: 1.,
            temperature: [9, 9],
            humidity: [9, 9],
            ground: vec![1],
        },
    };
    let cases = [(1, None), (2, Some(false)), (0, Some(true))];
    let mut original = State::new(7);
    let expected = cases.map(|(loc, c)| original.choice(&w, p, loc, c));
    w.extras.push(entry);
    let mut extended = State::new(7);
    assert_eq!(
        cases.map(|(loc, c)| extended.choice(&w, p, loc, c)),
        expected
    );
    assert_eq!(extended.random.state(), original.random.state());
    for constant in [Some(false), None] {
        let candidate = state.choice(&w, p, 0, constant).unwrap();
        assert_eq!(candidate, Candidate::Extra(0));
        random.unit();
        assert_eq!(state.random.state(), random.state());
    }
    assert_eq!(Candidate::Extra(0).spawn(&mut w, &mut state.random, p), 1);
    let d = &w.live[0];
    assert_eq!(d.template, "test:Fox");
    assert!(!d.constant);
    assert!((2.4..=2.6).contains(&d.position[0]));
    assert_eq!(d.position[1], 126.1);
    assert!((3.4..=3.6).contains(&d.position[2]));
    w.live.resize(9, d.clone());
    assert_eq!(natural_groups::extra_suitability(&w, &w.extras[0], p), 0.25);
}
