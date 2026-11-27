//! Explicit source-uniform line pipeline probes; never authority evidence.
use crate::{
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
fn source(phase: usize) -> serde_json::Value {
    static DATA: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_reader(flate2::read::GzDecoder::new(
            &include_bytes!("../tests/fixtures/lightning24/draw.json.gz")[..],
        ))
        .unwrap()
    })["samples"][phase]
        .clone()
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
    time: Res<Time<Real>>,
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
    let s = source(state.phase);
    let position: [f32; 3] = serde_json::from_value(s["input"]["position"].clone()).unwrap();
    let p = Vec3::from_array(position);
    let eye = p + Vec3::new(-20., 80., -180.);
    **camera = Transform::from_translation(eye).looking_at(p + Vec3::Y * 90., Vec3::Y);
    for bolt in &bolts {
        commands.entity(bolt).insert(RenderLayers::layer(9));
    }
    qa.0 = Some(Probe {
        input: Input {
            position,
            brightness: s["input"]["brightness"].as_f64().unwrap() as f32,
            direction: serde_json::from_value(s["input"]["direction"].clone()).unwrap(),
            scale: (s["clip_w"].as_f64().unwrap() as f32) * 2.
                / ((s["width"].as_f64().unwrap() as f32)
                    * (s["projection_x"].as_f64().unwrap() as f32)),
            sky_fog: s["sky_fog"].as_f64().unwrap() as f32,
        },
        seed: s["input"]["seed"].as_i64().unwrap() as u32,
    });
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
) {
    if !shots.contains(event.entity) {
        return;
    }
    let phase = state.phase;
    let image = event.image.clone().try_into_dynamic().unwrap();
    image
        .save(format!("validation/lightning-native-{phase}.png"))
        .unwrap();
    let s = source(phase);
    assert_eq!(display.vertices, s["vertices"].as_array().unwrap().len());
    state.reports.push(serde_json::json!({"source_case":phase,"name":s["input"]["name"],"vertices":display.vertices,"size":[image.width(),image.height()],"line_list":true,"source_geometry_injection":false}));
    state.phase += 1;
    state.frames = 0;
    state.pending = false;
    if state.phase == 6 {
        std::fs::write("validation/lightning-native-report.json",serde_json::to_vec_pretty(&serde_json::json!({"native_gpu_capture":true,"source_uniform_injection":true,"production_authority":false,"scope":"Production generated line mesh and depth-read/no-write additive material with isolated source input and fixed visual RNG. Original DrawLightning managed vertices are a separate oracle. Seed zero preserves original Gaussian nonfinite edge case.","cases":state.reports})).unwrap()).unwrap();
    }
}

#[derive(Component)]
struct WorldShot;
#[derive(bevy::ecs::system::SystemParam)]
pub struct WorldState<'w> {
    game: Res<'w, crate::Session>,
    time: Res<'w, Time<Real>>,
    qa: Res<'w, lightning_view::Override>,
    sky_qa: Res<'w, crate::sky::Override>,
    display: Res<'w, lightning_view::Presentation>,
    sky: Res<'w, crate::sky::Presentation>,
    fragments: Res<'w, crate::block_debris_view::Presentation>,
}
pub fn world_audit(
    mut commands: Commands,
    mut audit: ResMut<Audit>,
    state: WorldState,
    mut client: ResMut<crate::client::Client>,
    mut camera: Single<(&mut Transform, &mut crate::Player)>,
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
            let mut report: serde_json::Value =
                serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
            report["final_audio"] = serde_json::json!({"sounds_spawned":state.display.sounds,"native_audio_sink_observed":state.display.audio_sink_observed,"last_sound":state.display.last_sound});
            assert_eq!(
                state.fragments.created_particles, 125,
                "Natural strike must create 125 source fragments"
            );
            let fragments = state.fragments.report();
            assert_eq!(fragments["active_particles"], 0);
            assert_eq!(fragments["systems"], 0);
            report["final_fragments"] = fragments;
            std::fs::write(path, serde_json::to_vec_pretty(&report).unwrap()).unwrap();
            client.queue(crate::protocol::Intent::Save);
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
) {
    if !shots.contains(event.entity) {
        return;
    }
    let image = event.image.clone().try_into_dynamic().unwrap();
    image.save("validation/lightning-world.png").unwrap();
    std::fs::write("validation/lightning-world-report.json",serde_json::to_vec_pretty(&serde_json::json!({"native_gpu_capture":true,"production_authority":true,"render_override":false,"position_injection_after_transfer":false,"course_initialization":"controlled terrain/weather/RNG before Runtime ownership, subsequent ordinary stationary/look inputs only","submission":audit.submitted,"capture_callback":{"game_time":state.game.game_time,"lightning":state.game.lightning,"sounds_spawned":state.display.sounds,"received_events":state.display.received},"size":[image.width(),image.height()]})).unwrap()).unwrap();
    audit.phase = 1;
    audit.finished_at = state.time.elapsed_secs();
    audit.pending = false;
}
