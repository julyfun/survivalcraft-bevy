//! Private native replay: scene preparation precedes Runtime. This observer can
//! only read Session/Client and send normal keyboard/picking window events.
use sc_client::{
    Page,
    Session,
    client::Client,
};
use sc_ui_hud::vital_stats_ui::{Action, DialogState, Field};
use bevy::{
    input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
        mouse::MouseButtonInput,
    },
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::{CursorGrabMode, CursorMoved, CursorOptions, PrimaryWindow, WindowEvent},
};
#[derive(Resource, Default)]
pub struct Capture {
    enabled: bool,
    stage: u8,
    frames: u32,
    pending: bool,
    images: Vec<serde_json::Value>,
    states: Vec<serde_json::Value>,
    elapsed: f64,
    position: Vec3,
    health: f32,
    saved: u64,
    item_count: u32,
    pickables: usize,
}
impl Capture {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..default()
        }
    }
}
#[derive(Component)]
struct Shot(String, String);
#[expect(
    clippy::too_many_arguments,
    reason = "read-only UI observer and ordinary event writers"
)]
pub fn drive(
    mut commands: Commands,
    mut state: ResMut<Capture>,
    game: Res<Session>,
    client: Res<Client>,
    dialog: Res<DialogState>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut events: MessageWriter<WindowEvent>,
    mut keyboard: MessageWriter<KeyboardInput>,
    scroll: (
        ResMut<bevy::input::mouse::AccumulatedMouseScroll>,
        Single<&ScrollPosition, With<sc_ui_hud::vital_stats_ui::Scroll>>,
    ),
    window: Single<(Entity, &Window, &CursorOptions), With<PrimaryWindow>>,
    buttons: Query<(
        &Action,
        &ComputedNode,
        &UiGlobalTransform,
        &InheritedVisibility,
    )>,
    camera: Single<&Transform, With<sc_client::Player>>,
    visuals: (
        Res<sc_render::render::Landscape>,
        Res<sc_render::item_models::Icons>,
    ),
    time: Res<Time<Real>>,
    locale: Res<sc_i18n::i18n::I18n>,
    mut exit: MessageWriter<AppExit>,
) {
    let (landscape, icons) = visuals;
    let (mut scroll_input, viewport) = scroll;
    if !state.enabled {
        return;
    }
    assert!(
        time.elapsed_secs() < 110.,
        "Statistics native timeout stage {} page {:?} topic {:?} notice {}",
        state.stage,
        game.page,
        dialog.topic,
        game.notice
    );
    assert_eq!(window.2.grab_mode, CursorGrabMode::None);
    if state.pending {
        return;
    }
    state.frames += 1;
    let frame = state.frames;
    let mut key = |code, pressed| {
        if pressed {
            keys.press(code);
        } else {
            keys.release(code);
        }
        keyboard.write(KeyboardInput {
            window: window.0,
            key_code: code,
            logical_key: Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified),
            text: None,
            state: if pressed {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            },
            repeat: false,
        });
    };
    let mut click = |action: Action, f: u32| {
        let same = |a: &Action| match (*a, action) {
            (Action::Entry, Action::Entry)
            | (Action::Choke, Action::Choke)
            | (Action::Ok, Action::Ok) => true,
            (Action::Link(a), Action::Link(b)) => a == b,
            _ => false,
        };
        let Some((_, _, transform, _)) = buttons
            .iter()
            .find(|(a, n, _, v)| same(a) && v.get() && n.size().min_element() > 1.)
        else {
            return;
        };
        if f == 1 {
            events.write(WindowEvent::CursorMoved(CursorMoved {
                window: window.0,
                position: transform.translation / window.1.scale_factor(),
                delta: None,
            }));
        }
        if f == 3 || f == 5 {
            events.write(WindowEvent::MouseButtonInput(MouseButtonInput {
                window: window.0,
                button: MouseButton::Left,
                state: if f == 3 {
                    ButtonState::Pressed
                } else {
                    ButtonState::Released
                },
            }));
        }
    };
    let mut shot = None;
    match state.stage {
        0 if client.connected
            && game.playing
            && landscape.meshes.len() >= 49
            && icons.image(162).is_some()
            && time.elapsed_secs() > 3. =>
        {
            state.stage = 1;
            state.frames = 0;
        }
        1 => {
            if frame == 1 {
                key(KeyCode::KeyC, true);
            }
            if frame == 3 {
                key(KeyCode::KeyC, false);
            }
            if (20..=25).contains(&frame) {
                click(Action::Entry, frame - 19);
            }
            if frame > 50 && game.page == Page::Stats && game.stats.is_some() {
                shot = Some("stats".to_owned());
            }
        }
        2..=13 => {
            let field = Field::ALL[(state.stage - 2) as usize];
            if frame == 1 {
                key(KeyCode::Enter, true);
            }
            if frame == 3 {
                key(KeyCode::Enter, false);
            }
            if (10..=15).contains(&frame) {
                click(Action::Link(field), frame - 9);
            }
            if frame == 20 {
                assert_eq!(dialog.topic, Some(field));
                state.elapsed = game.elapsed;
                state.position = camera.translation;
                state.item_count = game.inventory.slot(game.selected).count;
                state.pickables = client.pickables.len();
                if state.stage == 2 {
                    key(KeyCode::KeyW, true);
                    key(KeyCode::KeyQ, true);
                    key(KeyCode::KeyC, true);
                }
            }
            if frame == 26 && state.stage == 2 {
                key(KeyCode::KeyW, false);
                key(KeyCode::KeyQ, false);
                key(KeyCode::KeyC, false);
            }
            let check_scroll =
                field == Field::Strength || (field == Field::Health && locale.code() == "en-US");
            if check_scroll && frame == 50 {
                scroll_input.unit = bevy::input::mouse::MouseScrollUnit::Line;
                scroll_input.delta = Vec2::new(0., -20.);
            }
            if frame > 42 {
                assert_eq!(game.page, Page::Stats);
                assert_eq!(game.inventory.slot(game.selected).count, state.item_count);
                assert_eq!(
                    client.pickables.len(),
                    state.pickables,
                    "Modal leaked Q drop"
                );
                assert!(
                    game.elapsed > state.elapsed,
                    "Help incorrectly paused world"
                );
                assert!(
                    camera.translation.distance(state.position) < 0.01,
                    "Modal leaked movement"
                );
                assert!(
                    client.input.axes.iter().all(|v| *v == 0.)
                        && !client.input.dig
                        && !client.input.use_item
                );
                if check_scroll {
                    if frame == 43 {
                        shot = Some(format!("topic-{field:?}-top").to_lowercase());
                    }
                    if frame > 60 {
                        assert!(viewport.0.y > 0., "Long dialog could not scroll");
                        shot = Some(format!("topic-{field:?}").to_lowercase());
                    }
                } else {
                    shot = Some(format!("topic-{field:?}").to_lowercase());
                }
            }
        }
        14 => {
            if frame == 1 {
                key(KeyCode::Escape, true);
            }
            if frame == 3 {
                key(KeyCode::Escape, false);
            }
            if frame == 8 {
                key(KeyCode::KeyC, true);
            }
            if frame == 10 {
                key(KeyCode::KeyC, false);
            }
            if frame == 15 {
                assert_eq!(game.page, Page::Craft);
                assert!(game.clothing_open);
            }
            if (20..=25).contains(&frame) {
                click(Action::Entry, frame - 19);
            }
            if frame == 35 {
                assert_eq!(game.page, Page::Stats);
                key(KeyCode::KeyE, true);
            }
            if frame == 37 {
                key(KeyCode::KeyE, false);
            }
            if frame == 42 {
                assert!(game.playing && game.page == Page::Home);
                key(KeyCode::KeyC, true);
            }
            if frame == 44 {
                key(KeyCode::KeyC, false);
            }
            if (52..=57).contains(&frame) {
                click(Action::Entry, frame - 51);
            }
            if frame > 68 && game.page == Page::Stats && game.stats.is_some() {
                state.health = game.health;
                state.stage = 15;
                state.frames = 0;
            }
        }
        15 => {
            if frame <= 6 {
                click(Action::Choke, frame);
            }
            if frame > 12 && game.health < state.health - 0.09 && game.health > 0. {
                assert!(game.life.as_ref().is_some_and(|s| s.red > 0.));
                shot = Some("choked".to_owned());
            }
        }
        16 => {
            if game.health > 0. {
                click(Action::Choke, (frame - 1) % 12 + 1);
            }
            if frame > 70
                && game.health == 0.
                && let Some(life) = game.life.as_ref().filter(|s| s.respawn_ready)
            {
                assert!(game.stats.is_none());
                assert_eq!(life.cause, "Choked");
                shot = Some("death".to_owned());
            }
        }
        17 => {
            if frame == 1 {
                key(KeyCode::Space, true);
            }
            if frame == 3 {
                key(KeyCode::Space, false);
            }
            if frame > 35 && game.health == 1. && game.playing {
                shot = Some("respawn".to_owned());
            }
        }
        18 => {
            if frame == 1 {
                state.saved = client.saves_received;
                key(KeyCode::Escape, true);
            }
            if frame == 3 {
                key(KeyCode::Escape, false);
            }
            if frame > 25 && !game.playing && client.saves_received > state.saved {
                let report = serde_json::json!({"locale":locale.code(),"mode":game.rules.mode,"protocol":sc_world::protocol::VERSION,"images":state.images,"states":state.states,"normal_keyboard_and_picking":true,"core_session_client_camera_mutation":false,"physical_input_claimed":false,"save_acknowledged":true});
                if !sc_client::capture_output::json(
                    &mut exit,
                    format!(
                        "validation/vital-stats-native-{}-{}.json",
                        game.rules.mode.name(),
                        locale.code()
                    ),
                    &report,
                ) {
                    return;
                }
                state.enabled = false;
                exit.write(AppExit::Success);
            }
        }
        _ => {}
    }
    if let Some(name) = shot {
        let stamp = sc_client::capture_output::timestamp_nanos();
        let file = format!(
            "vital-stats-{}-{}-{name}-{stamp}.png",
            game.rules.mode.name(),
            locale.code()
        );
        state.states.push(serde_json::json!({"name":name,"page":format!("{:?}",game.page),"health":game.health,"elapsed":game.elapsed,"stats":game.stats,"life":game.life,"topic":format!("{:?}",dialog.topic),"scroll_y":viewport.0.y,"tick":client.tick}));
        commands
            .spawn((Screenshot::primary_window(), Shot(name, file)))
            .observe(captured);
        state.pending = true;
    }
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut state: ResMut<Capture>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(shot) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot get shot for vital stats capture",
        shots.get(event.entity),
    ) else {
        return;
    };
    let Some(image) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot decode vital stats capture screenshot",
        event.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
    if matches!(shot.0.as_str(), "stats" | "choked" | "respawn") {
        // CPU mesh counts can lead the first GPU pipeline upload. Observe a
        // rendered scene before accepting the frame, without advancing replay.
        let rgb = image.to_rgb8();
        let ground = rgb
            .enumerate_pixels()
            .filter(|(x, y, p)| {
                *x < rgb.width() / 5
                    && *y > rgb.height() / 2
                    && *y < rgb.height() - 110
                    && ((u16::from(p[0]) * 10 > u16::from(p[2]) * 11
                        && u16::from(p[1]) * 10 > u16::from(p[2]) * 8)
                        || (u16::from(p[1]) * 10 > u16::from(p[2]) * 12
                            && u16::from(p[1]) * 10 > u16::from(p[0]) * 9))
            })
            .count();
        if ground < 5000 {
            state.states.pop();
            state.pending = false;
            return;
        }
    }
    if sc_client::capture_output::require_result(
        &mut exit,
        "Cannot save vital stats capture screenshot",
        image.save(format!("validation/{}", shot.1)),
    )
    .is_none()
    {
        return;
    }
    state.images.push(
        serde_json::json!({"name":shot.0,"file":shot.1,"size":[image.width(),image.height()]}),
    );
    state.pending = false;
    if !shot.0.ends_with("-top") {
        state.stage += 1;
        state.frames = 0;
    }
}
