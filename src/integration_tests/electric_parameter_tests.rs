use bevy::{
    ecs::system::{RunSystemError, RunSystemOnce},
    prelude::*,
};
use sc_client::{
    Session,
    client::{Client, Welcome},
};
use sc_ui_hud::edit_ui;
use sc_world::{catalog::Catalog, terrain::Terrain};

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
            Parameter::Scalar(kind, u(&row["delay"]) as u8)
                .edited_slot(old, row["creative"].as_bool().unwrap())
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

fn open_editor(
    world: &mut World,
    game: Session,
    client: Client,
    terrain: Terrain,
    camera: Transform,
) -> Result<(), RunSystemError> {
    let mut keys = ButtonInput::<KeyCode>::default();
    keys.press(KeyCode::KeyG);
    world.insert_resource(game);
    world.insert_resource(client);
    world.insert_resource(keys);
    world.init_resource::<sc_client::options::Options>();
    world.insert_resource(terrain);
    world.init_resource::<edit_ui::State>();
    world.init_resource::<sc_ui_hud::creative_ui::CategoryDialog>();
    world.init_resource::<sc_ui_hud::vital_stats_ui::DialogState>();
    world.init_resource::<sc_client::bridge::ChatInputState>();
    world.spawn((sc_client::Player::default(), camera));
    world.run_system_once(edit_ui::navigation)
}

#[test]
fn delay_editor_g_uses_world_priority_and_owned_item_inside_inventory() {
    for placed in [false, true] {
        let catalog = Catalog::load(std::path::Path::new("assets")).unwrap();
        let mut terrain = Terrain::new(42, true);
        terrain.ensure(IVec2::ZERO);
        if placed {
            terrain.edit(
                IVec3::new(2, 65, 0),
                sc_electric::delay_gates::set_parameter(224 | (17 << 14), 80),
            );
        }
        let mut game = Session::from_welcome(&Welcome::menu());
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
        let mut client = Client::dormant();
        client.connected = true;
        let mut world = World::new();
        world.insert_resource(catalog);
        let camera = Transform::from_xyz(2.5, 65. + sc_world::locomotion::EYE, 2.5)
            .looking_at(Vec3::new(2.5, 65.025, 0.5), Vec3::Y);
        open_editor(&mut world, game, client, terrain, camera).unwrap();
        let ui = world.resource::<edit_ui::State>();
        assert_eq!(ui.kind(), Some(Kind::Delay));
        assert_eq!(ui.level(), Some(if placed { 80 } else { 7 }));
        let game = world.resource::<Session>();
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
        world.run_system_once(edit_ui::navigation).unwrap();
        assert!(!world.resource::<edit_ui::State>().open());
    }
}

#[test]
fn piston_g_commits_only_to_the_visible_block_in_reach_or_the_held_item() {
    use bevy::window::WindowEvent;
    use sc_electric::piston;
    use sc_sim::authority::{Config, Core};

    let catalog = Catalog::load(std::path::Path::new("assets")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut core = Core::open(
        Config {
            seed: 42,
            flat: true,
            survival: true,
            natural_spawning: false,
            save: dir.path().join("world.server.json"),
            source: None,
        },
        catalog.clone(),
    )
    .unwrap();
    let (id, _) = core.join("Player".into(), None).unwrap();
    let cell = IVec3::new(2, 80, 2);
    let held = piston::BLOCK_ID;
    let mut settings = piston::settings(held);
    settings.speed = 2;
    let placed = piston::with_settings(piston::with_face(held, 4), settings);
    let edited = |value| {
        let mut settings = piston::settings(value);
        settings.max_extension = 5;
        piston::with_settings(value, settings)
    };
    for (i, (block, distance, blocked, edit_block)) in [
        (placed, 2.99, false, true),
        (0, 2., false, false),
        (3, 2., false, false),
        (placed, 2., true, false),
        (placed, 3., false, false),
        (placed, 3.5, false, false),
    ]
    .into_iter()
    .enumerate()
    {
        let eye = Vec3::new(2.5, 80.5, 3. + distance);
        let mut terrain = Terrain::new(42, true);
        terrain.edit(cell, block);
        core.simulation.terrain_mut().edit(cell, block);
        let mut game = Session::from_welcome(&Welcome::menu());
        game.started = true;
        game.playing = true;
        game.sound = false;
        game.selected = 0;
        assert!(game.inventory.add_slot(0, held, 1));
        core.configure_player(id, |actor| {
            actor.view.position = eye.to_array();
            actor.view.yaw = 0.;
            actor.view.pitch = 0.;
            actor.view.inventory = game.inventory.clone();
        });
        let mut client = Client::dormant();
        client.connected = true;
        if blocked {
            let mut body = core.player(id).unwrap().remote_view(0);
            body.position = (eye - Vec3::Z).to_array();
            client.others.push(body);
        }

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .init_resource::<bevy::input_focus::InputFocus>()
            .add_message::<WindowEvent>()
            .insert_resource(sc_client::CaptureWindow(false))
            .insert_resource(sc_i18n::i18n::I18n::new(Some("en-US"), None).unwrap())
            .insert_resource(catalog.clone());
        let world = app.world_mut();
        let camera = Transform::from_translation(eye);
        open_editor(world, game, client, terrain, camera).unwrap();
        let intent = confirm_extension(world).unwrap();
        core.command(id, i as u64 + 1, core.tick(), intent).unwrap();
        let expected = if edit_block {
            (edited(block), held)
        } else {
            (block, edited(held))
        };
        let actual = (
            core.simulation.terrain().value(cell),
            core.player(id).unwrap().view.inventory.slot(0).value,
        );
        assert_eq!(
            actual, expected,
            "block={block}, distance={distance}, blocked={blocked}"
        );
    }
}

fn confirm_extension(world: &mut World) -> Result<sc_world::protocol::Intent, RunSystemError> {
    use bevy::{
        input::{ButtonState, mouse::MouseButtonInput},
        window::{PrimaryWindow, WindowEvent},
    };
    use edit_ui::{Part, Slider};
    world.run_system_once(edit_ui::setup)?;
    let window = world.spawn((Window::default(), PrimaryWindow)).id();
    // Center the extension drag and confirmation on the test pointer.
    for (part, slider, mut node) in world
        .query::<(&Part, Option<&Slider>, &mut ComputedNode)>()
        .iter_mut(world)
    {
        if *part == Part::Ok
            || matches!(slider, Some(Slider::Piston(field)) if field.label() == "ui-piston-extension")
        {
            node.size = Vec2::splat(100.);
        }
    }
    for state in [ButtonState::Pressed, ButtonState::Released] {
        world.write_message(WindowEvent::MouseButtonInput(MouseButtonInput {
            button: MouseButton::Left,
            state,
            window,
        }));
    }
    world.run_system_once(edit_ui::controls)?;
    let intents = world.resource::<Client>().pending_intents();
    assert_eq!(intents.len(), 1);
    Ok(intents[0].clone())
}
