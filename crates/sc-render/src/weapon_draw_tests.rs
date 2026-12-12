use super::*;
use serde_json::Value;
fn f(v: &Value) -> f32 {
    v.as_f64().unwrap() as f32
}
#[test]
fn item_processing_draw_states_match_every_original_queued_vertex() {
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("../../../tests/fixtures/weapon-draw24/reference.json.gz")[..],
    )
    .read_to_end(&mut raw)
    .unwrap();
    let source: Value = serde_json::from_slice(&raw).unwrap();
    let draws = source["draws"].as_array().unwrap();
    assert_eq!(draws.len(), 175);
    assert_eq!(data().unwrap().models.len(), 1596);
    let mut vertices = 0;
    let mut captures = 0;
    for draw in draws {
        let value = draw["value"].as_u64().unwrap() as u32;
        let model = model(value).unwrap();
        assert_eq!(model.value, value);
        assert!(
            std::ptr::eq(
                model,
                super::model(value | (37 << 22) | (3 << 30) | 0x3c00).unwrap()
            ),
            "wear/light/unused bits must preserve the actual weapon view"
        );
        for (key, actual) in [
            ("icon_scale", model.icon_scale),
            ("first_person_scale", model.first_person_scale),
        ] {
            assert_eq!(actual.to_bits(), f(&draw[key]).to_bits());
        }
        for (key, actual) in [
            ("icon_view", model.icon_view),
            ("icon_offset", model.icon_offset),
            ("first_person_rotation", model.first_person_rotation),
            ("first_person_offset", model.first_person_offset),
        ] {
            for (i, scalar) in actual.iter().enumerate() {
                assert_eq!(scalar.to_bits(), f(&draw[key][i]).to_bits());
            }
        }
        for (index, key) in ["ui", "first", "third", "world", "world_turned", "projected"]
            .into_iter()
            .enumerate()
        {
            let expected = &draw[key][0];
            let geometry = match index {
                0 => model.geometry(Mode::Ui),
                1 => model.geometry(Mode::First),
                2 => model.geometry(Mode::Third),
                3 => model.geometry(Mode::World),
                5 => model.projected(),
                _ => &model.geometries[model.geometry[index]],
            };
            assert_eq!(geometry.texture, expected["texture"].as_str().unwrap());
            let rows = expected["vertices"].as_array().unwrap();
            assert_eq!(rows.len(), geometry.vertices.len());
            for (a, b) in geometry.vertices.iter().zip(rows) {
                for (i, v) in a.position.iter().chain(a.uv.iter()).enumerate() {
                    assert_eq!(v.to_bits(), f(&b[i]).to_bits(), "{value} {key} float {i}");
                }
                for (i, v) in a.color.iter().enumerate() {
                    assert_eq!(u64::from(*v), b[i + 5].as_u64().unwrap());
                }
                vertices += 1;
            }
            assert_eq!(
                geometry.indices,
                expected["indices"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_u64().unwrap() as u32)
                    .collect::<Vec<_>>()
            );
            captures += 1;
        }
    }
    assert_eq!(captures, 1050);
    assert!(vertices > 90_000);
}

#[test]
fn item_processing_weapon_states_keep_a_stable_localization_identity() {
    for locale in ["en-US", "zh-CN"] {
        let text = sc_i18n::i18n::I18n::new(Some(locale), None).unwrap();
        for model in weapon_data().unwrap().models.iter() {
            assert_eq!(
                text.item_name(model.value, "missing"),
                text.item_name(model.value & 1023, "missing")
            );
        }
    }
}
