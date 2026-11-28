//! Real Eat calls and real widget processing. This replay deliberately excludes
//! the full disease update and desktop audio, which need separate integration.
use crate::{
    food,
    inventory::{Inventory, Slot},
    metabolism,
};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Deserialize, PartialEq)]
struct Message {
    text: String,
    blinking: bool,
}
#[derive(Deserialize)]
struct Snapshot {
    food: f32,
    random: u64,
    satiation: BTreeMap<u16, f32>,
    sickness: f32,
    greenout: f32,
    last_nausea: Option<f64>,
    food_items_eaten: u64,
    times_sick: u64,
    messages: Vec<Message>,
}
#[derive(Deserialize)]
struct Case {
    value: u32,
    initial: Snapshot,
    accepted: bool,
    after: Snapshot,
}
#[derive(Deserialize)]
struct Frame {
    accepted: bool,
    after: Snapshot,
}
#[derive(Deserialize)]
struct Trace {
    value: u32,
    food_before_each: f32,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
struct Processing {
    value: u32,
    count: u32,
    creative: bool,
    single: bool,
    split: bool,
    initial: Snapshot,
    accepted: bool,
    source: [u32; 2],
    after: Snapshot,
}
#[derive(Deserialize)]
struct Metadata {
    value: u32,
    nutrition: Option<f32>,
    sickness: Option<f32>,
    food_bucket: Option<bool>,
    exception: Option<String>,
}
#[derive(Deserialize)]
struct Source {
    format: String,
    assemblies: BTreeMap<String, String>,
    metadata: Vec<Metadata>,
    cases: Vec<Case>,
    traces: Vec<Trace>,
    processing: Vec<Processing>,
}
fn text(n: food::Notice) -> &'static str {
    use food::Notice::*;
    match n {
        TooSick => "You feel too sick to eat this",
        Full => "You are full, no more food!",
        VeryRisky => "It tastes horrible, no more!",
        Risky => "It tastes odd, no more",
        OverSatiated => "Eat something else, you will get sick!",
        Repeated => "You eat this too often",
        WellFed => "You have eaten well",
        Good => "Good, but you want more",
    }
}
struct Replay {
    state: metabolism::State,
    food: f32,
    sickness: f32,
    greenout: f32,
    last_nausea: Option<f64>,
    eaten: u64,
    sick_count: u64,
}
impl Replay {
    fn new(s: &Snapshot) -> Self {
        let mut state = metabolism::State::new(s.food, 42, 0.8);
        assert_eq!(state.random.state(), s.random);
        state.satiation = s.satiation.clone();
        Self {
            state,
            food: s.food,
            sickness: s.sickness,
            greenout: s.greenout,
            last_nausea: s.last_nausea,
            eaten: s.food_items_eaten,
            sick_count: s.times_sick,
        }
    }
    fn effects(&mut self, result: &food::Outcome) -> Vec<Message> {
        if result.accepted {
            self.eaten += 1;
        }
        // The fixture intentionally bounds the real nausea branch to health .05,
        // recently puked at time 0, game time 10. No delayed injury is possible.
        if result.nausea {
            self.greenout = 4. + (2. - 4.) * 0.05;
            self.last_nausea = Some(10.);
        }
        if result.start_sickness {
            if self.sickness == 0. {
                self.sick_count += 1;
            }
            self.sickness = 900.;
        }
        result
            .notice
            .map(|n| Message {
                text: text(n).into(),
                blinking: true,
            })
            .into_iter()
            .collect()
    }
    fn compare(&self, expected: &Snapshot, messages: &[Message], where_: &str) {
        assert_eq!(
            self.food.to_bits(),
            expected.food.to_bits(),
            "{where_}: food"
        );
        assert_eq!(self.state.random.state(), expected.random, "{where_}: RNG");
        assert_eq!(
            self.state.satiation, expected.satiation,
            "{where_}: satiation"
        );
        assert_eq!(
            self.sickness.to_bits(),
            expected.sickness.to_bits(),
            "{where_}: sickness"
        );
        assert_eq!(
            self.greenout.to_bits(),
            expected.greenout.to_bits(),
            "{where_}: greenout"
        );
        assert_eq!(
            self.last_nausea, expected.last_nausea,
            "{where_}: nausea time"
        );
        assert_eq!(
            self.eaten, expected.food_items_eaten,
            "{where_}: eaten stats"
        );
        assert_eq!(
            self.sick_count, expected.times_sick,
            "{where_}: sickness stats"
        );
        assert_eq!(messages, expected.messages, "{where_}: messages");
    }
}
#[test]
fn real_source_eat_and_processing_calls() {
    let source: Source =
        serde_json::from_slice(include_bytes!("../tests/fixtures/food24/eat.json")).unwrap();
    assert_eq!(source.format, "FOOD24/1");
    assert_eq!(
        source.assemblies["Survivalcraft.exe"],
        "74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71"
    );
    let mut invalid_eggs = 0;
    for row in &source.metadata {
        let actual = food::properties(row.value);
        if let Some(exception) = &row.exception {
            assert_eq!(exception, "System.ArgumentOutOfRangeException");
            assert!(actual.is_none());
            invalid_eggs += 1;
        } else {
            let actual = actual.unwrap();
            assert_eq!(
                actual.nutrition.to_bits(),
                row.nutrition.unwrap().to_bits(),
                "{} nutrition",
                row.value
            );
            assert_eq!(
                actual.sickness.to_bits(),
                row.sickness.unwrap().to_bits(),
                "{} sickness",
                row.value
            );
            assert_eq!(
                actual.bucket,
                row.food_bucket.unwrap(),
                "{} bucket",
                row.value
            );
        }
    }
    assert_eq!(invalid_eggs, 5);
    let mut count = 0;
    for (index, c) in source.cases.iter().enumerate() {
        let mut r = Replay::new(&c.initial);
        let result = food::eat(&mut r.state, &mut r.food, c.value, r.sickness > 0.);
        assert_eq!(result.accepted, c.accepted, "Eat {index}");
        let messages = r.effects(&result);
        r.compare(&c.after, &messages, &format!("Eat {index}"));
        count += 1;
    }
    for t in &source.traces {
        let initial = Snapshot {
            food: t.food_before_each,
            random: crate::noise::Random::new(42).state(),
            satiation: BTreeMap::new(),
            sickness: 0.,
            greenout: 0.,
            last_nausea: None,
            food_items_eaten: 0,
            times_sick: 0,
            messages: vec![],
        };
        let mut r = Replay::new(&initial);
        for (index, f) in t.frames.iter().enumerate() {
            r.food = t.food_before_each;
            let result = food::eat(&mut r.state, &mut r.food, t.value, r.sickness > 0.);
            assert_eq!(result.accepted, f.accepted);
            let messages = r.effects(&result);
            r.compare(&f.after, &messages, &format!("Trace {} {index}", t.value));
            count += 1;
        }
    }
    for (index, c) in source.processing.iter().enumerate() {
        let mut r = Replay::new(&c.initial);
        let mut bag = Inventory {
            creative: c.creative,
            visible: 7,
            ..Default::default()
        };
        let slot = if c.creative { 0 } else { 10 };
        bag.add_slot(slot, c.value, c.count);
        assert_eq!(bag.slot(slot).count, c.count);
        let mut outcome = food::Outcome::default();
        let accepted = if c.split {
            false
        } else {
            let offered = if c.single { c.count.min(1) } else { c.count };
            let removed = bag.remove_slot(slot, offered.min(1));
            let (returned, result) = food::process(
                &mut r.state,
                &mut r.food,
                c.value,
                offered,
                removed,
                r.sickness > 0.,
            );
            outcome = result;
            if returned != Slot::default() {
                bag.add_slot(
                    slot,
                    returned.value,
                    returned.count.min(bag.capacity(slot, returned.value)),
                );
            }
            true
        };
        assert_eq!(accepted, c.accepted, "Processing {index}");
        let actual = bag.slot(slot);
        assert_eq!(
            [actual.value, actual.count],
            c.source,
            "Processing {index}: source"
        );
        let messages = r.effects(&outcome);
        r.compare(&c.after, &messages, &format!("Processing {index}"));
        count += 1;
    }
    let report = serde_json::json!({"metadata":source.metadata.len(),"invalid_egg_metadata_rejected":invalid_eggs,"isolated_eat_calls":source.cases.len(),"sequential_eat_calls":source.traces.iter().map(|t|t.frames.len()).sum::<usize>(),"widget_processing_calls":source.processing.len(),"total_calls":count,"scalar_and_random_differences":0,"live_integration":false,"full_sickness_progression":false,"desktop_audio_playback_claimed":false});
    std::fs::write(
        "validation/food-source-report.json",
        serde_json::to_string_pretty(&report).unwrap() + "\n",
    )
    .unwrap();
}
