//! Explicit source-uniform probes plus normal server-driven star captures.
use sc_render::{
    sky,
    sky_material::{self, SkyMaterial},
    stars,
};
use bevy::{
    camera::{ClearColorConfig, visibility::RenderLayers},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
const CASES: [usize; 18] = [
    1, 9, 13, 17, 2, 121, 241, 265, 273, 281, 529, 537, 545, 793, 801, 809, 1, 1,
];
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
#[derive(Component)]
pub struct Panel(bool);
pub fn setup(
    mut commands: Commands,
    audit: Res<Audit>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut plain: ResMut<Assets<StandardMaterial>>,
    mut materials: ResMut<Assets<SkyMaterial>>,
) {
    if !audit.enabled {
        return;
    }
    commands.spawn((
        Camera3d::default(),
        Camera {
            order: 10,
            clear_color: ClearColorConfig::Custom(Color::BLACK),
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
        Probe,
        RenderLayers::layer(9),
    ));
    let mesh = meshes.add(Rectangle::new(1., 1.));
    commands.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(plain.add(StandardMaterial {
            base_color: Color::linear_rgb(0.1, 0.2, 0.3),
            unlit: true,
            fog_enabled: false,
            cull_mode: None,
            ..default()
        })),
        Transform::default(),
        Visibility::Hidden,
        Panel(false),
        RenderLayers::layer(9),
    ));
    let mut late = sky_material::material(None, AlphaMode::Premultiplied);
    late.base.base_color = Color::linear_rgba(0.1, 0.2, 0.3, 0.6);
    late.base.depth_bias = -30000.;
    commands.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(materials.add(late)),
        Transform::default(),
        Visibility::Hidden,
        Panel(true),
        RenderLayers::layer(9),
    ));
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct Scene<'w, 's> {
    camera: Option<Single<'w, 's, &'static mut Transform, With<Probe>>>,
    panels: Query<
        'w,
        's,
        (
            &'static Panel,
            &'static mut Transform,
            &'static mut Visibility,
        ),
        Without<Probe>,
    >,
    layers: Query<'w, 's, (Entity, &'static sky::SkyLayer)>,
}
pub fn audit(
    mut commands: Commands,
    mut state: ResMut<Audit>,
    mut qa: ResMut<sky::Override>,
    mut scene: Scene,
    (time, game): sc_client::capture_output::ProbeClock,
    mut exit: MessageWriter<AppExit>,
) {
    if !state.enabled || state.pending {
        return;
    }
    assert!(time.elapsed_secs() < 150., "Stars GPU capture timed out");
    if state.phase == CASES.len() {
        exit.write(AppExit::Success);
        state.pending = true;
        return;
    }
    let Some(mut camera) = scene.camera else {
        return;
    };
    let Some(sample) = sc_client::capture_output::require_result(
        &mut exit,
        "Load star probe",
        stars::reference().and_then(|source| {
            CASES
                .get(state.phase)
                .and_then(|&case| source.samples.get(case))
                .ok_or("Missing star fixture case")
        }),
    ) else {
        return;
    };
    let s = sample;
    let eye = Vec3::from_array(s.input.eye);
    let direction = Vec3::from_array(s.input.direction);
    // Both material pipelines must be drawn before the depth controls are
    // captured; a Hidden mesh does not warm a per-view pipeline.
    let warmup = state.phase == 0 && time.elapsed_secs() < 4.;
    **camera = Transform::from_translation(eye).looking_to(direction, Vec3::Y);
    for (entity, layer) in &scene.layers {
        commands.entity(entity).insert(if layer.0 == 5 {
            RenderLayers::layer(9)
        } else {
            RenderLayers::default()
        });
    }
    for (panel, mut transform, mut visibility) in &mut scene.panels {
        let active = warmup
            || if panel.0 {
                state.phase == 17
            } else {
                state.phase == 16
            };
        *visibility = if active {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        let depth = if panel.0 { 1200. } else { 500. };
        let scale = 2. * (75_f32.to_radians() / 2.).tan() * depth / 720.;
        *transform = Transform {
            translation: eye + direction * depth,
            rotation: camera.rotation,
            scale: Vec3::new(100. * scale, 120. * scale, 1.),
        };
    }
    let mut view = stars::view(&s.input);
    // Actual source uniforms for visible draws; no visible-source uniform exists
    // for the skipped branch. Its disabled gate is checked by the unit reference test.
    if let (Some(color), Some(world)) = (s.color, s.world) {
        view = stars::View {
            brightness: color[3],
            visible: s.visible,
            world,
        };
    }
    qa.0 = Some(sc_render::sky_parity::Frame {
        stars: Some(view),
        input: s.input,
        game_time: 0.,
        sky_light: s.sky_light,
        moon: 0,
        sky_fog: s.sky_fog,
        fog_color: [0, 0, 0, 255],
        vertices: Vec::new(),
        batches: Vec::new(),
    });
    if !sc_client::capture_output::scene_ready(&game) {
        state.frames = 0;
        return;
    }
    state.frames += 1;
    if warmup {
        state.frames = 0;
        return;
    }
    if state.frames < 45 || time.elapsed_secs() < 3. {
        return;
    }
    state.pending = true;
    commands
        .spawn((Screenshot::primary_window(), Shot))
        .observe(captured);
}
#[derive(bevy::ecs::system::SystemParam)]
struct Evidence<'w, 's> {
    meshes: Res<'w, Assets<Mesh>>,
    materials: Res<'w, Assets<SkyMaterial>>,
    layers: Query<
        'w,
        's,
        (
            &'static sky::SkyLayer,
            &'static Mesh3d,
            &'static MeshMaterial3d<SkyMaterial>,
            &'static Visibility,
        ),
    >,
}
impl Evidence<'_, '_> {
    fn report(&self) -> Result<serde_json::Value, &'static str> {
        let (_, mesh, mat, visible) = self
            .layers
            .iter()
            .find(|(layer, ..)| layer.0 == 5)
            .ok_or("Missing production star layer")?;
        let mesh = self.meshes.get(&mesh.0).ok_or("Missing star mesh")?;
        let mat = self.materials.get(&mat.0).ok_or("Missing star material")?;
        let indices = mesh.indices().ok_or("Missing star mesh indices")?;
        Ok(
            serde_json::json!({"mesh_vertices":mesh.count_vertices(),"mesh_indices":indices.len(),"alpha_mode_add":matches!(mat.base.alpha_mode,AlphaMode::Add),"uniform_alpha":mat.base.base_color.to_linear().alpha,"fog_enabled":mat.base.fog_enabled,"visible":*visible!=Visibility::Hidden}),
        )
    }
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<(), With<Shot>>,
    mut state: ResMut<Audit>,
    display: Res<sky::Presentation>,
    evidence: Evidence,
    mut exit: MessageWriter<AppExit>,
) {
    if !shots.contains(event.entity) {
        return;
    }
    let Some(image) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot decode stars ui screenshot",
        event.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
    if image.to_rgba8().get_pixel(590, 360).0[3] == 0 {
        state.pending = false;
        state.frames = 0;
        return;
    }
    let phase = state.phase;
    if sc_client::capture_output::require_result(
        &mut exit,
        "Cannot save stars ui screenshot",
        image.save(format!("validation/stars-native-{phase}.png")),
    )
    .is_none()
    {
        return;
    }
    let Some(star_layer) = sc_client::capture_output::require_result(
        &mut exit,
        "Read captured star layer",
        evidence.report(),
    ) else {
        return;
    };
    state.reports.push(serde_json::json!({"phase":phase,"source_case":CASES[phase],"control":if phase==16 {"near_opaque_occluder"}else if phase==17 {"late_transparent_behind_stars"}else{"none"},"size":[image.width(),image.height()],"actual_star_layer":star_layer,"actual_sky":display.report()}));
    state.phase += 1;
    state.frames = 0;
    state.pending = false;
    if state.phase == CASES.len() {
        sc_client::capture_output::json(
            &mut exit,
            "validation/stars-native-report.json",
            &serde_json::json!({"native_gpu_capture":true,"source_uniform_injection":true,"source_geometry_injection":false,"production_authority":false,"scope":"Production generated star mesh/material with isolated fixture draw uniforms and camera. Near opaque / late behind translucent panels test depth read and no depth write. Bevy uses linear color.","cases":state.reports}),
        );
    }
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct Clock<'w> {
    game: Res<'w, sc_client::Session>,
    time: Res<'w, Time<Real>>,
    qa: Res<'w, sky::Override>,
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
        "Production star capture timed out"
    );
    client.input.active = true;
    client.input.axes = [0.; 3];
    if let Some(f) = &display.frame {
        let angle =
            -0.4 - 0.7 * (0.5 - 0.5 * (((f.input.year - 0.125) * 2. * std::f32::consts::PI).cos()));
        let direction = Vec3::new(0., -angle.sin(), angle.cos());
        camera.1.yaw = (-direction.x).atan2(-direction.z);
        camera.1.pitch = direction.y.asin();
        camera.0.rotation = Quat::from_euler(EulerRot::YXZ, camera.1.yaw, camera.1.pitch, 0.);
        client.input.yaw = camera.1.yaw;
        client.input.pitch = camera.1.pitch;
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
    event: On<ScreenshotCaptured>,
    shots: Query<(), With<WorldShot>>,
    mut state: ResMut<Audit>,
    clock: Clock,
    sky: (
        Res<sky::Presentation>,
        Single<&Transform, With<sc_client::Player>>,
    ),
    evidence: Evidence,
    mut exit: MessageWriter<AppExit>,
) {
    let (display, camera) = sky;
    if !shots.contains(event.entity) {
        return;
    }
    assert!(
        clock.qa.0.is_none(),
        "Production star capture cannot use a render override"
    );
    let game = &clock.game;
    let rain = if game.weather.precipitation > 0.5 {
        "rain"
    } else {
        "clear"
    };
    let name = format!(
        "{}-{}-{rain}",
        game.environment.season, game.environment.mode
    );
    let Some(image) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot decode stars ui screenshot",
        event.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
    if sc_client::capture_output::require_result(
        &mut exit,
        "Cannot save stars ui screenshot",
        image.save(format!("validation/stars-world-native-{name}.png")),
    )
    .is_none()
    {
        return;
    }
    let Some(star_layer) = sc_client::capture_output::require_result(
        &mut exit,
        "Read captured star layer",
        evidence.report(),
    ) else {
        return;
    };
    if !sc_client::capture_output::json(
        &mut exit,
        format!("validation/stars-world-native-{name}.json"),
        &serde_json::json!({"native_gpu_capture":true,"source_uniform_injection":false,"source_geometry_injection":false,"production_authority":true,"input":"Ordinary stationary/look inputs only; no position teleport","sky":display.report(),"actual_star_layer":star_layer,"elapsed":game.elapsed,"game_time":game.game_time,"environment":game.environment,"weather":game.weather,"eye":camera.translation.to_array(),"direction":camera.forward().to_array(),"size":[image.width(),image.height()]}),
    ) {
        return;
    }
    state.phase = 1;
    state.frames = 0;
}
