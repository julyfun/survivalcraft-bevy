//! Food spoilage, eating and nutrition rules. The caller owns inventory removal and
//! dispatches sound, messages and sickness effects; no device or UI state enters.
use crate::{inventory::Slot, metabolism};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

pub const PUMPKIN_ROT_PERIOD: u32 = 80;

/// Minutes between spoilage steps. The packed damage field holds the current step.
pub fn rot_period(value: u32) -> u32 {
    match value & 1023 {
        161 => 20,
        77 | 88 | 176 => 30,
        110 | 251 => 80,
        131 if value >> 14 & 8 != 0 => PUMPKIN_ROT_PERIOD,
        118 if properties(value).is_some_and(|egg| egg.nutrition > 0.) => 120,
        239..=242 | 247 => 120,
        78 | 89 | 162 => 150,
        177 => 200,
        _ => 0,
    }
}

/// Count multiples of the period in the half-open range, including step zero.
/// A scan can spoil an item, but the replacement starts aging on the next scan.
pub fn advance_rot(value: u32, steps: &std::ops::Range<u64>) -> u32 {
    let period = u64::from(rot_period(value));
    if period == 0 || steps.is_empty() {
        return value;
    }
    let hits = steps.end.div_ceil(period) - steps.start.div_ceil(period);
    if hits == 0 {
        return value;
    }
    crate::item_damage::damage_with_limit(value, hits.min(2) as u32, 1)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Properties {
    pub nutrition: f32,
    pub sickness: f32,
    pub bucket: bool,
}
#[derive(Deserialize)]
struct Row {
    value: u32,
    nutrition: f32,
    sickness: f32,
    #[serde(default)]
    food_bucket: bool,
}
#[derive(Deserialize)]
struct Data {
    blocks: Vec<Row>,
    eggs: Vec<Row>,
}
fn data() -> Result<&'static Data, &'static String> {
    static DATA: OnceLock<Result<Data, String>> = OnceLock::new();
    DATA.get_or_init(|| {
        let data: Data = serde_json::from_slice(include_bytes!("../../../data/food24.json"))
            .map_err(|error| format!("Cannot load food properties: {error}"))?;
        if data.blocks.is_empty()
            || data
                .blocks
                .iter()
                .enumerate()
                .any(|(id, row)| row.value as usize != id)
        {
            return Err("Food properties have an invalid block index".into());
        }
        Ok(data)
    })
    .as_ref()
}

pub fn validate_metadata() -> Result<(), String> {
    data().map(|_| ()).map_err(String::clone)
}

pub fn properties(value: u32) -> Option<Properties> {
    let data = data().ok()?;
    let id = value & 1023;
    let packed = value >> 14;
    let row = if id == 118 {
        data.eggs
            .get((((packed >> 4) & 4095) * 2 + (packed & 1)) as usize)?
    } else {
        data.blocks.get(id as usize).or(data.blocks.first())?
    };
    debug_assert!(id >= 300 || id == 118 || row.value == id);
    Some(Properties {
        nutrition: if matches!(id, 131 | 244) && packed & 7 != 0 {
            0.
        } else {
            row.nutrition
        },
        sickness: row.sickness,
        bucket: row.food_bucket,
    })
}

/// Stable semantic reasons; presentation chooses the language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Notice {
    TooSick,
    Full,
    VeryRisky,
    Risky,
    OverSatiated,
    Repeated,
    WellFed,
    Good,
}
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    pub accepted: bool,
    pub pitch: Option<f32>,
    pub notice: Option<Notice>,
    pub nausea: bool,
    pub start_sickness: bool,
}
pub fn eat(state: &mut metabolism::State, food: &mut f32, value: u32, sick: bool) -> Outcome {
    let Some(p) = properties(value).filter(|p| p.nutrition > 0.) else {
        return Outcome::default();
    };
    if sick && p.sickness > 0. {
        return Outcome {
            notice: Some(Notice::TooSick),
            ..Default::default()
        };
    }
    if *food >= 0.98 {
        return Outcome {
            notice: Some(Notice::Full),
            ..Default::default()
        };
    }
    let pitch = -0.2 + (0.2 - -0.2) * state.random.unit();
    let nutrition = if sick {
        p.nutrition * 0.75
    } else {
        p.nutrition
    };
    *food = (*food + nutrition).clamp(0., 1.);
    let satiation = state.satiation.entry((value & 1023) as u16).or_default();
    *satiation += nutrition.max(0.5);
    let notice = if sick {
        None
    } else if p.sickness >= 0.5 {
        Some(Notice::VeryRisky)
    } else if p.sickness > 0. {
        Some(Notice::Risky)
    } else if *satiation > 2.5 {
        Some(Notice::OverSatiated)
    } else if *satiation > 2. {
        Some(Notice::Repeated)
    } else if *food > 0.85 {
        Some(Notice::WellFed)
    } else {
        Some(Notice::Good)
    };
    // Bool always advances the original stream, even at probability zero.
    let start_sickness = state.random.unit() < p.sickness || *satiation > 3.5;
    Outcome {
        accepted: true,
        pitch: Some(pitch),
        notice,
        nausea: sick,
        start_sickness,
    }
}

/// Clothing slot processing: a bucket return cannot replace a partial
/// stack, so whole-stack processing returns the removed source before eating.
pub fn process(
    state: &mut metabolism::State,
    food: &mut f32,
    value: u32,
    offered: u32,
    removed: u32,
    sick: bool,
) -> (Slot, Outcome) {
    if removed != 1 {
        return (Slot::default(), Outcome::default());
    }
    let Some(p) = properties(value).filter(|p| p.nutrition > 0.) else {
        return (Slot::default(), Outcome::default());
    };
    let mut result = if p.bucket {
        Slot {
            value: 90 | (crate::item_damage::without_wear(value) & !16383),
            count: 1,
        }
    } else {
        Slot::default()
    };
    let original = Slot {
        value,
        count: removed,
    };
    if offered > 1 && result.count > 0 && result.value != value {
        return (original, Outcome::default());
    }
    let outcome = eat(state, food, value, sick);
    if !outcome.accepted {
        result = original;
    }
    (result, outcome)
}

#[test]
fn rot_preserves_variants_and_stops_at_one_replacement_per_scan() {
    let pumpkin = 131 | (11 << 14);
    let egg = crate::eggs::laid_value(1);
    for (fresh, spoiled, period) in [
        (161, 241, 20),
        (88, 240, 30),
        (176, 247, 30),
        (110, 245, 80),
        (251, 252, 80),
        (egg, 246, 120),
        (78, 239, 150),
        (177, 242, 200),
        (pumpkin, 244 | (11 << 14), 80),
    ] {
        let stale = advance_rot(fresh, &(0..1));
        assert_eq!(crate::item_damage::get(stale), 1);
        assert_eq!(crate::item_damage::without_wear(stale), fresh);
        assert_eq!(advance_rot(stale, &(1..period)), stale);
        assert_eq!(advance_rot(stale, &(period..period + 1)), spoiled);
        assert_eq!(advance_rot(fresh, &(0..1000)), spoiled);
    }
    for stable in [131, 244, 245, 246, 252, crate::eggs::laid_value(40)] {
        assert_eq!(rot_period(stable), 0);
    }
    for rotten in [239, 240, 241, 242, 247] {
        assert_eq!(advance_rot(rotten, &(1..241)), 168 | (2 << 14));
    }
}

#[test]
fn drinking_aged_milk_returns_a_clean_bucket() {
    let mut hunger = 0.2;
    let mut state = metabolism::State::new(hunger, 0, 1.);
    let milk = crate::item_damage::set(110, 1);
    let (slot, result) = process(&mut state, &mut hunger, milk, 1, 1, false);
    assert!(result.accepted);
    assert_eq!(
        slot,
        Slot {
            value: 90,
            count: 1
        }
    );
}
