//! Actual original widget and queue evidence. Source UI is not yet live here.
use crate::{
    creature_behavior_parity::compare,
    level::{self, Inputs},
    level_details::{self, Kind, Reason},
};
use bevy::math::Vec2;
use serde_json::{Value, json};
use std::io::Read;
fn source() -> Value {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        include_bytes!("../tests/fixtures/vital-stats24/reference.json.gz").as_slice(),
    )
    .read_to_string(&mut raw)
    .unwrap();
    serde_json::from_str(&raw).unwrap()
}
fn number(v: &Value, key: &str) -> f32 {
    v[key].as_f64().unwrap() as f32
}
fn inputs(v: &Value) -> Inputs {
    let d = v["diseases"].as_u64().unwrap_or(0);
    Inputs {
        female: v["female"].as_bool().unwrap(),
        level: number(v, "level"),
        stamina: number(v, "stamina"),
        mode: v["mode"].as_u64().unwrap() as u8,
        sick: d & 1 != 0,
        puking: d & 2 != 0,
        flu: d & 4 != 0,
        coughing: d & 8 != 0,
        ..Default::default()
    }
}
// Original Single custom numeric format uses seven significant decimal digits
// and rounds decimal halves away from zero, unlike Rust's fixed formatter.
fn fixed(v: f32, decimals: usize) -> String {
    if v.is_infinite() {
        return "Infinity".into();
    }
    let scientific = format!("{v:.6e}");
    let (mantissa, exponent) = scientific.split_once('e').unwrap();
    let mut digits: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).collect();
    let mut point = exponent.parse::<i32>().unwrap() + 1;
    if point <= 0 {
        digits.splice(0..0, std::iter::repeat_n(b'0', (1 - point) as usize));
        point = 1;
    }
    let keep = point as usize + decimals;
    digits.resize(digits.len().max(keep + 1), b'0');
    let round_up = digits[keep] >= b'5';
    digits.truncate(keep);
    if round_up {
        let mut carry = true;
        for d in digits.iter_mut().rev() {
            if *d == b'9' {
                *d = b'0';
            } else {
                *d += 1;
                carry = false;
                break;
            }
        }
        if carry {
            digits.insert(0, b'1');
            point += 1;
        }
    }
    if decimals > 0 {
        digits.insert(point as usize, b'.');
    }
    if mantissa.starts_with('-') {
        digits.insert(0, b'-');
    }
    String::from_utf8(digits).unwrap()
}
fn description(r: &Reason) -> String {
    match *r {
        Reason::Class(female) => if female { "Female" } else { "Male" }.into(),
        Reason::Level(level) => format!("Level {}", fixed(level, 0)),
        Reason::Stamina(percent) => format!("{}% Stamina", fixed(percent, 0)),
        Reason::Sickness(v) => if v { "Sickness" } else { "No Sickness" }.into(),
        Reason::Vomiting(v) => if v { "Vomiting" } else { "Not Vomiting" }.into(),
        Reason::Flu(v) => if v { "Flu" } else { "No Flu" }.into(),
        Reason::Coughing(v) => if v { "Coughing" } else { "Not Coughing" }.into(),
        Reason::Mode(mode) => format!(
            "{} Mode",
            [
                "Creative",
                "Harmless",
                "Survival",
                "Challenging",
                "Cruel",
                "Adventure"
            ][mode as usize]
        ),
        Reason::Clothing(value) => crate::clothing::garment(value).unwrap().name.clone(),
    }
}
fn detail(i: Inputs, clothes: &[u32], kind: Kind) -> Value {
    let d = level_details::calculate(i, clothes, kind);
    json!({"total":d.total,"rows":d.rows.iter().map(|r|json!({"description":description(&r.reason),"value":r.value})).collect::<Vec<_>>()})
}
fn ordered(values: &Value) -> Vec<u32> {
    let mut values: Vec<_> = values
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap() as u32)
        .collect();
    values.sort_by_key(|&v| crate::clothing::garment(v).unwrap().slot);
    values
}
fn write(name: &str, report: &Value) {
    crate::save::write_bytes_atomic(
        std::path::Path::new(name),
        serde_json::to_string_pretty(report).unwrap().as_bytes(),
    )
    .unwrap();
}
#[test]
fn original_widget_values_ordered_factors_and_factor_dialog_text() {
    let s = source();
    let mut diffs = Vec::new();
    let mut max = 0.;
    for (n, c) in s["cases"].as_array().unwrap().iter().enumerate() {
        let i = inputs(c);
        let f = level::calculate(i);
        let bars = crate::vital_stats::values([
            number(c, "health"),
            i.stamina,
            number(c, "food"),
            number(c, "rest"),
            number(c, "temperature"),
            number(c, "wetness"),
            i.level,
        ]);
        for (key, v) in [
            "Health",
            "Stamina",
            "Food",
            "Sleep",
            "Temperature",
            "Wetness",
            "Experience",
        ]
        .into_iter()
        .zip(bars)
        {
            compare(
                &json!(v),
                &c["bars"][key],
                &format!("{n}.bars.{key}"),
                &mut max,
                &mut diffs,
            );
        }
        let title = format!(
            "Source Player, Level {} {}",
            fixed(i.level.floor(), 0),
            if i.female { "Female" } else { "Male" }
        );
        compare(
            &json!(title),
            &c["title"],
            &format!("{n}.title"),
            &mut max,
            &mut diffs,
        );
        for (key, v) in [
            ("Strength", f.strength),
            ("Resilience", f.resilience),
            ("Speed", f.speed),
            ("Hunger", f.hunger),
        ] {
            compare(
                &json!(format!("x {}", fixed(v, 2))),
                &c["labels"][key],
                &format!("{n}.label.{key}"),
                &mut max,
                &mut diffs,
            );
        }
        compare(
            &json!(format!("{} clo", fixed(number(c, "insulation"), 2))),
            &c["labels"]["Insulation"],
            "insulation",
            &mut max,
            &mut diffs,
        );
        for (key, kind) in [
            ("Strength", Kind::Strength),
            ("Resilience", Kind::Resilience),
            ("Speed", Kind::Speed),
            ("Hunger", Kind::Hunger),
        ] {
            compare(
                &detail(i, &[], kind),
                &c["factors"][key],
                &format!("{n}.factors.{key}"),
                &mut max,
                &mut diffs,
            );
        }
    }
    for (n, g) in s["garments"].as_array().unwrap().iter().enumerate() {
        compare(
            &json!(format!("{} clo", fixed(number(g, "insulation"), 2))),
            &g["insulation_text"],
            "garment insulation text",
            &mut max,
            &mut diffs,
        );
        compare(
            &detail(inputs(g), &ordered(&g["values"]), Kind::Speed),
            &g["speed"],
            &format!("garment{n}"),
            &mut max,
            &mut diffs,
        );
    }
    let i = inputs(&s["dialog_context"]);
    let clothes = ordered(&s["dialog_context"]["clothes"]);
    for dialog in s["dialogs"].as_array().unwrap() {
        let kind = match dialog["link"].as_str().unwrap() {
            "Strength" => Kind::Strength,
            "Resilience" => Kind::Resilience,
            "Speed" => Kind::Speed,
            "Hunger" => Kind::Hunger,
            _ => continue,
        };
        let d = level_details::calculate(i, &clothes, kind);
        let names = d
            .rows
            .iter()
            .map(|r| format!("{:>24}", description(&r.reason)))
            .collect::<Vec<_>>()
            .join("\n");
        let values = d
            .rows
            .iter()
            .map(|r| format!("x {}", fixed(r.value, 2)))
            .collect::<Vec<_>>()
            .join("\n");
        for (field, text) in [
            ("namesWidget", names),
            ("valuesWidget", values),
            ("totalNameWidget", format!("{:>24}", "TOTAL")),
            ("totalValueWidget", format!("x {}", fixed(d.total, 2))),
        ] {
            compare(
                &json!(text.trim_end()),
                &dialog["texts"][field],
                field,
                &mut max,
                &mut diffs,
            );
        }
    }
    let r = json!({"widget_frames":s["cases"].as_array().unwrap().len(),"clothing_lists":s["garments"].as_array().unwrap().len(),"factor_dialog_constructors":8,"maximum_error":max,"differences":diffs});
    write("validation/vital-stats-widget-source-report.json", &r);
    assert_eq!(r["differences"], json!([]), "{r}");
}
#[test]
fn original_half_bar_draw_boundaries_uvs_positions_and_colors() {
    let s = source();
    let mut diffs = Vec::new();
    let mut max = 0.;
    let mut vertices = 0;
    let origin = |name: &str| {
        let x = s["layout"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"] == format!("{name}ValueBar"))
            .unwrap();
        Vec2::new(
            x["position"][0].as_f64().unwrap() as f32,
            x["position"][1].as_f64().unwrap() as f32,
        )
    };
    for (n, d) in s["draws"].as_array().unwrap().iter().enumerate() {
        let name = d["name"].as_str().unwrap();
        let lit = match name {
            "Health" => [160, 32, 0, 255],
            "Stamina" => [0, 128, 0, 255],
            "Food" => [112, 64, 0, 255],
            "Sleep" => [112, 112, 136, 255],
            "Temperature" => [0, 96, 255, 255],
            "Wetness" => [0, 0, 128, 255],
            "Experience" => [255, 208, 128, 255],
            _ => unreachable!(),
        };
        // Source layout varies by row; retain the measured position while
        // independently calculating every half-bar and its floating boundaries.
        let uv = [
            Vec2::new(567. / 594., 51. / 702.),
            Vec2::new(583. / 594., 83. / 702.),
        ];
        let position = origin(name);
        let quads = crate::value_bar::halves(
            number(d, "value"),
            10,
            Vec2::new(14., 28.),
            position,
            uv,
            lit,
            [48, 48, 48, 80],
        );
        let mut vs = Vec::new();
        let mut indices = Vec::new();
        for q in quads {
            let n = vs.len();
            for (p, uv) in q.position.into_iter().zip(q.uv) {
                vs.push(json!([
                    p.x, p.y, uv.x, uv.y, q.color[0], q.color[1], q.color[2], q.color[3]
                ]));
            }
            indices.extend([n, n + 1, n + 2, n + 2, n + 3, n]);
        }
        vertices += vs.len();
        compare(
            &json!(vs),
            &d["vertices"],
            &format!("draw{n}"),
            &mut max,
            &mut diffs,
        );
        compare(
            &json!(indices),
            &d["indices"],
            "indices",
            &mut max,
            &mut diffs,
        );
    }
    let r = json!({"draws":s["draws"].as_array().unwrap().len(),"vertices":vertices,"maximum_error":max,"differences":diffs});
    write("validation/vital-stats-bar-source-report.json", &r);
    assert_eq!(r["differences"], json!([]), "{r}");
}
#[test]
fn actual_original_choke_button_injury_including_creative_and_dead_players() {
    let s = source();
    let mut diffs = Vec::new();
    let mut max = 0.;
    for (n, c) in s["chokes"].as_array().unwrap().iter().enumerate() {
        let mut state = crate::health::State::default();
        let mut health = number(c, "before");
        state.injure(
            &mut health,
            0.1,
            c["invulnerable"].as_bool().unwrap(),
            true,
            "Choked",
        );
        compare(
            &json!(health),
            &c["after"],
            &format!("choke{n}"),
            &mut max,
            &mut diffs,
        );
        compare(
            &json!(state.cause),
            &c["cause"],
            "cause",
            &mut max,
            &mut diffs,
        );
    }
    let r = json!({"actual_button_updates":s["chokes"].as_array().unwrap().len(),"damage_and_cause_maximum_error":max,"differences":diffs,"full_player_statistics_port_claimed":false});
    write("validation/vital-stats-choke-source-report.json", &r);
    assert_eq!(r["differences"], json!([]), "{r}");
}
