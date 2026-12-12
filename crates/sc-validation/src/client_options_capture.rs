//! Extends the private HUD course through normal menu picking and keyboard input.
use sc_client::{
    Page,
    Session,
    client::Client,
};
use sc_ui_menu::client_options::{Options, Toggle};
use sc_ui_hud::{
    survival_hud::Panel,
    ui::Action,
};
use bevy::{
    diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin},
    input::{ButtonState, mouse::MouseButtonInput},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::{CursorMoved, PrimaryWindow, WindowEvent},
};
/// Synthetic native acceptance inputs are applied after the engine clears the
/// frame's keyboard state, before the ordinary menu/gameplay adapters read it.
/// Empty in normal play; never changes Session or bypasses an action handler.
#[derive(Resource, Default)]
pub struct ReplayKeys(pub Vec<(KeyCode, bool)>);
pub fn keyboard(mut requests: ResMut<ReplayKeys>, mut buttons: ResMut<ButtonInput<KeyCode>>) {
    for (key, pressed) in requests.0.drain(..) {
        if pressed {
            buttons.press(key);
        } else {
            buttons.release(key);
        }
    }
}
#[derive(Resource, Default)]
pub struct Capture {
    enabled: bool,
    step: usize,
    sub: u8,
    frames: u8,
    pending: bool,
    records: Vec<serde_json::Value>,
    save: Option<u64>,
    started: Option<f64>,
    continuation: bool,
}
impl Capture {
    pub fn new(enabled: bool, continuation: bool) -> Self {
        Self {
            enabled,
            continuation,
            ..default()
        }
    }
    pub fn finished(&self) -> bool {
        !self.enabled && self.save.is_some()
    }
}
#[derive(Clone, Copy)]
enum Step {
    Shot(&'static str),
    Key(KeyCode),
    Back,
    Menu,
    Toggle(Toggle),
    Page(Page),
    Options(bool, bool),
    Done,
}
fn steps() -> Vec<Step> {
    vec![
        Step::Shot("performance-on"),
        Step::Back,
        Step::Page(Page::Pause),
        Step::Menu,
        Step::Page(Page::Settings),
        Step::Shot("settings"),
        Step::Toggle(Toggle::Performance),
        Step::Options(false, false),
        Step::Key(KeyCode::Escape),
        Step::Key(KeyCode::Enter),
        Step::Shot("performance-off"),
        Step::Key(KeyCode::Escape),
        Step::Menu,
        Step::Page(Page::Settings),
        Step::Toggle(Toggle::Supplies),
        Step::Options(false, true),
        Step::Shot("starter-on"),
        Step::Toggle(Toggle::Supplies),
        Step::Toggle(Toggle::Performance),
        Step::Options(true, false),
        Step::Key(KeyCode::Escape),
        Step::Key(KeyCode::Enter),
        Step::Shot("performance-restored"),
        Step::Done,
    ]
}
#[derive(Component)]
struct Shot(String);
type Targets<'w, 's, Kind> = Query<
    'w,
    's,
    (
        &'static Kind,
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
    ),
>;
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w> {
    hud: Res<'w, crate::hud_feedback_capture::Capture>,
    time: Res<'w, Time<Real>>,
    game: Res<'w, Session>,
    options: Res<'w, Options>,
    diagnostics: Res<'w, DiagnosticsStore>,
    timing: Res<'w, sc_ui_hud::performance_ui::Timing>,
    assets: Res<'w, AssetServer>,
    images: Res<'w, Assets<Image>>,
    atlas: Res<'w, sc_render::world_texture::WorldAtlas>,
}
#[expect(
    clippy::too_many_arguments,
    reason = "read-only native UI and GPU telemetry observer"
)]
pub fn drive(
    mut state: ResMut<Capture>,
    view: View,
    window: Single<(Entity, &Window), With<PrimaryWindow>>,
    menus: Targets<Action>,
    toggles: Targets<Toggle>,
    panels: Targets<Panel>,
    mut events: MessageWriter<WindowEvent>,
    mut keys: ResMut<ReplayKeys>,
    mut commands: Commands,
    mut client: ResMut<Client>,
    display: Query<(&sc_ui_hud::performance_ui::Display, &Node)>,
    mut exit: MessageWriter<AppExit>,
) {
    let View {
        hud,
        time,
        game,
        options,
        diagnostics,
        timing,
        assets,
        images,
        atlas,
    } = view;
    if !state.enabled || !hud.finished() {
        return;
    }
    let started = *state.started.get_or_insert(time.elapsed_secs_f64());
    assert!(
        time.elapsed_secs_f64() - started < 85.,
        "Options capture timeout step {} sub {}, page {:?} playing {}",
        state.step,
        state.sub,
        game.page,
        game.playing
    );
    if state.pending {
        return;
    }
    state.frames += 1;
    if state.frames < 8 {
        return;
    }
    state.frames = 0;
    let action = steps()[state.step];
    match action {
        Step::Page(page) => {
            if game.page != page {
                return;
            }
        }
        Step::Options(performance, starter) => {
            assert_eq!(
                (options.performance, options.debug_mode),
                (performance, starter)
            );
        }
        Step::Key(code) => {
            eprintln!(
                "Options keyboard {code:?} pressed={} page={:?} playing={}",
                state.sub == 0,
                game.page,
                game.playing
            );
            keys.0.push((code, state.sub == 0));
            if state.sub == 0 {
                state.sub = 1;
                return;
            }
            state.sub = 0;
        }
        Step::Back => {
            let Some((_, _, back, _)) = panels.iter().find(|(panel, node, _, visible)| {
                **panel == Panel::Back && visible.get() && node.size().min_element() > 1.
            }) else {
                return;
            };
            let Some((_, _, gear, _)) = panels.iter().find(|(panel, node, _, visible)| {
                **panel == Panel::SelfView && visible.get() && node.size().min_element() > 1.
            }) else {
                return;
            };
            assert_eq!(back.translation.x, gear.translation.x);
            assert!(back.translation.y < gear.translation.y);
            keys.0.push((KeyCode::AltLeft, state.sub != 2));
            if click(
                &mut state,
                &mut events,
                window.0,
                window.1,
                back.translation,
            ) {
                return;
            }
        }
        Step::Menu => {
            let target = menus.iter().find(|(a, n, _, v)| {
                v.get() && n.size().min_element() > 1. && matches!(*a, Action::Settings)
            });
            let Some((_, _, transform, _)) = target else {
                return;
            };
            if click(
                &mut state,
                &mut events,
                window.0,
                window.1,
                transform.translation,
            ) {
                return;
            }
        }
        Step::Toggle(toggle) => {
            let target = toggles.iter().find(|(a, n, _, v)| {
                v.get()
                    && n.size().min_element() > 1.
                    && std::mem::discriminant(*a) == std::mem::discriminant(&toggle)
            });
            let Some((_, _, transform, _)) = target else {
                return;
            };
            if click(
                &mut state,
                &mut events,
                window.0,
                window.1,
                transform.translation,
            ) {
                return;
            }
        }
        Step::Shot(name) => {
            let Some((text, node)) = sc_client::capture_output::require_result(
                &mut exit,
                "Read performance display",
                display.single(),
            ) else {
                return;
            };
            let fps = diagnostics
                .get(&FrameTimeDiagnosticsPlugin::FPS)
                .and_then(bevy::diagnostic::Diagnostic::smoothed);
            let gpu = sc_ui_hud::performance_ui::gpu_time(&diagnostics);
            if options.performance
                && (!text.value.starts_with("CPUMEM ") || fps.is_none() || timing.cpu_ms.is_none())
            {
                return;
            }
            assert_eq!(node.display == Display::Flex, options.performance);
            let Some(handle) = sc_client::capture_output::require_option(
                &mut exit,
                "Cannot get handle for client options capture",
                assets.get_handle::<Image>("imported/Textures/Blocks.png"),
            ) else {
                return;
            };
            let Some(item_atlas) = images.get(handle.id()) else {
                return;
            };
            assert_eq!(
                item_atlas.texture_descriptor.mip_level_count, 1,
                "Item/UI atlas must remain independent of terrain mipmaps"
            );
            let Some(image) = sc_client::capture_output::require_option(
                &mut exit,
                "Cannot get image for client options capture",
                images.get(atlas.image.id()),
            ) else {
                return;
            };
            assert_eq!(image.texture_descriptor.mip_level_count, 5);
            let mode = if game.survival {
                "survival"
            } else {
                "creative"
            };
            let path = format!("validation/feedback-options-{mode}-{name}.png");
            state.records.push(serde_json::json!({"stage":name,"page":format!("{:?}",game.page),"playing":game.playing,
                "performance":options.performance,"starter_chests":options.debug_mode,"text":text.value,
                "overlay_displayed":node.display==Display::Flex,"fps":fps,"cpu_ms":timing.cpu_ms,"gpu_ms":gpu,"rtt_ms":client.rtt.milliseconds(client.rtt.now()),
                "atlas_mip_levels":image.texture_descriptor.mip_level_count,"atlas_sampler":format!("{:?}",image.sampler),"image":path}));
            state.pending = true;
            commands
                .spawn((Screenshot::primary_window(), Shot(path)))
                .observe(captured);
            return;
        }
        Step::Done => {
            if let Some(sequence) = state.save {
                if client.tracked_result(sequence) != Some(true)
                    || client.snapshot_acknowledged < sequence
                {
                    return;
                }
                let mode = if game.survival {
                    "survival"
                } else {
                    "creative"
                };
                if !sc_client::capture_output::json(
                    &mut exit,
                    format!("validation/feedback-options-{mode}.json"),
                    &serde_json::json!({
                        "records":state.records,"save_acknowledged":true,"normal_picking_and_keyboard":true,
                        "physical_input_claimed":false,"post_runtime_options_session_core_camera_or_pose_injection":false
                    }),
                ) {
                    return;
                }
                state.enabled = false;
                if !state.continuation {
                    exit.write(AppExit::Success);
                }
            } else {
                let Some(save) = sc_client::capture_output::require_option(
                    &mut exit,
                    "Queue options capture save",
                    client.queue_tracked(sc_world::protocol::Intent::Save),
                ) else {
                    return;
                };
                state.save = Some(save);
            }
            return;
        }
    }
    state.step += 1;
}
fn click(
    state: &mut Capture,
    events: &mut MessageWriter<WindowEvent>,
    entity: Entity,
    window: &Window,
    position: Vec2,
) -> bool {
    match state.sub {
        0 => {
            events.write(WindowEvent::CursorMoved(CursorMoved {
                window: entity,
                position: position / window.scale_factor(),
                delta: None,
            }));
        }
        1 | 2 => {
            events.write(WindowEvent::MouseButtonInput(MouseButtonInput {
                window: entity,
                button: MouseButton::Left,
                state: if state.sub == 1 {
                    ButtonState::Pressed
                } else {
                    ButtonState::Released
                },
            }));
        }
        _ => unreachable!(),
    }
    state.sub += 1;
    if state.sub == 3 {
        state.sub = 0;
        false
    } else {
        true
    }
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut state: ResMut<Capture>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(shot) = shots.get(event.entity) else {
        return;
    };
    if !sc_client::capture_output::screenshot(&mut exit, &shot.0, &event.image) {
        return;
    }
    state.pending = false;
    state.step += 1;
    state.frames = 0;
}
