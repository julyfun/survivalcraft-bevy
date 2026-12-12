//! Explicit isolated source-geometry QA and ordinary authority-driven sky captures.
use sc_render::sky;
use sc_render::sky_parity::Frame;
use bevy::{
    camera::{ClearColorConfig, visibility::RenderLayers},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
const CASES: [usize; 12] = [0, 16, 24, 40, 42, 44, 46, 47, 216, 224, 112, 288];
#[derive(Resource, Default)]
pub struct Audit {
    enabled: bool,
    world: bool,
    phase: usize,
    frames: u32,
    pending: bool,
    reports: Vec<serde_json::Value>,
}
impl Audit {
    pub fn new(enabled: bool, world: bool) -> Self {
        Self {
            enabled,
            world,
            ..default()
        }
    }
}
#[derive(Component)]
pub struct Probe;
#[derive(Component)]
struct Shot;
#[derive(Component)]
struct WorldShot;
fn source(phase: usize) -> Result<&'static Frame, String> {
    #[derive(serde::Deserialize)]
    struct Reference {
        samples: Vec<Frame>,
    }
    static DATA: std::sync::OnceLock<Result<Reference, String>> = std::sync::OnceLock::new();
    let &index = CASES.get(phase).ok_or("Missing sky capture phase")?;
    sc_client::capture_output::gzip_fixture(
        &DATA,
        "sky fixture",
        sc_core::test_fixtures::include_fixture_bytes!("sky24/reference.json.gz"),
    )?
    .samples
    .get(index)
    .ok_or_else(|| format!("Missing sky source sample {index}"))
}
pub fn setup(mut commands: Commands, audit: Res<Audit>) {
    if !audit.enabled {
        return;
    }
    commands.spawn((
        Camera3d::default(),
        Camera {
            order: 10,
            clear_color: ClearColorConfig::Custom(Color::srgb_u8(23, 31, 47)),
            ..default()
        },
        Projection::Perspective(PerspectiveProjection {
            fov: 75_f32.to_radians(),
            near: 0.1,
            far: 2400.,
            ..default()
        }),
        Transform::default(),
        Tonemapping::None,
        DebandDither::Disabled,
        Msaa::Off,
        RenderLayers::layer(9),
        Probe,
    ));
}
pub fn audit(
    mut commands: Commands,
    mut state: ResMut<Audit>,
    mut qa: ResMut<sky::Override>,
    camera: Option<Single<&mut Transform, With<Probe>>>,
    layers: Query<Entity, With<sky::SkyLayer>>,
    (time, game): sc_client::capture_output::ProbeClock,
    mut exit: MessageWriter<AppExit>,
) {
    if !state.enabled || state.pending {
        return;
    }
    assert!(time.elapsed_secs() < 90., "Sky native capture timed out");
    if state.phase >= CASES.len() {
        qa.0 = None;
        exit.write(AppExit::Success);
        state.enabled = false;
        return;
    }
    let Some(mut camera) = camera else {
        return;
    };
    let Some(f) =
        sc_client::capture_output::require_result(&mut exit, "Load sky probe", source(state.phase))
    else {
        return;
    };
    let eye = Vec3::from_array(f.input.eye);
    let direction = Vec3::from_array(f.input.direction);
    **camera = Transform::from_translation(eye).looking_to(direction, Vec3::Y);
    for entity in &layers {
        commands.entity(entity).insert(RenderLayers::layer(9));
    }
    qa.0 = Some(f.clone());
    if !sc_client::capture_output::scene_ready(&game) {
        state.frames = 0;
        return;
    }
    state.frames += 1;
    if state.frames < 45 || time.elapsed_secs() < 3. {
        return;
    }
    state.pending = true;
    commands
        .spawn((Screenshot::primary_window(), Shot))
        .observe(captured);
}
fn captured(
    capture: On<ScreenshotCaptured>,
    shots: Query<(), With<Shot>>,
    mut state: ResMut<Audit>,
    display: Res<sky::Presentation>,
    mut exit: MessageWriter<AppExit>,
) {
    if !shots.contains(capture.entity) {
        return;
    }
    let Some(image) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot decode sky ui screenshot",
        capture.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
    if image.to_rgba8().get_pixel(590, 360).0[3] == 0 {
        state.pending = false;
        state.frames = 0;
        return;
    }
    let case = CASES[state.phase];
    if sc_client::capture_output::require_result(
        &mut exit,
        "Cannot save sky ui screenshot",
        image.save(format!("validation/sky-native-source-{case}.png")),
    )
    .is_none()
    {
        return;
    }
    state.reports.push(serde_json::json!({"source_case":case,"size":[image.width(),image.height()],"actual_sky":display.report()}));
    state.phase += 1;
    state.frames = 0;
    state.pending = false;
    if state.phase == CASES.len() {
        sc_client::capture_output::json(
            &mut exit,
            "validation/sky-native-report.json",
            &serde_json::json!({"native_gpu_capture":true,"source_geometry_injection":true,"scope":"Actual production sky mesh/material adapters rendering original captured vertices, indices and colors on an isolated camera layer. Linear-color Bevy GPU evidence, not original device pixels or authority evidence.","fov_degrees":75.,"cases":state.reports}),
        );
    }
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct Clock<'w> {
    game: Res<'w, sc_client::Session>,
    time: Res<'w, Time<Real>>,
}
pub fn world_audit(
    mut commands: Commands,
    mut state: ResMut<Audit>,
    display: Res<sky::Presentation>,
    mut client: ResMut<sc_client::client::Client>,
    mut camera: Single<(&mut Transform, &mut sc_client::Player)>,
    clock: Clock,
    mut exit: MessageWriter<AppExit>,
) {
    if !state.world {
        return;
    }
    assert!(
        clock.time.elapsed_secs() < 35.,
        "Production sky capture timed out"
    );
    client.input.active = true;
    client.input.axes = [0.; 3];
    if let Some(f) = &display.frame {
        let name = if clock.game.environment.mode == 2
            || (clock.game.environment.mode == 0 && f.sky_light < 0.45)
        {
            "Moon"
        } else {
            "Sun"
        };
        let batch = f.batches.iter().find(|b| {
            if name == "Moon" {
                b.texture.starts_with(name)
            } else {
                b.texture == name
            }
        });
        if let Some(batch) = batch {
            let center = batch
                .vertices
                .iter()
                .map(|v| Vec3::from_array(v.p))
                .sum::<Vec3>()
                / 4.;
            let dir = (center - camera.0.translation).normalize();
            camera.1.yaw = (-dir.x).atan2(-dir.z);
            camera.1.pitch = dir.y.asin();
            camera.0.rotation = Quat::from_euler(EulerRot::YXZ, camera.1.yaw, camera.1.pitch, 0.);
            client.input.yaw = camera.1.yaw;
            client.input.pitch = camera.1.pitch;
        }
    }
    if state.phase > 0 {
        state.frames += 1;
        if state.frames == 1 {
            client.queue(sc_world::protocol::Intent::Save);
        }
        if state.frames > 45 {
            exit.write(AppExit::Success);
            state.world = false;
        }
        return;
    }
    if !state.pending
        && clock.time.elapsed_secs() > 4.
        && clock.game.elapsed > 304.
        && display.frame.is_some()
    {
        state.pending = true;
        commands
            .spawn((Screenshot::primary_window(), WorldShot))
            .observe(world_captured);
    }
}
fn world_captured(
    capture: On<ScreenshotCaptured>,
    shots: Query<(), With<WorldShot>>,
    mut state: ResMut<Audit>,
    snapshot: (Res<sky::Presentation>, Res<sc_client::Session>),
    camera: Single<&Transform, With<sc_client::Player>>,
    qa: Res<sky::Override>,
    mut exit: MessageWriter<AppExit>,
) {
    let (display, game) = snapshot;
    if !shots.contains(capture.entity) {
        return;
    }
    assert!(
        qa.0.is_none(),
        "Production capture must not inject source geometry"
    );
    let name = format!("{}-{}", game.environment.season, game.environment.mode);
    let Some(image) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot decode sky ui screenshot",
        capture.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
    if sc_client::capture_output::require_result(
        &mut exit,
        "Cannot save sky ui screenshot",
        image.save(format!("validation/sky-world-native-{name}.png")),
    )
    .is_none()
    {
        return;
    }
    if !sc_client::capture_output::json(
        &mut exit,
        format!("validation/sky-world-native-{name}.json"),
        &serde_json::json!({"native_gpu_capture":true,"source_geometry_injection":false,"production_authority":true,"input":"Ordinary look yaw/pitch and stationary movement; no position teleport","sky":display.report(),"game_time":game.game_time,"elapsed":game.elapsed,"environment":game.environment,"weather":game.weather,"eye":camera.translation.to_array(),"direction":camera.forward().to_array(),"size":[image.width(),image.height()]}),
    ) {
        return;
    }
    state.phase = 1;
    state.frames = 0;
}
