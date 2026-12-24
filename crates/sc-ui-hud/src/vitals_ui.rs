//! Original single 50×14 temperature bar, using the seven original atlas regions.
use sc_client::Session;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
#[derive(Component)]
pub struct TemperatureBar;
#[derive(Resource, Default)]
pub struct Audit {
    enabled: bool,
    phase: u8,
    frames: u32,
    wait_until: f64,
    water: Option<sc_world::vitals::View>,
    report: Option<serde_json::Value>,
}
impl Audit {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..Default::default()
        }
    }
}
#[derive(Component)]
struct AuditShot(bool);
pub fn audit(
    mut commands: Commands,
    mut audit: ResMut<Audit>,
    time: Res<Time<Real>>,
    game: Res<Session>,
    mut client: ResMut<sc_client::client::Client>,
    camera: Single<&Transform, With<sc_client::Player>>,
    mut exit: MessageWriter<AppExit>,
) {
    if !audit.enabled {
        return;
    }
    audit.frames += 1;
    match audit.phase {
        0 if audit.frames > 16
            && game.vitals.wetness > 0.8
            && game.notice.contains("completely wet") =>
        {
            audit.water = Some(game.vitals.clone());
            audit.phase = 1;
            commands
                .spawn((Screenshot::primary_window(), AuditShot(true)))
                .observe(captured);
        }
        2 => {
            client.input.active = true;
            client.input.axes = [-1., 0., 0.];
            client.input.yaw = 0.;
            client.input.jump = true;
            if camera.translation.x < -3.2 {
                client.input.axes = [0.; 3];
                client.input.jump = false;
                audit.phase = 3;
                audit.wait_until = time.elapsed_secs_f64() + 3.;
            }
        }
        3 => {
            client.input.active = true;
            client.input.axes = [0.; 3];
            client.input.jump = false;
            if time.elapsed_secs_f64() >= audit.wait_until
                && audit
                    .water
                    .as_ref()
                    .is_some_and(|water| game.vitals.wetness < water.wetness - 0.005)
                && game.vitals.target > 12.
            {
                audit.phase = 4;
                commands
                    .spawn((Screenshot::primary_window(), AuditShot(false)))
                    .observe(captured);
            }
        }
        5 if time.elapsed_secs_f64() >= audit.wait_until => {
            exit.write(AppExit::Success);
            audit.phase = 6;
        }
        _ => {}
    }
}
fn captured(
    capture: On<ScreenshotCaptured>,
    shots: Query<&AuditShot>,
    mut audit: ResMut<Audit>,
    scene: (Res<Session>, Res<Time<Real>>),
    mut client: ResMut<sc_client::client::Client>,
    bar: Single<(&ComputedNode, &UiGlobalTransform), With<TemperatureBar>>,
    mut exit: MessageWriter<AppExit>,
) {
    let (game, time) = scene;
    let Ok(shot) = shots.get(capture.entity) else {
        return;
    };
    let name = if shot.0 { "water" } else { "drying" };
    let Some(image) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot decode vitals ui screenshot",
        capture.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
    if sc_client::capture_output::require_result(
        &mut exit,
        "Cannot save vitals ui screenshot",
        image.save(format!("validation/vitals-native-{name}.png")),
    )
    .is_none()
    {
        return;
    }
    let Some(rect) = sc_client::capture_output::require_result(
        &mut exit,
        "Read temperature bar atlas region",
        region(game.vitals.bar),
    ) else {
        return;
    };
    let entry = serde_json::json!({"vitals":game.vitals,"notice":game.notice,"bar_size":bar.0.size().to_array(),"bar_center":bar.1.translation.to_array(),"atlas_rect":[rect.min.to_array(),rect.max.to_array()],"window_pixels":[image.width(),image.height()]});
    if shot.0 {
        audit.report = Some(serde_json::json!({"water":entry}));
        audit.phase = 2;
    } else {
        let Some(mut report) = audit.report.take() else {
            sc_client::capture_output::fail(
                &mut exit,
                "Cannot finish vitals capture without the water phase report",
            );
            return;
        };
        report["drying"] = entry;
        report["native_gpu_capture"] = true.into();
        report["scripted_inputs_use_production_client"] = true.into();
        report["manual_window_activation"] = false.into();
        if !sc_client::capture_output::json(&mut exit, "validation/vitals-native-report.json", &report)
        {
            return;
        }
        client.queue(sc_world::protocol::Intent::Save);
        audit.phase = 5;
        audit.wait_until = time.elapsed_secs_f64() + 1.;
    }
}
#[derive(Default)]
pub struct Flash {
    serial: u64,
    count: f32,
}
pub fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    row: Query<Entity, With<crate::survival_hud::VitalRow>>,
) {
    let parent = row.iter().next();
    let bar = commands
        .spawn((
            sc_client::bridge::WorldScoped,
            TemperatureBar,
            ImageNode::new(assets.load("imported/Atlases/AtlasTexture.png")),
            if parent.is_some() {
                Node {
                    width: Val::Px(50.),
                    height: Val::Px(14.),
                    align_self: AlignSelf::FlexEnd,
                    margin: UiRect::horizontal(Val::Px(8.)),
                    ..default()
                }
            } else {
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(50.),
                    bottom: Val::Px(76.),
                    width: Val::Px(50.),
                    height: Val::Px(14.),
                    ..default()
                }
            },
            ZIndex(2),
            Pickable::IGNORE,
            Visibility::Hidden,
        ))
        .id();
    if let Some(parent) = parent {
        commands.entity(parent).insert_children(1, &[bar]);
    }
}
pub fn temperature_regions() -> Result<&'static [Rect; 7], &'static str> {
    // Stable HUD atlas slots shared by the stock and replacement textures.
    static REGIONS: std::sync::LazyLock<[Rect; 7]> = std::sync::LazyLock::new(|| {
        [
            (409., 661.),
            (409., 677.),
            (537., 505.),
            (43., 687.),
            (215., 685.),
            (163., 685.),
            (111., 685.),
        ]
        .map(|(x, y)| Rect::new(x, y, x + 50., y + 14.))
    });
    Ok(&REGIONS)
}
fn region(index: i32) -> Result<Rect, &'static str> {
    temperature_regions().map(|regions| regions[index.clamp(0, 6) as usize])
}

pub fn update(
    game: Res<Session>,
    time: Res<Time<Real>>,
    mut flash: Local<Flash>,
    mut filtered_atlas: Local<Option<Handle<Image>>>,
    mut images: ResMut<Assets<Image>>,
    mut bar: Single<(&mut ImageNode, &mut Visibility), With<TemperatureBar>>,
) {
    let (ref mut image, ref mut visible) = *bar;
    // The original widget uses linear filtering. Nearest sampling can skip
    // the one-texel tick marks when the HUD is drawn at a fractional scale.
    if let Some(filtered) = &*filtered_atlas {
        if image.image != *filtered {
            image.image = filtered.clone();
        }
    } else if let Some(atlas) = images.get(&image.image) {
        let mut atlas = atlas.clone();
        atlas.sampler = bevy::image::ImageSampler::linear();
        let handle = images.add(atlas);
        image.image = handle.clone();
        *filtered_atlas = Some(handle);
    }
    let rect = region(game.vitals.bar).ok();
    visible.set_if_neq(
        if rect.is_some()
            && game.survival
            && game.health > 0.
            && crate::survival_hud::available(&game)
            && !game.sleep.as_ref().is_some_and(|s| s.factor > 0.)
        {
            Visibility::Visible
        } else {
            Visibility::Hidden
        },
    );
    if game.vitals.flash_serial != flash.serial {
        flash.serial = game.vitals.flash_serial;
        flash.count = flash.count.max(10.);
    }
    let value = if flash.count > 0. {
        1. - (flash.count * std::f32::consts::PI).sin().abs()
    } else {
        1.
    };
    image
        .reborrow()
        .map_unchanged(|image| &mut image.color)
        .set_if_neq(Color::srgba(value, value, value, value));
    image
        .reborrow()
        .map_unchanged(|image| &mut image.rect)
        .set_if_neq(rect);
    flash.count = (flash.count - 4. * time.delta_secs()).max(0.);
}
