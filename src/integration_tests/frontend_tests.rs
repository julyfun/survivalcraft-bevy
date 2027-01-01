//! Production menu observers and keyboard adapters; no gameplay or save mutation.
use sc_ui_hud::ui::*;
use bevy::{
    prelude::*,
    ui_widgets::{Activate, Button},
};
use sc_client::{Page, Session};
use sc_i18n::i18n::I18n;

#[test]
fn world_effects_stay_visible_and_audible_across_inventory_and_pause() {
    let mut game = Session::from_welcome(&sc_client::client::Welcome::menu());
    assert!(!game.world_view_visible());
    assert_eq!(sc_client::bridge::ambient_gain(&game), 0.);
    game.resume();
    for page in [Page::Craft, Page::Stats] {
        game.page = page;
        game.playing = false;
        assert!(game.world_view_visible() && game.world_view_animating());
        game.pause_world();
        assert!(game.world_view_visible() && !game.world_view_animating());
        assert_eq!(sc_client::bridge::ambient_gain(&game), 0.5);
        game.resume_pause();
        assert_eq!(game.page, page);
    }
    game.resume();
    game.pause_world();
    assert!(game.world_view_visible() && !game.world_view_animating());
    assert_eq!(sc_client::bridge::ambient_gain(&game), 0.5);
    game.sound = false;
    assert_eq!(sc_client::bridge::ambient_gain(&game), 0.);
}
#[test]
fn frontend_loading_draw_boots_with_one_title_and_five_source_squares() {
    let directory = tempfile::tempdir().unwrap();
    let mut game = Session::from_welcome(&sc_client::client::Welcome::menu());
    game.page = Page::Loading;
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
        .init_asset::<Image>()
        .insert_resource(test_catalog())
        .insert_resource(game)
        .insert_resource(sc_ui_menu::world_menu::Browser::new(
            directory.path().into(),
            None,
        ))
        .insert_resource(sc_i18n::i18n::I18n::new(Some("en-US"), None).unwrap())
        .add_systems(Update, sc_ui_menu::world_menu::draw)
        .add_observer(sc_ui_menu::world_menu::on_menu_action);
    app.update(); // Exercise the actual deferred bundles, including ChildOf.
    let world = app.world_mut();
    assert_eq!(world.query::<&Text>().iter(world).count(), 1);
    assert_eq!(
        world
            .query::<&sc_ui_hud::value_bar_ui::Bar>()
            .iter(world)
            .count(),
        1
    );
    assert_eq!(
        world
            .query::<&sc_ui_hud::value_bar_ui::Square>()
            .iter(world)
            .count(),
        5
    );
}
#[test]
fn frontend_escape_closes_equipment_before_pausing() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = app(directory.path());
    app.world_mut()
        .resource_mut::<sc_client::client::Client>()
        .connected = true;
    {
        let mut game = app.world_mut().resource_mut::<Session>();
        game.started = true;
        game.page = Page::Craft;
        game.clothing_open = true;
    }
    escape(&mut app);
    let game = app.world().resource::<Session>();
    assert!(game.playing && !game.clothing_open);
    assert_eq!(game.page, Page::Home);
    assert!(!game.save_now);
    escape(&mut app);
    assert_eq!(app.world().resource::<Session>().page, Page::Pause);
    assert!(app.world().resource::<Session>().save_now);
    let settings = app
        .world_mut()
        .spawn((Button, Action::Settings))
        .observe(activate)
        .id();
    let resume = app
        .world_mut()
        .spawn((Button, Action::Resume))
        .observe(activate)
        .id();
    app.world_mut().trigger(Activate { entity: settings });
    assert_eq!(app.world().resource::<Session>().page, Page::Settings);
    escape(&mut app);
    assert_eq!(app.world().resource::<Session>().page, Page::Pause);
    app.world_mut().trigger(Activate { entity: resume });
    let game = app.world().resource::<Session>();
    assert_eq!(game.page, Page::Home);
    assert!(!game.clothing_open && game.playing);
}
#[test]
fn protocol_core_uses_edit_and_hud_back_before_pausing() {
    use bevy::ecs::system::RunSystemOnce;
    use sc_ui_hud::{edit_ui, survival_hud::{Panel, activate}};

    let directory = tempfile::tempdir().unwrap();
    let mut app = app(directory.path());
    let world = app.world_mut();
    let mut game = world.resource_mut::<Session>();
    game.started = true;
    game.health = 1.;
    game.resume();
    assert!(game.inventory.add_slot(0, 212, 1));
    let cell = IVec3::new(2, 65, 0);
    let mut client = world.resource_mut::<sc_client::client::Client>();
    client.connected = true;
    client
        .protocols
        .cabinets
        .push(sc_world::protocol_core::Cabinet {
            cell: cell.to_array(),
            owner: 0,
            enabled: true,
            size: [16; 3],
            village: false,
        });
    world
        .insert_resource(sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap());
    let mut terrain = sc_world::terrain::Terrain::new(42, true);
    terrain.ensure(IVec2::ZERO);
    terrain.edit(cell, sc_world::protocol_core::CABINET);
    world.insert_resource(terrain);
    world.init_resource::<sc_ui_hud::vital_stats_ui::DialogState>();
    let camera = Transform::from_xyz(2.5, 66.6, 3.5)
        .looking_at(cell.as_vec3() + Vec3::splat(0.5), Vec3::Y);
    world.spawn((sc_client::Player::default(), camera));
    world.resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyG);
    world.run_system_once(edit_ui::navigation).unwrap();
    assert_eq!(world.resource::<edit_ui::State>().external_block(), Some(cell.to_array()));
    let entity = world.spawn(Panel::Back).observe(activate).id();
    world.trigger(Activate { entity });
    world.run_system_once(edit_ui::navigation).unwrap();
    let editor = world.resource::<edit_ui::State>();
    assert!(!editor.open() && editor.blocks());
    assert!(world.resource::<Session>().playing);
}

#[test]
fn inventory_keyboard_and_hud_share_toggling_and_click_sound() {
    use sc_ui_hud::survival_hud::{Panel, activate};

    let directory = tempfile::tempdir().unwrap();
    let mut app = app(directory.path());
    app.add_plugins(AssetPlugin::default())
        .init_asset::<AudioSource>()
        .init_asset_loader::<bevy::audio::AudioLoader>();
    let world = app.world_mut();
    let mut game = world.resource_mut::<Session>();
    game.health = 1.;
    game.resume();
    let inventory = world.spawn(Panel::Inventory).observe(activate).id();
    let equipment = world.spawn(Panel::SelfView).observe(activate).id();
    let mut expected_clicks = 0;
    for (key, button, page, clothing) in [
        (Some(KeyCode::KeyE), inventory, Page::Craft, false),
        (None, equipment, Page::Craft, true),
        (Some(KeyCode::KeyE), inventory, Page::Craft, false),
        (None, inventory, Page::Home, false),
        (Some(KeyCode::KeyC), equipment, Page::Craft, true),
        (None, equipment, Page::Home, false),
    ] {
        let world = app.world_mut();
        let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
        keys.reset_all();
        if let Some(key) = key {
            keys.press(key);
        } else {
            expected_clicks += 1;
            world.trigger(Activate { entity: button });
        }
        app.update();
        let world = app.world_mut();
        let game = world.resource::<Session>();
        assert_eq!((game.page, game.clothing_open), (page, clothing));
        assert_eq!(game.playing, page == Page::Home);
        assert_eq!(
            world.query::<&frontend::MenuSound>().iter(world).count(),
            expected_clicks
        );
    }
}
#[test]
fn inventory_and_equipment_crossfade_in_both_directions() {
    use sc_ui_hud::{
        clothing_ui,
        creative_ui,
        inventory_ui,
    };
    use sc_render::clothing_view;
    use std::time::Duration;

    for survival in [true, false] {
        let directory = tempfile::tempdir().unwrap();
        let mut app = app(directory.path());
        app.add_plugins(AssetPlugin::default())
            .init_asset::<Image>()
            .init_resource::<clothing_view::Presentation>()
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                Duration::from_millis(20),
            ))
            .add_systems(Startup, (inventory_ui::setup, clothing_ui::setup))
            .add_systems(
                Update,
                (
                    creative_ui::mount,
                    creative_ui::update,
                    inventory_ui::mount,
                    clothing_ui::update,
                )
                    .chain()
                    .after(crate::input),
            )
            .add_systems(PostUpdate, panel_motion::advance);
        {
            let mut game = app.world_mut().resource_mut::<Session>();
            game.health = 1.;
            game.sound = false;
            game.survival = survival;
            game.inventory.creative = !survival;
            game.resume();
        }
        press(&mut app, KeyCode::KeyE);
        let equipment = app
            .world_mut()
            .query_filtered::<Entity, With<clothing_ui::Panel>>()
            .single(app.world())
            .unwrap();
        let opened_panel = |app: &mut App| {
            app.world_mut()
                .query::<(Entity, &panel_motion::Motion)>()
                .iter(app.world())
                .find(|(_, motion)| motion.open)
                .unwrap()
                .0
        };

        let finish_fade = |app: &mut App| {
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .reset_all();
            for _ in 0..10 {
                app.update();
            }
        };
        for key in [KeyCode::KeyC, KeyCode::KeyE] {
            finish_fade(&mut app);
            let outgoing = opened_panel(&mut app);
            press(&mut app, key);
            let incoming = opened_panel(&mut app);
            assert_ne!(outgoing, incoming);
            let world = app.world();
            assert_eq!(world.resource::<Session>().page, Page::Craft);
            assert_eq!(
                world.resource::<Session>().clothing_open,
                key == KeyCode::KeyC
            );
            for (entity, open) in [(outgoing, false), (incoming, true)] {
                let motion = world.get::<panel_motion::Motion>(entity).unwrap();
                assert_eq!(motion.open, open);
                assert!((0. ..1.).contains(&motion.progress()));
                assert_eq!(
                    world.get::<Visibility>(entity),
                    Some(&Visibility::Inherited)
                );
            }
        }
        finish_fade(&mut app);
        assert_eq!(
            app.world().get::<Visibility>(equipment),
            Some(&Visibility::Hidden)
        );
        let inventory = opened_panel(&mut app);
        assert_eq!(
            app.world()
                .get::<panel_motion::Motion>(inventory)
                .unwrap()
                .progress(),
            1.
        );
    }
}

#[test]
fn frontend_pause_leaves_notices_in_hud() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = app(directory.path());
    app.insert_resource(sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap())
        .add_systems(Update, refresh);
    let label = app.world_mut().spawn((MenuText, Text::new(""))).id();
    for locale in ["zh-CN", "en-US"] {
        app.insert_resource(I18n::new(Some(locale), None).unwrap());
        {
            let mut game = app.world_mut().resource_mut::<Session>();
            game.started = true;
            game.page = Page::Pause;
            game.notice = sc_i18n::i18n::vital_notice(
                &I18n::new(Some(locale), None).unwrap(),
                "You are panting, slow down".into(),
            );
        }
        app.update();
        app.world_mut().resource_mut::<Session>().page = Page::Home;
        app.update();
        assert_eq!(
            app.world().get::<Text>(label).unwrap().0,
            if locale == "zh-CN" {
                "你气喘吁吁，慢一点"
            } else {
                "You are panting, slow down"
            }
        );
    }
}
#[test]
fn frontend_save_quit_requests_home_while_loading_cancel_keeps_library_destination() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = app(directory.path());
    {
        let mut game = app.world_mut().resource_mut::<Session>();
        game.started = true;
        game.page = Page::Pause;
    }
    let button = app
        .world_mut()
        .spawn((Button, Action::Leave))
        .observe(activate)
        .id();
    app.world_mut().trigger(Activate { entity: button });
    app.world_mut().flush();
    assert!(matches!(
        app.world().resource::<sc_ui_menu::world_menu::Browser>().request,
        Some(sc_ui_menu::world_menu::Request::QuitToHome)
    ));
}
#[test]
fn frontend_actual_world_row_contains_size_unit_and_date() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new();
    let mut game = Session::from_welcome(&sc_client::client::Welcome::menu());
    game.page = Page::Worlds;
    let mut browser = sc_ui_menu::world_menu::Browser::new(dir.path().into(), None);
    browser.entries.push(sc_server::world_library::Entry {
        world_id: [0; 16],
        path: dir.path().join("world.server.json"),
        name: "Row fixture".into(),
        mode: sc_world::world_rules::Mode::Survival,
        join_access: sc_world::server_management::JoinAccess::Allowed,
        max_players: sc_world::server_management::DEFAULT_MAX_ONLINE_PLAYERS,
        saved: std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_599_387_200),
        bytes: 1536,
        has_owner: false,
        error: None,
    });
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
        .init_asset::<Image>()
        .insert_resource(test_catalog())
        .insert_resource(game)
        .insert_resource(browser)
        .insert_resource(sc_i18n::i18n::I18n::new(Some("en-US"), None).unwrap())
        .add_systems(Update, sc_ui_menu::world_menu::draw)
        .add_observer(sc_ui_menu::world_menu::on_menu_action);
    app.update();
    let world = app.world_mut();
    let texts: Vec<_> = world
        .query::<&Text>()
        .iter(world)
        .map(|text| sc_i18n::i18n::without_isolation(&text.0))
        .collect();
    assert!(
        texts.iter().any(|text| text.contains("2KB") && text.contains("2020")),
        "{texts:?}"
    );
}
#[test]
fn frontend_actual_startup_builds_both_roots_without_duplicate_components() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
        .init_asset::<Image>()
        .add_systems(Startup, setup);
    app.update();
    let world = app.world_mut();
    assert_eq!(
        world
            .query_filtered::<Entity, With<Menu>>()
            .iter(world)
            .count(),
        1
    );
    assert_eq!(
        world
            .query_filtered::<Entity, With<PauseMenu>>()
            .iter(world)
            .count(),
        0
    );
    assert_eq!(
        world
            .query_filtered::<Entity, With<Hud>>()
            .iter(world)
            .count(),
        0
    );
    app.add_systems(Update, (setup_world, sc_render::health_view::setup));
    app.update();
    let world = app.world_mut();
    assert_eq!(
        world
            .query_filtered::<Entity, With<Menu>>()
            .iter(world)
            .count(),
        2
    );
    assert_eq!(
        world
            .query_filtered::<Entity, With<PauseMenu>>()
            .iter(world)
            .count(),
        1
    );
    assert_eq!(
        world
            .query_filtered::<Entity, With<Hud>>()
            .iter(world)
            .count(),
        1
    );
}
#[test]
fn frontend_escape_returns_through_world_pages_without_quitting_home() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = app(directory.path());
    app.init_resource::<bevy::input_focus::InputFocus>()
        .add_systems(Update, sc_ui_menu::world_menu::refresh.before(navigation));
    app.world_mut().resource_mut::<Session>().page = Page::NewWorld;
    escape(&mut app);
    assert_eq!(app.world().resource::<Session>().page, Page::Worlds);
    assert!(app.world().resource::<Messages<AppExit>>().is_empty());
    escape(&mut app);
    assert_eq!(app.world().resource::<Session>().page, Page::Home);
    assert!(app.world().resource::<Messages<AppExit>>().is_empty());
    escape(&mut app);
    assert_eq!(app.world().resource::<Session>().page, Page::Home);
    assert!(app.world().resource::<Messages<AppExit>>().is_empty());
}
#[test]
fn frontend_connected_welcome_is_a_paused_world_instead_of_offline_home() {
    let mut welcome = sc_client::client::Welcome::menu();
    // Presentation-only protocol double: real Welcome player IDs start at one.
    welcome.you.id = 7;
    let mut game = Session::from_welcome(&welcome);
    assert!(game.started && !game.playing);
    assert_eq!(game.page, Page::Pause);
    game.resume();
    assert!(game.started && game.playing);
    assert_eq!(game.page, Page::Home);
}
#[test]
fn frontend_original_data_size_formatter() {
    let cases: serde_json::Value = serde_json::from_slice(sc_core::test_fixtures::include_json!(
        "frontend-size-reference.json"
    ))
    .unwrap();
    assert_eq!(cases["cases"].as_array().unwrap().len(), 48);
    for case in cases["cases"].as_array().unwrap() {
        assert_eq!(
            sc_world::world_browser::format_size(
                case["bytes"].as_u64().unwrap(),
                case["digits"].as_u64().unwrap() as u32
            ),
            case["text"].as_str().unwrap(),
            "{case}"
        );
    }
}
fn test_catalog() -> sc_world::catalog::Catalog {
    sc_world::catalog::Catalog {
        blocks: Default::default(),
        recipes: Vec::new(),
        creatures: sc_world::creatures::test_defs().unwrap().clone(),
    }
}
fn app(directory: &std::path::Path) -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_message::<AppExit>()
        .insert_resource(test_catalog())
        .insert_resource(Session::from_welcome(&sc_client::client::Welcome::menu()))
        .insert_resource(sc_client::client::Client::dormant())
        .insert_resource(sc_ui_menu::world_menu::Browser::new(directory.into(), None))
        .insert_resource(sc_ui_hud::edit_ui::State::default())
        .insert_resource(sc_ui_hud::creative_ui::CategoryDialog::default())
        .insert_resource(sc_client::CaptureWindow(true))
        .insert_resource(sc_i18n::i18n::I18n::new(Some("en-US"), None).unwrap())
        .init_resource::<sc_client::options::Options>()
        .init_resource::<sc_client::bridge::ChatInputState>()
        .init_resource::<ButtonInput<KeyCode>>()
        .add_observer(sc_ui_menu::world_menu::on_menu_action)
        .add_systems(Update, (navigation, crate::input).chain());
    app.world_mut()
        .spawn((Window::default(), bevy::window::PrimaryWindow));
    app
}
fn escape(app: &mut App) {
    press(app, KeyCode::Escape);
}

fn press(app: &mut App, key: KeyCode) {
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.reset_all();
    keys.press(key);
    app.update();
}
#[test]
fn frontend_home_routes_to_library_without_starting_world_or_writing_save() {
    let directory = tempfile::tempdir().unwrap();
    let absent = directory.path().join("uncreated");
    let mut app = app(&absent);
    let button = app
        .world_mut()
        .spawn((Button, Action::Play))
        .observe(activate)
        .id();
    app.world_mut().trigger(Activate { entity: button });
    app.world_mut().flush();
    assert_eq!(app.world().resource::<Session>().page, Page::Worlds);
    assert!(!app.world().resource::<Session>().started);
    assert!(!app.world().resource::<sc_client::client::Client>().connected);
    assert!(matches!(
        app.world().resource::<sc_ui_menu::world_menu::Browser>().request,
        Some(sc_ui_menu::world_menu::Request::Refresh)
    ));
    assert!(!absent.exists());
}
#[test]
fn frontend_escape_distinguishes_home_settings_and_pause_without_double_toggle() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = app(directory.path());
    app.add_plugins(AssetPlugin::default())
        .init_asset::<AudioSource>()
        .init_asset_loader::<bevy::audio::AudioLoader>();
    app.world_mut().resource_mut::<Session>().page = Page::Settings;
    escape(&mut app);
    assert_eq!(app.world().resource::<Session>().page, Page::Home);
    {
        app.world_mut()
            .resource_mut::<sc_client::client::Client>()
            .connected = true;
        app.world_mut().resource_mut::<Session>().resume();
    }
    escape(&mut app);
    assert_eq!(app.world().resource::<Session>().page, Page::Pause);
    assert!(!app.world().resource::<Session>().playing);
    app.world_mut().resource_mut::<Session>().page = Page::Help;
    escape(&mut app);
    assert_eq!(app.world().resource::<Session>().page, Page::Pause);
    let sounds = app
        .world_mut()
        .query::<&frontend::MenuSound>()
        .iter(app.world())
        .count();
    escape(&mut app);
    assert!(app.world().resource::<Session>().playing);
    assert_eq!(
        app.world_mut()
            .query::<&frontend::MenuSound>()
            .iter(app.world())
            .count(),
        sounds
    );
    let button = app
        .world_mut()
        .spawn((Button, Action::Play))
        .observe(activate)
        .id();
    // The offline Play action cannot browse or replace a currently held lease.
    app.world_mut().resource_mut::<Session>().playing = false;
    app.world_mut().trigger(Activate { entity: button });
    assert!(
        app.world()
            .resource::<sc_ui_menu::world_menu::Browser>()
            .request
            .is_none()
    );
}
#[test]
fn frontend_focus_loss_releases_controls_and_keeps_world_active() {
    use sc_client::{
        CaptureWindow,
        client::Client,
    };
    use crate::{
        cursor,
        input,
        release_unfocused_controls,
    };
    use sc_world::protocol;
    use bevy::{
        input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
        window::{CursorGrabMode, CursorOptions, PrimaryWindow},
    };

    let directory = tempfile::tempdir().unwrap();
    let mut app = app(directory.path());
    app.insert_resource(CaptureWindow(false))
        .init_resource::<sc_ui_hud::inventory_ui::Gesture>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<AccumulatedMouseMotion>()
        .init_resource::<AccumulatedMouseScroll>()
        .add_systems(PreUpdate, release_unfocused_controls)
        .add_systems(Update, cursor.after(input));
    let window = app
        .world_mut()
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(app.world())
        .unwrap();
    app.world_mut().resource_mut::<Session>().resume();
    app.update();
    assert_eq!(
        app.world().get::<CursorOptions>(window).unwrap().grab_mode,
        crate::GAMEPLAY_GRAB
    );

    app.world_mut().get_mut::<Window>(window).unwrap().focused = false;
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyW);
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    {
        let mut client = app.world_mut().resource_mut::<Client>();
        client.dig_pressed = true;
        client.input = protocol::Input {
            active: true,
            dig: true,
            aim: true,
            use_item: true,
            axes: [0., 0., -1.],
            ..default()
        };
    }
    app.update();
    let game = app.world().resource::<Session>();
    assert!(game.playing && !game.save_now);
    assert!(
        !app.world()
            .resource::<ButtonInput<KeyCode>>()
            .pressed(KeyCode::KeyW)
    );
    assert!(
        !app.world()
            .resource::<ButtonInput<MouseButton>>()
            .pressed(MouseButton::Left)
    );
    let client = app.world().resource::<Client>();
    assert!(!client.dig_pressed);
    let input = &client.input;
    assert!(input.active && input.cancel_aim);
    assert!(!input.dig && !input.aim && !input.use_item);
    assert_eq!(input.axes, [0.; 3]);
    let cursor = app.world().get::<CursorOptions>(window).unwrap();
    assert!(cursor.visible);
    assert_eq!(cursor.grab_mode, CursorGrabMode::None);

    app.world_mut().get_mut::<Window>(window).unwrap().focused = true;
    app.update();
    assert_eq!(
        app.world().get::<CursorOptions>(window).unwrap().grab_mode,
        crate::GAMEPLAY_GRAB
    );
    escape(&mut app);
    assert_eq!(app.world().resource::<Session>().page, Page::Pause);
}

#[test]
fn frontend_home_and_pause_use_separate_roots() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = app(directory.path());
    app.insert_resource(sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap())
        .add_systems(Update, refresh);
    let home = app.world_mut().spawn((Menu, Visibility::Inherited)).id();
    let pause = app
        .world_mut()
        .spawn((Menu, PauseMenu, Visibility::Inherited))
        .id();
    app.update();
    assert_eq!(
        *app.world().get::<Visibility>(home).unwrap(),
        Visibility::Inherited
    );
    assert_eq!(
        *app.world().get::<Visibility>(pause).unwrap(),
        Visibility::Hidden
    );
    {
        let mut game = app.world_mut().resource_mut::<Session>();
        game.started = true;
        game.page = Page::Pause;
    }
    app.update();
    assert_eq!(
        *app.world().get::<Visibility>(home).unwrap(),
        Visibility::Hidden
    );
    assert_eq!(
        *app.world().get::<Visibility>(pause).unwrap(),
        Visibility::Inherited
    );
}
