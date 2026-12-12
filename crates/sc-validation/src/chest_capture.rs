//! Explicit isolated GPU replay using normal WindowEvent -> UI intents -> ClientIo -> Core.
use sc_client::{
    Session,
    client::Client,
};
use sc_ui_hud::inventory_ui::{Cell, DragDiagnostics, SplitLabel};
use sc_world::protocol::Intent;
use bevy::{
    app::AppExit,
    input::{ButtonState, mouse::MouseButtonInput},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::{CursorGrabMode, CursorMoved, CursorOptions, PrimaryWindow, WindowEvent},
};
#[derive(Resource, Default)]
pub struct Capture {
    pub enabled: bool,
    stage: u8,
    since: f64,
    sent: bool,
    pending: bool,
    frames: u32,
    save_before: u64,
    states: Vec<serde_json::Value>,
    sinks: std::collections::BTreeSet<Entity>,
    audio: Vec<serde_json::Value>,
    images: std::collections::BTreeMap<u8, String>,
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
type Cells<'w, 's> = Query<
    'w,
    's,
    (
        &'static Cell,
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
    ),
>;
#[allow(clippy::too_many_arguments)] // Normal UI/event replay inputs.
pub fn drive(
    mut state: ResMut<Capture>,
    game: Res<Session>,
    window: Single<(Entity, &Window), With<PrimaryWindow>>,
    cells: Cells,
    mut events: MessageWriter<WindowEvent>,
    time: Res<Time>,
    mut client: ResMut<Client>,
    icons: Res<sc_render::item_models::Icons>,
    landscape: Res<sc_render::render::Landscape>,
) {
    if !state.enabled || state.pending {
        return;
    }
    assert!(
        time.elapsed_secs_f64() < 40.,
        "Chest UI replay timeout: stage {}",
        state.stage
    );
    if !landscape.meshes.contains_key(&IVec2::ZERO) {
        return;
    }
    if !game.bench.chest || game.bench.target.is_none() {
        return;
    }
    if game
        .inventory
        .slots
        .iter()
        .any(|s| s.count > 0 && icons.image(s.value).is_none())
    {
        return;
    }
    if state.stage == 0 && time.elapsed_secs_f64() < 1.0 {
        return;
    }
    state.frames += 1;
    let center = |index| {
        cells
            .iter()
            .find(|(cell, n, _, v)| cell.0 == index && v.get() && n.size().min_element() > 1.)
            .map(|(_, _, t, _)| t.translation / window.1.scale_factor())
    };
    let cursor = |events: &mut MessageWriter<WindowEvent>, point| {
        events.write(WindowEvent::CursorMoved(CursorMoved {
            window: window.0,
            position: point,
            delta: None,
        }));
    };
    let button = |events: &mut MessageWriter<WindowEvent>, pressed| {
        events.write(WindowEvent::MouseButtonInput(MouseButtonInput {
            window: window.0,
            button: MouseButton::Left,
            state: if pressed {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            },
        }));
    };
    if state.sent {
        return;
    }
    match state.stage {
        0 => {}
        1 => {
            let (Some(from), Some(to)) = (center(0), center(26)) else {
                return;
            };
            cursor(&mut events, from);
            button(&mut events, true);
            cursor(&mut events, to);
        }
        2 => button(&mut events, false),
        3 => {
            let Some(p) = center(26) else {
                return;
            };
            cursor(&mut events, p);
            button(&mut events, true);
        }
        4 => {
            button(&mut events, false);
            let Some(p) = center(27) else {
                return;
            };
            cursor(&mut events, p);
            button(&mut events, true);
            button(&mut events, false);
        }
        5 => {
            let Some(p) = center(26) else {
                return;
            };
            cursor(&mut events, p);
            button(&mut events, true);
            button(&mut events, false);
        }
        6 => {
            let (Some(from), Some(to)) = (center(26), center(0)) else {
                return;
            };
            cursor(&mut events, from);
            button(&mut events, true);
            cursor(&mut events, to);
            button(&mut events, false);
        }
        7 => {
            state.save_before = client.saves_received;
            client.queue(Intent::Save);
        }
        _ => return,
    }
    state.sent = true;
    state.since = time.elapsed_secs_f64();
}
#[allow(clippy::too_many_arguments)] // Bevy observation inputs; no simulation mutation.
pub fn observe(
    mut commands: Commands,
    mut state: ResMut<Capture>,
    game: Res<Session>,
    client: Res<Client>,
    drag: Res<DragDiagnostics>,
    split: Query<(&SplitLabel, &Visibility)>,
    time: Res<Time>,
    mut exit: MessageWriter<AppExit>,
    cells: Cells,
    sinks: Query<(Entity, &AudioPlayer, &AudioSink)>,
    assets: Res<AssetServer>,
    window: Single<(&CursorOptions, &Window), With<PrimaryWindow>>,
    settings: Res<sc_ui_hud::ui_layout::Settings>,
) {
    if state.enabled {
        for (entity, player, sink) in &sinks {
            if state.sinks.insert(entity) {
                state.audio.push(serde_json::json!({"path":assets.get_path(player.0.id()).map(|p|p.to_string()),"volume":sink.volume().to_linear(),"speed":sink.speed()}));
            }
        }
    }
    if !state.enabled || state.pending || !state.sent || state.frames < 8 {
        return;
    }
    let ready = match state.stage {
        0 => game.bench.chest && game.bench.target.is_some(),
        1 => {
            drag.visible
                && drag.from == Some(0)
                && drag.count == 5
                && drag.over == Some(26)
                && drag.target_ring
        }
        2 => game.chest.slot(0).count == 5 && game.inventory.slot(0).count == 0,
        3 => {
            time.elapsed_secs_f64() - state.since > 0.6
                && split
                    .iter()
                    .any(|(s, v)| s.0 == 26 && *v == Visibility::Inherited)
        }
        4 => game.chest.slot(0).count == 4 && game.chest.slot(1).count == 1,
        5 => {
            time.elapsed_secs_f64() - state.since > 0.05
                && !split
                    .iter()
                    .any(|(s, v)| s.0 == 26 && *v == Visibility::Inherited)
        }
        6 => {
            game.inventory.slot(0).count == 4
                && game.chest.slot(0).count == 0
                && game.chest.slot(1).count == 1
        }
        7 => client.saves_received > state.save_before,
        _ => false,
    };
    if !ready {
        return;
    }
    assert_eq!(
        window.0.grab_mode,
        CursorGrabMode::None,
        "Hidden replay must not grab the desktop cursor"
    );
    let visible:Vec<_>=cells.iter().filter(|(_,n,_,v)|v.get() && n.size().min_element()>1.).map(|(c,n,t,_)|serde_json::json!({"index":c.0,"size":n.size().to_array(),"center":t.translation.to_array()})).collect();
    assert_eq!(
        visible.len(),
        32 + usize::from(game.inventory.visible),
        "Hidden panel cells leaked or chest slots are missing"
    );
    let stage = state.stage;
    state.states.push(serde_json::json!({"stage":stage,"tick":client.tick,"inventory":game.inventory,"chest":game.chest,"bench":game.bench.target,"drag":{"visible":drag.visible,"count":drag.count,"target_ring":drag.target_ring},"normal_window_events":true,"visible_cells":visible}));
    if matches!(stage, 0 | 1 | 3 | 4 | 6) {
        state.pending = true;
        let stamp = sc_client::capture_output::timestamp_nanos();
        let image = format!("chest-ui-{stage}-{stamp}.png");
        state.images.insert(stage, image.clone());
        commands
            .spawn((Screenshot::primary_window(), Shot(image)))
            .observe(captured);
    } else {
        advance(&mut state);
    }
    if stage == 7 {
        assert_eq!(
            game.inventory.slot(0).count + game.chest.slot(0).count + game.chest.slot(1).count,
            5
        );
        let r = serde_json::json!({"scripted_gpu_and_window_event_replay":true,"physical_input_claimed":false,"initialization_before_runtime":true,"post_runtime_inventory_or_core_injection":false,"states":state.states,"audio":state.audio,"saved":true,"native_cursor_grab":format!("{:?}",window.0.grab_mode),"images":state.images,"physical_size":[window.1.physical_width(),window.1.physical_height()],"dpi":window.1.scale_factor(),"ui_scale":settings.scale});
        if !sc_client::capture_output::json(&mut exit, "validation/chest-native-report.json", &r) {
            return;
        }
        state.enabled = false;
        exit.write(AppExit::Success);
    }
}
fn advance(state: &mut Capture) {
    state.stage += 1;
    state.frames = 0;
    state.sent = false;
    state.pending = false;
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut state: ResMut<Capture>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(shot) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot get shot for chest capture",
        shots.get(event.entity),
    ) else {
        return;
    };
    if !sc_client::capture_output::screenshot(&mut exit, format!("validation/{}", shot.0), &event.image)
    {
        return;
    }
    advance(&mut state);
}
