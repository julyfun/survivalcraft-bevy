//! Hidden native replay through normal keyboard state and WindowEvent. No
//! Session, inventory, actor or camera mutation is available to this observer.
use crate::{
    Page, Session,
    client::Client,
    feeding_course::Kind,
    inventory_ui::{Cell, DragDiagnostics},
    protocol::Intent,
};
use bevy::{
    input::{ButtonState, mouse::MouseButtonInput},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::{CursorGrabMode, CursorMoved, CursorOptions, PrimaryWindow, WindowEvent},
};
#[derive(Resource, Default)]
pub struct Capture {
    kind: Option<Kind>,
    stage: u8,
    key_sent: bool,
    sent: bool,
    pending: bool,
    frames: u32,
    before: Option<crate::inventory::Slot>,
    states: Vec<serde_json::Value>,
    images: std::collections::BTreeMap<u8, String>,
    saves: u64,
    portrait_started: bool,
    portrait_ready: bool,
    portrait_reads: u32,
    ready_frames: u8,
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
#[expect(clippy::too_many_arguments, reason = "native UI adapter resources")]
pub fn drive(
    mut state: ResMut<Capture>,
    game: Res<Session>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut events: MessageWriter<WindowEvent>,
    window: Single<(Entity, &Window), With<PrimaryWindow>>,
    cells: Cells,
    time: Res<Time>,
    landscape: Res<crate::render::Landscape>,
    icons: Res<crate::item_models::Icons>,
) {
    let Some(kind) = state.kind else {
        return;
    };
    assert!(
        time.elapsed_secs() < 55.,
        "Feeding GPU timeout {} stage {}",
        kind.name(),
        state.stage
    );
    if state.pending
        || state.sent
        || time.elapsed_secs() < 5.
        || landscape.meshes.len() < 49
        || !landscape.meshes.contains_key(&IVec2::ZERO)
    {
        return;
    }
    if game.page != Page::Craft || !game.clothing_open {
        if !state.key_sent && game.playing {
            keys.press(KeyCode::KeyC);
            state.key_sent = true;
        }
        return;
    }
    let center = |cell| {
        cells
            .iter()
            .find(|(c, n, _, v)| c.0 == cell && v.get() && n.size().min_element() > 1.)
            .map(|(_, _, t, _)| t.translation / window.1.scale_factor())
    };
    let (Some(source), Some(target)) = (center(kind.cell()), center(49)) else {
        return;
    };
    let source_slot = game.inventory_slot(kind.cell());
    if state.stage == 0 && (source_slot.count == 0 || icons.image(source_slot.value).is_none()) {
        return;
    }
    state.frames += 1;
    if state.frames < 15 {
        return;
    }
    let cursor = |events: &mut MessageWriter<WindowEvent>, position| {
        events.write(WindowEvent::CursorMoved(CursorMoved {
            window: window.0,
            position,
            delta: None,
        }));
    };
    let button = if kind == Kind::Creative {
        MouseButton::Right
    } else {
        MouseButton::Left
    };
    match state.stage {
        0 => state.before = Some(source_slot),
        1 => {
            cursor(&mut events, source);
            events.write(WindowEvent::MouseButtonInput(MouseButtonInput {
                window: window.0,
                button,
                state: ButtonState::Pressed,
            }));
            cursor(&mut events, target);
        }
        2 => {
            events.write(WindowEvent::MouseButtonInput(MouseButtonInput {
                window: window.0,
                button,
                state: ButtonState::Released,
            }));
        }
        _ => return,
    }
    state.sent = true;
}
#[expect(
    clippy::too_many_arguments,
    reason = "read-only native capture resources"
)]
pub fn observe(
    mut commands: Commands,
    mut state: ResMut<Capture>,
    game: Res<Session>,
    client: Res<Client>,
    drag: Res<DragDiagnostics>,
    window: Single<(&Window, &CursorOptions), With<PrimaryWindow>>,
    locale: Res<crate::i18n::I18n>,
    audio: Res<crate::material_audio_view::Presentation>,
    clothing: Res<crate::clothing_view::Presentation>,
    icons: Res<crate::item_models::Icons>,
    drag_root: Single<&UiGlobalTransform, With<crate::inventory_ui::DragRoot>>,
    drag_target: Single<&UiGlobalTransform, With<crate::inventory_ui::DragTarget>>,
    cells: Query<(&Cell, &UiGlobalTransform)>,
    camera: Single<(&crate::Player, &GlobalTransform)>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(kind) = state.kind else {
        return;
    };
    if state.pending || !state.sent {
        return;
    }
    let stage = state.stage;
    if !state.portrait_started
        && let Some(target) = &clothing.target
    {
        commands
            .spawn(bevy::render::gpu_readback::Readback::texture(
                target.clone(),
            ))
            .observe(portrait);
        state.portrait_started = true;
    }
    let Some(before) = crate::capture_output::require_option(
        &mut exit,
        "Cannot get before for feeding capture",
        state.before,
    ) else {
        return;
    };
    let Some((_, body)) = cells.iter().find(|(cell, _)| cell.0 == 49) else {
        return;
    };
    let body_center = body.translation;
    let visual_alignment_error = drag_root
        .translation
        .distance(body_center)
        .max(drag_target.translation.distance(body_center));
    let expected_notice = match kind {
        Kind::Full => Some(crate::sickness::Notice::Food(crate::food::Notice::Full)),
        Kind::Rejection => Some(crate::sickness::Notice::Food(crate::food::Notice::TooSick)),
        _ => None,
    };
    let audio_report = audio.report();
    let ate = audio.recent().iter().any(|sound| {
        sound.path.contains("/HumanEat/")
            && audio
                .observed_sinks()
                .iter()
                .any(|sink| sink.id == sound.id)
    });
    let ready = match stage {
        0 => state.portrait_ready,
        1 => {
            drag.visible && drag.over == Some(49) && drag.target_ring && visual_alignment_error < 1.
        }
        2 => {
            let current = game.inventory_slot(kind.cell());
            let changed = if let Some(reason) = expected_notice {
                game.notice == crate::food_view::notice(reason, &locale).0 && current == before
            } else if matches!(kind, Kind::Milk | Kind::Soup | Kind::Creative) {
                current.value == 90 && current.count == before.count && ate
            } else {
                current.value == before.value && current.count + 1 == before.count && ate
            };
            changed
                && icons.image(current.value).is_some()
                && (kind != Kind::Sick
                    || game
                        .sickness
                        .as_ref()
                        .is_some_and(|s| s.puking && s.greenout > 0.2))
        }
        3 => client.saves_received > state.saves,
        _ => false,
    };
    if !ready {
        state.ready_frames = 0;
        return;
    }
    state.ready_frames += 1;
    if state.ready_frames < 3 {
        return;
    }
    state.ready_frames = 0;
    assert_eq!(window.1.grab_mode, CursorGrabMode::None);
    if stage == 3 {
        let report = serde_json::json!({"kind":kind.name(),"locale":locale.code(),"dpi":window.0.scale_factor(),"physical_size":[window.0.physical_width(),window.0.physical_height()],"images":state.images,"states":state.states,"saved":true,"normal_keyboard_state_and_window_events":true,"post_runtime_actor_inventory_or_camera_injection":false,"physical_input_claimed":false,"native_cursor_grab":"None","particle_geometry_claimed":false});
        if !crate::capture_output::json_line(
            &mut exit,
            format!(
                "validation/feeding-ui-{}-{}-dpi{}.json",
                kind.name(),
                locale.code(),
                window.0.scale_factor()
            ),
            &report,
        ) {
            return;
        }
        state.kind = None;
        exit.write(AppExit::Success);
        return;
    }
    state.states.push(serde_json::json!({"stage":stage,"tick":client.tick,"food":game.food,"health":game.health,"inventory":game.inventory,"clothes":game.clothes,"source":game.inventory_slot(kind.cell()),"sickness":game.sickness,"notice":game.notice,"audio":audio_report,"camera_pitch":camera.0.pitch,"camera_position":camera.1.translation().to_array(),"drag":{"visible":drag.visible,"from":drag.from,"over":drag.over,"count":drag.count,"target_ring":drag.target_ring,"root_center":drag_root.translation.to_array(),"target_center":drag_target.translation.to_array(),"body_center":body_center.to_array(),"visual_alignment_error":visual_alignment_error}}));
    let stamp = crate::capture_output::timestamp_nanos();
    let name = format!(
        "feeding-ui-{}-{}-dpi{}-{stage}-{stamp}.png",
        kind.name(),
        locale.code(),
        window.0.scale_factor()
    );
    commands
        .spawn((Screenshot::primary_window(), Shot(name)))
        .observe(captured);
    state.pending = true;
}
fn portrait(
    event: On<bevy::render::gpu_readback::ReadbackComplete>,
    mut state: ResMut<Capture>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(kind) = state.kind else {
        return;
    };
    state.portrait_reads += 1;
    if event.data.len() != 320 * 576 * 4 || !state.portrait_reads.is_multiple_of(15) {
        return;
    }
    let pixels: Vec<_> = event.data.chunks_exact(4).filter(|p| p[3] > 0).collect();
    let colors: std::collections::BTreeSet<_> =
        pixels.iter().map(|p| [p[0], p[1], p[2], p[3]]).collect();
    state.portrait_ready =
        pixels.len() > 1000 && pixels.len() < 320 * 576 * 3 / 4 && colors.len() > 16;
    let image = Image::new(
        bevy::render::render_resource::Extent3d {
            width: 320,
            height: 576,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        event.data.clone(),
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::default(),
    );
    if !crate::capture_output::screenshot(
        &mut exit,
        format!("target/feeding-portrait-{}.png", kind.name()),
        &image,
    ) {
        return;
    }
    crate::capture_output::json(
        &mut exit,
        format!("target/feeding-portrait-{}.json", kind.name()),
        &serde_json::json!({"opaque":pixels.len(),"colors":colors.len(),"ready":state.portrait_ready,"readbacks":state.portrait_reads}),
    );
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut state: ResMut<Capture>,
    mut client: ResMut<Client>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(shot) = shots.get(event.entity) else {
        return;
    };
    let Some(image) = crate::capture_output::require_result(
        &mut exit,
        "Cannot decode feeding capture screenshot",
        event.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
    let rgb = image.to_rgb8();
    let grass = rgb
        .enumerate_pixels()
        .filter(|(x, y, p)| {
            *x < rgb.width() / 6
                && *y >= rgb.height() / 2
                && *y < 5 * rgb.height() / 6
                && u16::from(p[1]) * 10 > u16::from(p[0]) * 12
                && u16::from(p[1]) * 10 > u16::from(p[2]) * 11
        })
        .count();
    if grass < 5000 {
        state.states.pop();
        state.pending = false;
        return;
    }
    let name = shot.0.clone();
    if crate::capture_output::require_result(
        &mut exit,
        "Cannot save feeding capture screenshot",
        image.save(format!("validation/{name}")),
    )
    .is_none()
    {
        return;
    }
    let stage = state.stage;
    state.images.insert(stage, name);
    state.stage += 1;
    state.frames = 0;
    state.sent = false;
    state.pending = false;
    if state.stage == 3 {
        state.saves = client.saves_received;
        client.queue(Intent::Save);
        state.sent = true;
    }
}
