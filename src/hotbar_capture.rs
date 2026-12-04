//! Private source-layout acceptance. Initial legacy fixture precedes Runtime; capture is readonly.
use crate::{
    Session,
    client::Client,
    protocol::{Input, Intent},
};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};
#[derive(Resource, Default)]
pub struct Capture {
    pub enabled: bool,
    phase: u8,
    frames: u32,
    saves: u64,
    report: Option<serde_json::Value>,
}
impl Capture {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..Default::default()
        }
    }
}
#[derive(Component)]
struct Shot(String);
pub fn prepare(core: &mut crate::authority::Core) -> Result<(), String> {
    use crate::{
        inventory::Inventory,
        locomotion::{Body, EYE},
    };
    core.spawn = [0.5, 65. + EYE, 0.5];
    core.simulation.clear_creatures();
    core.simulation.time_mut().weather.enabled = false;
    core.simulation.time_mut().calendar.mode = 1;
    let (id, _) = core.join("Legacy toolbar".into(), None)?;
    core.disconnect(id);
    core.local_owner = Some(id);
    core.simulation.configure_player(id, |a| {
        a.view.inventory = if core.config.survival {
            Inventory::default()
        } else {
            Inventory::creative()
        };
        for (i, value, count) in [(0, 9, 4), (7, 9, 5), (8, 3 | (1 << 14), 2), (9, 29, 1)] {
            a.view.inventory.add_slot(i, value, count);
        }
        a.view.selected = 9;
        a.view.yaw = 0.7;
        a.view.position = core.spawn;
        a.body = Some(Body {
            position: [0.5, 65., 0.5],
            ..Default::default()
        });
    })?;
    core.save()
}
pub fn drive(
    mut state: ResMut<Capture>,
    game: Res<Session>,
    time: Res<Time>,
    mut client: ResMut<Client>,
    mut exit: MessageWriter<AppExit>,
) {
    if !state.enabled {
        return;
    }
    assert!(
        time.elapsed_secs() < 40.,
        "Private hotbar capture timed out"
    );
    client.input = Input {
        yaw: 0.7,
        selected: game.selected as u8,
        ..Default::default()
    };
    if state.phase == 2 {
        state.saves = client.saves_received;
        client.queue(Intent::Save);
        state.phase = 3;
    }
    if state.phase == 3 && client.saves_received > state.saves {
        let report = state.report.as_mut().unwrap();
        report["saved"] = serde_json::json!(true);
        let name = report["artifact"].as_str().unwrap().to_owned();
        std::fs::write(
            format!("validation/{name}.json"),
            serde_json::to_string_pretty(report).unwrap() + "\n",
        )
        .unwrap();
        state.phase = 4;
        exit.write(AppExit::Success);
    }
}
type Cells<'w, 's> = Query<
    'w,
    's,
    (
        &'static crate::inventory_ui::Cell,
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
    ),
>;
#[allow(clippy::too_many_arguments)]
pub fn observe(
    mut commands: Commands,
    mut state: ResMut<Capture>,
    game: Res<Session>,
    client: Res<Client>,
    settings: Res<crate::ui_layout::Settings>,
    window: Single<(&Window, &CursorOptions), With<PrimaryWindow>>,
    cells: Cells,
    images: Res<crate::item_models::Icons>,
    time: Res<Time>,
    landscape: Res<crate::render::Landscape>,
) {
    if !state.enabled
        || state.phase != 0
        || time.elapsed_secs() < 5.
        || landscape.meshes.len() < 49
        || !landscape.meshes.contains_key(&IVec2::ZERO)
        || images.image(9).is_none()
    {
        return;
    }
    let (physical, available) = crate::ui_layout::root(
        window.0.physical_width() as f32,
        window.0.physical_height() as f32,
        settings.scale,
    );
    let count = crate::ui_layout::visible(available.x, game.inventory.creative);
    if game.inventory.visible != count {
        return;
    }
    let shown:Vec<_>=cells.iter().filter(|(c,n,_,v)|c.0<10&&v.get()&&n.size().min_element()>1.).map(|(c,n,t,_)|serde_json::json!({"index":c.0,"size":n.size().to_array(),"center":t.translation.to_array()})).collect();
    if shown.len() != count as usize {
        return;
    }
    state.frames += 1;
    if state.frames < 20 {
        return;
    }
    assert_eq!(window.1.grab_mode, CursorGrabMode::None);
    let artifact = format!(
        "hotbar-ui-{}-{}-dpi{}",
        if game.inventory.creative {
            "Creative"
        } else {
            "Survival"
        },
        settings.scale,
        window.0.scale_factor()
    );
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let shot = format!("{artifact}-{stamp}");
    state.report = Some(
        serde_json::json!({"artifact":artifact,"image":format!("{shot}.png"),"physical_size":[window.0.physical_width(),window.0.physical_height()],"dpi":window.0.scale_factor(),"ui_scale":settings.scale,"source_root_scale":physical,"source_available":available.to_array(),"visible":count,"inventory":game.inventory,"selected":game.selected,"cells":shown,"pickables":client.pickables,"terrain_meshes":landscape.meshes.len(),"center_terrain_mesh_present":true,"legacy_fixture_before_runtime":true,"scripted_normal_inactive_input":true,"post_runtime_inventory_core_pose_injection":false,"physical_input_claimed":false,"native_cursor_grab":"None","saved":false}),
    );
    commands
        .spawn((Screenshot::primary_window(), Shot(shot)))
        .observe(captured);
    state.phase = 1;
}
fn captured(event: On<ScreenshotCaptured>, shots: Query<&Shot>, mut state: ResMut<Capture>) {
    let image = event.image.clone().try_into_dynamic().unwrap();
    // Mesh entities can precede asynchronous material pipelines. Accept the actual
    // private flat-course framebuffer only when its grass is rendered, then Save.
    let rgb = image.to_rgb8();
    let grass = rgb
        .enumerate_pixels()
        .filter(|(x, y, p)| {
            *x < rgb.width() / 2
                && *y >= rgb.height() / 2
                && *y < 5 * rgb.height() / 6
                && u16::from(p[1]) * 10 > u16::from(p[0]) * 12
                && u16::from(p[1]) * 10 > u16::from(p[2]) * 11
        })
        .count();
    if grass < 20_000 {
        state.frames = 0;
        state.phase = 0;
        return;
    }
    state.report.as_mut().unwrap()["actual_terrain_grass_pixels"] = serde_json::json!(grass);
    image
        .save(format!(
            "validation/{}.png",
            shots.get(event.entity).unwrap().0
        ))
        .unwrap();
    state.phase = 2;
}
