use sc_world::{
    footsteps::Motion,
    terrain::{Chunk, Terrain},
};
#[test]
fn presentation_eye_offset_is_removed_once_before_authority_and_inputs() {
    use bevy::{ecs::system::RunSystemOnce, prelude::*};
    let mut world = World::new();
    let mut player = sc_client::Player::default();
    player.bob.offset = 0.06;
    let e = world.spawn((player, Transform::from_xyz(0., 1.6, 0.))).id();
    world.run_system_once(sc_render::walk_bob::restore).unwrap();
    assert!((world.get::<Transform>(e).unwrap().translation.y - 1.54).abs() < 0.000001);
    assert_eq!(world.get::<sc_client::Player>(e).unwrap().bob.offset, 0.);
    world.run_system_once(sc_render::walk_bob::restore).unwrap();
    assert!((world.get::<Transform>(e).unwrap().translation.y - 1.54).abs() < 0.000001);
}

#[test]
fn sleep_camera_lowers_then_rolls_and_restores_the_awake_pose() {
    use bevy::{ecs::system::RunSystemOnce, prelude::*};
    use std::time::Duration;

    let mut world = World::new();
    let mut game = sc_client::Session::from_welcome(&sc_client::client::Welcome::menu());
    game.started = true;
    game.health = 1.;
    game.playing = true;
    game.sleep = Some(sc_world::sleep::View {
        sleeping: true,
        ..default()
    });
    world.insert_resource(game);
    world.insert_resource(Terrain::new(1, true));
    let mut client = sc_client::client::Client::dormant();
    client.connected = true;
    world.insert_resource(client);
    let mut time: Time = Time::default();
    time.advance_by(Duration::from_millis(100));
    world.insert_resource(time);
    let eye = sc_world::locomotion::EYE;
    let awake = Transform::from_xyz(3., eye, 5.).with_rotation(Quat::from_euler(
        EulerRot::YXZ,
        1.,
        0.3,
        0.,
    ));
    let entity = world.spawn((sc_client::Player::default(), awake)).id();
    let frame = |world: &mut World| {
        world.run_system_once(sc_render::walk_bob::restore).unwrap();
        world.run_system_once(sc_render::walk_bob::apply).unwrap();
        *world.get::<Transform>(entity).unwrap()
    };
    let starting = frame(&mut world);
    assert!(starting.translation.y < eye);
    assert!(starting.rotation.abs_diff_eq(awake.rotation, 1e-6));
    for _ in 0..10 {
        frame(&mut world);
    }
    let asleep = frame(&mut world);
    assert!((asleep.translation.y - 0.2 * eye).abs() < 1e-6);
    assert!(asleep.rotation.abs_diff_eq(
        awake.rotation * Quat::from_rotation_z(80_f32.to_radians()),
        1e-6
    ));
    world.run_system_once(sc_render::walk_bob::restore).unwrap();
    world.run_system_once(sc_render::walk_bob::restore).unwrap();
    let restored = world.get::<Transform>(entity).unwrap();
    assert!(restored.translation.abs_diff_eq(awake.translation, 1e-6));
    assert_eq!(restored.rotation, awake.rotation);
    world.resource_mut::<sc_client::Session>().sleep = None;
    assert!(frame(&mut world).translation.y > asleep.translation.y);
    for _ in 0..10 {
        frame(&mut world);
    }
    let recovered = frame(&mut world);
    assert!(recovered.translation.abs_diff_eq(awake.translation, 1e-6));
    assert_eq!(recovered.rotation, awake.rotation);
}

#[test]
fn gameplay_controls_follow_the_inventory_hud() {
    use sc_client::{
        Page,
        Session,
    };
    use sc_ui_menu::client_options;
    use sc_ui_hud::{survival_hud, touch_controls};
    use bevy::{ecs::system::RunSystemOnce, prelude::*, ui::CornerRadius};

    let mut world = World::new();
    let mut game = Session::from_welcome(&sc_client::client::Welcome::menu());
    game.started = true;
    game.health = 1.;
    game.rules.mode = sc_world::world_rules::Mode::Creative;
    world.insert_resource(game);
    let options = client_options::Options {
        controls: client_options::Controls::Touch,
        ..Default::default()
    };
    world.insert_resource(options);
    world.insert_resource(sc_ui_hud::ui_layout::Settings::new(1.));
    world.insert_resource(sc_i18n::i18n::I18n::new(Some("en-US"), None).unwrap());
    let hud = world.spawn((sc_ui_hud::ui::Hud, Visibility::Hidden)).id();
    let buttons = [
        survival_hud::Panel::Action,
        survival_hud::Panel::More,
        survival_hud::Panel::Flight,
    ]
    .map(|panel| world.spawn((panel, Node::default())).id());
    world.run_system_once(touch_controls::setup).unwrap();
    for (page, underlay, playing, visible) in [
        (Page::Home, Page::Home, true, true),
        (Page::Craft, Page::Home, false, true),
        (Page::Stats, Page::Home, false, true),
        (Page::Pause, Page::Home, false, true),
        (Page::Pause, Page::Craft, false, true),
        (Page::Settings, Page::Home, false, false),
    ] {
        let scale = if playing { 1. } else { 0.5 };
        world.resource_mut::<sc_ui_hud::ui_layout::Settings>().scale = scale;
        let mut game = world.resource_mut::<Session>();
        game.page = page;
        game.pause_underlay = underlay;
        game.playing = playing;
        world.run_system_once(survival_hud::update).unwrap();
        world.run_system_once(touch_controls::display).unwrap();
        world.run_system_once(sc_ui_hud::ui::refresh).unwrap();
        for button in buttons {
            assert_eq!(
                world.get::<Node>(button).unwrap().display != Display::None,
                visible
            );
        }
        let mut zones = world.query::<(&touch_controls::Zone, &Node, &Pickable)>();
        assert_eq!(zones.iter(&world).count(), 3);
        for (zone, node, picking) in zones.iter(&world) {
            assert_eq!(node.display != Display::None, visible);
            assert_eq!(picking.is_hoverable, playing);
            let small = CornerRadius::circular(Val::Px(6.));
            let (top_left, top_right) = match zone {
                touch_controls::Zone::Move => {
                    assert_eq!(node.left, Val::Px(0.));
                    (small, CornerRadius::MAX)
                }
                touch_controls::Zone::Look => {
                    assert_eq!(node.right, Val::Px(0.));
                    (CornerRadius::MAX, small)
                }
                touch_controls::Zone::View => {
                    assert_eq!(node.width, Val::Percent(100.));
                    continue;
                }
            };
            assert_eq!(node.width, Val::VMin(34. * scale));
            assert_eq!(node.aspect_ratio, Some(1.));
            assert_eq!(node.border_radius.top_left, top_left);
            assert_eq!(node.border_radius.top_right, top_right);
            assert_eq!(node.border_radius.bottom_left, CornerRadius::ZERO);
            assert_eq!(node.border_radius.bottom_right, CornerRadius::ZERO);
        }
        let mut labels = world.query_filtered::<&TextFont, With<touch_controls::PadLabel>>();
        assert_eq!(labels.iter(&world).count(), 2);
        assert!(
            labels
                .iter(&world)
                .all(|font| font.font_size == FontSize::VMin(9.77 * scale))
        );
        assert_eq!(
            *world.get::<Visibility>(hud).unwrap() != Visibility::Hidden,
            visible
        );
    }
}
use bevy::math::{IVec2, IVec3, Vec3};
fn reference() -> serde_json::Value {
    serde_json::from_slice(sc_core::test_fixtures::include_json!("presentation24.json")).unwrap()
}
fn vector(v: &serde_json::Value) -> Vec3 {
    Vec3::from_array(serde_json::from_value(v.clone()).unwrap())
}
#[test]
fn original_corner_lights_shadows_and_chunk_seams() {
    let source = reference();
    for c in source["shadow_cases"].as_array().unwrap() {
        assert_eq!(
            sc_render::vertex_light::shadow(c[0].as_i64().unwrap() as u32),
            c[1].as_i64().unwrap() as i32,
            "{c}"
        );
    }
    for c in source["vertices"].as_array().unwrap() {
        let p = vector(&c["point"]).as_ivec3();
        let mut world = Terrain::new(42, true);
        for x in -1..=1 {
            for z in -1..=1 {
                let mut chunk = Chunk::empty();
                chunk.light = Some(sc_world::sections::LightSections::uniform(0));
                world.chunks.insert(IVec2::new(x, z), chunk);
            }
        }
        for edit in c["edits"].as_array().unwrap() {
            let q = p + IVec3::new(
                edit[0].as_i64().unwrap() as i32,
                edit[1].as_i64().unwrap() as i32,
                edit[2].as_i64().unwrap() as i32,
            );
            let value = edit[3].as_u64().unwrap() as u32;
            world.edit(q, value & !0x3c00);
            world
                .chunks
                .get_mut(&sc_world::terrain::key(q))
                .unwrap()
                .light
                .as_mut()
                .unwrap()
                .set_index(
                    (q.y + 256 * ((q.x & 15) + 16 * (q.z & 15))) as usize,
                    (value >> 10 & 15) as u8,
                );
        }
        assert_eq!(
            sc_render::vertex_light::level(&world, p, c["face"].as_u64().unwrap() as usize),
            c["level"].as_u64().unwrap() as u8,
            "{c}"
        );
    }
}
#[test]
fn original_human_eye_walking_stopping_platform_ladder_and_flight() {
    let source = reference();
    assert_eq!(source["walk_animation_speed"], 0.48);
    assert_eq!(source["walk_bob_height"], 0.05);
    for t in source["traces"].as_array().unwrap() {
        let samples = t["samples"].as_array().unwrap();
        let mut bob = sc_render::walk_bob::State::default();
        for tick in 1..=120 {
            let v = if t["name"] == "stop" && tick > 60 {
                Vec3::ZERO
            } else {
                vector(&samples[0]["velocity"])
            };
            bob.advance(Motion {
                velocity: v,
                standing_velocity: vector(&samples[0]["platform"]),
                ladder: t["ladder"].as_bool().unwrap(),
                flying: t["flying"].as_bool().unwrap(),
                slip: t["slip"].as_f64().map(|s| s as f32),
                speed: 0.48,
                dt: t["dt"].as_f64().unwrap() as f32,
            });
            if let Some(s) = samples.iter().find(|s| s["tick"] == tick) {
                assert!(
                    (bob.phase.movement - s["phase"].as_f64().unwrap() as f32).abs() < 0.000002,
                    "{} tick{tick} phase",
                    t["name"]
                );
                assert!(
                    (bob.height - s["bob"].as_f64().unwrap() as f32).abs() < 0.000002,
                    "{} tick{tick} bob",
                    t["name"]
                );
                assert!(
                    (65. + sc_world::locomotion::EYE + 2. * bob.height - vector(&s["eye"]).y).abs()
                        < 0.00001,
                    "{} tick{tick} eye",
                    t["name"]
                );
            }
        }
    }
}
#[test]
fn original_torch_and_lantern_emitters_animate_and_remove_immediately() {
    use sc_render::world_fire_effects::{Emitters, Kind};
    for c in reference()["torches"].as_array().unwrap() {
        let value = c["value"].as_u64().unwrap() as u32;
        let kind = if value & 1023 == 31 {
            Kind::Torch(value >> 14)
        } else {
            Kind::JackOLantern
        };
        let cells = std::collections::BTreeMap::from([([0, 65, 0], kind)]);
        let mut emitters = Emitters::default();
        emitters.sync(&cells);
        let e = &mut emitters.items[0];
        assert_eq!(e.pool.position, vector(&c["position"]));
        assert_eq!(e.pool.size, c["size"].as_f64().unwrap() as f32);
        assert_eq!(e.pool.distance, 32.);
        for _ in 0..120 {
            e.pool.draw(Vec3::new(0.5, 66., 3.), Vec3::NEG_Z);
            assert!(!e.pool.simulate(1. / 60.));
        }
        assert!(e.pool.particles.iter().any(|p| p.active && p.slot > 0));
        let serial = e.serial;
        emitters.sync(&cells);
        assert_eq!(emitters.items.len(), 1);
        assert_eq!(emitters.items[0].serial, serial);
        emitters.sync(&Default::default());
        assert!(emitters.items.is_empty());
    }
}
#[test]
fn source_level_15_actual_distance_matches_shared_authority_physics() {
    let source: serde_json::Value =
        serde_json::from_slice(sc_core::test_fixtures::include_json!("level-speed24.json")).unwrap();
    let mut world = Terrain::new(42, true);
    for x in -2..=2 {
        for z in -2..=2 {
            world.ensure(IVec2::new(x, z));
        }
    }
    // The original trace uses stone, rather than flat world's soil/grass friction.
    for x in -32..48 {
        for z in -32..48 {
            world.edit(IVec3::new(x, 64, z), 3);
        }
    }
    for c in source["cases"].as_array().unwrap() {
        let factor = sc_core::level::calculate(sc_core::level::Inputs {
            level: c["level"].as_f64().unwrap() as f32,
            stamina: c["stamina"].as_f64().unwrap() as f32,
            ..Default::default()
        })
        .speed;
        assert_eq!(factor, c["speed"].as_f64().unwrap() as f32);
        let mut body = sc_world::locomotion::Body {
            position: [0.5, 65., 0.5],
            standing: Some(3),
            ..Default::default()
        };
        for tick in 1..=180 {
            body.step(
                &world,
                &sc_world::locomotion::Control {
                    axes: [0., 0., -1.],
                    speed_factor: factor,
                    ..Default::default()
                },
                sc_world::protocol::DT,
            );
            if let Some(f) = c["frames"]
                .as_array()
                .unwrap()
                .iter()
                .find(|f| f["tick"] == tick)
            {
                assert!(
                    Vec3::from_array(body.position).distance(vector(&f["position"])) < 0.0001,
                    "{} tick{tick} position {:?} vs {}",
                    c["name"],
                    body.position,
                    f["position"]
                );
                assert!(
                    Vec3::from_array(body.velocity).distance(vector(&f["velocity"])) < 0.00001,
                    "{} tick{tick} velocity",
                    c["name"]
                );
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn world_session_clear_despawns_block_debris_warmup_entities() {
    use bevy::{ecs::system::RunSystemOnce, prelude::*};

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
    ))
    .init_asset::<Image>()
    .init_asset::<Mesh>()
    .init_asset::<sc_render::weather_splash_view::SplashMaterial>()
    .insert_resource(
        sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .insert_resource(sc_client::Session::from_welcome(
        &sc_client::client::Welcome::menu(),
    ))
    .insert_resource(Terrain::new(1, true))
    .init_resource::<sc_render::block_debris_view::Presentation>();

    let warmup_count = |world: &mut World| {
        world
            .query::<&Name>()
            .iter(world)
            .filter(|name| name.as_str() == "Block fragment pipeline warmup")
            .count()
    };

    for _ in 0..3 {
        app.world_mut()
            .spawn((sc_client::Player::default(), Transform::default()));
        app.world_mut()
            .run_system_once(sc_render::block_debris_view::update)
            .unwrap();
        assert_eq!(warmup_count(app.world_mut()), 1);

        crate::world_session::clear(app.world_mut());
        assert_eq!(warmup_count(app.world_mut()), 0);
    }
}

#[test]
fn hotbar_highlight_updates_same_frame_before_inventory_setup() {
    use bevy::{
        input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
        prelude::*,
        window::PrimaryWindow,
    };
    use sc_client::bridge::{PresentationStage, world_active};
    use sc_ui_hud::{inventory_ui, player_input, ui};

    let mut app = App::new();
    let mut game = sc_client::Session::from_welcome(&sc_client::client::Welcome::menu());
    game.started = true;
    game.playing = true;
    game.health = 1.;
    game.just_entered = false;
    game.inventory.visible = 10;
    game.inventory.add_slot(0, 9, 4);
    game.selected = 0;
    app.insert_resource(game)
        .insert_resource(sc_client::client::Client::dormant())
        .insert_resource(Terrain::new(1, true))
        .insert_resource(sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap())
        .insert_resource(sc_world::throwable::Profiles::load().unwrap())
        .insert_resource(sc_i18n::i18n::I18n::new(Some("en-US"), None).unwrap())
        .insert_resource(sc_render::item_models::Icons {
            blocks: Handle::default(),
            items: default(),
            editors: default(),
        })
        .insert_resource(PresentationStage {
            world_ready: true,
            inventory_ready: false,
        })
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<sc_client::options::Options>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<AccumulatedMouseMotion>()
        .init_resource::<AccumulatedMouseScroll>()
        .init_resource::<UiScale>()
        .init_resource::<inventory_ui::Gesture>()
        .add_systems(Startup, (ui::setup_world, inventory_ui::setup_drag))
        .add_systems(
            Update,
            (player_input::move_player, inventory_ui::drag_feedback)
                .chain()
                .run_if(world_active),
        );
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    app.world_mut()
        .spawn((sc_client::Player::default(), Transform::default()));

    let assert_highlight = |world: &mut World, expected: usize| {
        assert!(!world.resource::<PresentationStage>().inventory_ready);
        let fill_color = Color::srgba(0., 0., 0., 80. / 255.);
        let mut q = world.query::<(&inventory_ui::CellHighlight, &BorderColor, &BackgroundColor)>();
        let mut matched = 0;
        for (cell, border, fill) in q.iter(world) {
            if cell.0 == expected {
                assert_eq!(*border, BorderColor::all(Color::BLACK));
                assert_eq!(fill.0, fill_color);
                matched += 1;
            } else {
                assert_eq!(*border, BorderColor::all(Color::NONE));
                assert_eq!(fill.0, Color::NONE);
            }
        }
        assert_eq!(matched, 1);
    };

    // Cold start with inventory_ready == false highlights non-empty slot 0.
    app.update();
    assert_highlight(app.world_mut(), 0);

    // Selecting empty slot 3 via Digit4 updates highlight on the same frame and clears slot 0.
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Digit4);
    app.update();
    assert_highlight(app.world_mut(), 3);

    // Switching back to slot 0 via Digit1 updates same frame and clears slot 3.
    {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.reset_all();
        keys.press(KeyCode::Digit1);
    }
    app.update();
    assert_highlight(app.world_mut(), 0);
}
