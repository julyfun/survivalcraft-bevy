//! Private GPU acceptance using ordinary keyboard state and picking WindowEvents.
//! Session, Client, Core, inventory and camera are read-only to this driver.
use sc_client::{
    Page,
    Session,
    client::Client,
};
use crate::sleep_course::Kind;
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
    kind: Option<Kind>,
    stage: u8,
    frames: u32,
    pending: bool,
    images: Vec<serde_json::Value>,
    states: Vec<serde_json::Value>,
    saved: u64,
    portrait_started: bool,
    portrait_ready: bool,
    refusal_frames: u8,
}
impl Capture {
    pub fn new(kind: Option<Kind>) -> Self {
        Self {
            kind,
            ..Default::default()
        }
    }
}
#[derive(Component)]
struct Shot(String, String);
#[expect(
    clippy::too_many_arguments,
    reason = "read-only native observer and ordinary input-event writers"
)]
pub fn drive(
    mut commands: Commands,
    mut state: ResMut<Capture>,
    game: Res<Session>,
    client: Res<Client>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut events: MessageWriter<WindowEvent>,
    mut keyboard: MessageWriter<KeyboardInput>,
    window: Single<(Entity, &Window, &CursorOptions), With<PrimaryWindow>>,
    button: Query<
        (&ComputedNode, &UiGlobalTransform, &InheritedVisibility),
        With<sc_ui_hud::sleep_ui::SleepButton>,
    >,
    landscape: Res<sc_render::render::Landscape>,
    icons: Res<sc_render::item_models::Icons>,
    clothing: Res<sc_render::clothing_view::Presentation>,
    time: Res<Time<Real>>,
    locale: Res<sc_i18n::i18n::I18n>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(kind) = state.kind else { return };
    assert!(
        time.elapsed_secs() < 100.,
        "Sleep native timeout at stage {}, page {:?}, status {:?}, notice {}",
        state.stage,
        game.page,
        game.sleep,
        game.notice
    );
    if state.pending {
        return;
    }
    assert_eq!(window.2.grab_mode, CursorGrabMode::None);
    state.frames += 1;
    let key = |keys: &mut ButtonInput<KeyCode>,
               keyboard: &mut MessageWriter<KeyboardInput>,
               code,
               logical,
               pressed| {
        if pressed {
            keys.press(code)
        } else {
            keys.release(code)
        }
        keyboard.write(KeyboardInput {
            window: window.0,
            key_code: code,
            logical_key: logical,
            text: None,
            state: if pressed {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            },
            repeat: false,
        });
    };
    let mut shot = None;
    let forced = matches!(kind, Kind::Forced);
    let open = matches!(kind, Kind::Open);
    if game.clothing_open
        && !state.portrait_started
        && let Some(target) = &clothing.target
    {
        commands
            .spawn(bevy::render::gpu_readback::Readback::texture(
                target.clone(),
            ))
            .observe(portrait);
        state.portrait_started = true;
    }
    let ready = client.connected
        && game.playing
        && landscape.meshes.len() >= 49
        && client.tick > 5
        && time.elapsed_secs() > 3.
        && (forced || icons.image(162).is_some());
    if forced {
        match state.stage {
            0 if ready
                && game.sleep.as_ref().is_some_and(|s| {
                    s.factor == 1.
                        && s.message == Some(sc_world::sleep::Message::Unconscious)
                        && s.message_factor > 0.9
                }) =>
            {
                shot = Some("unconscious");
            }
            1 => {
                if state.frames == 1 {
                    key(
                        &mut keys,
                        &mut keyboard,
                        KeyCode::KeyW,
                        Key::Character("w".into()),
                        true,
                    );
                }
                if state.frames == 3 {
                    key(
                        &mut keys,
                        &mut keyboard,
                        KeyCode::KeyW,
                        Key::Character("w".into()),
                        false,
                    );
                }
                if state.frames == 12 {
                    assert!(
                        game.sleep
                            .as_ref()
                            .is_some_and(|s| s.sleeping && !s.manual_wake)
                    );
                }
                if game
                    .sleep
                    .as_ref()
                    .is_some_and(|s| !s.sleeping && s.factor == 0.)
                {
                    shot = Some("recovered");
                }
            }
            _ => {}
        }
    } else {
        match state.stage {
            0 if ready => {
                shot = Some("awake");
            }
            1 => {
                if state.frames == 1 {
                    key(
                        &mut keys,
                        &mut keyboard,
                        KeyCode::KeyC,
                        Key::Character("c".into()),
                        true,
                    );
                }
                if state.frames == 3 {
                    key(
                        &mut keys,
                        &mut keyboard,
                        KeyCode::KeyC,
                        Key::Character("c".into()),
                        false,
                    );
                }
                if state.frames > 12
                    && game.page == Page::Craft
                    && game.clothing_open
                    && state.portrait_ready
                    && button
                        .iter()
                        .any(|(n, _, v)| v.get() && n.size().min_element() > 1.)
                {
                    shot = Some("body");
                }
            }
            2 => {
                // A periodic fatigue reminder can replace a refusal in the same
                // authority frame. Retry the ordinary button until it is shown.
                let click_frame = if open {
                    (state.frames - 1) % 45 + 1
                } else {
                    state.frames
                };
                if click_frame <= 6 {
                    let Some((_, transform, _)) = button
                        .iter()
                        .find(|(n, _, v)| v.get() && n.size().min_element() > 1.)
                    else {
                        return;
                    };
                    if click_frame == 1 {
                        events.write(WindowEvent::CursorMoved(CursorMoved {
                            window: window.0,
                            position: transform.translation / window.1.scale_factor(),
                            delta: None,
                        }));
                    }
                    if click_frame == 3 || click_frame == 5 {
                        events.write(WindowEvent::MouseButtonInput(MouseButtonInput {
                            window: window.0,
                            button: MouseButton::Left,
                            state: if click_frame == 3 {
                                ButtonState::Pressed
                            } else {
                                ButtonState::Released
                            },
                        }));
                    }
                }
                if open {
                    state.refusal_frames = if game.notice
                        == sc_ui_hud::sleep_ui::notice(sc_world::sleep::Notice::Shelter, &locale)
                    {
                        state.refusal_frames.saturating_add(1)
                    } else {
                        0
                    };
                    if state.refusal_frames > 15 {
                        assert_eq!(game.page, Page::Craft);
                        assert!(game.sleep.as_ref().is_some_and(|s| !s.sleeping));
                        shot = Some("no-shelter");
                    }
                } else if game
                    .sleep
                    .as_ref()
                    .is_some_and(|s| s.sleeping && s.factor > 0.55 && s.factor < 0.9)
                {
                    assert_eq!(game.page, Page::Home);
                    shot = Some("falling-asleep");
                }
            }
            3 if !open => {
                if state.frames == 1 {
                    key(
                        &mut keys,
                        &mut keyboard,
                        KeyCode::KeyC,
                        Key::Character("c".into()),
                        true,
                    );
                }
                if state.frames == 3 {
                    key(
                        &mut keys,
                        &mut keyboard,
                        KeyCode::KeyC,
                        Key::Character("c".into()),
                        false,
                    );
                }
                if state.frames == 8 {
                    assert_eq!(game.page, Page::Home);
                    assert!(game.sleep.as_ref().is_some_and(|s| s.sleeping));
                }
                if game.sleep.as_ref().is_some_and(|s| {
                    s.sleeping
                        && s.factor == 1.
                        && s.manual_wake
                        && s.message == Some(sc_world::sleep::Message::Wake)
                        && s.message_factor > 0.9
                }) {
                    shot = Some("asleep");
                }
            }
            4 if !open => {
                if state.frames == 1 {
                    key(
                        &mut keys,
                        &mut keyboard,
                        KeyCode::KeyW,
                        Key::Character("w".into()),
                        true,
                    );
                }
                if state.frames == 3 {
                    key(
                        &mut keys,
                        &mut keyboard,
                        KeyCode::KeyW,
                        Key::Character("w".into()),
                        false,
                    );
                }
                if state.frames > 12
                    && game
                        .sleep
                        .as_ref()
                        .is_some_and(|s| !s.sleeping && s.factor == 0.)
                {
                    shot = Some("awake-again");
                }
            }
            _ => {}
        }
    }
    let finishing = if forced {
        state.stage == 2
    } else if open {
        state.stage == 3
    } else {
        state.stage == 5
    };
    if finishing {
        if state.frames == 1 {
            state.saved = client.saves_received;
        }
        if state.frames == 1 || state.frames == 15 {
            key(&mut keys, &mut keyboard, KeyCode::Escape, Key::Escape, true);
        }
        if state.frames == 3 || state.frames == 17 {
            key(
                &mut keys,
                &mut keyboard,
                KeyCode::Escape,
                Key::Escape,
                false,
            );
        }
        if state.frames > 25 && !game.playing && client.saves_received > state.saved {
            let report = serde_json::json!({"kind":kind.name(),"locale":locale.code(),"protocol":sc_world::protocol::VERSION,"images":state.images,"states":state.states,"ordinary_keyboard_and_picking_events":true,"core_session_client_camera_mutation":false,"physical_input_claimed":false,"save_acknowledged":true});
            if !sc_client::capture_output::json(
                &mut exit,
                format!(
                    "validation/sleep-native-{}-{}.json",
                    kind.name(),
                    locale.code()
                ),
                &report,
            ) {
                return;
            }
            state.kind = None;
            exit.write(AppExit::Success);
        }
    }
    if let Some(name) = shot {
        state.states.push(serde_json::json!({"name":name,"page":format!("{:?}",game.page),"sleep":game.sleep,"health":game.health,"elapsed":game.elapsed,"tick":client.tick,"notice":game.notice,"clothing_open":game.clothing_open}));
        let stamp = sc_client::capture_output::timestamp_nanos();
        let filename = format!("sleep-{}-{}-{name}-{stamp}.png", kind.name(), locale.code());
        commands
            .spawn((Screenshot::primary_window(), Shot(name.into(), filename)))
            .observe(captured);
        state.pending = true;
    }
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut state: ResMut<Capture>,
    game: Res<Session>,
    locale: Res<sc_i18n::i18n::I18n>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(shot) = shots.get(event.entity) else {
        return;
    };
    if shot.0 == "no-shelter"
        && game.notice != sc_ui_hud::sleep_ui::notice(sc_world::sleep::Notice::Shelter, &locale)
    {
        state.states.pop();
        state.pending = false;
        state.refusal_frames = 0;
        return;
    }
    let Some(image) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot decode sleep capture screenshot",
        event.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
    let rgb = image.to_rgb8();
    let floating_pixels = rgb
        .enumerate_pixels()
        .filter(|(x, y, p)| {
            *x > rgb.width() / 4
                && *x < 3 * rgb.width() / 4
                && *y > rgb.height() / 4
                && *y < 3 * rgb.height() / 4
                && p.0.iter().any(|v| *v > 150)
        })
        .count();
    let caption_pixels = rgb
        .enumerate_pixels()
        .filter(|(x, y, p)| {
            *x > rgb.width() / 10
                && *x < 9 * rgb.width() / 10
                && *y > rgb.height() - 65
                && *y < rgb.height() - 10
                && p.0.iter().any(|v| *v > 30)
        })
        .count();
    if matches!(shot.0.as_str(), "asleep" | "unconscious") {
        let sum: u64 = rgb
            .pixels()
            .map(|p| p.0.into_iter().map(u64::from).sum::<u64>())
            .sum();
        if sum as f64 / (rgb.width() as f64 * rgb.height() as f64 * 3.) > 15.
            || floating_pixels < 30
            || caption_pixels < 30
        {
            state.states.pop();
            state.pending = false;
            return;
        }
    }
    if matches!(
        shot.0.as_str(),
        "awake" | "body" | "awake-again" | "no-shelter" | "recovered"
    ) {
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
    let lit = rgb.pixels().filter(|p| p.0.iter().any(|v| *v > 20)).count();
    assert!(lit > 20, "Sleep screenshot lost its overlay/scene");
    if sc_client::capture_output::require_result(
        &mut exit,
        "Cannot save sleep capture screenshot",
        image.save(format!("validation/{}", shot.1)),
    )
    .is_none()
    {
        return;
    }
    state.images.push(serde_json::json!({"name":shot.0,"file":shot.1,"size":[image.width(),image.height()],"lit_pixels":lit,"floating_pixels":floating_pixels,"caption_pixels":caption_pixels}));
    state.pending = false;
    state.stage += 1;
    state.frames = 0;
}
fn portrait(event: On<bevy::render::gpu_readback::ReadbackComplete>, mut state: ResMut<Capture>) {
    let Some(image) = sc_render::clothing_view::portrait_image(&event.data) else {
        return;
    };
    let data = image.data.as_deref().unwrap_or_default();
    let pixels: Vec<_> = data.chunks_exact(4).filter(|p| p[3] > 0).collect();
    let colors: std::collections::BTreeSet<_> =
        pixels.iter().map(|p| [p[0], p[1], p[2], p[3]]).collect();
    state.portrait_ready =
        pixels.len() > 1000 && pixels.len() < data.len() / 4 * 3 / 4 && colors.len() > 16;
}
