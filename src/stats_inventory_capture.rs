//! Isolated normal event adapter and passive GPU observer; no replica/Core writes.
use crate::{
    Page, Session,
    client::Client,
    inventory_ui::{Cell, DragDiagnostics, SplitLabel},
    protocol::Intent,
    vital_stats_ui::{Action, DialogState, Field},
};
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
    frame: u32,
    since: f64,
    sent: bool,
    pending: bool,
    saved: u64,
    preview_bits: u32,
    states: Vec<serde_json::Value>,
    previews: Vec<serde_json::Value>,
    images: Vec<serde_json::Value>,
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
struct Shot {
    file: String,
    advance: bool,
}
fn key(
    keys: &mut ButtonInput<KeyCode>,
    keyboard: &mut MessageWriter<KeyboardInput>,
    window: Entity,
    code: KeyCode,
    pressed: bool,
) {
    if pressed {
        keys.press(code);
    } else {
        keys.release(code);
    }
    keyboard.write(KeyboardInput {
        window,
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
}
fn point(events: &mut MessageWriter<WindowEvent>, window: Entity, p: Vec2) {
    events.write(WindowEvent::CursorMoved(CursorMoved {
        window,
        position: p,
        delta: None,
    }));
}
fn button(
    events: &mut MessageWriter<WindowEvent>,
    window: Entity,
    which: MouseButton,
    pressed: bool,
) {
    events.write(WindowEvent::MouseButtonInput(MouseButtonInput {
        window,
        button: which,
        state: if pressed {
            ButtonState::Pressed
        } else {
            ButtonState::Released
        },
    }));
}
#[expect(
    clippy::too_many_arguments,
    reason = "read-only UI geometry and ordinary native event adapters"
)]
pub fn drive(
    mut state: ResMut<Capture>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    time: Res<Time<Real>>,
    window: Single<(Entity, &Window, &CursorOptions), With<PrimaryWindow>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut keyboard: MessageWriter<KeyboardInput>,
    mut events: MessageWriter<WindowEvent>,
    cells: Query<(
        &Cell,
        &ComputedNode,
        &UiGlobalTransform,
        &InheritedVisibility,
    )>,
    buttons: Query<(
        &Action,
        &ComputedNode,
        &UiGlobalTransform,
        &InheritedVisibility,
    )>,
    landscape: Res<crate::render::Landscape>,
    icons: Res<crate::item_models::Icons>,
) {
    if !state.enabled || state.pending {
        return;
    }
    assert!(
        time.elapsed_secs() < 110.,
        "Stats inventory timeout stage {} frame {} page {:?}",
        state.stage,
        state.frame,
        game.page
    );
    assert_eq!(window.2.grab_mode, CursorGrabMode::None);
    if state.stage == 0
        && !(client.connected
            && landscape.meshes.len() >= 49
            && icons.image(9).is_some()
            && icons.image(3).is_some()
            && time.elapsed_secs() > 3.)
    {
        return;
    }
    if state.frame == 0 {
        state.since = time.elapsed_secs_f64();
    }
    state.frame += 1;
    let f = state.frame;
    let center = |i| {
        cells
            .iter()
            .find(|(c, n, _, v)| c.0 == i && v.get() && n.size().min_element() > 1.)
            .map(|(_, _, t, _)| t.translation / window.1.scale_factor())
    };
    let action = |wanted: Action| {
        buttons
            .iter()
            .find(|(a, n, _, v)| {
                std::mem::discriminant(*a) == std::mem::discriminant(&wanted)
                    && match (**a, wanted) {
                        (Action::Link(a), Action::Link(b)) => a == b,
                        _ => true,
                    }
                    && v.get()
                    && n.size().min_element() > 1.
            })
            .map(|(_, _, t, _)| t.translation / window.1.scale_factor())
    };
    let (from, to, which, hold) = match state.stage {
        1 => (Some(6), None, MouseButton::Left, false),
        2 => (Some(0), None, MouseButton::Right, false),
        3 => (Some(0), None, MouseButton::Left, true),
        4 => (Some(3), None, MouseButton::Left, false),
        5 => (Some(0), None, MouseButton::Left, false),
        6 => (Some(0), Some(2), MouseButton::Left, false),
        7 => (Some(2), Some(4), MouseButton::Right, false),
        8 => (Some(2), None, MouseButton::Left, true),
        9 => (Some(1), None, MouseButton::Left, false),
        10 => (Some(2), Some(5), MouseButton::Left, false),
        13 => (Some(6), None, MouseButton::Left, false),
        16 => (Some(4), None, MouseButton::Left, false),
        _ => (None, None, MouseButton::Left, false),
    };
    if let Some(from) = from {
        if f == 1 {
            if let Some(p) = center(from) {
                point(&mut events, window.0, p);
            } else {
                state.frame = 0;
                return;
            }
        }
        if f == 3 {
            button(&mut events, window.0, which, true);
        }
        if f == 5 {
            if state.stage == 16 {
                point(
                    &mut events,
                    window.0,
                    Vec2::new(window.1.width() * 0.9, window.1.height() * 0.2),
                );
            } else if let Some(p) = to.and_then(center) {
                point(&mut events, window.0, p);
            }
        }
        if !state.sent
            && ((!hold && f == 7) || (hold && time.elapsed_secs_f64() - state.since > 0.7))
        {
            button(&mut events, window.0, which, false);
            state.sent = true;
        }
    } else {
        match state.stage {
            0 => {
                if f == 1 || f == 3 {
                    key(&mut keys, &mut keyboard, window.0, KeyCode::KeyC, f == 1);
                }
                if f == 21 {
                    if let Some(p) = action(Action::Entry) {
                        point(&mut events, window.0, p);
                    } else {
                        state.frame = 20;
                        return;
                    }
                }
                if f == 23 || f == 25 {
                    button(&mut events, window.0, MouseButton::Left, f == 23);
                }
                if f == 25 {
                    state.sent = true;
                }
            }
            11 | 15 => {
                let wanted = if state.stage == 11 {
                    Action::Link(Field::Health)
                } else {
                    Action::Entry
                };
                if f == 1 {
                    if let Some(p) = action(wanted) {
                        point(&mut events, window.0, p);
                    } else {
                        state.frame = 0;
                        return;
                    }
                }
                if f == 3 || f == 5 {
                    button(&mut events, window.0, MouseButton::Left, f == 3);
                }
                if state.stage == 11 {
                    if f == 17
                        && let Some(p) = center(0)
                    {
                        point(&mut events, window.0, p);
                    }
                    if f == 19 || f == 21 {
                        button(&mut events, window.0, MouseButton::Left, f == 19);
                    }
                    if f == 21 {
                        state.sent = true;
                    }
                } else if f == 5 {
                    state.sent = true;
                }
            }
            12 | 14 | 17 => {
                let code = match state.stage {
                    12 => KeyCode::Enter,
                    14 => KeyCode::KeyC,
                    _ => KeyCode::KeyQ,
                };
                if f == 1 || f == 3 {
                    key(&mut keys, &mut keyboard, window.0, code, f == 1);
                }
                if f == 3 {
                    state.sent = true;
                }
            }
            18 if f == 1 => {
                state.saved = client.saves_received;
                client.queue(Intent::Save);
                state.sent = true;
            }
            _ => {}
        }
    }
}
#[expect(
    clippy::too_many_arguments,
    reason = "passive native acceptance snapshots"
)]
pub fn observe(
    mut commands: Commands,
    mut state: ResMut<Capture>,
    game: Res<Session>,
    client: Res<Client>,
    dialog: Res<DialogState>,
    drag: Res<DragDiagnostics>,
    time: Res<Time<Real>>,
    splits: Query<(&SplitLabel, &Visibility, &InheritedVisibility)>,
    locale: Res<crate::i18n::I18n>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut exit: MessageWriter<AppExit>,
) {
    if !state.enabled || state.pending {
        return;
    }
    let preview = matches!(state.stage, 6 | 7 | 10 | 16)
        && drag.visible
        && state.preview_bits & (1 << state.stage) == 0;
    if !preview
        && (!state.sent
            || time.elapsed_secs_f64() - state.since
                < if matches!(state.stage, 0 | 3 | 8) {
                    1.0
                } else {
                    0.5
                })
    {
        return;
    }
    if state.stage == 0 && (game.page != Page::Stats || game.stats.is_none()) {
        return;
    }
    if state.stage == 11 && !dialog.open() {
        return;
    }
    if state.stage == 12 && dialog.open() {
        return;
    }
    if state.stage == 14 && !(game.page == Page::Craft && game.clothing_open) {
        return;
    }
    if state.stage == 15 && game.page != Page::Stats {
        return;
    }
    if !preview && state.stage == 16 && game.inventory.slot(4).count != 0 {
        return;
    }
    if state.stage == 17 && game.inventory.slot(1).count != 0 {
        return;
    }
    if state.stage == 18 && client.saves_received <= state.saved {
        return;
    }
    let split = splits
        .iter()
        .find(|(_, v, g)| **v == Visibility::Inherited && g.get())
        .map(|(c, _, _)| c.0);
    let stage = state.stage;
    let data = serde_json::json!({"stage":stage,"page":format!("{:?}",game.page),"selected":game.selected,"inventory":game.inventory,"personal_crafting":game.personal_crafting,"dialog":dialog.open(),"split":split,"drag":{"visible":drag.visible,"from":drag.from,"count":drag.count,"over":drag.over},"pickables":client.pickables,"tick":client.tick});
    if preview {
        state.preview_bits |= 1 << stage;
        state.previews.push(data);
    } else {
        state.states.push(data);
    }
    if stage == 18 {
        let report = serde_json::json!({"normal_window_events_and_keyboard_adapter":true,"physical_input_claimed":false,"post_runtime_core_inventory_or_camera_writes":false,"save_acknowledged":true,"locale":locale.code(),"creative":!game.survival,"dpi":window.scale_factor(),"physical_size":[window.physical_width(),window.physical_height()],"states":state.states,"previews":state.previews,"images":state.images});
        std::fs::write(
            format!(
                "validation/stats-inventory-native-{}-{}-dpi{}.json",
                if game.survival {
                    "Survival"
                } else {
                    "Creative"
                },
                locale.code(),
                window.scale_factor()
            ),
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
        state.enabled = false;
        exit.write(AppExit::Success);
        return;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let file = format!(
        "stats-inventory-ui-{}-{}-dpi{}-{stage}-{}-{stamp}.png",
        if game.survival {
            "Survival"
        } else {
            "Creative"
        },
        locale.code(),
        window.scale_factor(),
        if preview { "drag" } else { "after" }
    );
    state
        .images
        .push(serde_json::json!({"stage":stage,"preview":preview,"file":file}));
    state.pending = true;
    commands
        .spawn((
            Screenshot::primary_window(),
            Shot {
                file,
                advance: !preview,
            },
        ))
        .observe(captured);
}
fn captured(event: On<ScreenshotCaptured>, shots: Query<&Shot>, mut state: ResMut<Capture>) {
    let shot = shots.get(event.entity).unwrap();
    event
        .image
        .clone()
        .try_into_dynamic()
        .unwrap()
        .save(format!("validation/{}", shot.file))
        .unwrap();
    if shot.advance {
        state.stage += 1;
        state.frame = 0;
        state.sent = false;
    }
    state.pending = false;
}
