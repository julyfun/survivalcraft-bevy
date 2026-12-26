use super::*;
use std::io::Read;
#[test]
fn natural_spawn_original_all_58_suitability_closures_and_1024_material_traits() {
    let r: serde_json::Value = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../../tests/fixtures/natural-spawn24/reference.json.gz")[..],
    ))
    .unwrap();
    let inputs: Vec<Habitat> = serde_json::from_value(r["inputs"].clone()).unwrap();
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("../../../tests/fixtures/natural-spawn24/weights.bin.gz")[..],
    )
    .read_to_end(&mut raw)
    .unwrap();
    assert_eq!(raw.len(), inputs.len() * 58 * 4);
    let mut positive = [0usize; 58];
    let mut at = 0;
    for (case, h) in inputs.into_iter().enumerate() {
        for (i, n) in positive.iter_mut().enumerate() {
            let actual = weight(i, h);
            let expected = u32::from_le_bytes(raw[at..at + 4].try_into().unwrap());
            assert_eq!(
                actual.to_bits(),
                expected,
                "context{case} type{i} {} {h:?}",
                data().metadata[i].name
            );
            at += 4;
            *n += usize::from(actual > 0.);
        }
    }
    assert!(positive.iter().all(|n| *n > 0));
    let d: serde_json::Value =
        serde_json::from_str(include_str!("../../../data/natural-spawn24.json")).unwrap();
    for field in ["metadata", "traits", "defaults"] {
        assert_eq!(d[field], r[field]);
    }
    let defs = crate::creatures::test_defs().unwrap();
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/natural-spawn-suitability-source.json"),serde_json::to_vec_pretty(&serde_json::json!({"contexts":31425,"types":58,"comparisons":at/4,"bit_differences":0,"positive_per_type":positive.to_vec(),"traits":1024,"source_default_profiles":defs.natural_defaults.len(),"whole_natural_spawner_complete":false})).unwrap()).unwrap();
}

fn source() -> serde_json::Value {
    serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../../tests/fixtures/natural-spawn24/reference.json.gz")[..],
    ))
    .unwrap()
}
#[derive(Deserialize)]
struct Column {
    name: String,
    x: i32,
    z: i32,
    missing: bool,
    cells: Vec<u32>,
}
struct ColumnWorld<'a> {
    c: &'a Column,
    ready: bool,
    sky: u8,
}
impl Terrain for ColumnWorld<'_> {
    const HEIGHT: i32 = 256;
    fn ready(&self, key: [i32; 2]) -> bool {
        self.ready && !self.c.missing && key == [self.c.x >> 4, self.c.z >> 4]
    }
    fn cell(&self, p: [i32; 3]) -> u32 {
        if self.c.missing
            || !(0..Self::HEIGHT).contains(&p[1])
            || p[0] != self.c.x
            || p[2] != self.c.z
        {
            0
        } else {
            self.c.cells[p[1] as usize]
        }
    }
    fn light(&self, p: [i32; 3]) -> u8 {
        ((self.cell(p) >> 10) & 15) as u8
    }
    fn sky_value(&self) -> u8 {
        self.sky
    }
    fn habitat(&self, _: [i32; 3]) -> Habitat {
        unreachable!("Point tests never query species suitability")
    }
}
#[test]
fn natural_spawn_original_surface_cave_water_and_up_then_down_search_all_states() {
    let r = source();
    let columns: Vec<Column> = serde_json::from_value(r["columns"].clone()).unwrap();
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("../../../tests/fixtures/natural-spawn24/points.bin.gz")[..],
    )
    .read_to_end(&mut raw)
    .unwrap();
    let mut at = 0;
    for c in &columns {
        for sky in 0..16 {
            for state in r["states"].as_array().unwrap() {
                let w = ColumnWorld {
                    c,
                    ready: state["ready"].as_bool().unwrap(),
                    sky,
                };
                for y in 0..256 {
                    for location in 0..3 {
                        let p = [c.x, y, c.z];
                        assert_eq!(
                            test_point(&w, p, location),
                            raw[at] != 0,
                            "test {} sky{sky} state{state} y{y} location{location}",
                            c.name
                        );
                        let expected = i16::from_le_bytes(raw[at + 1..at + 3].try_into().unwrap());
                        let found = process_point(&w, p, location);
                        assert_eq!(
                            found.map(|p| p[1]).unwrap_or(-1),
                            i32::from(expected),
                            "process {} sky{sky} state{state} y{y} location{location}",
                            c.name
                        );
                        if let Some(found) = found {
                            assert_eq!([found[0], found[2]], [c.x, c.z]);
                        }
                        at += 3;
                    }
                }
            }
        }
    }
    assert_eq!(at, raw.len());
    assert_eq!(at / 3, 835584);
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/natural-spawn-points-source.json"),serde_json::to_vec_pretty(&serde_json::json!({"columns":columns.len(),"cases":at/3,"source_boolean_and_nullable_points_exact":true,"missing_negative_and_light_state_boundaries":true})).unwrap()).unwrap();
}
#[test]
fn natural_spawn_original_weighted_double_sum_location_shuffle_and_shared_random_order() {
    let r = source();
    let vectors: Vec<Vec<f32>> = serde_json::from_value(r["selection_vectors"].clone()).unwrap();
    let mut last = None;
    let mut random = sc_core::noise::Random::new(0);
    for row in r["selection"].as_array().unwrap() {
        let seed = row["seed"].as_u64().unwrap() as u32;
        if last != Some(seed) {
            last = Some(seed);
            random = sc_core::noise::Random::new(seed);
        }
        assert_eq!(random.state(), row["before"].as_u64().unwrap());
        assert_eq!(
            random_location(&mut random),
            row["location"].as_u64().unwrap() as u8
        );
        let selected = weighted(
            &mut random,
            &vectors[row["vector"].as_u64().unwrap() as usize],
        );
        assert_eq!(
            selected.map_or(-1, |n| n as i32),
            row["selected"].as_i64().unwrap() as i32,
            "{row}"
        );
        let expected: Vec<usize> = serde_json::from_value(row["shuffled"].clone()).unwrap();
        let mut shuffled: Vec<_> = (0..expected.len()).collect();
        shuffle(&mut random, &mut shuffled);
        assert_eq!(shuffled, expected);
        assert_eq!(random.state(), row["after"].as_u64().unwrap());
    }
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/natural-spawn-selection-source.json"),serde_json::to_vec_pretty(&serde_json::json!({"cases":1024,"double_sum_float_subtraction":true,"location_inclusive_thresholds":true,"source_fisher_yates_shared_random_exact":true})).unwrap()).unwrap();
}

#[derive(Debug)]
struct Created {
    template: String,
    position: [f32; 3],
    rotation: [f32; 4],
    constant: bool,
}
struct GroupWorld {
    h: Habitat,
    location: u8,
    added: Vec<Created>,
}
impl Terrain for GroupWorld {
    fn ready(&self, k: [i32; 2]) -> bool {
        (-1..=1).contains(&k[0]) && (-1..=1).contains(&k[1])
    }
    fn cell(&self, p: [i32; 3]) -> u32 {
        if !(0..256).contains(&p[1]) || !self.ready([p[0] >> 4, p[2] >> 4]) {
            return 0;
        }
        let y = p[1];
        let mut v = if y < self.h.y {
            u32::from(self.h.under)
        } else {
            0
        };
        if self.location == 1 && y == self.h.y + 4 {
            v = 3;
        }
        if self.location == 2 && (self.h.y - 1..=self.h.y + 2).contains(&y) {
            v = 18;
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
impl crate::natural_groups::World for GroupWorld {
    fn count_template(&self, name: &str) -> usize {
        self.added.iter().filter(|c| c.template == name).count()
    }
    fn create(
        &mut self,
        name: &str,
        position: [f32; 3],
        constant: bool,
        random: &mut sc_core::noise::Random,
    ) -> bool {
        if !crate::creatures::test_defs()
            .unwrap()
            .natural_defaults
            .contains_key(name)
        {
            return false;
        }
        let yaw = random.unit() * std::f32::consts::TAU;
        let half = f64::from(yaw * 0.5);
        self.added.push(Created {
            template: name.into(),
            position,
            constant,
            rotation: [0., half.sin() as f32, 0., half.cos() as f32],
        });
        true
    }
}
#[test]
fn natural_spawn_original_all_group_callbacks_creations_positions_flags_and_random_sequence() {
    let r = source();
    let mut count = 0;
    let mut maximum_rotation_error = 0f32;
    for row in r["groups"].as_array().unwrap() {
        let kind = row["index"].as_u64().unwrap() as usize;
        let h: Habitat = serde_json::from_value(row["habitat"].clone()).unwrap();
        let mut w = GroupWorld {
            h,
            location: data().metadata[kind].location,
            added: Vec::new(),
        };
        let mut random = sc_core::noise::Random::new(row["seed"].as_u64().unwrap() as u32);
        assert_eq!(random.state(), row["before"].as_u64().unwrap());
        let got = crate::natural_groups::spawn_kind(&mut w, &mut random, kind, [0, h.y, 0]);
        assert_eq!(
            random.state(),
            row["after"].as_u64().unwrap(),
            "kind {kind} seed{}",
            row["seed"]
        );
        assert_eq!(got, row["count"].as_u64().unwrap() as usize);
        let expected = row["added"].as_array().unwrap();
        assert_eq!(w.added.len(), expected.len());
        for (actual, expected) in w.added.iter().zip(expected) {
            assert_eq!(actual.template, expected["template"].as_str().unwrap());
            assert_eq!(actual.constant, expected["constant"].as_bool().unwrap());
            let position: [f32; 3] = serde_json::from_value(expected["position"].clone()).unwrap();
            assert_eq!(
                actual.position.map(f32::to_bits),
                position.map(f32::to_bits),
                "kind{kind} {actual:?}"
            );
            let rotation: [f32; 4] = serde_json::from_value(expected["rotation"].clone()).unwrap();
            for (&a, &b) in actual.rotation.iter().zip(&rotation) {
                let error = (a - b).abs();
                assert!(
                    error < 0.000001,
                    "rotation kind{kind}: {actual:?} {rotation:?}"
                );
                maximum_rotation_error = maximum_rotation_error.max(error);
            }
            assert_eq!(expected["duration"], 2.);
            count += 1;
        }
    }
    assert_eq!(r["groups"].as_array().unwrap().len(), 116);
    assert_eq!(count, 153);
    std::fs::write(sc_core::test_fixtures::workspace_path("validation/natural-spawn-groups-source.json"),serde_json::to_vec_pretty(&serde_json::json!({"groups":116,"created":count,"template_position_constant_and_random_exact":true,"maximum_rotation_absolute_error":maximum_rotation_error,"original_component_loads_and_entity_added_events":true,"full_original_ai_or_render_claimed":false})).unwrap()).unwrap();
}

#[test]
fn extra_spawn_validates_ranges_and_allows_ground_below_canopy() {
    let rule = ExtraSpawn {
        weight: 10.,
        temperature: [0, 15],
        humidity: [4, 9],
        ground: vec![8, 1023],
    };
    rule.validate("test").unwrap();
    let mut invalid = rule.clone();
    for weight in [0., -1., 10.1, f32::NAN, f32::INFINITY] {
        invalid.weight = weight;
        assert!(invalid.validate("test").is_err());
    }
    for bounds in [[-1, 1], [9, 8], [0, 16]] {
        let mut invalid = rule.clone();
        invalid.temperature = bounds;
        assert!(invalid.validate("test").is_err());
        invalid.temperature = rule.temperature;
        invalid.humidity = bounds;
        assert!(invalid.validate("test").is_err());
    }
    for ground in [vec![], vec![8, 1024]] {
        let mut invalid = rule.clone();
        invalid.ground = ground;
        assert!(invalid.validate("test").is_err());
    }
    let h = Habitat {
        shore: 21.,
        sky: 1.,
        temperature: 15,
        humidity: 4,
        y: 125,
        top: 131,
        under: 8,
        light: 13,
    };
    assert_eq!(rule.suitable(h), 10.);
    for bad in [
        Habitat { shore: 20., ..h },
        Habitat { humidity: 10, ..h },
        Habitat { under: 7, ..h },
    ] {
        assert_eq!(rule.suitable(bad), 0.);
    }
}
