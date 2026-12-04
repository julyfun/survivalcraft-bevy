//! Original single 50×14 temperature bar, using the seven original atlas regions.
use crate::Session;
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
    water: Option<crate::vitals::View>,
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
    mut client: ResMut<crate::client::Client>,
    camera: Single<&Transform, With<crate::Player>>,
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
    mut client: ResMut<crate::client::Client>,
    bar: Single<(&ComputedNode, &UiGlobalTransform), With<TemperatureBar>>,
    mut exit: MessageWriter<AppExit>,
) {
    let (game, time) = scene;
    let Ok(shot) = shots.get(capture.entity) else {
        return;
    };
    let name = if shot.0 { "water" } else { "drying" };
    let Some(image) = crate::capture_output::require_result(
        &mut exit,
        "Cannot decode vitals ui screenshot",
        capture.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
    if crate::capture_output::require_result(
        &mut exit,
        "Cannot save vitals ui screenshot",
        image.save(format!("validation/vitals-native-{name}.png")),
    )
    .is_none()
    {
        return;
    }
    let Some(rect) = crate::capture_output::require_result(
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
            crate::capture_output::fail(
                &mut exit,
                "Cannot finish vitals capture without the water phase report",
            );
            return;
        };
        report["drying"] = entry;
        report["native_gpu_capture"] = true.into();
        report["scripted_inputs_use_production_client"] = true.into();
        report["manual_window_activation"] = false.into();
        if !crate::capture_output::json(&mut exit, "validation/vitals-native-report.json", &report)
        {
            return;
        }
        client.queue(crate::protocol::Intent::Save);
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
pub(crate) fn temperature_regions() -> Result<&'static [Rect; 7], &'static str> {
    static REGIONS: std::sync::OnceLock<Result<[Rect; 7], String>> = std::sync::OnceLock::new();
    REGIONS
        .get_or_init(|| {
            let mut regions = [Rect::default(); 7];
            for (index, region) in regions.iter_mut().enumerate() {
                let name = format!("Temperature{index}");
                let cells = include_str!("../assets/imported/Atlases/Atlas.txt")
                    .lines()
                    .find(|line| line.split_whitespace().next() == Some(name.as_str()))
                    .ok_or_else(|| format!("Missing original atlas region {name}"))?
                    .split_whitespace();
                let values = cells
                    .skip(1)
                    .take(4)
                    .map(str::parse)
                    .collect::<Result<Vec<f32>, _>>()
                    .map_err(|error| format!("Invalid original atlas region {name}: {error}"))?;
                let [x, y, width, height] = values.as_slice() else {
                    return Err(format!("Incomplete original atlas region {name}"));
                };
                *region = Rect::new(*x, *y, x + width, y + height);
            }
            Ok(regions)
        })
        .as_ref()
        .map_err(String::as_str)
}
fn region(index: i32) -> Result<Rect, &'static str> {
    temperature_regions().map(|regions| regions[index.clamp(0, 6) as usize])
}

pub fn update(
    game: Res<Session>,
    time: Res<Time<Real>>,
    mut flash: Local<Flash>,
    mut bar: Single<(&mut ImageNode, &mut Visibility), With<TemperatureBar>>,
) {
    let (ref mut image, ref mut visible) = *bar;
    **visible = if game.survival
        && game.health > 0.
        && crate::survival_hud::available(&game)
        && !game.sleep.as_ref().is_some_and(|s| s.factor > 0.)
    {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    if game.vitals.flash_serial != flash.serial {
        flash.serial = game.vitals.flash_serial;
        flash.count = flash.count.max(10.);
    }
    let value = if flash.count > 0. {
        1. - (flash.count * std::f32::consts::PI).sin().abs()
    } else {
        1.
    };
    image.color = Color::srgba(value, value, value, value);
    image.rect = region(game.vitals.bar).ok();
    if image.rect.is_none() {
        **visible = Visibility::Hidden;
    }
    flash.count = (flash.count - 4. * time.delta_secs()).max(0.);
}
