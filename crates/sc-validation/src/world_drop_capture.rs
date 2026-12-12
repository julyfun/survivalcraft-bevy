//! Isolated initial course, then ordinary keyboard state + WindowEvent -> UI -> authority.
use sc_client::{
    Page,
    Session,
    client::Client,
};
use sc_ui_hud::inventory_ui::{Cell, DragDiagnostics};
use sc_world::protocol::Intent;
use bevy::{
    input::{ButtonState, mouse::MouseButtonInput},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::{CursorGrabMode, CursorMoved, CursorOptions, PrimaryWindow, WindowEvent},
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Bag,
    Creative,
    Personal,
    Clothing,
    Table,
    Furnace,
    Chest,
}
impl Kind {
    pub fn parse(s: &str) -> Result<Self, String> {
        Ok(match s {"bag"=>Self::Bag,"creative"=>Self::Creative,"personal"=>Self::Personal,"clothing"=>Self::Clothing,"table"=>Self::Table,"furnace"=>Self::Furnace,"chest"=>Self::Chest,_=>return Err("World drop kind must be bag, creative, personal, clothing, table, furnace or chest".into())})
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Bag => "bag",
            Self::Creative => "creative",
            Self::Personal => "personal",
            Self::Clothing => "clothing",
            Self::Table => "table",
            Self::Furnace => "furnace",
            Self::Chest => "chest",
        }
    }
    fn shared(self) -> bool {
        matches!(self, Self::Table | Self::Furnace | Self::Chest)
    }
    fn cell(self) -> usize {
        match self {
            Self::Personal | Self::Table | Self::Furnace => 35,
            Self::Chest => 26,
            Self::Clothing => sc_world::clothing::FIRST + 1,
            Self::Bag => 10,
            _ => 0,
        }
    }
}
pub fn prepare(core: &mut sc_sim::authority::Core, kind: Kind) -> Result<(), String> {
    use sc_world::inventory::{Inventory, Slot};
    core.simulation
        .set_spawn_point([0.5, 65. + sc_world::locomotion::EYE, 0.5]);
    let course_spawn = core.simulation.spawn_point();
    core.simulation.clear_creatures();
    core.simulation.time_mut().weather.enabled = false;
    core.simulation.time_mut().calendar.mode = 1;
    let cell = IVec3::new(0, 65, -3);
    match kind {
        Kind::Table => {
            core.edit(cell, 27);
            if core.simulation.table(&cell.to_array()).is_none() {
                core.simulation.set_table(
                    cell.to_array(),
                    sc_world::crafting_table::Table::new(3, core.revision(), 42),
                )?;
            }
            let catalog = core.simulation.catalog().clone();
            core.simulation
                .table_mut(&cell.to_array())
                .ok_or("Throw course table is missing")?
                .add(0, 9, 5, &catalog, 1.);
        }
        Kind::Furnace => {
            core.edit(cell, 64);
            core.simulation
                .furnace_mut(&cell.to_array())
                .ok_or("Throw course furnace is missing")?
                .slots[3] = Slot {
                value: 40,
                count: 7,
            };
        }
        Kind::Chest => {
            core.edit(cell, 45);
            core.simulation
                .chest_mut(&cell.to_array())
                .ok_or("Throw course chest is missing")?
                .add(0, 9, 5);
        }
        _ => {}
    }
    let (id, _) = core.join("World throw".into(), None)?;
    core.disconnect(id);
    core.local_owner = Some(id);
    core.simulation
        .configure_player_with_catalog(id, |a, catalog| {
            a.view.position = course_spawn;
            a.body = None;
            a.view.yaw = 0.;
            a.view.pitch = -0.3;
            a.view.inventory = if kind == Kind::Creative {
                Inventory::creative()
            } else {
                Inventory::default()
            };
            a.view.inventory.add_slot(0, 9, 5);
            a.view.inventory.add_slot(10, 9, 3);
            a.view.personal_crafting.add(0, 9, 5, catalog, 1.);
            let mut clothing = sc_world::clothing::State::new(42);
            clothing.set(1, vec![203 | (37 << 14), 203 | (1 << 14)]);
            a.view.clothes = (&clothing).into();
            a.clothing = Some(clothing);
        })?;
    let (observer, _) = core.join("World throw observer".into(), None)?;
    core.disconnect(observer);
    core.simulation.configure_player(observer, |a| {
        a.view.position = [2.5, 65. + sc_world::locomotion::EYE, 0.5];
        a.view.yaw = (2f32 / 3.).atan();
        a.view.pitch = -0.3;
        a.body = None;
    })?;
    core.save()
}
#[derive(Resource, Default)]
pub struct Capture {
    kind: Option<Kind>,
    stage: u8,
    pending: bool,
    sent: bool,
    frames: u32,
    key_sent: bool,
    q_sent: bool,
    before: Option<sc_world::inventory::Slot>,
    states: Vec<serde_json::Value>,
    images: std::collections::BTreeMap<u8, String>,
    saves: u64,
}
impl Capture {
    pub fn new(kind: Option<Kind>) -> Self {
        Self {
            kind,
            ..Default::default()
        }
    }
}
#[derive(Component)]
struct Shot(String);
type Cells<'w, 's> = Query<
    'w,
    's,
    (
        &'static Cell,
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
    ),
>;
#[allow(clippy::too_many_arguments)]
pub fn drive(
    mut state: ResMut<Capture>,
    game: Res<Session>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut events: MessageWriter<WindowEvent>,
    window: Single<(Entity, &Window), With<PrimaryWindow>>,
    cells: Cells,
    time: Res<Time>,
    landscape: Res<sc_render::render::Landscape>,
    icons: Res<sc_render::item_models::Icons>,
) {
    let Some(kind) = state.kind else {
        return;
    };
    assert!(
        time.elapsed_secs() < 50.,
        "World drop GPU timeout: {} stage {}",
        kind.name(),
        state.stage
    );
    if state.pending
        || state.sent
        || time.elapsed_secs() < 5.
        || landscape.meshes.len() < 49
        || !landscape.meshes.contains_key(&IVec2::ZERO)
    {
        return;
    }
    if game.page != Page::Craft {
        if !kind.shared() && !state.key_sent && game.playing {
            keys.press(if kind == Kind::Clothing {
                KeyCode::KeyC
            } else {
                KeyCode::KeyE
            });
            state.key_sent = true;
        }
        return;
    }
    if kind.shared() && game.bench.target.is_none() {
        return;
    }
    if kind == Kind::Bag {
        if !state.q_sent {
            keys.press(KeyCode::KeyQ);
            state.q_sent = true;
            return;
        }
        if game.inventory.slot(0).count != 0 {
            return;
        }
    }
    let cell = kind.cell();
    let source = game.inventory_slot(cell);
    if state.stage == 0 && (source.count == 0 || icons.image(source.value).is_none()) {
        return;
    }
    let center = cells
        .iter()
        .find(|(c, n, _, v)| c.0 == cell && v.get() && n.size().min_element() > 1.)
        .map(|(_, _, t, _)| t.translation / window.1.scale_factor());
    let Some(center) = center else {
        return;
    };
    let point = Vec2::new(window.1.width() * 0.9, window.1.height() * 0.2);
    let cursor = |events: &mut MessageWriter<WindowEvent>, point| {
        events.write(WindowEvent::CursorMoved(CursorMoved {
            window: window.0,
            position: point,
            delta: None,
        }));
    };
    let button = |events: &mut MessageWriter<WindowEvent>, pressed| {
        events.write(WindowEvent::MouseButtonInput(MouseButtonInput {
            window: window.0,
            button: MouseButton::Left,
            state: if pressed {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            },
        }));
    };
    state.frames += 1;
    if state.frames < 15 {
        return;
    }
    match state.stage {
        0 => {
            state.before = Some(source);
        }
        1 => {
            cursor(&mut events, center);
            button(&mut events, true);
            cursor(&mut events, point);
        }
        2 => button(&mut events, false),
        _ => return,
    }
    state.sent = true;
}
#[allow(clippy::too_many_arguments)]
pub fn observe(
    mut commands: Commands,
    mut state: ResMut<Capture>,
    game: Res<Session>,
    client: Res<Client>,
    drag: Res<DragDiagnostics>,
    window: Single<(&Window, &CursorOptions), With<PrimaryWindow>>,
    mut exit: MessageWriter<AppExit>,
    drops: Query<(
        &sc_render::dropped::Dropped,
        &Visibility,
        &ViewVisibility,
        &GlobalTransform,
    )>,
    camera: Single<&GlobalTransform, With<sc_client::Player>>,
) {
    let Some(kind) = state.kind else {
        return;
    };
    if state.pending || !state.sent {
        return;
    }
    let stage = state.stage;
    let visible_meshes: Vec<u64> = drops
        .iter()
        .filter(|(_, v, view, _)| **v == Visibility::Visible && view.get())
        .map(|(d, _, _, _)| d.id)
        .collect();
    #[derive(serde::Serialize)]
    struct ModelDistance {
        id: u64,
        distance: f32,
    }
    let model_distances: Vec<_> = drops
        .iter()
        .map(|(d, _, _, transform)| ModelDistance {
            id: d.id,
            distance: transform.translation().distance(camera.translation()),
        })
        .collect();
    let ready = match stage {
        0 => true,
        1 => drag.visible && drag.from == Some(kind.cell()) && drag.over.is_none(),
        2 => {
            let Some(before) = sc_client::capture_output::require_option(
                &mut exit,
                "Missing item before world drop",
                state.before,
            ) else {
                return;
            };
            let now = game.inventory_slot(kind.cell());
            now != before
                && client.pickables.iter().any(|p| {
                    visible_meshes.contains(&p.id)
                        && model_distances
                            .iter()
                            .any(|m| m.id == p.id && m.distance > 1.5)
                        && p.value == before.value
                        && p.count
                            == before.count.min(
                                if matches!(kind, Kind::Creative | Kind::Clothing) {
                                    1
                                } else {
                                    u32::MAX
                                },
                            )
                })
        }
        3 => client.saves_received > state.saves,
        _ => false,
    };
    if !ready {
        return;
    }
    assert_eq!(window.1.grab_mode, CursorGrabMode::None);
    if stage == 3 {
        let report = serde_json::json!({"kind":kind.name(),"dpi":window.0.scale_factor(),"physical_size":[window.0.physical_width(),window.0.physical_height()],"states":state.states,"images":state.images,"saved":true,"normal_keyboard_state_and_window_events":true,"modal_q_while_inventory_open":kind==Kind::Bag,"post_runtime_core_inventory_pose_injection":false,"physical_input_claimed":false,"native_cursor_grab":"None"});
        if !sc_client::capture_output::json_line(
            &mut exit,
            format!(
                "validation/world-drop-ui-{}-dpi{}.json",
                kind.name(),
                window.0.scale_factor()
            ),
            &report,
        ) {
            return;
        }
        state.kind = None;
        exit.write(AppExit::Success);
        return;
    }
    state.states.push(serde_json::json!({"stage":stage,"tick":client.tick,"inventory":game.inventory,"personal_crafting":game.personal_crafting,"clothes":game.clothes,"bench":game.bench.target,"crafting":game.crafting,"chest":game.chest,"furnace":game.furnace,"source":game.inventory_slot(kind.cell()),"pickables":client.pickables,"visible_pickable_meshes":visible_meshes,"pickable_model_distances":model_distances,"drag":{"visible":drag.visible,"count":drag.count,"from":drag.from,"over":drag.over,"target_ring":drag.target_ring}}));
    let stamp = sc_client::capture_output::timestamp_nanos();
    let name = format!(
        "world-drop-ui-{}-dpi{}-{stage}-{stamp}.png",
        kind.name(),
        window.0.scale_factor()
    );
    commands
        .spawn((Screenshot::primary_window(), Shot(name)))
        .observe(captured);
    state.pending = true;
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut state: ResMut<Capture>,
    mut client: ResMut<Client>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(shot) = shots.get(event.entity) else {
        return;
    };
    let Some(image) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot decode world drop capture screenshot",
        event.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
    let rgb = image.to_rgb8();
    let grass = rgb
        .enumerate_pixels()
        .filter(|(x, y, p)| {
            *x < rgb.width() / 6
                && *y >= rgb.height() / 2
                && *y < 5 * rgb.height() / 6
                && u16::from(p[1]) * 10 > u16::from(p[0]) * 12
                && u16::from(p[1]) * 10 > u16::from(p[2]) * 11
        })
        .count();
    if grass < 5000 {
        state.states.pop();
        state.pending = false;
        return;
    }
    let stage = state.stage;
    let name = shot.0.clone();
    if sc_client::capture_output::require_result(
        &mut exit,
        "Cannot save world drop capture screenshot",
        image.save(format!("validation/{name}")),
    )
    .is_none()
    {
        return;
    }
    state.images.insert(stage, name);
    state.stage += 1;
    state.frames = 0;
    state.pending = false;
    state.sent = false;
    if state.stage == 3 {
        state.saves = client.saves_received;
        client.queue(Intent::Save);
        state.sent = true;
    }
}
