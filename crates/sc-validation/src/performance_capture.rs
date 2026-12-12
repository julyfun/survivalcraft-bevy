//! Private native resize course. Changes only the window, never world or camera state.
use bevy::{
    diagnostic::DiagnosticsStore,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::PrimaryWindow,
};
const SIZES: [[u32; 2]; 3] = [[1180, 720], [1920, 1080], [1180, 720]];
#[derive(Resource, Default)]
pub struct Capture {
    enabled: bool,
    step: usize,
    frames: u32,
    frame_samples_ms: Vec<f64>,
    pending: bool,
    records: Vec<serde_json::Value>,
}
impl Capture {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..default()
        }
    }
}
pub fn drive(
    mut state: ResMut<Capture>,
    time: Res<Time<Real>>,
    game: Res<sc_client::Session>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    mut client: ResMut<sc_client::client::Client>,
    mut exit: MessageWriter<AppExit>,
) {
    if !state.enabled {
        return;
    }
    assert!(time.elapsed_secs() < 120., "Performance capture timeout");
    client.input.active = game.playing;
    if state.pending {
        return;
    }
    if state.step == SIZES.len() {
        if !sc_client::capture_output::json(
            &mut exit,
            "validation/performance-pixels.json",
            &state.records,
        ) {
            return;
        }
        state.enabled = false;
        exit.write(AppExit::Success);
        return;
    }
    let size = SIZES[state.step];
    if [window.physical_width(), window.physical_height()] != size {
        window.resolution.set_physical_resolution(size[0], size[1]);
        state.frames = 0;
        state.frame_samples_ms.clear();
    } else if game.playing {
        let ms = time.delta_secs_f64() * 1000.;
        if ms.is_finite() && ms > 0. {
            state.frames += 1;
            state.frame_samples_ms.push(ms);
        }
    }
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w, 's> {
    time: Res<'w, Time<Real>>,
    timing: Res<'w, sc_ui_hud::performance_ui::Timing>,
    diagnostics: Res<'w, DiagnosticsStore>,
    scale: Res<'w, UiScale>,
    window: Single<'w, 's, &'static Window, With<PrimaryWindow>>,
    text: Caption<'w, 's>,
    glyphs: Query<
        'w,
        's,
        (
            &'static ComputedNode,
            &'static UiGlobalTransform,
            &'static ImageNode,
        ),
    >,
    images: Res<'w, Assets<Image>>,
}
type Caption<'w, 's> = Single<
    'w,
    's,
    (
        &'static sc_ui_hud::performance_ui::Display,
        &'static Children,
        Option<&'static TextShadow>,
        Option<&'static BackgroundColor>,
    ),
>;
pub fn observe(mut state: ResMut<Capture>, v: View, mut commands: Commands) {
    if !state.enabled
        || state.pending
        || state.frames < 45
        || state.step >= SIZES.len()
        || v.timing.next - v.time.elapsed_secs_f64() < 0.12
    {
        return;
    }
    let physical = v.scale.0 * v.window.scale_factor();
    let mut glyphs = Vec::new();
    for child in v.text.1.iter() {
        let Ok((node, transform, image)) = v.glyphs.get(child) else {
            return;
        };
        if image.color != Color::WHITE {
            continue;
        }
        if node.size().min_element() <= 0. {
            return;
        }
        let Some(rect) = image.rect else {
            return;
        };
        glyphs.push(serde_json::json!({
            "min":(transform.translation - node.size() * 0.5).to_array(),
            "size":node.size().to_array(),
            "rect":[rect.min.x,rect.min.y,rect.max.x,rect.max.y],
            "sampler":v.images.get(&image.image).map(|i|format!("{:?}",i.sampler)),
        }));
    }
    if glyphs.is_empty() {
        return;
    }
    state.frame_samples_ms.sort_unstable_by(f64::total_cmp);
    let frames = &state.frame_samples_ms;
    let percentile = |percent: usize| {
        frames
            .get((frames.len() * percent).div_ceil(100).saturating_sub(1))
            .copied()
    };
    let frame_timing = serde_json::json!({
        "samples": frames.len(),
        "frame_ms_p50": percentile(50),
        "frame_ms_p95": percentile(95),
        "frame_ms_max": frames.last(),
        "client_cpu_ms_ema": v.timing.cpu_ms,
        "gpu_elapsed_ms": sc_ui_hud::performance_ui::gpu_time(&v.diagnostics),
    });
    let path = format!("validation/performance-pixels-{}.png", state.step);
    state.records.push(serde_json::json!({
        "image":path,"resolution":[v.window.physical_width(),v.window.physical_height()],
        "dpi":v.window.scale_factor(),"root_scale":physical,"font_scale":v.text.0.scale,
        "text":v.text.0.value,"glyphs":glyphs,"font":0,
        "shadow":v.text.2.is_some(),"background_alpha":v.text.3.map_or(0.,|b|b.0.alpha()),
        "world_or_camera_injection":false,"frame_timing":frame_timing,
    }));
    state.pending = true;
    commands
        .spawn(Screenshot::primary_window())
        .observe(captured);
}
fn captured(
    event: On<ScreenshotCaptured>,
    mut state: ResMut<Capture>,
    mut exit: MessageWriter<AppExit>,
) {
    let path = format!("validation/performance-pixels-{}.png", state.step);
    if !sc_client::capture_output::screenshot(&mut exit, path, &event.image) {
        state.enabled = false;
        return;
    }
    state.pending = false;
    state.step += 1;
    state.frames = 0;
    state.frame_samples_ms.clear();
}
