//! Native source-contract checks: premultiplied blending, depth writes and alpha cutouts.
use sc_render::precipitation::Vertex;
use bevy::{
    camera::{ClearColorConfig, visibility::RenderLayers},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
#[derive(Resource, Default)]
pub struct Audit {
    enabled: bool,
    pending: bool,
}
impl Audit {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..default()
        }
    }
}
#[derive(Component)]
struct Shot;
fn quad(cx: f32, depth: f32, color: [u8; 4]) -> Vec<Vertex> {
    let tangent = (75_f32.to_radians() / 2.).tan();
    let mut out = Vec::new();
    for (x, y, uv) in [
        (cx - 40., 340., [0., 1.]),
        (cx + 40., 340., [1., 1.]),
        (cx + 40., 260., [1., 0.]),
        (cx - 40., 260., [0., 0.]),
    ] {
        out.push(Vertex {
            p: [
                (2. * x / 1180. - 1.) * (1180. / 720.) * tangent * depth,
                (1. - 2. * y / 720.) * tangent * depth,
                -depth,
            ],
            uv,
            color,
        });
    }
    out
}
pub fn setup(
    mut commands: Commands,
    audit: Res<Audit>,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut basic: ResMut<Assets<sc_render::air_fog_view::FogMaterial>>,
    mut splashes: ResMut<Assets<sc_render::weather_splash_view::SplashMaterial>>,
) {
    if !audit.enabled {
        return;
    }
    commands.spawn((
        Camera3d::default(),
        Camera {
            order: 10,
            clear_color: ClearColorConfig::Custom(Color::srgb_u8(99, 99, 99)),
            ..default()
        },
        Projection::Perspective(PerspectiveProjection {
            fov: 75_f32.to_radians(),
            near: 0.01,
            far: 100.,
            ..default()
        }),
        Transform::IDENTITY,
        Tonemapping::None,
        DebandDither::Disabled,
        Msaa::Off,
        RenderLayers::layer(9),
    ));
    for (i, cx) in [120., 350., 590., 830., 1060.].into_iter().enumerate() {
        let mut vertices = quad(
            cx,
            2.,
            if i == 3 {
                [0; 4]
            } else if i == 4 {
                [255; 4]
            } else {
                [127, 0, 0, 127]
            },
        );
        if i != 0 {
            let mut behind = quad(cx, 3., [0, 180, 0, 255]);
            // Fixed opaque texel of the original 10×10 impact texture. The
            // foreground still spans its transparent cutout, in the same draw.
            if i == 4 {
                for v in &mut behind {
                    v.uv = [0.35, 0.05];
                }
            }
            vertices.extend(behind);
        }
        let mesh = meshes.add(sc_render::weather_view::mesh(vertices, 1));
        if matches!(i, 0 | 2) {
            commands.spawn((
                Mesh3d(mesh),
                MeshMaterial3d(basic.add(sc_render::air_fog_view::material(
                    sc_render::weather_view::shaft_material(None),
                ))),
                Transform::IDENTITY,
                RenderLayers::layer(9),
            ));
        } else {
            let texture = (i == 4).then(|| assets.load("imported/Textures/RainSplashParticle.png"));
            commands.spawn((
                Mesh3d(mesh),
                MeshMaterial3d(splashes.add(sc_render::weather_splash_view::material(texture))),
                Transform::IDENTITY,
                RenderLayers::layer(9),
            ));
        }
    }
}
pub fn audit(mut commands: Commands, mut audit: ResMut<Audit>, time: Res<Time<Real>>) {
    if audit.enabled && !audit.pending && time.elapsed_secs_f64() > 4. {
        audit.pending = true;
        commands
            .spawn((Screenshot::primary_window(), Shot))
            .observe(captured);
    }
}
fn captured(
    capture: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut exit: MessageWriter<AppExit>,
) {
    if shots.get(capture.entity).is_err() {
        return;
    }
    if !sc_client::capture_output::screenshot(
        &mut exit,
        "validation/weather-blending-native.png",
        &capture.image,
    ) {
        return;
    }
    if !sc_client::capture_output::json(
        &mut exit,
        "validation/weather-blending-native.json",
        &serde_json::json!({"native_gpu_capture":true,"background":[99,99,99],"centers":[[120,300],[350,300],[590,300],[830,300],[1060,300]],"size":80,"cases":["shaft_premultiplied","splash_depth_write","shaft_depth_read","splash_zero_alpha_discard","splash_texture_cutout"],"front":[127,0,0,127],"behind":[0,180,0,255]}),
    ) {
        return;
    }
    exit.write(AppExit::Success);
}
