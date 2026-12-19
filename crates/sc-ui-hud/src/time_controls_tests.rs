//! Presentation tests use a dormant transport; authority tests use the production Runtime.
use super::*;
use sc_world::{
    calendar::Period,
    world_rules::Mode,
};
use crate::time_controls;
use bevy::ui_widgets::{Activate, Button};

#[test]
fn self_view_button_switches_to_inventory_and_closes_without_replica_mutation() {
    let mut app = app();
    let own = app
        .world_mut()
        .spawn((crate::survival_hud::Panel::SelfView, Button))
        .observe(crate::survival_hud::activate)
        .id();
    let bag = app
        .world_mut()
        .spawn((crate::survival_hud::Panel::Inventory, Button))
        .observe(crate::survival_hud::activate)
        .id();
    for mode in Mode::ALL {
        {
            let mut game = app.world_mut().resource_mut::<Session>();
            game.rules.mode = mode;
            game.survival = mode != Mode::Creative;
            game.resume();
        }
        let before = app.world().resource::<Session>().inventory.clone();
        app.world_mut().trigger(Activate { entity: own });
        assert!(app.world().resource::<Session>().clothing_open);
        assert_eq!(app.world().resource::<Session>().page, Page::Craft);
        app.world_mut().trigger(Activate { entity: bag });
        assert!(!app.world().resource::<Session>().clothing_open);
        assert_eq!(app.world().resource::<Session>().page, Page::Craft);
        app.world_mut().trigger(Activate { entity: own });
        app.world_mut().trigger(Activate { entity: own });
        assert!(app.world().resource::<Session>().playing);
        assert_eq!(app.world().resource::<Session>().inventory, before);
    }
}

#[test]
fn inventory_entry_routes_personal_crafting_and_pointer_in_all_modes() {
    let mut app = app();
    let entity = app
        .world_mut()
        .spawn((crate::survival_hud::Panel::Inventory, Button))
        .observe(crate::survival_hud::activate)
        .id();
    for mode in Mode::ALL {
        {
            let mut game = app.world_mut().resource_mut::<Session>();
            game.rules.mode = mode;
            game.survival = mode != Mode::Creative;
            game.resume();
        }
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::AltLeft);
        assert!(crate::survival_hud::pointer_requested(
            app.world().resource::<Session>(),
            app.world().resource::<ButtonInput<KeyCode>>()
        ));
        let before = app.world().resource::<Session>().inventory.clone();
        app.world_mut().trigger(Activate { entity });
        let game = app.world().resource::<Session>();
        assert_eq!(game.page, Page::Craft);
        assert_eq!(game.crafting.size, 2);
        assert_eq!(game.inventory, before);
        assert!(matches!(
            app.world().resource::<Client>().pending.back(),
            Some(Intent::CloseCrafting)
        ));
        app.world_mut().trigger(Activate { entity });
        assert!(app.world().resource::<Session>().playing);
    }
    app.world_mut().resource_mut::<Session>().page = Page::Pause;
    app.world_mut().resource_mut::<Session>().playing = false;
    app.world_mut().resource_mut::<Client>().pending.clear();
    app.world_mut().trigger(Activate { entity });
    assert_eq!(app.world().resource::<Session>().page, Page::Pause);
    assert!(app.world().resource::<Client>().pending.is_empty());
}

fn app() -> App {
    let mut game = Session::from_welcome(&Welcome::menu());
    game.started = true;
    game.playing = true;
    game.rules.mode = Mode::Creative;
    game.survival = false;
    let mut client = Client::dormant();
    client.connected = true;
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(game)
        .insert_resource(client)
        .init_resource::<ButtonInput<KeyCode>>()
        .add_systems(Update, time_controls::keyboard);
    app
}

#[test]
fn time_controls_ui_routes_click_and_keyboard_without_mutating_clock() {
    let mut app = app();
    let entity = app
        .world_mut()
        .spawn((time_controls::TimeButton, Button, Node::default()))
        .observe(time_controls::activate)
        .id();
    let before = app.world().resource::<Session>().environment.clone();
    app.world_mut().trigger(Activate { entity });
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyT);
    app.update();
    let client = app.world().resource::<Client>();
    assert_eq!(
        client.pending.len(),
        1,
        "same-frame T and click must coalesce"
    );
    assert!(matches!(client.pending[0], Intent::CycleTime));
    assert_eq!(app.world().resource::<Session>().environment, before);
    for mode in Mode::ALL {
        app.world_mut().resource_mut::<Client>().pending.clear();
        app.world_mut().resource_mut::<Session>().rules.mode = mode;
        app.world_mut().trigger(Activate { entity });
        assert_eq!(
            app.world().resource::<Client>().pending.len(),
            usize::from(mode == Mode::Creative)
        );
    }
    {
        let mut game = app.world_mut().resource_mut::<Session>();
        game.rules.mode = Mode::Creative;
        game.environment.mode = 1;
    }
    assert!(!time_controls::visible(app.world().resource::<Session>()));
    app.world_mut().trigger(Activate { entity });
    assert!(app.world().resource::<Client>().pending.is_empty());
}

#[test]
fn time_controls_pointer_releases_game_actions_but_keeps_world_active() {
    use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
    let mut app = app();
    app.init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<sc_client::options::Options>()
        .insert_resource(AccumulatedMouseMotion {
            delta: Vec2::new(20., 30.),
        })
        .init_resource::<AccumulatedMouseScroll>()
        .insert_resource(sc_world::throwable::Profiles::load().unwrap())
        .insert_resource(sc_world::terrain::Terrain::new(42, true))
        .add_systems(Update, crate::player::move_player);
    let camera = app
        .world_mut()
        .spawn((Transform::default(), Player::default()))
        .id();
    let before = app.world().entity(camera).get::<Player>().unwrap().yaw;
    for key in [KeyCode::AltLeft, KeyCode::KeyW, KeyCode::Space] {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(key);
    }
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    app.update();
    let input = &app.world().resource::<Client>().input;
    assert!(input.active);
    assert_eq!(input.axes, [0., 0., -1.]);
    assert!(!input.dig && !input.aim && !input.use_item && !input.jump);
    assert_eq!(
        app.world().entity(camera).get::<Player>().unwrap().yaw,
        before
    );
}

#[test]
fn time_controls_original_midpoint_samples_and_localized_notices() {
    #[derive(serde::Deserialize)]
    struct Case {
        year: f32,
        offset: f64,
        elapsed: f64,
        period: Period,
        offset_after: f64,
        time_after: f32,
    }
    #[derive(serde::Deserialize)]
    struct Samples {
        cases: Vec<Case>,
    }
    let samples: Samples = serde_json::from_slice(sc_core::test_fixtures::include_json!(
        "time-controls-reference.json"
    ))
    .unwrap();
    assert_eq!(samples.cases.len(), 120);
    for (i, c) in samples.cases.iter().enumerate() {
        let mut state = sc_world::calendar::State {
            year: c.year,
            offset: c.offset,
            ..Default::default()
        };
        state.reload();
        let period = state.next_period(c.elapsed);
        assert_eq!(period, c.period, "case {i}");
        assert_eq!(state.offset, c.offset_after, "case {i}");
        assert_eq!(state.view(c.elapsed).time_of_day, c.time_after, "case {i}");
        assert_eq!(state.year, c.year);
        assert_eq!(state.game_time, 0.);
    }
    for language in ["en-US", "zh-CN"] {
        let locale = sc_i18n::i18n::I18n::new(Some(language), None).unwrap();
        let texts = [Period::Dawn, Period::Noon, Period::Dusk, Period::Midnight]
            .map(|p| time_controls::notice(p, &locale));
        assert!(texts.iter().all(|s| !s.is_empty() && !s.starts_with("ui-")));
        assert!(texts.windows(2).all(|w| w[0] != w[1]));
    }
}
