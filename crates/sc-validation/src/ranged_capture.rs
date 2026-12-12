//! Native normalized keyboard/mouse replay; Session and replica are read-only.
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
    window::{CursorMoved, PrimaryWindow, WindowEvent},
};
#[derive(Resource, Default)]
pub struct Capture {
    pub enabled: bool,
    stage: usize,
    frame: u32,
    since: f64,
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
            ..Default::default()
        }
    }
}
#[derive(Component)]
struct Shot(String);
#[expect(clippy::too_many_arguments, reason = "normalized native input replay")]
pub fn drive(
    mut state: ResMut<Capture>,
    game: Res<Session>,
    client: Res<Client>,
    ready: Res<sc_render::world_ready::Bridge>,
    time: Res<Time<Real>>,
    window: Single<(Entity, &Window), With<PrimaryWindow>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut keyboard: MessageWriter<KeyboardInput>,
    mut events: MessageWriter<WindowEvent>,
    cells: Query<(
        &Cell,
        &ComputedNode,
        &UiGlobalTransform,
        &InheritedVisibility,
    )>,
    big: Query<(&ComputedNode, &UiGlobalTransform), With<sc_ui_hud::weapon_ui::ProcessingOnly>>,
) {
    if !state.enabled || state.pending {
        return;
    }
    assert!(
        time.elapsed_secs() < 180.,
        "ranged capture timeout stage {} frame {} aim {:?} selected {} stats {:?}",
        state.stage,
        state.frame,
        client.aim,
        game.selected,
        client.ranged
    );
    if !(client.connected && ready.status().ready && game.started) {
        return;
    }
    if state.frame == 0 {
        state.since = time.elapsed_secs_f64();
    }
    state.frame += 1;
    let f = state.frame;
    let key = match state.stage {
        3 | 5 | 17 | 18 => Some(KeyCode::KeyG),
        6 => Some(KeyCode::Digit2),
        9 => Some(KeyCode::Digit3),
        12 => Some(KeyCode::Digit4),
        15 => Some(KeyCode::Digit1),
        _ => None,
    };
    if let Some(key) = key
        && (f == 1 || f == 3)
    {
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
    let right = if matches!(state.stage, 1 | 7 | 10 | 13 | 16) && f == 1 {
        Some(true)
    } else if matches!(state.stage, 2 | 8 | 11 | 14 | 18) && f == 1 {
        Some(false)
    } else {
        None
    };
    if let Some(pressed) = right {
        if pressed {
            mouse.press(MouseButton::Right);
        } else {
            mouse.release(MouseButton::Right);
        }
        events.write(WindowEvent::MouseButtonInput(MouseButtonInput {
            window: window.0,
            button: MouseButton::Right,
            state: if pressed {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            },
        }));
    }
    if state.stage == 4 {
        let source = cells
            .iter()
            .find(|(c, n, _, v)| c.0 == 10 && v.get() && n.size().min_element() > 1.)
            .map(|(_, _, p, _)| p.translation / window.1.scale_factor());
        let target = big
            .single()
            .ok()
            .map(|(_, p)| p.translation / window.1.scale_factor());
        if let (Some(source), Some(target)) = (source, target) {
            if f == 1 || f == 6 {
                events.write(WindowEvent::CursorMoved(CursorMoved {
                    window: window.0,
                    position: if f == 1 { source } else { target },
                    delta: None,
                }));
            }
            if f == 2 || f == 9 {
                events.write(WindowEvent::MouseButtonInput(MouseButtonInput {
                    window: window.0,
                    button: MouseButton::Left,
                    state: if f == 2 {
                        ButtonState::Pressed
                    } else {
                        ButtonState::Released
                    },
                }));
            }
        }
    }
}
#[expect(
    clippy::too_many_arguments,
    reason = "passive snapshot and GPU capture barriers"
)]
pub fn observe(
    mut commands: Commands,
    mut state: ResMut<Capture>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    time: Res<Time<Real>>,
    locale: Res<sc_i18n::i18n::I18n>,
    window: Single<&Window, With<PrimaryWindow>>,
    ready: Res<sc_render::world_ready::Bridge>,
    smoke: Res<sc_render::gun_smoke_view::Presentation>,
    controls: Res<sc_ui_hud::weapon_ui::Controls>,
    icons: Res<sc_render::item_models::Icons>,
    audio: Res<sc_render::material_audio_view::Presentation>,
    sights: Single<
        (&Visibility, &ComputedNode, &UiGlobalTransform),
        With<sc_render::weapon_view::Sights>,
    >,
    camera: Single<(&Camera, &GlobalTransform), With<sc_client::Player>>,
    mut exit: MessageWriter<AppExit>,
) {
    if !state.enabled
        || state.pending
        || state.frame < 10
        || time.elapsed_secs_f64() - state.since < 0.18
    {
        return;
    }
    let attacks = client.ranged.as_ref().map_or(0, |s| s.attacks);
    let value = |i: usize| game.inventory.slot(i).value >> 14;
    let aiming = |slot| client.aim.as_ref().is_some_and(|a| a.slot == slot);
    let condition = match state.stage {
        0 => game.playing,
        1 => aiming(0) && value(0) & 15 == 15,
        2 => game.playing && attacks == 1 && client.aim.is_none() && value(0) & 255 == 0,
        3 => game.page == Page::Craft && game.weapon_edit.is_some_and(|b| b.slot == 0),
        4 => game.page == Page::Craft && value(0) & 0xf0 == 16 && controls.settled(),
        5 => game.playing && game.weapon_edit.is_none(),
        6 => game.playing && game.selected == 1,
        7 => aiming(1),
        8 => game.playing && attacks == 2 && client.aim.is_none() && value(1) & 255 == 0,
        9 => game.playing && game.selected == 2,
        10 => aiming(2) && value(2) & 4 != 0,
        11 => game.playing && attacks == 3 && client.aim.is_none() && smoke.emissions >= 1,
        12 => game.playing && game.selected == 3,
        13 => aiming(3) && value(3) & 4 != 0,
        14 => game.playing && attacks == 11 && client.aim.is_none() && smoke.emissions >= 2,
        15 => game.playing && game.selected == 0,
        16 => aiming(0) && value(0) & 15 >= 6,
        17 => {
            game.page == Page::Craft
                && client.aim.is_none()
                && value(0) & 255 == 16
                && attacks == 11
        }
        18 | 19 => game.playing && client.aim.is_none() && attacks == 11,
        _ => false,
    };
    if !condition || !ready.status().ready {
        return;
    }
    if game.weapon_edit.is_some_and(|b| {
        icons
            .editor_image(game.inventory.slot(b.slot).value)
            .is_none()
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
    let projected = client.aim.as_ref().and_then(|aim| {
        let direction = Vec3::from_array(aim.direction);
        let origin = camera.1.translation() + direction * 50.;
        let center = camera.0.world_to_viewport(camera.1, origin).ok()?;
        let right = sc_world::navigation::normalize(direction.cross(Vec3::Y));
        let edge = camera.0.world_to_viewport(camera.1, origin + right * 8.).ok()?;
        Some(serde_json::json!({"center":(center*window.scale_factor()).to_array(),"size":2.*center.distance(edge)*window.scale_factor()}))
    });
    eprintln!(
        "ranged capture stage={stage} attacks={attacks} tick={} smoke={}/{}",
        client.tick, smoke.emissions, smoke.active
    );
    let snapshot = state.snapshot;
    let row = serde_json::json!({"stage":stage,"tick":client.tick,"snapshot_after_save":snapshot,"inventory":game.inventory,"selected":game.selected,"aim":client.aim,"statistics":client.ranged,"smoke_emissions":smoke.emissions,"smoke_active":smoke.active,"smoke_drawn_frames":smoke.drawn_frames,"audio_received":audio.received,"audio_played":audio.played,"audio_sinks_observed":audio.observed,"sights_visible":*sights.0==Visibility::Visible,"sights_size":sights.1.size().to_array(),"sights_center":sights.2.translation.to_array(),"sights_projected_physical":projected,"render":ready.status()});
    state.states.push(row);
    if stage == 19 {
        let data = serde_json::json!({"states":state.states,"images":state.images,"mode":if game.survival{"Survival"}else{"Creative"},"locale":locale.code(),"dpi":window.scale_factor(),"normal_keyboard_mouse_adapter":true,"physical_input_claimed":false,"post_runtime_core_inventory_or_camera_writes":false,"ordered_save_snapshot_barriers":20});
        if !sc_client::capture_output::json(
            &mut exit,
            format!(
                "validation/ranged-native-{}-{}-dpi{}.json",
                if game.survival {
                    "Survival"
                } else {
                    "Creative"
                },
                locale.code(),
                window.scale_factor()
            ),
            &data,
        ) {
            return;
        }
        state.enabled = false;
        exit.write(AppExit::Success);
        return;
    }
    if [5, 6, 9, 12, 15, 18].contains(&stage) {
        advance(&mut state);
        return;
    }
    let stamp = sc_client::capture_output::timestamp_nanos();
    let file = format!(
        "ranged-ui-{}-{}-dpi{}-{stage}-{stamp}.png",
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
fn advance(state: &mut Capture) {
    state.stage += 1;
    state.frame = 0;
    state.saved = None;
    state.snapshot = None;
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut state: ResMut<Capture>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(captured_shot) = shots.get(event.entity) else {
        sc_client::capture_output::fail(&mut exit, "Screenshot destination is missing");
        return;
    };
    if !sc_client::capture_output::screenshot(
        &mut exit,
        format!("validation/{}", captured_shot.0),
        &event.image,
    ) {
        return;
    }
    state.pending = false;
    advance(&mut state);
}
