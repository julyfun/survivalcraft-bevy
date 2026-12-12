//! Explicit source-uniform line pipeline probes; never authority evidence.
use sc_render::{
    lightning_draw::Input,
    lightning_view::{self, Probe},
};
use bevy::{
    camera::{ClearColorConfig, visibility::RenderLayers},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
#[derive(Resource, Default)]
pub struct Audit {
    enabled: bool,
    world: bool,
    submitted: Option<serde_json::Value>,
    finished_at: f32,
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
pub struct CameraProbe;
#[derive(Component)]
struct Shot;
#[derive(serde::Deserialize)]
struct SourceInput {
    name: String,
    seed: i64,
    position: [f32; 3],
    brightness: f64,
    direction: [f32; 3],
}

#[derive(serde::Deserialize)]
struct SourceSample {
    input: SourceInput,
    width: f64,
    projection_x: f64,
    clip_w: f64,
    sky_fog: f64,
    vertices: Vec<serde::de::IgnoredAny>,
}

fn source(phase: usize) -> Result<&'static SourceSample, String> {
    #[derive(serde::Deserialize)]
    struct Reference {
        samples: Vec<SourceSample>,
    }
    static DATA: std::sync::OnceLock<Result<Reference, String>> = std::sync::OnceLock::new();
    sc_client::capture_output::gzip_fixture(
        &DATA,
        "lightning draw fixture",
        sc_core::test_fixtures::include_fixture_bytes!("lightning24/draw.json.gz"),
    )?
    .samples
    .get(phase)
    .ok_or_else(|| format!("Missing lightning source sample {phase}"))
}
pub fn setup(mut commands: Commands, state: Res<Audit>) {
    if !state.enabled {
        return;
    }
    commands.spawn((
        CameraProbe,
        Camera3d::default(),
        Camera {
            order: 10,
            clear_color: ClearColorConfig::Custom(Color::BLACK),
            ..default()
        },
        Projection::Perspective(PerspectiveProjection {
            fov: 75f32.to_radians(),
            near: 0.1,
            far: 2400.,
            ..default()
        }),
        Transform::default(),
        RenderLayers::layer(9),
        Tonemapping::None,
        DebandDither::Disabled,
        Msaa::Off,
    ));
}
pub fn audit(
    mut commands: Commands,
    mut state: ResMut<Audit>,
    mut qa: ResMut<lightning_view::Override>,
    camera: Option<Single<&mut Transform, With<CameraProbe>>>,
    bolts: Query<Entity, With<lightning_view::Bolt>>,
    (time, game): sc_client::capture_output::ProbeClock,
    mut exit: MessageWriter<AppExit>,
) {
    if !state.enabled || state.pending {
        return;
    }
    assert!(
        time.elapsed_secs() < 90.,
        "Lightning native probe timed out"
    );
    if state.phase >= 6 {
        qa.0 = None;
        state.enabled = false;
        exit.write(AppExit::Success);
        return;
    }
    let Some(mut camera) = camera else {
        return;
    };
    let Some(sample) = sc_client::capture_output::require_result(
        &mut exit,
        "Load lightning probe",
        source(state.phase),
    ) else {
        return;
    };
    let position = sample.input.position;
    let p = Vec3::from_array(position);
    let eye = p + Vec3::new(-20., 80., -180.);
    **camera = Transform::from_translation(eye).looking_at(p + Vec3::Y * 90., Vec3::Y);
    for bolt in &bolts {
        commands.entity(bolt).insert(RenderLayers::layer(9));
    }
    qa.0 = Some(Probe {
        input: Input {
            position,
            brightness: sample.input.brightness as f32,
            direction: sample.input.direction,
            scale: (sample.clip_w as f32) * 2.
                / ((sample.width as f32) * (sample.projection_x as f32)),
            sky_fog: sample.sky_fog as f32,
        },
        seed: sample.input.seed as u32,
    });
    if !sc_client::capture_output::scene_ready(&game) {
        state.frames = 0;
        return;
    }
    state.frames += 1;
    if state.frames < 45 || time.elapsed_secs() < 4. {
        return;
    }
    state.pending = true;
    commands
        .spawn((Screenshot::primary_window(), Shot))
        .observe(captured);
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<(), With<Shot>>,
    mut state: ResMut<Audit>,
    display: Res<lightning_view::Presentation>,
    mut exit: MessageWriter<AppExit>,
) {
    if !shots.contains(event.entity) {
        return;
    }
    let phase = state.phase;
    let Some(image) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot decode lightning ui screenshot",
        event.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
    if sc_client::capture_output::require_result(
        &mut exit,
        "Cannot save lightning ui screenshot",
        image.save(format!("validation/lightning-native-{phase}.png")),
    )
    .is_none()
    {
        return;
    }
    let Some(sample) = sc_client::capture_output::require_result(
        &mut exit,
        "Load lightning capture reference",
        source(phase),
    ) else {
        return;
    };
    assert_eq!(display.vertices, sample.vertices.len());
    state.reports.push(serde_json::json!({"source_case":phase,"name":sample.input.name,"vertices":display.vertices,"size":[image.width(),image.height()],"line_list":true,"source_geometry_injection":false}));
    state.phase += 1;
    state.frames = 0;
    state.pending = false;
    if state.phase == 6 {
        sc_client::capture_output::json(
            &mut exit,
            "validation/lightning-native-report.json",
            &serde_json::json!({"native_gpu_capture":true,"source_uniform_injection":true,"production_authority":false,"scope":"Production generated line mesh and depth-read/no-write additive material with isolated fixture input and fixed visual RNG. Reference lightning vertices are checked separately. Seed zero preserves Gaussian nonfinite edge case.","cases":state.reports}),
        );
    }
}

#[derive(Component)]
struct WorldShot;
#[derive(bevy::ecs::system::SystemParam)]
pub struct WorldState<'w> {
    game: Res<'w, sc_client::Session>,
    time: Res<'w, Time<Real>>,
    qa: Res<'w, lightning_view::Override>,
    sky_qa: Res<'w, sc_render::sky::Override>,
    display: Res<'w, lightning_view::Presentation>,
    sky: Res<'w, sc_render::sky::Presentation>,
    fragments: Res<'w, sc_render::block_debris_view::Presentation>,
}
pub fn world_audit(
    mut commands: Commands,
    mut audit: ResMut<Audit>,
    state: WorldState,
    mut client: ResMut<sc_client::client::Client>,
    mut camera: Single<(&mut Transform, &mut sc_client::Player)>,
    mut exit: MessageWriter<AppExit>,
) {
    if !audit.world {
        return;
    }
    assert!(
        state.time.elapsed_secs() < 45.,
        "Production lightning capture timed out"
    );
    assert!(
        state.qa.0.is_none() && state.sky_qa.0.is_none(),
        "Production lightning must not inject render state"
    );
    let target = Vec3::new(2., 85., 0.);
    let direction = (target - camera.0.translation).normalize();
    camera.1.yaw = (-direction.x).atan2(-direction.z);
    camera.1.pitch = direction.y.asin();
    camera.0.rotation = Quat::from_euler(EulerRot::YXZ, camera.1.yaw, camera.1.pitch, 0.);
    client.input.active = true;
    client.input.axes = [0.; 3];
    client.input.yaw = camera.1.yaw;
    client.input.pitch = camera.1.pitch;
    if audit.phase > 0 {
        if state.time.elapsed_secs() - audit.finished_at > 6. {
            assert!(
                state.display.sounds == 1 && state.display.audio_sink_observed,
                "Thunder did not reach native AudioSink"
            );
            let path = "validation/lightning-world-report.json";
            let Some(mut report): Option<serde_json::Value> =
                sc_client::capture_output::read_report(&mut exit, path)
            else {
                return;
            };
            report["final_audio"] = serde_json::json!({"sounds_spawned":state.display.sounds,"native_audio_sink_observed":state.display.audio_sink_observed,"last_sound":state.display.last_sound});
            assert_eq!(
                state.fragments.created_particles, 125,
                "Natural strike must create 125 source fragments"
            );
            let fragments = state.fragments.report();
            assert_eq!(fragments["active_particles"], 0);
            assert_eq!(fragments["systems"], 0);
            report["final_fragments"] = fragments;
            if !sc_client::capture_output::json(&mut exit, path, &report) {
                return;
            }
            client.queue(sc_world::protocol::Intent::Save);
            exit.write(AppExit::Success);
            audit.world = false;
        }
        return;
    }
    if audit.pending {
        return;
    }
    if state
        .game
        .lightning
        .as_ref()
        .is_some_and(|v| v.brightness > 0.2 && v.brightness < 0.6)
        && state.display.vertices > 0
        && state.time.elapsed_secs() > 4.
    {
        audit.submitted = Some(
            serde_json::json!({"game_time":state.game.game_time,"elapsed":state.game.elapsed,"lightning":state.game.lightning,"weather":state.game.weather,"camera":camera.0.translation.to_array(),"direction":camera.0.forward().to_array(),"vertices":state.display.vertices,"received_events":state.display.received,"sounds_spawned":state.display.sounds,"sky":state.sky.report()}),
        );
        audit.pending = true;
        commands
            .spawn((Screenshot::primary_window(), WorldShot))
            .observe(world_captured);
    }
}
fn world_captured(
    event: On<ScreenshotCaptured>,
    shots: Query<(), With<WorldShot>>,
    mut audit: ResMut<Audit>,
    state: WorldState,
    mut exit: MessageWriter<AppExit>,
) {
    if !shots.contains(event.entity) {
        return;
    }
    let Some(image) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot decode lightning ui screenshot",
        event.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
    if sc_client::capture_output::require_result(
        &mut exit,
        "Cannot save lightning ui screenshot",
        image.save("validation/lightning-world.png"),
    )
    .is_none()
    {
        return;
    }
    if !sc_client::capture_output::json(
        &mut exit,
        "validation/lightning-world-report.json",
        &serde_json::json!({"native_gpu_capture":true,"production_authority":true,"render_override":false,"position_injection_after_transfer":false,"course_initialization":"controlled terrain/weather/RNG before Runtime ownership, subsequent ordinary stationary/look inputs only","submission":audit.submitted,"capture_callback":{"game_time":state.game.game_time,"lightning":state.game.lightning,"sounds_spawned":state.display.sounds,"received_events":state.display.received},"size":[image.width(),image.height()]}),
    ) {
        return;
    }
    audit.phase = 1;
    audit.finished_at = state.time.elapsed_secs();
    audit.pending = false;
}
