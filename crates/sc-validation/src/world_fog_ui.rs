//! Explicit isolated GPU probes; these never mutate authority or normal clients.
use sc_render::{
    air_fog_view::{FogMaterial, Uniform},
    clothing_view::ClothingMaterial,
    weather_splash_view::SplashMaterial,
};
use bevy::{
    asset::RenderAssetUsages,
    camera::{ClearColorConfig, visibility::RenderLayers},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    prelude::*,
    render::{
        render_resource::{Extent3d, TextureDimension, TextureFormat},
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
};
#[derive(Resource, Default)]
pub struct Audit {
    pub enabled: bool,
    phase: usize,
    frames: u32,
    pending: bool,
    points: Vec<serde_json::Value>,
    reports: Vec<serde_json::Value>,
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
pub struct Probe;
#[derive(Component)]
struct Shot;
#[derive(Component)]
pub struct Relative(Vec3);
#[derive(bevy::ecs::system::SystemParam)]
pub struct Materials<'w> {
    surfaces: ResMut<'w, Assets<FogMaterial>>,
    particles: ResMut<'w, Assets<SplashMaterial>>,
    clothes: ResMut<'w, Assets<ClothingMaterial>>,
}
fn source(phase: usize) -> Result<sc_render::air_fog::Fog, String> {
    match phase {
        0 | 1 => crate::air_fog_ui::source_sample([72, 156][phase]).map(|(_, fog)| fog),
        2 => Ok(sc_render::air_fog::Fog {
            color: [24, 65, 101, 255],
            start: 0.,
            density: 0.06,
            bottom: 0.,
            top: 1.,
            fog_density: 0.,
            vertical: 1.,
            extended: false,
        }),
        _ => Err(format!("Missing world fog phase {phase}")),
    }
}
pub fn setup(
    mut commands: Commands,
    audit: Res<Audit>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: Materials,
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
        Probe,
        RenderLayers::layer(9),
    ));
    let tangent = (75_f32.to_radians() / 2.).tan();
    for row in 0..4 {
        for col in 0..8 {
            let alpha = [0, 64, 192, 255][row];
            let texture = images.add(Image::new_fill(
                Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                &[128, 96, 64, alpha],
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
            ));
            let mut mesh = Mesh::from(Rectangle::new(1., 1.));
            mesh.insert_attribute(
                Mesh::ATTRIBUTE_COLOR,
                vec![[0.4, 0.6, 0.8, if col == 5 { 1. } else { 0.5 }]; 4],
            );
            let distance = 20.;
            let x = ((col as f32 + 0.5) * 1180. / 8.).floor();
            let y = ((row as f32 + 0.5) * 720. / 4.).floor();
            let relative = Vec3::new(
                (2. * (x + 0.5) / 1180. - 1.) * (1180. / 720.) * tangent * distance,
                (1. - 2. * (y + 0.5) / 720.) * tangent * distance,
                -distance,
            );
            let scale = 80. * 2. * tangent * distance / 720.;
            let base = StandardMaterial {
                base_color: Color::linear_rgba(1., 1., 1., 0.8),
                base_color_texture: Some(texture),
                unlit: true,
                fog_enabled: col != 4 && col != 7,
                alpha_mode: if col == 5 {
                    AlphaMode::Blend
                } else {
                    AlphaMode::Premultiplied
                },
                cull_mode: None,
                ..default()
            };
            let mut entity = commands.spawn((
                Mesh3d(meshes.add(mesh)),
                Transform::from_translation(relative).with_scale(Vec3::new(scale, scale, 1.)),
                Relative(relative),
                RenderLayers::layer(9),
            ));
            match col {
                0 | 1 => {
                    let mut m = sc_render::air_fog_view::material(base);
                    m.extension.fixed = true;
                    m.extension.model = col == 1;
                    entity.insert(MeshMaterial3d(materials.surfaces.add(m)));
                }
                2..=5 => {
                    let mut m = match col {
                        4 => sc_render::weather_splash_view::item_material(base),
                        5 => sc_render::weather_splash_view::cracks_material(base),
                        _ => sc_render::weather_splash_view::particle_material(base),
                    };
                    m.extension.fixed = true;
                    if col == 3 {
                        m.base.fog_enabled = false;
                    }
                    entity.insert(MeshMaterial3d(materials.particles.add(m)));
                }
                _ => {
                    let mut m = ClothingMaterial {
                        base,
                        extension: default(),
                    };
                    m.extension.fixed = true;
                    entity.insert(MeshMaterial3d(materials.clothes.add(m)));
                }
            }
        }
    }
}
pub fn audit(
    mut commands: Commands,
    mut audit: ResMut<Audit>,
    (time, game): sc_client::capture_output::ProbeClock,
    camera: Option<Single<&mut Transform, With<Probe>>>,
    mut quads: Query<(&Relative, &mut Transform), Without<Probe>>,
    mut materials: Materials,
    mut exit: MessageWriter<AppExit>,
) {
    if !audit.enabled || audit.pending {
        return;
    }
    assert!(time.elapsed_secs() < 90., "World fog capture timed out");
    if audit.phase == 3 {
        exit.write(AppExit::Success);
        audit.pending = true;
        return;
    }
    let Some(mut camera) = camera else {
        return;
    };
    let eye = Vec3::new(0.5, 76., 0.5);
    camera.translation = eye;
    for (relative, mut t) in &mut quads {
        t.translation = eye + relative.0;
    }
    let Some(fog) = sc_client::capture_output::require_result(
        &mut exit,
        "Load world fog probe",
        source(audit.phase),
    ) else {
        return;
    };
    let uniform = Uniform::from_fog(&fog);
    for (_, m) in materials.surfaces.iter_mut() {
        if m.extension.fixed {
            m.extension.fog = uniform;
            m.extension.fog.color.w = 0.8;
            m.extension.fog.layer.w = if m.extension.model { 1. } else { 0. };
        }
    }
    for (_, m) in materials.particles.iter_mut() {
        if m.extension.fixed {
            m.extension.fog = uniform;
            m.extension.fog.color.w = 0.8;
        }
    }
    for (_, m) in materials.clothes.iter_mut() {
        if m.extension.fixed {
            m.extension.fog = uniform;
            m.extension.fog.layer.w = 1.;
        }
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
    event: On<ScreenshotCaptured>,
    shots: Query<(), With<Shot>>,
    mut audit: ResMut<Audit>,
    mut exit: MessageWriter<AppExit>,
) {
    if !shots.contains(event.entity) {
        return;
    }
    let Some(image) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot decode world fog ui screenshot",
        event.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
    if image.to_rgba8().get_pixel(590, 360).0[3] == 0 {
        audit.pending = false;
        audit.frames = 0;
        return;
    }
    if sc_client::capture_output::require_result(
        &mut exit,
        "Cannot save world fog ui screenshot",
        image.save(format!("validation/world-fog-native-{}.png", audit.phase)),
    )
    .is_none()
    {
        return;
    }
    let phase = audit.phase;
    let Some(fog) = sc_client::capture_output::require_result(
        &mut exit,
        "Load world fog capture reference",
        source(phase),
    ) else {
        return;
    };
    audit.reports.push(serde_json::json!({"phase":phase,"fog":fog,"eye":[0.5,76.,0.5],"size":[image.width(),image.height()]}));
    if audit.points.is_empty() {
        for row in 0..4 {
            for col in 0..8 {
                audit.points.push(serde_json::json!({"column":col,"texture_alpha":([0,64,192,255][row]),"pixel":[((col as f32+0.5)*1180./8.).floor() as u32,((row as f32+0.5)*720./4.).floor() as u32]}));
            }
        }
    }
    audit.phase += 1;
    audit.frames = 0;
    audit.pending = false;
    if audit.phase == 3 {
        sc_client::capture_output::json(
            &mut exit,
            "validation/world-fog-native-report.json",
            &serde_json::json!({"native_gpu_capture":true,"render_uniform_injection":true,"production_authority":false,"scope":"Isolated production material probes; source air parameters and controlled liquid parameters. Geometry/uniform injection explicitly limited to this capture flag; not source-device pixels or gameplay/network proof.","families":["terrain_vertex_alpha","model_fragment_alpha","particle_vertex_alpha","particle_fog_disabled","point_item_no_rgb_fog","cracks_half_alpha_discard","world_clothing_fragment_alpha","preview_clothing_no_fog"],"points":audit.points,"cases":audit.reports}),
        );
    }
}
