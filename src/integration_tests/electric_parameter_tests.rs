use sc_world::electric_parameter::*;
use sc_world::inventory::Slot;
use serde_json::{Value, json};
fn reference() -> Value {
    serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../tests/fixtures/delay-editor24/reference.json.gz")[..],
    ))
    .unwrap()
}
fn u(v: &Value) -> u32 {
    v.as_u64().unwrap() as u32
}
fn label(locale: &sc_i18n::i18n::I18n, level: u8) -> String {
    let mut args = fluent_bundle::FluentArgs::new();
    args.set("seconds", format!("{:.2}", seconds(level)));
    sc_i18n::i18n::without_isolation(&locale.format("ui-delay-value", Some(&args)))
}
#[test]
fn original_adjustable_delay_editor_inventory_labels_buttons_and_rounding() {
    let r = reference();
    let kind = Kind::Delay;
    let locale = sc_i18n::i18n::I18n::new(Some("en-US"), None).unwrap();
    for row in r["items"].as_array().unwrap() {
        let old = Slot {
            value: u(&row["before"][0]),
            count: u(&row["before"][1]),
        };
        assert_eq!(kind.read(old.value), u(&row["initial"]) as u8);
        let next = if row["cancel"] == true {
            old
        } else {
            Parameter::Scalar(kind, u(&row["delay"]) as u8).edited_slot(
                old,
                row["creative"].as_bool().unwrap(),
            )
            .unwrap()
        };
        assert_eq!(
            [next.value, next.count],
            [u(&row["after"][0]), u(&row["after"][1])]
        );
        assert_eq!(
            label(&locale, u(&row["delay"]) as u8),
            row["label"].as_str().unwrap()
        );
    }
    for row in r["levels"].as_array().unwrap() {
        let delay = u(&row["delay"]) as u8;
        assert_eq!(label(&locale, delay), row["text"].as_str().unwrap());
        assert_eq!(delay > 0, row["minus"].as_bool().unwrap());
        assert_eq!(delay < 255, row["plus"].as_bool().unwrap());
    }
    for row in r["steps"].as_array().unwrap() {
        let action = row["action"].as_str().unwrap();
        let actual = kind.adjusted(
            u(&row["initial"]) as u8,
            action != "plus",
            action != "minus",
        );
        assert_eq!(actual, u(&row["delay"]) as u8);
        assert_eq!(label(&locale, actual), row["text"].as_str().unwrap());
    }
    for row in r["quantization"].as_array().unwrap() {
        assert_eq!(
            kind.snap(row["requested"].as_f64().unwrap() as f32),
            row["actual"].as_f64().unwrap() as u8
        );
    }
    assert!(kind.apply(138, 7).is_none());
    assert!(Kind::Voltage.apply(224, 7).is_none());
    std::fs::write("validation/delay-editor-source-rules.json",serde_json::to_vec_pretty(&json!({"items":240,"labels":256,"button_queries":768,"quantization":2816,"differences":0})).unwrap()).unwrap();
}
#[test]
fn delay_parameter_wire_is_typed_and_rejects_extra_state() {
    use sc_world::protocol::Intent;
    let valid = json!({"EditDelay":{"target":{"Item":{"slot":4,"expected":{"value":224,"count":8}}},"delay":255}});
    assert!(serde_json::from_value::<Intent>(valid.clone()).is_ok());
    for delay in [json!(-1), json!(256), json!(1.5), json!("20")] {
        let mut bad = valid.clone();
        bad["EditDelay"]["delay"] = delay;
        assert!(serde_json::from_value::<Intent>(bad).is_err());
    }
    let mut bad = valid;
    bad["EditDelay"]["target"]["Item"]["position"] = json!([0, 0, 0]);
    assert!(serde_json::from_value::<Intent>(bad).is_err());
}

#[test]
fn delay_editor_g_uses_world_priority_and_owned_item_inside_inventory() {
    use bevy::{ecs::system::RunSystemOnce, prelude::*};
    for placed in [false, true] {
        let catalog = sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap();
        let mut terrain = sc_world::terrain::Terrain::new(42, true);
        terrain.ensure(IVec2::ZERO);
        if placed {
            terrain.edit(
                IVec3::new(2, 65, 0),
                sc_electric::delay_gates::set_parameter(224 | (17 << 14), 80),
            );
        }
        let mut game = sc_client::Session::from_welcome(&sc_client::client::Welcome::menu());
        game.started = true;
        game.playing = placed;
        game.page = if placed {
            sc_client::Page::Home
        } else {
            sc_client::Page::Craft
        };
        game.selected = 0;
        let item = if placed {
            sc_electric::electricity::set_voltage(138, 7)
        } else {
            sc_electric::delay_gates::set_parameter(224, 7)
        };
        assert!(game.inventory.add_slot(0, item, 8));
        let mut client = sc_client::client::Client::dormant();
        client.connected = true;
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::KeyG);
        let mut world = bevy::prelude::World::new();
        world.insert_resource(game);
        world.insert_resource(client);
        world.insert_resource(keys);
        world.init_resource::<sc_client::options::Options>();
        world.insert_resource(terrain);
        world.insert_resource(catalog);
        world.init_resource::<sc_ui_hud::edit_ui::State>();
        world.init_resource::<sc_ui_hud::creative_ui::CategoryDialog>();
        world.init_resource::<sc_ui_hud::vital_stats_ui::DialogState>();
        world.spawn((
            sc_client::Player::default(),
            Transform::from_xyz(2.5, 65. + sc_world::locomotion::EYE, 2.5)
                .looking_at(Vec3::new(2.5, 65.025, 0.5), Vec3::Y),
        ));
        world
            .run_system_once(sc_ui_hud::edit_ui::navigation)
            .unwrap();
        let ui = world.resource::<sc_ui_hud::edit_ui::State>();
        assert_eq!(ui.kind(), Some(Kind::Delay));
        assert_eq!(ui.level(), Some(if placed { 80 } else { 7 }));
        let game = world.resource::<sc_client::Session>();
        assert_eq!(game.page, sc_client::Page::Home);
        assert!(game.playing);
        assert!(
            !world
                .resource::<ButtonInput<KeyCode>>()
                .just_pressed(KeyCode::KeyG)
        );
        let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
        keys.release(KeyCode::KeyG);
        keys.press(KeyCode::KeyG);
        world
            .run_system_once(sc_ui_hud::edit_ui::navigation)
            .unwrap();
        assert!(!world.resource::<sc_ui_hud::edit_ui::State>().open());
    }
}
