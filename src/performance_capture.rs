//! Private native resize course. Changes only the window, never world or camera state.
use bevy::{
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
    game: Res<crate::Session>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    mut client: ResMut<crate::client::Client>,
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
        std::fs::write(
            "validation/performance-pixels.json",
            serde_json::to_vec_pretty(&state.records).unwrap(),
        )
        .unwrap();
        state.enabled = false;
        exit.write(AppExit::Success);
        return;
    }
    let size = SIZES[state.step];
    if [window.physical_width(), window.physical_height()] != size {
        window.resolution.set_physical_resolution(size[0], size[1]);
        state.frames = 0;
    } else if game.playing {
        state.frames += 1;
    }
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w, 's> {
    time: Res<'w, Time<Real>>,
    timing: Res<'w, crate::performance_ui::Timing>,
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
        &'static crate::bitmap_ui::BitmapText,
        &'static Children,
        Option<&'static TextShadow>,
        Option<&'static BackgroundColor>,
    ),
    With<crate::performance_ui::Display>,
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
    let path = format!("validation/performance-pixels-{}.png", state.step);
    state.records.push(serde_json::json!({
        "image":path,"resolution":[v.window.physical_width(),v.window.physical_height()],
        "dpi":v.window.scale_factor(),"root_scale":physical,"font_scale":v.text.0.scale,
        "text":v.text.0.value,"glyphs":glyphs,"font":v.text.0.font,
        "shadow":v.text.2.is_some(),"background_alpha":v.text.3.map_or(0.,|b|b.0.alpha()),
        "world_or_camera_injection":false,
    }));
    state.pending = true;
    commands
        .spawn(Screenshot::primary_window())
        .observe(captured);
}
fn captured(event: On<ScreenshotCaptured>, mut state: ResMut<Capture>) {
    let path = state.records.last().unwrap()["image"].as_str().unwrap();
    event
        .image
        .clone()
        .try_into_dynamic()
        .unwrap()
        .save(path)
        .unwrap();
    state.pending = false;
    state.step += 1;
    state.frames = 0;
}
