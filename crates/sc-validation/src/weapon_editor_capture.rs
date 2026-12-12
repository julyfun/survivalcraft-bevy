//! Ordinary window-event replay and read-only renderer/inventory observations.
use sc_client::{
    Page,
    Session,
    client::Client,
};
use sc_ui_hud::inventory_ui::Cell;
use sc_world::protocol::Intent;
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
    pub enabled: bool,
    stage: usize,
    frame: u32,
    since: f64,
    sent: bool,
    pending: bool,
    saved: Option<u64>,
    snapshot: Option<u64>,
    states: Vec<serde_json::Value>,
    images: Vec<String>,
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
struct Shot(String);
#[expect(
    clippy::too_many_arguments,
    reason = "ordinary native events and read-only computed UI geometry"
)]
pub fn drive(
    mut state: ResMut<Capture>,
    game: Res<Session>,
    client: Res<Client>,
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
    ready: Res<sc_render::world_ready::Bridge>,
    large: Query<(&ComputedNode, &UiGlobalTransform), With<sc_ui_hud::weapon_ui::ProcessingOnly>>,
    action: Query<
        (&ComputedNode, &UiGlobalTransform, &InheritedVisibility),
        With<sc_ui_hud::survival_hud::ActionButton>,
    >,
) {
    if !state.enabled || state.pending {
        return;
    }
    assert!(
        time.elapsed_secs() < 140.,
        "weapon editor capture timeout stage {} page {:?}",
        state.stage,
        game.page
    );
    assert_eq!(window.2.grab_mode, CursorGrabMode::None);
    if state.stage == 0
        && state.frame == 0
        && !(client.connected && game.playing && ready.status().ready)
    {
        return;
    }
    if state.frame == 0 {
        state.since = time.elapsed_secs_f64();
    }
    state.frame += 1;
    let f = state.frame;
    // Exercise the normal HUD edit button for crossbow, bow and musket entry. Remaining
    // cases retain G to cover both adapters against the same source course.
    if matches!(state.stage, 0 | 9 | 12) {
        if f == 1 {
            let Some((_, transform, _)) = action
                .iter()
                .find(|(n, _, v)| v.get() && n.size().min_element() > 1.)
            else {
                state.frame = 0;
                return;
            };
            events.write(WindowEvent::CursorMoved(CursorMoved {
                window: window.0,
                position: transform.translation / window.1.scale_factor(),
                delta: None,
            }));
        }
        // Release even if activation has already hidden the HUD button.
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
        if f >= 8 {
            state.sent = true;
        }
        return;
    }
    let key = match state.stage {
        0 | 9 | 12 | 16 => Some(KeyCode::KeyG),
        8 | 11 => Some(KeyCode::KeyG),
        _ => None,
    };
    if let Some(key) = key {
        if f == 1 || f == 3 {
            let pressed = f == 1;
            if pressed {
                keys.press(key);
            } else {
                keys.release(key);
            }
            keyboard.write(KeyboardInput {
                window: window.0,
                key_code: key,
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
        if matches!(state.stage, 8 | 11) && (f == 6 || f == 8) {
            let key = if state.stage == 8 {
                KeyCode::Digit2
            } else {
                KeyCode::Digit7
            };
            let pressed = f == 6;
            if pressed {
                keys.press(key);
            } else {
                keys.release(key);
            }
            keyboard.write(KeyboardInput {
                window: window.0,
                key_code: key,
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
        if f >= 8 {
            state.sent = true;
        }
        return;
    }
    if matches!(state.stage, 2 | 4) {
        if f == 1 {
            events.write(WindowEvent::MouseButtonInput(MouseButtonInput {
                window: window.0,
                button: MouseButton::Left,
                state: ButtonState::Released,
            }));
            state.sent = true;
        }
        return;
    }
    let big = large.single().ok();
    let bigpoint = |y: f32| {
        big.map(|(node, transform)| {
            transform.transform_point2(
                (Vec2::new(115., y) / 230. - node.size() / node.size().x / 2.) * node.size().x,
            ) / window.1.scale_factor()
        })
    };
    let point = |index| {
        cells
            .iter()
            .find(|(c, n, _, v)| c.0 == index && v.get() && n.size().min_element() > 1.)
            .map(|(_, _, p, _)| p.translation / window.1.scale_factor())
    };
    let bow_pull = matches!(state.stage, 1 | 3 | 6);
    let from = match state.stage {
        5 => 2,
        7 | 13 => 4,
        10 => 0,
        14 => 5,
        15 => 10,
        _ => 0,
    };
    if f == 1 || f == 5 {
        let position = if bow_pull {
            bigpoint(if f == 1 {
                if state.stage == 6 { 166. } else { 85. }
            } else if state.stage == 1 {
                139.
            } else if state.stage == 6 {
                85.
            } else {
                166.
            })
        } else if f == 1 {
            point(from)
        } else {
            bigpoint(144.)
        };
        if let Some(position) = position {
            events.write(WindowEvent::CursorMoved(CursorMoved {
                window: window.0,
                position,
                delta: None,
            }));
        } else {
            state.frame = 0;
            return;
        }
    }
    if f == 3 || (f == 7 && (!bow_pull || state.stage == 6)) {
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
    if f == 7 {
        state.sent = true;
    }
}
#[expect(
    clippy::too_many_arguments,
    reason = "passive acceptance data and ordinary save barriers"
)]
pub fn observe(
    mut commands: Commands,
    mut state: ResMut<Capture>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    time: Res<Time<Real>>,
    locale: Res<sc_i18n::i18n::I18n>,
    window: Single<&Window, With<PrimaryWindow>>,
    icons: Res<sc_render::item_models::Icons>,
    ready: Res<sc_render::world_ready::Bridge>,
    mut exit: MessageWriter<AppExit>,
    controls: Res<sc_ui_hud::weapon_ui::Controls>,
    instruction: Single<&Text, With<sc_ui_hud::weapon_ui::Instruction>>,
    drag: Res<sc_ui_hud::inventory_ui::DragDiagnostics>,
) {
    if !state.enabled || state.pending || !state.sent || time.elapsed_secs_f64() - state.since < 0.5
    {
        return;
    }
    if matches!(state.stage, 8 | 11 | 16) {
        if !game.playing
            || game.weapon_edit.is_some()
            || (state.stage == 8 && game.selected != 1)
            || (state.stage == 11 && game.selected != 6)
        {
            return;
        }
    } else if game.page != Page::Craft || game.weapon_edit.is_none() {
        return;
    }
    if !controls.settled() {
        return;
    }
    if game.weapon_edit.is_some_and(|b| {
        icons
            .editor_image(game.inventory.slot(b.slot).value)
            .is_none()
    }) {
        return;
    }
    if !ready.status().ready {
        return;
    }
    if [0, 1, 2, 3, 4, 5, 6, 10].into_iter().any(|i| {
        let s = game.inventory.slot(i);
        s.count > 0 && icons.image(s.value).is_none()
    }) {
        return;
    }
    if let Some(saved) = state.saved {
        if client.saves_received <= saved {
            return;
        }
    } else {
        state.saved = Some(client.saves_received);
        client.queue(Intent::Save);
        return;
    }
    if let Some(tick) = state.snapshot {
        if client.tick <= tick {
            return;
        }
    } else {
        state.snapshot = Some(client.tick);
        return;
    }
    let stage = state.stage;
    eprintln!(
        "weapon-editor capture stage={stage} tick={} crossbow_draw={} pulling={}",
        client.tick,
        (game.inventory.slot(3).value >> 14) & 15,
        controls.pulling()
    );
    let data = serde_json::json!({"stage":stage,"inventory":game.inventory,"personal_crafting":game.personal_crafting,"tick":client.tick,"snapshot_after_save":state.snapshot,"render":ready.status(),"instruction":if game.weapon_edit.is_some(){Some(instruction.0.clone())}else{None},"weapon":game.weapon_edit.map(|b|serde_json::json!({"slot":b.slot,"contents":b.contents})),"selected":game.selected,"pulling":controls.pulling(),"inventory_drag_visible":drag.visible});
    state.states.push(data);
    if stage == 16 {
        let report = serde_json::json!({"states":state.states,"images":state.images,"creative":!game.survival,"locale":locale.code(),"dpi":window.scale_factor(),"normal_window_events_and_keyboard_adapter":true,"physical_input_claimed":false,"post_runtime_inventory_or_core_writes":false,"ordered_save_snapshot_barriers":17});
        if !sc_client::capture_output::json(
            &mut exit,
            format!(
                "validation/weapon-editor-native-{}-{}-dpi{}.json",
                if game.survival {
                    "Survival"
                } else {
                    "Creative"
                },
                locale.code(),
                window.scale_factor()
            ),
            &report,
        ) {
            return;
        }
        state.enabled = false;
        exit.write(AppExit::Success);
        return;
    }
    if ![0, 1, 2, 3, 5, 9, 10, 12, 13, 14, 15].contains(&stage) {
        state.stage += 1;
        state.frame = 0;
        state.sent = false;
        state.saved = None;
        state.snapshot = None;
        return;
    }
    let stamp = sc_client::capture_output::timestamp_nanos();
    let file = format!(
        "weapon-editor-ui-{}-{}-dpi{}-{stage}-{stamp}.png",
        if game.survival {
            "Survival"
        } else {
            "Creative"
        },
        locale.code(),
        window.scale_factor()
    );
    state.images.push(file.clone());
    state.pending = true;
    commands
        .spawn((Screenshot::primary_window(), Shot(file)))
        .observe(captured);
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut state: ResMut<Capture>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(shot) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot get shot for weapon editor capture",
        shots.get(event.entity),
    ) else {
        return;
    };
    if !sc_client::capture_output::screenshot(&mut exit, format!("validation/{}", shot.0), &event.image)
    {
        return;
    }
    state.stage += 1;
    state.frame = 0;
    state.sent = false;
    state.pending = false;
    state.saved = None;
    state.snapshot = None;
}
