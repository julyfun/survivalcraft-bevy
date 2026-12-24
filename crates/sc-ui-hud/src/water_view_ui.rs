//! Original additive water-crossing overlay, below frost and all game widgets.
use sc_client::{
    Page,
    Player,
    Session,
};
use sc_world::terrain::Terrain;
use sc_render::water_view::{self, Crossing, Depths, Frame};
use bevy::{
    ecs::system::SystemParam,
    image::ImageLoaderSettings,
    prelude::*,
    render::{
        render_resource::{
            AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState,
            RenderPipelineDescriptor,
        },
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    shader::ShaderRef,
    ui_render::ui_material::UiMaterialKey,
};
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct SplashMaterial {
    #[uniform(0)]
    offset: Vec4,
    #[uniform(1)]
    tint: Vec4,
    #[texture(2)]
    image: Handle<Image>,
}
impl UiMaterial for SplashMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/water_splash.wesl".into()
    }
    fn specialize(descriptor: &mut RenderPipelineDescriptor, _: UiMaterialKey<Self>) {
        let blend = BlendComponent {
            src_factor: BlendFactor::SrcAlpha,
            dst_factor: BlendFactor::One,
            operation: BlendOperation::Add,
        };
        if let Some(fragment) = &mut descriptor.fragment {
            for target in fragment.targets.iter_mut().flatten() {
                target.blend = Some(BlendState {
                    color: blend,
                    alpha: blend,
                });
            }
        }
    }
}
#[derive(Component)]
pub struct Panel;
#[derive(Resource, Default)]
pub struct Presentation {
    crossing: Crossing,
    depths: Depths,
    frame: Option<Frame>,
    eye: Vec3,
}
pub fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut materials: ResMut<Assets<SplashMaterial>>,
    audit: Res<Audit>,
) {
    if audit.render {
        commands.spawn((
            sc_client::bridge::WorldScoped,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                ..default()
            },
            BackgroundColor(Color::srgb(128. / 255., 128. / 255., 128. / 255.)),
            ZIndex(99),
            Pickable::IGNORE,
        ));
    }
    let material = materials.add(SplashMaterial {
        offset: Vec4::ZERO,
        tint: Vec4::ZERO,
        image: assets
            .load_builder()
            .with_settings(|s: &mut ImageLoaderSettings| {
                s.is_srgb = false;
            })
            .load("imported/Textures/SplashOverlay.png"),
    });
    commands.spawn((
        sc_client::bridge::WorldScoped,
        Panel,
        MaterialNode(material),
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.),
            height: Val::Percent(100.),
            ..default()
        },
        ZIndex(if audit.render { 100 } else { -2 }),
        Visibility::Hidden,
        Pickable::IGNORE,
    ));
}
pub fn update(
    game: Res<Session>,
    world: Res<Terrain>,
    camera: Single<&Transform, With<Player>>,
    mut display: ResMut<Presentation>,
    mut panel: Single<(&MaterialNode<SplashMaterial>, &mut Visibility), With<Panel>>,
    mut materials: ResMut<Assets<SplashMaterial>>,
    (audit, mut exit): (Res<Audit>, MessageWriter<AppExit>),
) {
    display.eye = camera.translation;
    display.depths = water_view::depths(&world, camera.translation);
    let depth = display.depths.water;
    display.crossing.update(game.elapsed, depth);
    display.frame = display.crossing.frame(
        game.elapsed,
        camera.forward().to_array(),
        camera.up().to_array(),
    );
    let Some(injected) = sc_client::capture_output::require_result(
        &mut exit,
        "Load water splash probe",
        audit
            .case()
            .map(Case::frame)
            .transpose()
            .map(Option::flatten),
    ) else {
        return;
    };
    let frame = if audit.render {
        injected.as_ref()
    } else {
        display.frame.as_ref()
    };
    let (handle, visibility) = &mut *panel;
    let visible = frame.is_some()
        && (audit.render
            || (game.started && matches!(game.page, Page::Home | Page::Pause | Page::Craft)));
    visibility.set_if_neq(if visible {
        Visibility::Visible
    } else {
        Visibility::Hidden
    });
    if let Some(mut material) = materials.get_mut(&handle.0) {
        let (offset, tint) = frame
            .filter(|_| visible)
            .map_or((Vec4::ZERO, Vec4::ZERO), |frame| {
                (
                    Vec4::new(frame.offset[0], frame.offset[1], 0., 0.),
                    Vec4::from_array(frame.color.map(|c| f32::from(c) / 255.)),
                )
            });
        if material.offset != offset || material.tint != tint {
            material.offset = offset;
            material.tint = tint;
        }
    }
}
struct Case {
    name: &'static str,
    source: &'static str,
    frame: usize,
    size: [u32; 2],
}
const CASES: [Case; 8] = [
    Case {
        name: "clear",
        source: "dry",
        frame: 0,
        size: [1180, 720],
    },
    Case {
        name: "enter",
        source: "enter",
        frame: 0,
        size: [1180, 720],
    },
    Case {
        name: "fading",
        source: "enter",
        frame: 30,
        size: [1180, 720],
    },
    Case {
        name: "exit",
        source: "exit",
        frame: 20,
        size: [1180, 720],
    },
    Case {
        name: "turn",
        source: "turning",
        frame: 20,
        size: [1180, 720],
    },
    Case {
        name: "portrait",
        source: "portrait",
        frame: 20,
        size: [720, 1180],
    },
    Case {
        name: "faded",
        source: "enter",
        frame: 180,
        size: [1180, 720],
    },
    Case {
        name: "restored",
        source: "enter",
        frame: 0,
        size: [1180, 720],
    },
];
#[derive(serde::Deserialize)]
struct SplashVertex {
    uv: [f32; 2],
    color: [u8; 4],
}
#[derive(serde::Deserialize)]
struct SplashFrame {
    vertices: Vec<SplashVertex>,
}
#[derive(serde::Deserialize)]
struct SplashCase {
    name: String,
    frames: Vec<SplashFrame>,
}
impl Case {
    fn frame(&self) -> Result<Option<Frame>, String> {
        #[derive(serde::Deserialize)]
        struct Reference {
            cases: Vec<SplashCase>,
        }
        static SOURCE: std::sync::OnceLock<Result<Reference, String>> = std::sync::OnceLock::new();
        let frame = sc_client::capture_output::gzip_fixture(
            &SOURCE,
            "water splash fixture",
            sc_core::test_fixtures::include_fixture_bytes!("splash24/reference.json.gz"),
        )?
        .cases
        .iter()
        .find(|case| case.name == self.source)
        .and_then(|case| case.frames.get(self.frame))
        .ok_or_else(|| {
            format!(
                "Missing splash fixture frame {}:{}",
                self.source, self.frame
            )
        })?;
        Ok(frame.vertices.first().map(|first| Frame {
            offset: first.uv,
            color: first.color,
            factor: 0.,
        }))
    }
}
#[derive(Resource, Default)]
pub struct Audit {
    render: bool,
    route: bool,
    deep: bool,
    phase: usize,
    frames: u32,
    pending: bool,
    done: bool,
    reports: Vec<serde_json::Value>,
}
impl Audit {
    pub fn new(render: bool, route: bool, deep: bool) -> Self {
        Self {
            render,
            route: route || deep,
            deep,
            ..default()
        }
    }
    fn case(&self) -> Option<&'static Case> {
        if self.render {
            CASES.get(self.phase)
        } else {
            None
        }
    }
}
#[derive(Component)]
struct Shot;
#[derive(SystemParam)]
pub struct AuditClock<'w> {
    game: Res<'w, Session>,
    time: Res<'w, Time<Real>>,
}
pub fn audit(
    mut commands: Commands,
    mut audit: ResMut<Audit>,
    display: Res<Presentation>,
    clock: AuditClock,
    mut client: ResMut<sc_client::client::Client>,
    mut exit: MessageWriter<AppExit>,
    mut camera: Single<(&mut Transform, &mut Player)>,
) {
    if !(audit.render || audit.route) || audit.pending {
        return;
    }
    let game = &clock.game;
    let time = &clock.time;
    assert!(
        time.elapsed_secs() < 40.,
        "Water splash capture timed out, phase {} eye {:?} depth {:?}",
        audit.phase,
        display.eye,
        display.depths
    );
    if audit.render && !sc_client::capture_output::scene_ready(game) {
        return;
    }
    audit.frames += 1;
    if audit.route {
        client.input.active = true;
        client.input.axes = [0.; 3];
        client.input.jump = false;
        client.input.yaw = 0.;
        let (transform, player) = &mut *camera;
        player.yaw = 0.;
        player.pitch =
            if (audit.phase == 1 && display.eye.x >= 0.2) || (audit.deep && audit.phase == 2) {
                -1.2
            } else {
                -0.15
            };
        transform.rotation = Quat::from_euler(EulerRot::YXZ, player.yaw, player.pitch, 0.);
        client.input.pitch = player.pitch;
        if audit.done {
            if audit.frames > 45 {
                exit.write(AppExit::Success);
                audit.pending = true;
            }
            return;
        }
        let exit_phase = if audit.deep { 3 } else { 2 };
        let platform_phase = exit_phase + 1;
        let ready = match audit.phase {
            0 => time.elapsed_secs() > 3. && display.depths.water <= 0.,
            1 => {
                client.input.axes = if display.eye.x < 0.2 {
                    [1., 0., 0.]
                } else {
                    [0., 0., -1.]
                };
                display.depths.water > 0. && display.frame.is_some()
            }
            2 if audit.deep => {
                client.input.axes = [0., 0., -1.];
                if display.depths.water >= 8. {
                    client.input.axes = [0.; 3];
                    player.yaw = std::f32::consts::PI;
                    client.input.yaw = player.yaw;
                    player.pitch = 0.8;
                    client.input.pitch = player.pitch;
                    transform.rotation =
                        Quat::from_euler(EulerRot::YXZ, player.yaw, player.pitch, 0.);
                    true
                } else {
                    false
                }
            }
            p if p == exit_phase => {
                client.input.axes = [-1., 0., 0.];
                client.input.jump = true;
                display.depths.water <= 0. && display.frame.is_some()
            }
            p if p == platform_phase => {
                if display.eye.x >= -3.2 {
                    client.input.axes = [-1., 0., 0.];
                    client.input.jump = true;
                }
                display.eye.x < -3.2
                    && display.frame.is_none()
                    && display
                        .crossing
                        .cross_time
                        .is_some_and(|t| game.elapsed > t + 1.3)
            }
            _ => false,
        };
        if !ready {
            return;
        }
    } else {
        if audit.frames < 45 {
            return;
        }
        if audit.case().is_none() {
            exit.write(AppExit::Success);
            audit.pending = true;
            return;
        }
    }
    audit.pending = true;
    commands
        .spawn((Screenshot::primary_window(), Shot))
        .observe(captured);
}
#[derive(SystemParam)]
pub struct CaptureEnvironment<'w, 's> {
    display: Res<'w, Presentation>,
    game: Res<'w, Session>,
    fog: Res<'w, crate::liquid_fog_ui::Presentation>,
    air: Res<'w, sc_render::air_fog_view::Presentation>,
    sky: Query<'w, 's, (&'static sc_render::sky::SkyLayer, &'static Visibility)>,
    sky_view: Res<'w, sc_render::sky::Presentation>,
}
fn captured(
    capture: On<ScreenshotCaptured>,
    shots: Query<(), With<Shot>>,
    mut audit: ResMut<Audit>,
    environment: CaptureEnvironment,
    mut window: Single<&mut Window>,
    mut client: ResMut<sc_client::client::Client>,
    mut exit: MessageWriter<AppExit>,
) {
    if !shots.contains(capture.entity) {
        return;
    }
    let display = &environment.display;
    let game = &environment.game;
    let Some(image) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot decode water view ui screenshot",
        capture.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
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
    if audit.render {
        let Some(case) = sc_client::capture_output::require_option(
            &mut exit,
            "Cannot get case for water view ui",
            audit.case(),
        ) else {
            return;
        };
        if sc_client::capture_output::require_result(
            &mut exit,
            "Cannot save water view ui screenshot",
            image.save(format!("validation/splash-native-{}.png", case.name)),
        )
        .is_none()
        {
            return;
        }
        audit.reports.push(serde_json::json!({"name":case.name,"source_case":case.source,"source_frame":case.frame,"size":[image.width(),image.height()]}));
    } else {
        let name = if audit.deep {
            ["dry", "shallow", "deep", "exited", "faded"][audit.phase]
        } else {
            ["dry", "underwater", "exited", "faded"][audit.phase]
        };
        let prefix = if audit.deep {
            "liquid-fog-route"
        } else {
            "splash-route"
        };
        if sc_client::capture_output::require_result(
            &mut exit,
            "Cannot save water view ui screenshot",
            image.save(format!("validation/{prefix}-{name}.png")),
        )
        .is_none()
        {
            return;
        }
        audit.reports.push(serde_json::json!({"name":name,"eye":display.eye.to_array(),"depths":display.depths,"underwater":display.crossing.underwater,"cross_time":display.crossing.cross_time,"time":game.elapsed,"frame":display.frame,"fog":environment.fog.active,"calendar":game.environment,"star_view":environment.sky_view.frame.as_ref().and_then(|f|f.stars.as_ref()),"star_layer_visible":environment.sky.iter().any(|(l,v)|l.0==5&&*v!=Visibility::Hidden),"visible_sky":environment.sky.iter().filter(|(_,v)|**v!=Visibility::Hidden).count(),"applied_falloff":environment.fog.applied_falloff,"applied_color":environment.fog.applied_color,"air_fog":environment.air.fog,"height_fog_enabled":environment.air.height_enabled,"terrain_fog_materials":environment.air.terrain_materials,"size":[image.width(),image.height()]}));
    }
    audit.phase += 1;
    audit.frames = 0;
    audit.pending = false;
    if let Some(next) = audit.case() {
        window
            .resolution
            .set(next.size[0] as f32, next.size[1] as f32);
    }
    if (audit.render && audit.case().is_none())
        || (audit.route && audit.phase == if audit.deep { 5 } else { 4 })
    {
        let name = if audit.render { "native" } else { "route" };
        let prefix = if audit.deep { "liquid-fog" } else { "splash" };
        if !sc_client::capture_output::json(
            &mut exit,
            format!("validation/{prefix}-{name}-report.json"),
            &serde_json::json!({"scope":if audit.render {"Render-only fixture uniform test over controlled gray; Bevy linear additive compositing"}else{"Ordinary production input walking into water, diving, swimming/jumping out and waiting; no camera teleport or uniform injection"},"native_gpu_capture":true,"render_uniform_injection":audit.render,"cases":audit.reports}),
        ) {
            return;
        }
        client.queue(sc_world::protocol::Intent::Save);
        audit.done = true;
    }
}
