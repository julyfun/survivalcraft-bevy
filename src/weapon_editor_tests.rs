use super::*;
use crate::weapon_presentation::{Pull, bar_color, draw_position, position_draw};
use serde_json::Value;
use std::io::Read;
fn json(bytes: &[u8]) -> Value {
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(bytes)
        .read_to_end(&mut raw)
        .unwrap();
    serde_json::from_slice(&raw).unwrap()
}
fn f(v: &Value) -> f32 {
    v.as_f64().unwrap() as f32
}
#[test]
fn weapon_editor_actual_widgets_draw_rounding_instructions_pull_traces_and_bars() {
    let source = json(include_bytes!(
        "../tests/fixtures/weapon-editor24/reference.json.gz"
    ));
    let locale = crate::i18n::I18n::new(Some("en-US"), None).unwrap();
    for row in source["instructions"].as_array().unwrap() {
        assert_eq!(
            locale.text(crate::weapon_ui::instruction_key(instruction(
                row["value"].as_u64().unwrap() as u32
            ))),
            row["text"].as_str().unwrap()
        );
    }
    for row in source["positions"].as_array().unwrap() {
        assert_eq!(
            draw_position(row["draw"].as_u64().unwrap() as u8).to_bits(),
            f(&row["position"]).to_bits()
        );
    }
    for row in source["rounds"].as_array().unwrap() {
        assert_eq!(
            position_draw(f(&row["position"])),
            row["draw"].as_u64().unwrap() as u8,
            "{row}"
        );
    }
    let mut frames = 0;
    for trace in source["traces"].as_array().unwrap() {
        let expected = trace["frames"].as_array().unwrap();
        let mut value = expected[0]["value"].as_u64().unwrap() as u32;
        let mut pull = Pull::default();
        for (i, point) in trace["points"].as_array().unwrap().iter().enumerate() {
            let text = locale.text(crate::weapon_ui::instruction_key(instruction(value)));
            let action = if point.is_null() {
                pull.release()
            } else if i == 0 {
                pull.begin(value, [f(&point[0]), f(&point[1])], 230.)
                    .then_some(CrossbowAction::Begin)
            } else {
                pull.press(f(&point[1]))
            };
            if let Some(action) = action {
                value = transition(value, action).unwrap();
            }
            let row = &expected[i + 1];
            assert_eq!(
                value,
                row["value"].as_u64().unwrap() as u32,
                "{} {i}",
                trace["name"]
            );
            assert_eq!(text, row["instruction"].as_str().unwrap());
            assert_eq!(pull.offset, row["drag_offset"].as_f64().map(|x| x as f32));
            frames += 1;
        }
    }
    assert_eq!(frames, 42);
    for row in source["bars"].as_array().unwrap() {
        let vertices = row["vertices"].as_array().unwrap();
        assert_eq!(vertices.len(), 12);
        for i in 0..3 {
            let color = bar_color(f(&row["value"]), i);
            for v in &vertices[usize::from(i) * 4..usize::from(i) * 4 + 4] {
                assert_eq!(
                    color,
                    std::array::from_fn(|k| v[4 + k].as_u64().unwrap() as u8)
                );
            }
        }
    }
    let shape = crate::inventory_skin::shapes()
        .unwrap()
        .iter()
        .find(|s| s.name == "inventory-panel")
        .unwrap();
    for panel in source["backgrounds"].as_array().unwrap() {
        let original = panel["vertices"].as_array().unwrap();
        assert_eq!(shape.vertices.len(), original.len());
        for (a, b) in shape.vertices.iter().zip(original) {
            for (k, v) in a.iter().enumerate() {
                assert_eq!(v.to_bits(), f(&b[k]).to_bits());
            }
        }
    }
}
#[test]
fn weapon_editor_custom_view_matches_original_projected_vertices() {
    let source = json(include_bytes!(
        "../tests/fixtures/weapon-editor-draw24/reference.json.gz"
    ));
    assert_eq!(source["draws"].as_array().unwrap().len(), 178);
    for draw in source["draws"].as_array().unwrap() {
        let value = draw["value"].as_u64().unwrap() as u32;
        let model = crate::draw_models::editor_model(value).unwrap();
        let actual = model.projected();
        let expected = &draw["projected"][0];
        assert_eq!(model.value, value);
        assert_eq!(actual.texture, expected["texture"].as_str().unwrap());
        let vertices = expected["vertices"].as_array().unwrap();
        assert_eq!(actual.vertices.len(), vertices.len());
        for (a, b) in actual.vertices.iter().zip(vertices) {
            for (i, v) in a.position.iter().chain(a.uv.iter()).enumerate() {
                assert_eq!(v.to_bits(), f(&b[i]).to_bits(), "{value} vertex {i}");
            }
            assert_eq!(
                a.color,
                std::array::from_fn(|i| b[5 + i].as_u64().unwrap() as u8)
            );
        }
        assert_eq!(
            actual.indices,
            expected["indices"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i.as_u64().unwrap() as u32)
                .collect::<Vec<_>>()
        );
    }
}
#[test]
fn weapon_editor_gui_schedule_initializes_with_inventory_before_gameplay_input() {
    use bevy::prelude::*;
    let mut app = App::new();
    app.add_plugins(crate::weapon_ui::WeaponUiPlugin);
    app.add_systems(
        Update,
        (
            crate::client::receive,
            crate::inventory_ui::input,
            crate::input,
            crate::client::send_input,
        )
            .chain(),
    );
    app.add_systems(
        Update,
        crate::weapon_editor_capture::drive
            .after(crate::client::receive)
            .before(crate::input)
            .before(crate::weapon_ui::navigation)
            .before(crate::inventory_ui::input),
    );
    app.add_systems(
        Update,
        crate::weapon_editor_capture::observe
            .after(crate::weapon_ui::controls)
            .after(crate::client::send_input),
    );
    let mut schedule = app
        .world_mut()
        .resource_mut::<Schedules>()
        .remove(Update)
        .unwrap();
    schedule.initialize(app.world_mut()).unwrap();
}
#[test]
fn weapon_editor_g_respects_active_item_editability_and_modal_toggle() {
    use bevy::{ecs::system::RunSystemOnce, prelude::*};
    for (value, playing, page, expected, blocked) in [
        (3, false, crate::Page::Craft, crate::Page::Craft, false),
        (191, false, crate::Page::Craft, crate::Page::Home, false),
        (191, false, crate::Page::Stats, crate::Page::Home, false),
        (191, false, crate::Page::Stats, crate::Page::Stats, true),
        (191, true, crate::Page::Home, crate::Page::Craft, false),
    ] {
        let mut world = World::new();
        let mut game = crate::Session::from_welcome(&crate::client::Welcome::menu());
        game.started = true;
        game.page = page;
        game.playing = playing;
        game.selected = 0;
        assert!(game.inventory.add_slot(0, value, 1));
        let mut client = crate::client::Client::dormant();
        client.connected = true;
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::KeyG);
        world.insert_resource(game);
        world.insert_resource(client);
        world.insert_resource(keys);
        if blocked {
            let mut dialog = crate::vital_stats_ui::DialogState::default();
            dialog.topic = Some(crate::vital_stats_ui::Field::Health);
            world.insert_resource(dialog);
        }
        world.run_system_once(crate::weapon_ui::navigation).unwrap();
        assert_eq!(world.resource::<crate::Session>().page, expected);
        if playing {
            assert_eq!(
                world.resource::<crate::Session>().weapon_edit,
                Some(Binding {
                    slot: 0,
                    contents: 191
                })
            );
        }
    }
}
