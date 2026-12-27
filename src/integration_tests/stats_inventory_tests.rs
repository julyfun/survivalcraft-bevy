//! Normal WindowEvents, actual client receive/send and threaded ServerApp. No replica writes.
use sc_ui_hud::inventory_ui::*;
use bevy::{
    input::ButtonState,
    prelude::*,
    window::{PrimaryWindow, WindowEvent},
};
use sc_client::{Page, Session, client::Client};
use sc_sim::authority::{Config, Core};
use sc_world::{
    catalog::Catalog,
    protocol::Intent,
};
use bevy::{
    asset::AssetPlugin,
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseButtonInput},
    window::CursorMoved,
};
use std::{
    io::Read,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

fn frame(app: &mut App) {
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_millis(40));
    app.update();
}
fn pointer(app: &mut App, window: Entity, point: Vec2) {
    app.world_mut()
        .write_message(WindowEvent::CursorMoved(CursorMoved {
            window,
            position: point,
            delta: None,
        }));
}
fn button(app: &mut App, window: Entity, which: MouseButton, pressed: bool) {
    app.world_mut()
        .write_message(WindowEvent::MouseButtonInput(MouseButtonInput {
            window,
            button: which,
            state: if pressed {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            },
        }));
}
fn click(app: &mut App, window: Entity, index: usize, which: MouseButton, scale: f32) {
    pointer(
        app,
        window,
        Vec2::new(200. + index as f32 * 72. * scale, 600.),
    );
    button(app, window, which, true);
    button(app, window, which, false);
    frame(app);
}
fn drag(app: &mut App, window: Entity, from: usize, to: usize, which: MouseButton, scale: f32) {
    pointer(
        app,
        window,
        Vec2::new(200. + from as f32 * 72. * scale, 600.),
    );
    button(app, window, which, true);
    pointer(app, window, Vec2::new(200. + to as f32 * 72. * scale, 600.));
    button(app, window, which, false);
    frame(app);
}
fn flush(app: &mut App, save: &std::path::Path) {
    let before = app.world().resource::<Client>().saves_received;
    let sequence = app
        .world_mut()
        .resource_mut::<Client>()
        .queue_tracked(Intent::Save)
        .unwrap();
    let mut accepted = false;
    for _ in 0..200 {
        frame(app);
        if let Some(ok) = app
            .world_mut()
            .resource_mut::<Client>()
            .tracked_result(sequence)
        {
            assert!(ok, "Authority rejected the UI save checkpoint");
            accepted = true;
        }
        let client = app.world().resource::<Client>();
        if accepted && client.saves_received > before && client.snapshot_acknowledged >= sequence {
            // A save count can include an older in-flight receipt. Neither it
            // nor an arbitrary post-receipt sleep proves this command's state
            // has reached the replica and durable file. Observe both revisions.
            let stored: serde_json::Value =
                serde_json::from_slice(&std::fs::read(save).unwrap()).unwrap();
            if stored["players"][client.id.to_string()]["view"]["acknowledged"]
                .as_u64()
                .is_some_and(|ack| ack >= sequence)
            {
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!(
        "UI checkpoint {sequence} did not reach its authority receipt, snapshot and save revision"
    );
}
#[test]
fn original_stats_hotbar_window_events_local_tcp_and_dialog_boundaries() {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("../../tests/fixtures/stats-inventory24/reference.json.gz")[..],
    )
    .read_to_string(&mut raw)
    .unwrap();
    let source: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let mut cases = Vec::new();
    for trace in source["traces"].as_array().unwrap() {
        for tcp in [false, true] {
            for dpi in [1., 2.] {
                let creative = trace["creative"].as_bool().unwrap();
                let dir = tempfile::tempdir().unwrap();
                let save = dir.path().join("stats.server.json");
                let mut core = Core::open(
                    Config {
                        natural_spawning: false,
                        seed: 42,
                        flat: true,
                        survival: !creative,
                        save: save.clone(),
                        source: None,
                    },
                    Catalog::load(std::path::Path::new("assets")).unwrap(),
                )
                .unwrap();
                sc_validation::stats_inventory_course::prepare(&mut core).unwrap();
                let id = core.local_owner.unwrap();
                let mut server = None;
                let (client, welcome) = if tcp {
                    let credentials = dir.path().join("identity.json");
                    let world_cred =
                        sc_transport::server_connection::world_credentials(dir.path(), core.world_id);
                    std::fs::write(
                        &world_cred,
                        serde_json::to_vec(&core.player(id).unwrap().token).unwrap(),
                    )
                    .unwrap();
                    let stop = Arc::new(AtomicBool::new(false));
                    let runtime = sc_server::server::Runtime::new(
                        core,
                        Some("127.0.0.1:0".parse().unwrap()),
                        stop.clone(),
                        None,
                    )
                    .unwrap();
                    let addr = runtime.address().unwrap();
                    let thread = std::thread::spawn(move || sc_server::server::run(runtime, false));
                    server = Some((stop, thread));
                    Client::remote(addr, "UI".into(), &credentials).unwrap()
                } else {
                    let (host, io, resume, local_mods) = sc_server::server::start_local(core, None).unwrap();
                    Client::connect_local(host, io, Some(("Player".into(), false, String::new())), resume, local_mods).unwrap()
                };
                let mut game = Session::from_welcome(&welcome);
                game.page = Page::Stats;
                game.started = true;
                game.sound = false;
                let catalog = Catalog::load(std::path::Path::new("assets")).unwrap();
                let world = welcome.replica(&catalog);
                let scale = 0.7;
                let mut app = App::new();
                app.add_plugins((bevy::app::TaskPoolPlugin::default(), AssetPlugin::default()))
                    .insert_resource(game)
                    .insert_resource(client)
                    .insert_resource(world)
                    .init_resource::<sc_client::options::Options>()
                    .insert_resource(Time::<()>::default())
                    .insert_resource(Time::<Real>::default())
                    .insert_resource(Gesture::default())
                    .insert_resource(sc_ui_hud::vital_stats_ui::DialogState::default())
                    .insert_resource(UiScale(scale))
                    .insert_resource(sc_i18n::i18n::I18n::new(Some("en-US"), None).unwrap())
                    .insert_resource(ButtonInput::<KeyCode>::default())
                    .insert_resource(ButtonInput::<MouseButton>::default())
                    .insert_resource(AccumulatedMouseMotion::default())
                    .insert_resource(AccumulatedMouseScroll::default())
                    .insert_resource(sc_world::throwable::Profiles::load().unwrap())
                    .add_message::<WindowEvent>()
                    .add_systems(
                        Update,
                        (
                            sc_client::client::receive,
                            input,
                            sc_ui_hud::player_input::move_player,
                            sc_client::client::send_input,
                        )
                            .chain(),
                    );
                app.world_mut().spawn((
                    sc_client::Player::default(),
                    Transform::from_translation(Vec3::from_array(welcome.you.position)),
                    GlobalTransform::default(),
                ));
                let mut native = Window::default();
                native.resolution.set_scale_factor_override(Some(dpi));
                let window = app.world_mut().spawn((native, PrimaryWindow)).id();
                for index in 0..7 {
                    app.world_mut().spawn((
                        Cell(index),
                        ComputedNode {
                            size: Vec2::splat(72. * scale * dpi),
                            ..default()
                        },
                        UiGlobalTransform::from_xy(
                            (200. + index as f32 * 72. * scale) * dpi,
                            600. * dpi,
                        ),
                        InheritedVisibility::VISIBLE,
                    ));
                }
                // A stale visible geometry cache for a hidden crafting slot must not be actionable.
                app.world_mut().spawn((
                    Cell(26),
                    ComputedNode {
                        size: Vec2::splat(72. * scale * dpi),
                        ..default()
                    },
                    UiGlobalTransform::from_xy(200. * dpi, 400. * dpi),
                    InheritedVisibility::VISIBLE,
                ));
                app.world_mut()
                    .resource_mut::<Client>()
                    .queue(Intent::InspectStats);
                flush(&mut app, &save);
                assert!(
                    app.world().resource::<Session>().stats.is_some(),
                    "creative={creative}, tcp={tcp}, dpi={dpi}"
                );
                let initial_craft = app.world().resource::<Session>().personal_crafting.clone();
                // The source drag threshold is in scaled root units, not DPI
                // pixels. Exact threshold stays a click; the next point drags.
                pointer(&mut app, window, Vec2::new(200., 600.));
                button(&mut app, window, MouseButton::Left, true);
                frame(&mut app);
                pointer(&mut app, window, Vec2::new(200. + 10. * scale, 600.));
                frame(&mut app);
                assert!(
                    !app.world()
                        .resource::<Gesture>()
                        .pressed
                        .as_ref()
                        .unwrap()
                        .dragging
                );
                pointer(&mut app, window, Vec2::new(200. + 10. * scale + 0.1, 600.));
                frame(&mut app);
                assert!(
                    app.world()
                        .resource::<Gesture>()
                        .pressed
                        .as_ref()
                        .unwrap()
                        .dragging
                );
                app.world_mut().write_message(WindowEvent::WindowFocused(
                    bevy::window::WindowFocused {
                        window,
                        focused: false,
                    },
                ));
                frame(&mut app);
                let frames = trace["frames"].as_array().unwrap();
                for expected in frames {
                    let op = expected["op"].as_str().unwrap();
                    match op {
                        "initial" => {}
                        "click6" => click(&mut app, window, 6, MouseButton::Left, scale),
                        "special0_no_visible_other" => {
                            click(&mut app, window, 0, MouseButton::Right, scale)
                        }
                        "hold0" | "hold2" => {
                            let index = if op == "hold0" { 0 } else { 2 };
                            pointer(
                                &mut app,
                                window,
                                Vec2::new(200. + index as f32 * 72. * scale, 600.),
                            );
                            button(&mut app, window, MouseButton::Left, true);
                            frame(&mut app);
                            app.world_mut()
                                .resource_mut::<Time>()
                                .advance_by(Duration::from_millis(550));
                            app.update();
                            button(&mut app, window, MouseButton::Left, false);
                            frame(&mut app);
                        }
                        "split0_to3" => click(&mut app, window, 3, MouseButton::Left, scale),
                        "cancel_split0" => click(&mut app, window, 0, MouseButton::Left, scale),
                        "drag0_to2" => drag(&mut app, window, 0, 2, MouseButton::Left, scale),
                        "single2_to4" => drag(&mut app, window, 2, 4, MouseButton::Right, scale),
                        "failed_split2_to1_selects1" => {
                            click(&mut app, window, 1, MouseButton::Left, scale)
                        }
                        "split_drag2_to5" => drag(&mut app, window, 2, 5, MouseButton::Left, scale),
                        "dialog_blocks_click" => {
                            app.world_mut()
                                .resource_mut::<sc_ui_hud::vital_stats_ui::DialogState>()
                                .topic = Some(sc_ui_hud::vital_stats_ui::Field::Health);
                            click(&mut app, window, 0, MouseButton::Left, scale);
                        }
                        "dialog_keeps_split" => {
                            app.world_mut()
                                .resource_mut::<sc_ui_hud::vital_stats_ui::DialogState>()
                                .topic = None;
                            frame(&mut app);
                        }
                        "split2_to6_after_dialog" => {
                            click(&mut app, window, 6, MouseButton::Left, scale)
                        }
                        "modal_change_clears_split" => {
                            app.world_mut().resource_mut::<Session>().page = Page::Craft;
                            frame(&mut app);
                        }
                        _ => panic!("Unknown original operation {op}"),
                    }
                    flush(&mut app, &save);
                    let game = app.world().resource::<Session>();
                    assert!(
                        !game.notice.contains("Server rejected action"),
                        "Unexpected inventory rejection: {op}"
                    );
                    let gesture = app.world().resource::<Gesture>();
                    let slots: Vec<_> = (0..7)
                        .map(|i| {
                            let s = game.inventory.slot(i);
                            [s.value, s.count]
                        })
                        .collect();
                    assert_eq!(
                        serde_json::json!(slots),
                        expected["slots"],
                        "{creative}/{tcp}/{dpi}/{op}"
                    );
                    assert_eq!(
                        game.selected as u64,
                        expected["active"].as_u64().unwrap(),
                        "{op}"
                    );
                    let split = expected["has_split"]
                        .as_bool()
                        .unwrap()
                        .then(|| expected["split"].as_u64().unwrap() as usize);
                    assert_eq!(gesture.split, split, "{op}");
                    let saved: serde_json::Value =
                        serde_json::from_slice(&std::fs::read(&save).unwrap()).unwrap();
                    assert_eq!(
                        saved["players"][id.to_string()]["view"]["selected"],
                        expected["active"],
                        "server selected: {op}"
                    );
                    assert_eq!(
                        serde_json::to_value(&game.personal_crafting).unwrap(),
                        serde_json::to_value(&initial_craft).unwrap(),
                        "Hidden crafting changed: {op}"
                    );
                }
                // Return to Stats and click a stale hidden crafting hit-box: no transfer.
                app.world_mut().resource_mut::<Session>().page = Page::Stats;
                frame(&mut app);
                let before = app.world().resource::<Session>().inventory.clone();
                pointer(&mut app, window, Vec2::new(200., 400.));
                button(&mut app, window, MouseButton::Left, true);
                button(&mut app, window, MouseButton::Left, false);
                frame(&mut app);
                flush(&mut app, &save);
                assert_eq!(app.world().resource::<Session>().inventory, before);
                // A dialog must retain cursor movement while swallowing clicks.
                app.world_mut()
                    .resource_mut::<sc_ui_hud::vital_stats_ui::DialogState>()
                    .topic = Some(sc_ui_hud::vital_stats_ui::Field::Health);
                pointer(&mut app, window, Vec2::new(200. + 6. * 72. * scale, 600.));
                button(&mut app, window, MouseButton::Left, true);
                button(&mut app, window, MouseButton::Left, false);
                frame(&mut app);
                app.world_mut()
                    .resource_mut::<sc_ui_hud::vital_stats_ui::DialogState>()
                    .topic = None;
                button(&mut app, window, MouseButton::Left, true);
                button(&mut app, window, MouseButton::Left, false);
                frame(&mut app);
                flush(&mut app, &save);
                assert_eq!(app.world().resource::<Session>().selected, 6);
                cases.push(serde_json::json!({"creative":creative,"tcp":tcp,"dpi":dpi,"source_frames":frames.len(),"actual_receive_send_server_app":true,"hidden_crafting_unchanged":true,"no_post_runtime_inventory_or_core_writes":true}));
                drop(app);
                if let Some((stop, thread)) = server {
                    stop.store(true, Ordering::Release);
                    thread.join().unwrap().unwrap();
                }
            }
        }
    }
    std::fs::write(
        "validation/stats-inventory-window-event-report.json",
        serde_json::to_vec_pretty(&cases).unwrap(),
    )
    .unwrap();
}
