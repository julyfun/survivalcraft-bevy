//! Production menu observers and keyboard adapters; no gameplay or save mutation.
use super::*;
#[test]
fn frontend_loading_draw_boots_with_one_title_and_five_source_squares() {
    let directory = tempfile::tempdir().unwrap();
    let mut game = Session::from_welcome(&crate::client::Welcome::menu());
    game.page = Page::Loading;
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
        .init_asset::<Image>()
        .insert_resource(game)
        .insert_resource(crate::world_menu::Browser::new(
            directory.path().into(),
            None,
        ))
        .insert_resource(crate::i18n::I18n::new(Some("en-US"), None).unwrap())
        .add_systems(Update, crate::world_menu::draw);
    app.update(); // Exercise the actual deferred bundles, including ChildOf.
    let world = app.world_mut();
    assert_eq!(world.query::<&Text>().iter(world).count(), 1);
    assert_eq!(
        world
            .query::<&crate::value_bar_ui::Bar>()
            .iter(world)
            .count(),
        1
    );
    assert_eq!(
        world
            .query::<&crate::value_bar_ui::Square>()
            .iter(world)
            .count(),
        5
    );
}
#[test]
fn frontend_pause_more_closes_before_resume_and_keeps_help_return_route() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = app(directory.path());
    app.init_resource::<PauseState>();
    {
        let mut game = app.world_mut().resource_mut::<Session>();
        game.started = true;
        game.page = Page::Pause;
    }
    let more = app
        .world_mut()
        .spawn((Button, Action::More))
        .observe(activate)
        .id();
    let help = app
        .world_mut()
        .spawn((Button, Action::Help))
        .observe(activate)
        .id();
    app.world_mut().trigger(Activate { entity: more });
    assert!(app.world().resource::<PauseState>().more);
    escape(&mut app);
    assert_eq!(app.world().resource::<Session>().page, Page::Pause);
    assert!(!app.world().resource::<PauseState>().more);
    app.world_mut().trigger(Activate { entity: more });
    app.world_mut().trigger(Activate { entity: help });
    assert_eq!(app.world().resource::<Session>().page, Page::Help);
    assert!(!app.world().resource::<PauseState>().more);
    escape(&mut app);
    assert_eq!(app.world().resource::<Session>().page, Page::Pause);
    assert!(!app.world().resource::<Session>().playing);
}
#[test]
fn frontend_pause_displays_authoritative_survival_days_in_both_locales() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = app(directory.path());
    app.insert_resource(crate::catalog::Catalog::load(std::path::Path::new("assets")).unwrap())
        .add_systems(Update, refresh);
    let label = app.world_mut().spawn((MenuText, Text::new(""))).id();
    for locale in ["zh-CN", "en-US"] {
        app.insert_resource(I18n::new(Some(locale), None).unwrap());
        {
            let mut game = app.world_mut().resource_mut::<Session>();
            game.started = true;
            game.page = Page::Pause;
            game.elapsed = 12600.; // declared replicated, persisted world-duration fixture
            game.game_time = 1.;
            game.environment.day = 800.;
            game.notice = "Existing notice".into();
        }
        app.update();
        let actual = crate::i18n::without_isolation(&app.world().get::<Text>(label).unwrap().0);
        assert!(actual.contains("10.5"), "{actual}");
        assert!(actual.contains(if locale == "zh-CN" {
            "生存天数"
        } else {
            "days survived"
        }));
        assert!(actual.ends_with("Existing notice"));
        // Neither wall-clock UI frames nor creative day-offset changes may add
        // survival time. The server's persisted elapsed time is the sole input.
        app.world_mut().resource_mut::<Session>().game_time = 99999.;
        app.world_mut().resource_mut::<Session>().environment.day = 900.;
        app.update();
        assert_eq!(
            crate::i18n::without_isolation(&app.world().get::<Text>(label).unwrap().0),
            actual
        );
        app.world_mut().resource_mut::<Session>().page = Page::Home;
        app.update();
        assert_eq!(app.world().get::<Text>(label).unwrap().0, "Existing notice");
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
    assert!(matches!(
        app.world().resource::<crate::world_menu::Browser>().request,
        Some(crate::world_menu::Request::QuitToHome)
    ));
}
#[test]
fn frontend_actual_world_row_contains_size_unit_date_and_original_player_floor() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new();
    let mut game = Session::from_welcome(&crate::client::Welcome::menu());
    game.page = Page::Worlds;
    let mut browser = crate::world_menu::Browser::new(dir.path().into(), None);
    browser.entries.push(crate::world_library::Entry {
        path: dir.path().join("world.server.json"),
        name: "Row fixture".into(),
        mode: crate::world_rules::Mode::Survival,
        saved: std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_599_387_200),
        bytes: 1536,
        players: 0,
        error: None,
    });
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
        .init_asset::<Image>()
        .insert_resource(game)
        .insert_resource(browser)
        .insert_resource(crate::i18n::I18n::new(Some("en-US"), None).unwrap())
        .add_systems(Update, crate::world_menu::draw);
    app.update();
    let world = app.world_mut();
    let texts: Vec<_> = world
        .query::<&Text>()
        .iter(world)
        .map(|text| crate::i18n::without_isolation(&text.0))
        .collect();
    assert!(
        texts
            .iter()
            .any(|text| text.contains("2KB") && text.contains("1 player") && text.contains("2020")),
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
fn frontend_escape_returns_through_world_pages_once_before_quitting_home() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = app(directory.path());
    app.init_resource::<bevy::input_focus::InputFocus>()
        .init_resource::<bevy::input::mouse::AccumulatedMouseScroll>()
        .add_systems(Update, crate::world_menu::refresh.before(navigation));
    app.world_mut().resource_mut::<Session>().page = Page::NewWorld;
    escape(&mut app);
    assert_eq!(app.world().resource::<Session>().page, Page::Worlds);
    assert!(app.world().resource::<Messages<AppExit>>().is_empty());
    escape(&mut app);
    assert_eq!(app.world().resource::<Session>().page, Page::Home);
    assert!(app.world().resource::<Messages<AppExit>>().is_empty());
    escape(&mut app);
    assert!(!app.world().resource::<Messages<AppExit>>().is_empty());
}
#[test]
fn frontend_connected_welcome_is_a_paused_world_instead_of_offline_home() {
    let mut welcome = crate::client::Welcome::menu();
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
    let cases: serde_json::Value = serde_json::from_slice(include_bytes!(
        "../tests/fixtures/frontend-size-reference.json"
    ))
    .unwrap();
    assert_eq!(cases["cases"].as_array().unwrap().len(), 48);
    for case in cases["cases"].as_array().unwrap() {
        assert_eq!(
            crate::world_browser::format_size(
                case["bytes"].as_u64().unwrap(),
                case["digits"].as_u64().unwrap() as u32
            ),
            case["text"].as_str().unwrap(),
            "{case}"
        );
    }
}
fn app(directory: &std::path::Path) -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_message::<AppExit>()
        .insert_resource(Session::from_welcome(&crate::client::Welcome::menu()))
        .insert_resource(crate::client::Client::dormant())
        .insert_resource(crate::world_menu::Browser::new(directory.into(), None))
        .insert_resource(crate::voltage_ui::State::default())
        .insert_resource(crate::creative_ui::CategoryDialog::default())
        .insert_resource(crate::CaptureWindow(true))
        .insert_resource(crate::i18n::I18n::new(Some("en-US"), None).unwrap())
        .init_resource::<ButtonInput<KeyCode>>()
        .add_systems(Update, (navigation, crate::input).chain());
    app.world_mut()
        .spawn((Window::default(), bevy::window::PrimaryWindow));
    app
}
fn escape(app: &mut App) {
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.release(KeyCode::Escape);
    keys.clear();
    keys.press(KeyCode::Escape);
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
    assert_eq!(app.world().resource::<Session>().page, Page::Worlds);
    assert!(!app.world().resource::<Session>().started);
    assert!(!app.world().resource::<crate::client::Client>().connected);
    assert!(matches!(
        app.world().resource::<crate::world_menu::Browser>().request,
        Some(crate::world_menu::Request::Refresh)
    ));
    assert!(!absent.exists());
}
#[test]
fn frontend_escape_distinguishes_home_settings_and_pause_without_double_toggle() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = app(directory.path());
    app.world_mut().resource_mut::<Session>().page = Page::Settings;
    escape(&mut app);
    assert_eq!(app.world().resource::<Session>().page, Page::Home);
    {
        app.world_mut()
            .resource_mut::<crate::client::Client>()
            .connected = true;
        app.world_mut().resource_mut::<Session>().resume();
    }
    escape(&mut app);
    assert_eq!(app.world().resource::<Session>().page, Page::Pause);
    assert!(!app.world().resource::<Session>().playing);
    app.world_mut().resource_mut::<Session>().page = Page::Help;
    escape(&mut app);
    assert_eq!(app.world().resource::<Session>().page, Page::Pause);
    escape(&mut app);
    assert!(app.world().resource::<Session>().playing);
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
            .resource::<crate::world_menu::Browser>()
            .request
            .is_none()
    );
}
#[test]
fn frontend_focus_loss_releases_controls_and_keeps_world_active() {
    use crate::{
        CaptureWindow, client::Client, cursor, input, protocol, release_unfocused_controls,
    };
    use bevy::{
        input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
        window::{CursorGrabMode, CursorOptions, PrimaryWindow},
    };

    let directory = tempfile::tempdir().unwrap();
    let mut app = app(directory.path());
    app.insert_resource(CaptureWindow(false))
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
        CursorGrabMode::Locked
    );

    app.world_mut().get_mut::<Window>(window).unwrap().focused = false;
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyW);
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    app.world_mut().resource_mut::<Client>().input = protocol::Input {
        active: true,
        dig: true,
        aim: true,
        use_item: true,
        axes: [0., 0., -1.],
        ..default()
    };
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
    let input = &app.world().resource::<Client>().input;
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
        CursorGrabMode::Locked
    );
    escape(&mut app);
    assert_eq!(app.world().resource::<Session>().page, Page::Pause);
}

#[test]
fn frontend_home_and_pause_use_separate_roots() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = app(directory.path());
    app.insert_resource(crate::catalog::Catalog::load(std::path::Path::new("assets")).unwrap())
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
