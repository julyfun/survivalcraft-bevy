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
) {
    if !state.enabled || state.pending {
        return;
    }
    assert!(
        time.elapsed_secs() < 140.,
        "item processing capture timeout stage {} page {:?}",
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
    if state.stage == 0 {
        if f == 1 || f == 3 {
            let pressed = f == 1;
            if pressed {
                keys.press(KeyCode::KeyC);
            } else {
                keys.release(KeyCode::KeyC);
            }
            keyboard.write(KeyboardInput {
                window: window.0,
                key_code: KeyCode::KeyC,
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
        if f == 3 {
            state.sent = true;
        }
        return;
    }
    if state.stage >= 6 {
        state.sent = true;
        return;
    }
    let (from, to) = match state.stage {
        1 => (0, 1),
        2 => (2, 3),
        3 => (4, 6),
        4 => (5, 6),
        5 => (10, 6),
        _ => unreachable!(),
    };
    let point = |index| {
        cells
            .iter()
            .find(|(c, n, _, v)| c.0 == index && v.get() && n.size().min_element() > 1.)
            .map(|(_, _, p, _)| p.translation / window.1.scale_factor())
    };
    if f == 1 || f == 5 {
        if let Some(position) = point(if f == 1 { from } else { to }) {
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
    if f == 3 || f == 7 {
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
) {
    if !state.enabled || state.pending || !state.sent || time.elapsed_secs_f64() - state.since < 0.5
    {
        return;
    }
    if game.page != Page::Craft || !game.clothing_open {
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
    let data = serde_json::json!({"stage":stage,"inventory":game.inventory,"personal_crafting":game.personal_crafting,"tick":client.tick,"snapshot_after_save":state.snapshot,"render":ready.status()});
    state.states.push(data);
    if stage == 6 {
        let report = serde_json::json!({"states":state.states,"images":state.images,"creative":!game.survival,"locale":locale.code(),"dpi":window.scale_factor(),"normal_window_events_and_keyboard_adapter":true,"physical_input_claimed":false,"post_runtime_inventory_or_core_writes":false,"ordered_save_snapshot_barriers":7});
        if !sc_client::capture_output::json(
            &mut exit,
            format!(
                "validation/item-processing-native-{}-{}-dpi{}.json",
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
    let stamp = sc_client::capture_output::timestamp_nanos();
    let file = format!(
        "item-processing-ui-{}-{}-dpi{}-{stage}-{stamp}.png",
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
        "Cannot get shot for item processing capture",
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
