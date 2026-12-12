//! Native production-material audit against original air-fog samples.
use sc_render::air_fog::{Fog, Input};
use sc_render::air_fog_view::{self, FogMaterial, Uniform};
use bevy::{
    camera::{ClearColorConfig, visibility::RenderLayers},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
const CASES: [usize; 11] = [0, 6, 12, 18, 156, 222, 366, 732, 1098, 14, 20];
#[derive(Resource, Default)]
pub struct Audit {
    enabled: bool,
    world: bool,
    phase: usize,
    frames: u32,
    pending: bool,
    points: Vec<serde_json::Value>,
    reports: Vec<serde_json::Value>,
    materials: Vec<Handle<FogMaterial>>,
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
pub fn prepare_course(core: &mut sc_sim::authority::Core) -> Result<(), String> {
    crate::calendar_ui::prepare_course(core, 0.125, 1)?;
    let elapsed = core.simulation.time().elapsed;
    let season = core.simulation.time().calendar.view(elapsed).season;
    core.simulation.time_mut().weather = sc_world::weather::State::new(core.simulation.seed());
    core.simulation.time_mut().weather.manual_fog_start(0.);
    core.simulation
        .time_mut()
        .weather
        .update(elapsed, 25., season);
    core.simulation.terrain_mut().weather = core.simulation.time().weather.view();
    // Isolated course population is prepared before the same production server
    // takes ownership; the rendering client only receives creature snapshots.
    core.simulation.clear_creatures();
    for (id, model, position) in [
        (900, "Cow", [-2.5, 65., -5.5]),
        (901, "Horse", [2.5, 65., -14.5]),
    ] {
        core.import_creature(sc_sim::authority::Creature {
            constant_spawn: false,
            udder: None,
            navigation: None,
            model_state: None,
            loot: None,
            life: None,
            view: sc_world::protocol::CreatureView {
                pose: None,
                id,
                model: model.into(),
                position,
                yaw: 0.,
                phase: 0.,
                speed: 0.,
                health: 1.,
            },
            home: [position[0], position[2]],
            body: None,
        });
    }
    for (distance, block) in [(8, 3), (20, 9), (36, 3)] {
        for x in -3..=2 {
            for y in 65..=70 {
                core.edit(IVec3::new(x, y, -distance), block);
            }
        }
    }
    core.save()
}
#[derive(Component)]
struct WorldShot;
pub fn world_audit(
    mut commands: Commands,
    mut audit: ResMut<Audit>,
    time: Res<Time<Real>>,
    view: Res<air_fog_view::Presentation>,
    game: Res<sc_client::Session>,
    mut client: ResMut<sc_client::client::Client>,
    mut exit: MessageWriter<AppExit>,
) {
    if !audit.world {
        return;
    }
    client.input.active = true;
    client.input.axes = [0.; 3];
    client.input.yaw = 0.;
    client.input.pitch = -0.12;
    assert!(
        time.elapsed_secs() < 30.,
        "Production air-fog capture timed out"
    );
    if audit.phase > 0 {
        if audit.frames == 0 {
            client.queue(sc_world::protocol::Intent::Save);
        }
        audit.frames += 1;
        if audit.frames > 45 {
            exit.write(AppExit::Success);
            audit.world = false;
        }
        return;
    }
    if !audit.pending
        && time.elapsed_secs() > 4.
        && game.elapsed > 304.
        && view.height_enabled
        && view.terrain_materials > 0
    {
        audit.pending = true;
        commands
            .spawn((Screenshot::primary_window(), WorldShot))
            .observe(world_captured);
    }
}
#[derive(bevy::ecs::system::SystemParam)]
struct WorldState<'w, 's> {
    client: Res<'w, sc_client::client::Client>,
    materials: Res<'w, Assets<FogMaterial>>,
    camera: Single<'w, 's, (&'static Transform, &'static DistanceFog), With<sc_client::Player>>,
    diagnostics: sc_render::world_fog_view::Diagnostics<'w, 's>,
}
fn world_captured(
    capture: On<ScreenshotCaptured>,
    shots: Query<(), With<WorldShot>>,
    mut audit: ResMut<Audit>,
    view: Res<air_fog_view::Presentation>,
    game: Res<sc_client::Session>,
    state: WorldState,
    mut exit: MessageWriter<AppExit>,
) {
    if !shots.contains(capture.entity) {
        return;
    }
    let WorldState {
        client,
        materials,
        camera,
        diagnostics,
    } = state;
    let Some(image) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot decode air fog ui screenshot",
        capture.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
    if sc_client::capture_output::require_result(
        &mut exit,
        "Cannot save air fog ui screenshot",
        image.save("validation/air-fog-world-native.png"),
    )
    .is_none()
    {
        return;
    }
    let uniforms: Vec<_> = materials
        .iter()
        .filter(|(_, m)| !m.extension.fixed)
        .map(|(_, m)| {
            let color = view
                .uniform
                .color
                .with_w(m.base.base_color.to_linear().alpha);
            let layer = view
                .uniform
                .layer
                .with_w(u8::from(m.extension.model).into());
            serde_json::json!({
                "model": m.extension.model,
                "color": color.to_array(),
                "haze": view.uniform.haze.to_array(),
                "layer": layer.to_array(),
            })
        })
        .collect();
    if !sc_client::capture_output::json(
        &mut exit,
        "validation/air-fog-world-native.json",
        &serde_json::json!({"native_gpu_capture":true,"render_uniform_injection":false,"production_authority":true,"world_models":diagnostics.report(client.creatures.len()),"weather":game.weather,"input":view.input,"fog":view.fog,"height_enabled":view.height_enabled,"material_uniforms":uniforms,"eye":camera.0.translation.to_array(),"camera_color":camera.1.color.to_srgba().to_f32_array(),"elapsed":game.elapsed,"size":[image.width(),image.height()]}),
    ) {
        return;
    }
    audit.phase = 1;
    audit.frames = 0;
}
#[derive(Component)]
pub struct CameraProbe;
#[derive(Component)]
struct Shot;
#[derive(serde::Deserialize)]
struct AirFogSample {
    #[serde(flatten)]
    input: Input,
    #[serde(flatten)]
    fog: Fog,
}

pub fn source_sample(index: usize) -> Result<(Input, Fog), String> {
    #[derive(serde::Deserialize)]
    struct Reference {
        samples: Vec<AirFogSample>,
    }
    static DATA: std::sync::OnceLock<Result<Reference, String>> = std::sync::OnceLock::new();
    let sample = sc_client::capture_output::gzip_fixture(
        &DATA,
        "air fog fixture",
        sc_core::test_fixtures::include_fixture_bytes!("airfog24/reference.json.gz"),
    )?
    .samples
    .get(index)
    .ok_or_else(|| format!("Missing air fog sample {index}"))?;
    Ok((sample.input, sample.fog.clone()))
}

fn source(phase: usize) -> Result<(Input, Fog), String> {
    let &index = CASES.get(phase).ok_or("Missing air fog phase")?;
    source_sample(index)
}
pub fn setup(
    mut commands: Commands,
    mut audit: ResMut<Audit>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<FogMaterial>>,
) {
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
            near: 0.01,
            far: 240.,
            ..default()
        }),
        Transform::default(),
        Tonemapping::None,
        DebandDither::Disabled,
        Msaa::Off,
        CameraProbe,
        RenderLayers::layer(9),
    ));
    let mesh = meshes.add(Rectangle::new(1., 1.));
    let tangent = (75_f32.to_radians() / 2.).tan();
    for row in 0..3 {
        for col in 0..8 {
            let enabled = col < 7;
            let distance = [2., 8., 20., 45., 65., 85., 120., 45.][col];
            let x = ((col as f32 + 0.5) * 1180. / 8.).floor();
            let y = [180., 360., 540.][row];
            let relative = Vec3::new(
                (2. * (x + 0.5) / 1180. - 1.) * (1180. / 720.) * tangent * distance,
                (1. - 2. * (y + 0.5) / 720.) * tangent * distance,
                -distance,
            );
            let scale = 70. * 2. * tangent * distance / 720.;
            let mut m = air_fog_view::material(StandardMaterial {
                base_color: Color::WHITE,
                unlit: true,
                fog_enabled: enabled,
                cull_mode: None,
                ..default()
            });
            m.extension.fixed = true;
            let material = materials.add(m);
            audit.materials.push(material.clone());
            commands.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material),
                Transform::from_translation(relative).with_scale(Vec3::new(scale, scale, 1.)),
                RenderLayers::layer(9),
                Relative(relative),
            ));
            audit.points.push(serde_json::json!({"pixel":[x as u32,y as u32],"relative":relative.to_array(),"distance":distance,"fog_enabled":enabled}));
        }
    }
}
#[derive(Component)]
pub struct Relative(Vec3);
pub fn audit(
    mut commands: Commands,
    mut audit: ResMut<Audit>,
    (time, game): sc_client::capture_output::ProbeClock,
    camera: Option<Single<&mut Transform, With<CameraProbe>>>,
    mut quads: Query<(&Relative, &mut Transform), Without<CameraProbe>>,
    mut materials: ResMut<Assets<FogMaterial>>,
    mut exit: MessageWriter<AppExit>,
) {
    if !audit.enabled || audit.pending {
        return;
    }
    let Some(mut camera) = camera else {
        return;
    };
    assert!(time.elapsed_secs() < 90., "Air fog GPU capture timed out");
    if audit.phase >= CASES.len() {
        exit.write(AppExit::Success);
        audit.pending = true;
        return;
    }
    let Some((input, fog)) =
        sc_client::capture_output::require_result(&mut exit, "Load air fog probe", source(audit.phase))
    else {
        return;
    };
    let eye = Vec3::from_array(input.eye);
    camera.translation = eye;
    for (relative, mut t) in &mut quads {
        t.translation = eye + relative.0;
    }
    for handle in &audit.materials {
        let Some(mut material) = materials.get_mut(handle) else {
            sc_client::capture_output::fail(&mut exit, "Missing material for air fog probe");
            return;
        };
        material.extension.fog = Uniform::from_fog(&fog);
    }
    if !sc_client::capture_output::scene_ready(&game) {
        audit.frames = 0;
        return;
    }
    audit.frames += 1;
    if audit.frames < 45 || time.elapsed_secs() < 3. {
        return;
    }
    audit.pending = true;
    commands
        .spawn((Screenshot::primary_window(), Shot))
        .observe(captured);
}
fn captured(
    capture: On<ScreenshotCaptured>,
    shots: Query<(), With<Shot>>,
    mut audit: ResMut<Audit>,
    mut exit: MessageWriter<AppExit>,
) {
    if !shots.contains(capture.entity) {
        return;
    }
    let Some(image) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot decode air fog ui screenshot",
        capture.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
    if image.to_rgba8().get_pixel(590, 360).0[3] == 0 {
        audit.pending = false;
        audit.frames = 0;
        return;
    }
    let Some((input, fog)) =
        sc_client::capture_output::require_result(&mut exit, "Load air fog probe", source(audit.phase))
    else {
        return;
    };
    let name = format!("source-{}", CASES[audit.phase]);
    if sc_client::capture_output::require_result(
        &mut exit,
        "Cannot save air fog ui screenshot",
        image.save(format!("validation/air-fog-native-{name}.png")),
    )
    .is_none()
    {
        return;
    }
    audit.reports.push(serde_json::json!({"name":name,"input":input,"fog":fog,"size":[image.width(),image.height()]}));
    audit.phase += 1;
    audit.frames = 0;
    audit.pending = false;
    if audit.phase == CASES.len() {
        sc_client::capture_output::json(
            &mut exit,
            "validation/air-fog-native-report.json",
            &serde_json::json!({"native_gpu_capture":true,"source_parameter_injection":true,"scope":"Actual production FogMaterial on 3D white geometry, source air-fog parameters and unfogged controls. Bevy GPU evidence, not original device pixels.","points":audit.points,"cases":audit.reports}),
        );
    }
}
