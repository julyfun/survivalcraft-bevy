//! Original liquid haze through Bevy's real 3D distance-fog pipeline.
use crate::{
    Player, Session,
    liquid_fog::{self, Fog},
};
use bevy::{
    camera::{ClearColorConfig, visibility::RenderLayers},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
#[derive(Resource, Default)]
pub struct Presentation {
    pub active: Option<Fog>,
    pub applied_falloff: [f32; 2],
    pub applied_color: [f32; 4],
}
pub fn apply(value: Option<&Fog>, target: &mut DistanceFog) {
    if let Some(f) = value {
        target.color = Color::srgba(
            f32::from(f.color[0]) / 255.,
            f32::from(f.color[1]) / 255.,
            f32::from(f.color[2]) / 255.,
            if f.density > 0. {
                f32::from(f.color[3]) / 255.
            } else {
                0.
            },
        );
        target.falloff = FogFalloff::Linear {
            start: f.start,
            end: if f.density > 0. {
                f.start + 1. / f.density
            } else {
                f.start + 1.
            },
        };
    } else {
        target.falloff = FogFalloff::Linear {
            start: 41.,
            end: 67.,
        };
    }
    target.directional_light_color = Color::NONE;
}
pub fn update(
    world: Res<crate::terrain::Terrain>,
    game: Res<Session>,
    mut camera: Single<(&Transform, &mut DistanceFog), With<Player>>,
    mut clear: ResMut<ClearColor>,
    mut sky: Query<&mut Visibility, With<crate::sky::SkyLayer>>,
    mut view: ResMut<Presentation>,
) {
    view.active = liquid_fog::sample(&world, camera.0.translation, game.elapsed);
    apply(view.active.as_ref(), &mut camera.1);
    if view.active.is_some() {
        clear.0 = camera.1.color.with_alpha(1.);
    }
    for mut visible in &mut sky {
        *visible = if view.active.is_some() {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
    if let FogFalloff::Linear { start, end } = camera.1.falloff {
        view.applied_falloff = [start, end];
    }
    let c = camera.1.color.to_srgba();
    view.applied_color = [c.red, c.green, c.blue, c.alpha];
}
pub fn prepare_course(
    core: &mut crate::authority::Core,
    year: Option<f32>,
    mode: Option<u8>,
) -> Result<(), String> {
    crate::vitals_server::prepare_course(core)?;
    for x in -2..=10 {
        for z in -4..=4 {
            for y in 43..=68 {
                let wall = x == -2 || x == 10 || z == -4 || z == 4 || y == 43;
                core.edit(
                    IVec3::new(x, y, z),
                    if wall {
                        3
                    } else {
                        18 | if y == 68 { 16 << 14 } else { 0 }
                    },
                );
            }
        }
    }
    // Explicit course settings are established before the production server
    // takes ownership. The route itself still sends ordinary movement input.
    if let Some(year) = year {
        core.simulation.time_mut().calendar.year = year;
    }
    if let Some(mode) = mode {
        core.simulation.time_mut().calendar.mode = mode;
    }
    if year.is_some() || mode.is_some() {
        core.simulation.time_mut().calendar.reload();
        core.world.set_environment(
            core.simulation
                .time()
                .calendar
                .view(core.simulation.time().elapsed),
        );
    }
    core.save()
}
#[derive(Component)]
pub struct ProbeCamera;
#[derive(Resource, Default)]
pub struct Audit {
    enabled: bool,
    phase: usize,
    frames: u32,
    pending: bool,
    reports: Vec<serde_json::Value>,
    points: Vec<serde_json::Value>,
}
impl Audit {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..default()
        }
    }
}
type FogCase = (&'static str, i32, i32, i32, f32, f32, u16, bool);
const CASES: [FogCase; 9] = [
    ("clear", 0, 0, 0, 0., 0., 0, true),
    ("shallow", 68, 12, 12, 1., 1., 18, true),
    ("deep", 68, 12, 12, 10., 1., 18, true),
    ("night", 68, 12, 12, 10., 0., 18, true),
    ("dry_climate", 68, 12, 0, 4., 1., 18, true),
    ("cold_high", 220, 0, 15, 4., 0.5, 18, true),
    ("magma", 68, 12, 12, 4., 1., 92, true),
    ("disabled", 68, 12, 12, 4., 0.5, 226, false),
    ("restored", 0, 0, 0, 0., 0., 0, true),
];
fn source_case(index: usize) -> Option<Fog> {
    let &(_, top, t, h, depth, sky, id, enabled) = CASES.get(index)?;
    if id == 0 {
        return None;
    }
    static SOURCE: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    let data = SOURCE.get_or_init(|| {
        serde_json::from_reader(flate2::read::GzDecoder::new(
            &include_bytes!("../tests/fixtures/liquidfog24/reference.json.gz")[..],
        ))
        .expect("Original fog fixture")
    });
    let s = data["samples"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| {
            s["id"] == id
                && s["top"] == top
                && s["temperature"] == t
                && s["humidity"] == h
                && s["requested_depth"].as_f64() == Some(f64::from(depth))
                && s["sky"].as_f64() == Some(f64::from(sky))
                && s["enabled"] == enabled
        })
        .expect("Original fog render case");
    Some(Fog {
        kind: if id == 92 {
            liquid_fog::Kind::Magma
        } else {
            liquid_fog::Kind::Water
        },
        color: serde_json::from_value(s["color"].clone()).unwrap(),
        start: s["start"].as_f64().unwrap() as f32,
        density: s["density"].as_f64().unwrap() as f32,
        fog_density: 0.,
        bottom: 0.,
        top: 1.,
        vertical: 1.,
        sky_visible: false,
    })
}
pub fn setup(
    mut commands: Commands,
    mut audit: ResMut<Audit>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if !audit.enabled {
        return;
    }
    commands.spawn((
        Camera3d::default(),
        Camera {
            order: 10,
            clear_color: ClearColorConfig::Custom(Color::srgb(23. / 255., 31. / 255., 47. / 255.)),
            ..default()
        },
        Projection::Perspective(PerspectiveProjection {
            fov: 75_f32.to_radians(),
            near: 0.0005,
            far: 200.,
            ..default()
        }),
        Transform::default(),
        DistanceFog::default(),
        Tonemapping::None,
        DebandDither::Disabled,
        Msaa::Off,
        ProbeCamera,
        RenderLayers::layer(9),
    ));
    let mesh = meshes.add(Rectangle::new(1., 1.));
    let tangent = (75_f32.to_radians() / 2.).tan();
    for (row, fog_enabled) in [true, false].into_iter().enumerate() {
        let material = materials.add(StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            fog_enabled,
            cull_mode: None,
            ..default()
        });
        for (i, distance) in [0.025, 0.05, 0.1, 0.25, 0.5, 1., 2., 4., 8.]
            .into_iter()
            .enumerate()
        {
            let x = ((i as f32 + 0.5) * 1180. / 9.).floor();
            let y = if row == 0 { 240. } else { 480. };
            let position = Vec3::new(
                (2. * (x + 0.5) / 1180. - 1.) * (1180. / 720.) * tangent * distance,
                (1. - 2. * (y + 0.5) / 720.) * tangent * distance,
                -distance,
            );
            let scale = 80. * 2. * tangent * distance / 720.;
            commands.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(position).with_scale(Vec3::new(scale, scale, 1.)),
                RenderLayers::layer(9),
            ));
            audit.points.push(serde_json::json!({"pixel":[x as u32,y as u32],"position":position.to_array(),"fog_enabled":fog_enabled,"z_distance":distance}));
        }
    }
}
#[derive(Component)]
struct Shot;
pub fn audit(
    mut commands: Commands,
    mut audit: ResMut<Audit>,
    time: Res<Time<Real>>,
    camera: Option<Single<(&mut Camera, &mut DistanceFog), With<ProbeCamera>>>,
    mut exit: MessageWriter<AppExit>,
) {
    if !audit.enabled || audit.pending {
        return;
    }
    let Some(mut camera) = camera else {
        return;
    };
    assert!(time.elapsed_secs() < 40., "Fog GPU capture timed out");
    if audit.phase >= CASES.len() {
        exit.write(AppExit::Success);
        audit.pending = true;
        return;
    }
    let value = source_case(audit.phase);
    apply(value.as_ref(), &mut camera.1);
    camera.0.clear_color = ClearColorConfig::Custom(if value.is_some() {
        camera.1.color.with_alpha(1.)
    } else {
        Color::srgb(23. / 255., 31. / 255., 47. / 255.)
    });
    audit.frames += 1;
    if audit.frames < 60 || time.elapsed_secs() < 3. {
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
    mut client: ResMut<crate::client::Client>,
) {
    if !shots.contains(capture.entity) {
        return;
    }
    let image = capture
        .image
        .clone()
        .try_into_dynamic()
        .expect("3D fog GPU screenshot");
    if image
        .to_rgba8()
        .get_pixel(image.width() / 2, image.height() / 2)
        .0[3]
        == 0
    {
        audit.pending = false;
        audit.frames = 0;
        return;
    }
    let name = CASES[audit.phase].0;
    image
        .save(format!("validation/liquid-fog-native-{name}.png"))
        .expect("Save 3D fog screenshot");
    let fog = source_case(audit.phase);
    audit
        .reports
        .push(serde_json::json!({"name":name,"fog":fog,"size":[image.width(),image.height()]}));
    audit.phase += 1;
    audit.frames = 0;
    audit.pending = false;
    if audit.phase == CASES.len() {
        std::fs::write("validation/liquid-fog-native-report.json",serde_json::to_vec_pretty(&serde_json::json!({"scope":"Original fixture parameters in actual Bevy 3D DistanceFog on unlit white geometry, with unfogged material controls. No UI fog imitation and no original GPU image claim.","native_gpu_capture":true,"render_parameter_injection":true,"points":audit.points,"cases":audit.reports})).unwrap()).expect("Save fog GPU report");
        client.queue(crate::protocol::Intent::Save);
    }
}
