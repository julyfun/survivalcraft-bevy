//! Original frost coverage and blackout gradient over the enhanced Bevy scene.
use sc_client::{
    Page,
    Session,
};
use sc_render::screen_overlays::{Ice, blackout};
use bevy::{
    asset::RenderAssetUsages,
    image::ImageLoaderSettings,
    prelude::*,
    render::{
        render_resource::{
            AsBindGroup, BlendState, Extent3d, RenderPipelineDescriptor, TextureDimension,
            TextureFormat,
        },
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    shader::ShaderRef,
    ui_render::ui_material::UiMaterialKey,
};
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct OverlayMaterial {
    #[uniform(0)]
    factors: Vec4,
    #[uniform(3)]
    red_inner: Vec4,
    #[uniform(4)]
    red_outer: Vec4,
    #[uniform(5)]
    green_inner: Vec4,
    #[uniform(6)]
    green_outer: Vec4,
    #[texture(1, filterable = false)]
    field: Handle<Image>,
    #[texture(2)]
    ice: Handle<Image>,
}
impl UiMaterial for OverlayMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/screen_overlays.wesl".into()
    }
    fn specialize(descriptor: &mut RenderPipelineDescriptor, _: UiMaterialKey<Self>) {
        if let Some(fragment) = &mut descriptor.fragment {
            for target in fragment.targets.iter_mut().flatten() {
                target.blend = Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING);
            }
        }
    }
}
#[derive(Component)]
pub struct Panel {
    size: [u32; 2],
    warmup_frames: u8,
}
fn field_image(width: u32, height: u32, field: Vec<f32>) -> Image {
    Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        field.iter().flat_map(|v| v.to_le_bytes()).collect(),
        TextureFormat::R32Float,
        RenderAssetUsages::default(),
    )
}
pub fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<OverlayMaterial>>,
    audit: Res<Audit>,
) {
    if audit.enabled && !audit.natural {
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
    let material = materials.add(OverlayMaterial {
        factors: Vec4::ZERO,
        red_inner: Vec4::ZERO,
        red_outer: Vec4::ZERO,
        green_inner: Vec4::ZERO,
        green_outer: Vec4::ZERO,
        field: images.add(field_image(1, 1, vec![2.])),
        ice: assets
            .load_builder()
            .with_settings(|s: &mut ImageLoaderSettings| {
                s.is_srgb = false;
            })
            .load("imported/Textures/IceOverlay.png"),
    });
    commands.spawn((
        sc_client::bridge::WorldScoped,
        Panel {
            size: [1, 1],
            warmup_frames: 0,
        },
        MaterialNode(material),
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.),
            height: Val::Percent(100.),
            ..default()
        },
        // World view (including overlays) renders before HUD widgets.
        ZIndex(if audit.enabled && !audit.natural {
            100
        } else {
            -1
        }),
        Visibility::Hidden,
        Pickable::IGNORE,
    ));
}
pub fn update(
    game: Res<Session>,
    window: Single<&Window>,
    audit: Res<Audit>,
    mut panel: Single<(&mut Panel, &MaterialNode<OverlayMaterial>, &mut Visibility)>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<OverlayMaterial>>,
) {
    let (ref mut state, handle, ref mut visibility) = *panel;
    let (ice, black) = if let Some(case) = audit.case() {
        (case.ice, case.black)
    } else {
        (
            game.vitals.ice,
            game.vitals
                .blackout
                .max(game.sleep.as_ref().map_or(0., |s| s.blackout)),
        )
    };
    let red = if audit.enabled && !audit.natural {
        0.
    } else {
        game.life.as_ref().map_or(0., |s| s.red)
    };
    let show = audit.enabled
        || (game.started
            && matches!(
                game.page,
                Page::Home | Page::Pause | Page::Craft | Page::Stats
            ));
    let green = if audit.enabled && !audit.natural {
        0.
    } else {
        game.sickness.as_ref().map_or(0., |s| s.greenout)
    };
    // Submit an alpha-zero quad during startup so the material pipeline is
    // prepared before a player's first blackout. Hide idle overlays afterward.
    let warming = state.warmup_frames < 8;
    state.warmup_frames = state.warmup_frames.saturating_add(1);
    let visible = warming || (show && (ice > 0. || black > 0.01 || red > 0.01 || green > 0.01));
    visibility.set_if_neq(if visible {
        Visibility::Visible
    } else {
        Visibility::Hidden
    });
    if !visible {
        return;
    }
    let Some(mut material) = materials.get_mut(&handle.0) else {
        return;
    };
    let size = [
        window.physical_width().max(1),
        window.physical_height().max(1),
    ];
    if ice > 0. && state.size != size {
        let field = Ice::new(size[0] as f32, size[1] as f32).field(size[0], size[1]);
        let image = field_image(size[0], size[1], field);
        if let Some(mut current) = images.get_mut(&material.field) {
            *current = image;
        } else {
            material.field = images.add(image);
        }
        state.size = size;
    }
    let [inner, outer] = if black > 0.01 {
        blackout(black)
    } else {
        [0.; 2]
    };
    material.factors = Vec4::new(ice, inner, outer, 1.);
    let channel =
        |f: f32| Vec4::from_array([255., 64., 0., 255.].map(|c| (c * f) as u8 as f32 / 255.));
    material.red_inner = channel(if red > 0.01 {
        (2. * (red - 0.5)).clamp(0., 1.)
    } else {
        0.
    });
    material.red_outer = channel(if red > 0.01 { red } else { 0. });
    let channel =
        |f: f32| Vec4::from_array([166., 175., 103., 255.].map(|c| (c * f) as u8 as f32 / 255.));
    material.green_inner = channel(if green > 0.01 { green } else { 0. });
    material.green_outer = channel(if green > 0.01 {
        (2. * green).clamp(0., 1.)
    } else {
        0.
    });
}
struct Case {
    name: &'static str,
    ice: f32,
    black: f32,
    size: [u32; 2],
}
const CASES: [Case; 7] = [
    Case {
        name: "clear",
        ice: 0.,
        black: 0.,
        size: [1180, 720],
    },
    Case {
        name: "frost",
        ice: 0.5,
        black: 0.,
        size: [1180, 720],
    },
    Case {
        name: "blackout",
        ice: 0.,
        black: 0.75,
        size: [1180, 720],
    },
    Case {
        name: "combined",
        ice: 0.5,
        black: 0.75,
        size: [1180, 720],
    },
    Case {
        name: "black",
        ice: 0.,
        black: 1.,
        size: [1180, 720],
    },
    Case {
        name: "portrait",
        ice: 0.5,
        black: 0.,
        size: [720, 1180],
    },
    Case {
        name: "restored",
        ice: 0.5,
        black: 0.,
        size: [1180, 720],
    },
];
#[derive(Resource, Default)]
pub struct Audit {
    enabled: bool,
    natural: bool,
    done: bool,
    phase: usize,
    frames: u32,
    pending: bool,
    reports: Vec<serde_json::Value>,
}
impl Audit {
    pub fn new(enabled: bool, natural: bool) -> Self {
        Self {
            enabled: enabled || natural,
            natural,
            ..default()
        }
    }
    fn case(&self) -> Option<&'static Case> {
        if self.enabled && !self.natural {
            CASES.get(self.phase)
        } else {
            None
        }
    }
}
#[derive(Component)]
struct Shot;
pub fn audit(
    mut commands: Commands,
    mut audit: ResMut<Audit>,
    game: Res<Session>,
    mut client: ResMut<sc_client::client::Client>,
    mut exit: MessageWriter<AppExit>,
    time: Res<Time<Real>>,
) {
    if !audit.enabled || audit.pending {
        return;
    }
    assert!(
        time.elapsed_secs() < 30.,
        "Overlay native capture timed out"
    );
    audit.frames += 1;
    if audit.frames < 45 {
        return;
    }
    if audit.natural {
        if audit.done {
            exit.write(AppExit::Success);
        } else {
            client.input.active = true;
            client.input.axes = [0.; 3];
            if game.vitals.ice < 0.1 || time.elapsed_secs() < 3. {
                return;
            }
            commands
                .spawn((Screenshot::primary_window(), Shot))
                .observe(natural_captured);
        }
        audit.pending = true;
        return;
    }
    if audit.case().is_none() {
        exit.write(AppExit::Success);
        audit.pending = true;
        return;
    }
    audit.pending = true;
    commands
        .spawn((Screenshot::primary_window(), Shot))
        .observe(captured);
}
type OverlayView<'w, 's> = (
    Single<'w, 's, &'static MaterialNode<OverlayMaterial>, With<Panel>>,
    Res<'w, Assets<OverlayMaterial>>,
);

fn natural_captured(
    capture: On<ScreenshotCaptured>,
    shots: Query<(), With<Shot>>,
    mut audit: ResMut<Audit>,
    game: Res<Session>,
    overlay: OverlayView,
    mut client: ResMut<sc_client::client::Client>,
    mut exit: MessageWriter<AppExit>,
) {
    let (panel, materials) = overlay;
    if !shots.contains(capture.entity) {
        return;
    }
    let Some(image) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot decode screen overlays ui screenshot",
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
    if sc_client::capture_output::require_result(
        &mut exit,
        "Cannot save screen overlays ui screenshot",
        image.save("validation/overlays-native-cold.png"),
    )
    .is_none()
    {
        return;
    }
    let Some(material) = materials.get(&panel.0) else {
        sc_client::capture_output::fail(&mut exit, "Missing material for the captured cold overlay");
        return;
    };
    let factors = material.factors;
    assert_eq!(factors.x, game.vitals.ice);
    assert!(game.vitals.temperature < 6. && game.vitals.ice > 0.1);
    if !sc_client::capture_output::json(
        &mut exit,
        "validation/overlays-native-cold-report.json",
        &serde_json::json!({"isolated_initial_temperature":0.5,"authoritative_vitals":game.vitals,"material_factors":factors.to_array(),"render_uniform_injection":false,"native_gpu_capture":true,"input":"Production client active=true, axes zero"}),
    ) {
        return;
    }
    client.queue(sc_world::protocol::Intent::Save);
    audit.done = true;
    audit.pending = false;
    audit.frames = 0;
}
fn captured(
    capture: On<ScreenshotCaptured>,
    shots: Query<(), With<Shot>>,
    mut audit: ResMut<Audit>,
    mut window: Single<&mut Window>,
    game: Res<Session>,
    mut client: ResMut<sc_client::client::Client>,
    mut exit: MessageWriter<AppExit>,
) {
    if !shots.contains(capture.entity) {
        return;
    }
    let Some(case) = sc_client::capture_output::require_option(
        &mut exit,
        "Cannot get case for screen overlays ui",
        audit.case(),
    ) else {
        return;
    };
    let Some(image) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot decode screen overlays ui screenshot",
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
    if sc_client::capture_output::require_result(
        &mut exit,
        "Cannot save screen overlays ui screenshot",
        image.save(format!("validation/overlays-native-{}.png", case.name)),
    )
    .is_none()
    {
        return;
    }
    audit.reports.push(serde_json::json!({"name":case.name,"ice":case.ice,"blackout":case.black,"size":[image.width(),image.height()]}));
    audit.phase += 1;
    audit.frames = 0;
    audit.pending = false;
    if let Some(next) = audit.case() {
        window
            .resolution
            .set(next.size[0] as f32, next.size[1] as f32);
    } else {
        if !sc_client::capture_output::json(
            &mut exit,
            "validation/overlays-native-report.json",
            &serde_json::json!({"scope":"Render-only uniform injection over a controlled gray background, production UI material; not authority or original GPU capture.","cases":audit.reports,"authoritative_vitals_unchanged":game.vitals,"native_gpu_capture":true}),
        ) {
            return;
        }
        client.queue(sc_world::protocol::Intent::Save);
    }
}
