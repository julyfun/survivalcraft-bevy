//! Inventory presentation sends observed-slot intents. It never edits the client replica.
#[cfg(test)]
#[path = "ui_feedback_tests.rs"]
mod ui_feedback_tests;
use sc_client::{
    Page,
    Session,
    client::Client,
};
use sc_render::item_models::{IconRegion, Icons};
use sc_world::{
    inventory::Slot,
    protocol::Intent,
};
use bevy::{
    ecs::system::SystemParam,
    input::{ButtonState, touch::TouchPhase},
    prelude::*,
    window::{AppLifecycle, PrimaryWindow, WindowEvent, WindowFocused},
};

#[derive(Component)]
pub struct Panel;
#[derive(Component)]
pub struct Cell(pub usize);
#[derive(Component)]
pub struct CellImage(pub usize);
#[derive(Component)]
pub struct SlotOverlay(usize);
#[derive(Component)]
pub struct CellText(pub usize);
#[derive(Component)]
pub struct HealthBar(pub usize);

pub(crate) fn durability(value: u32) -> Option<f32> {
    let limit = sc_world::item_damage::properties(value).durability;
    (limit > 0).then(|| {
        let remaining = limit - sc_world::item_damage::get(value) as i32;
        (remaining as f32 / limit as f32).clamp(0., 1.)
    })
}

#[derive(Component)]
pub struct Info;
#[derive(Clone, Copy, PartialEq, Eq)]
enum SlotPointer {
    Mouse(MouseButton),
    Touch(u64),
}

impl SlotPointer {
    fn right(self) -> bool {
        self == Self::Mouse(MouseButton::Right)
    }
}

#[derive(Clone)]
pub struct Press {
    from: usize,
    source: Slot,
    point: Vec2,
    since: f64,
    pointer: SlotPointer,
    pub dragging: bool,
    held: bool,
    attachment_host: Option<(Slot, u32)>,
}

impl Press {
    fn single(&self, split: Option<usize>) -> bool {
        self.pointer.right() || split == Some(self.from)
    }
}

struct PendingMove {
    sequence: u64,
    from: usize,
    source: Slot,
    single: bool,
}

#[derive(Resource, Default)]
pub struct Gesture {
    clothing_context: bool,
    page: Option<Page>,
    cursor: Vec2,
    mouse_cursor: Vec2,
    pub pressed: Option<Press>,
    pending: Vec<PendingMove>,
    pub split: Option<usize>,
    context: Option<sc_world::protocol::BenchTarget>,
    shift: u8,
    alt: u8,
    mouse_consumed: bool,
    creative_context: Option<(usize, usize)>,
    weapon_context: Option<sc_world::weapon_editor::Binding>,
}

impl Gesture {
    fn mouse_pressed(&self) -> bool {
        self.pressed
            .as_ref()
            .is_some_and(|press| matches!(press.pointer, SlotPointer::Mouse(_)))
    }

    pub fn mouse_active(&self) -> bool {
        self.mouse_consumed || self.mouse_pressed()
    }

    pub(crate) fn display_host_value(&self, slot: usize, current: Slot) -> Option<u32> {
        let press = self.pressed.as_ref().filter(|p| p.dragging && p.from == slot)?;
        let (expected, stripped) = press.attachment_host?;
        (current == expected).then_some(stripped)
    }

    fn pending_move(&self, from: usize) -> Option<&PendingMove> {
        self.pending.iter().find(|m| m.from == from)
    }

    fn sync_moves(&mut self, game: &Session, client: &mut Client) {
        // A successful Result can precede inventory and workbench updates.
        // The following snapshot also covers accepted moves that transferred nothing.
        self.pending.retain(|m| {
            if client.connected
                && client.snapshot_acknowledged < m.sequence
                && game.inventory_slot(m.from) == m.source
                && client.tracked_result(m.sequence) != Some(false)
            {
                return true;
            }
            client.forget_tracked(m.sequence);
            false
        });
    }

    fn cancel_moves(&mut self, client: &mut Client) {
        self.pressed = None;
        for m in self.pending.drain(..) {
            client.forget_tracked(m.sequence);
        }
    }
}
fn label(text: &str, size: f32) -> impl Bundle {
    (
        crate::ui::text(text, if size >= 20. { 24. } else { 12. }),
        TextColor(if size >= 20. {
            Color::srgba(1., 1., 1., 192. / 255.)
        } else {
            Color::WHITE
        }),
        Pickable::IGNORE,
    )
}
#[derive(Component)]
pub struct CellHighlight(pub usize);
#[derive(Component)]
pub struct SplitLabel(pub usize);
#[derive(Component)]
pub struct CraftTitle;
#[derive(Component)]
pub struct CraftOutput(bool);
#[derive(Component)]
pub struct CraftInput(usize);
#[derive(Component)]
pub struct CraftArrow(u8);
#[derive(Component)]
pub struct Ellipsis;
fn placed(left: f32, top: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(left),
        top: Val::Px(top),
        ..default()
    }
}
#[derive(Resource)]
pub struct CraftArrows(Vec<(u8, Handle<Image>)>);

pub fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    existing: Option<Res<CraftArrows>>,
) {
    commands.init_resource::<Gesture>();
    if existing.is_none() {
        commands.insert_resource(CraftArrows(
            crate::crafting_ui::layouts()
                .iter()
                .map(|v| (v.size, images.add(crate::crafting_ui::arrow(v))))
                .collect(),
        ));
    }
}

pub fn mount(
    mut commands: Commands,
    game: Res<Session>,
    panel: Option<Single<&mut crate::ui::panel_motion::Motion, With<Panel>>>,
    arrows: Res<CraftArrows>,
) {
    let visible = game.world_ui_page() == Page::Craft
        && !game.creative_inventory()
        && !game.clothing_open
        && game.weapon_edit.is_none()
        && !game.bench.chest;
    if let Some(mut panel) = panel {
        panel.open = visible;
        return;
    }
    // Tree and archetype allocation can otherwise stall the first inventory frame on Web.
    let prepare = cfg!(target_arch = "wasm32")
        && game.started
        && game.page == Page::Loading
        && !game.inventory.creative;
    if !visible && !prepare {
        return;
    }
    let Some(layout) = crate::crafting_ui::layout(2) else {
        return;
    };
    commands
        .spawn((
            sc_client::bridge::WorldScoped,
            Panel,
            if visible {
                crate::ui::panel_motion::Motion::opening()
            } else {
                crate::ui::panel_motion::Motion::default()
            },
            Visibility::Hidden,
            crate::ui::INVENTORY_PANEL,
            Pickable::IGNORE,
            crate::ui::inventory_panel_root(),
        ))
        .with_children(|p| {
            p.spawn((Node {
                width: Val::Px(layout.panel[0]),
                height: Val::Px(layout.panel[1]),

                ..default()
            },))
                .with_children(|p| {
                    p.spawn((
                        crate::inventory_skin::Skin("inventory-panel"),
                        Pickable::IGNORE,
                    ));
                    for (size, image) in &arrows.0 {
                        p.spawn((
                            CraftArrow(*size),
                            ImageNode::new(image.clone()),
                            Pickable::IGNORE,
                            Node {
                                width: Val::Px(layout.panel[0]),
                                height: Val::Px(layout.panel[1]),
                                ..placed(0., 0.)
                            },
                        ));
                    }
                    p.spawn((
                        CraftTitle,
                        label(&layout.title, 24.),
                        placed(layout.title_position[0], layout.title_position[1]),
                    ));
                    p.spawn((
                        label("Inventory", 24.),
                        sc_i18n::i18n::Localized("ui-inventory-title"),
                        placed(layout.inventory[0], layout.title_position[1]),
                    ));
                    for row in 0..4 {
                        for col in 0..4 {
                            p.spawn(placed(
                                layout.inventory[0] + layout.slot[0] * col as f32,
                                layout.inventory[1] + layout.slot[1] * row as f32,
                            ))
                            .with_children(|p| cell(p, 10 + row * 4 + col, layout.slot[0]));
                        }
                    }
                    for row in 0..3 {
                        for col in 0..3 {
                            p.spawn((
                                CraftInput(row * 3 + col),
                                placed(
                                    layout.grid[0] + layout.slot[0] * col as f32,
                                    layout.grid[1] + layout.slot[1] * row as f32,
                                ),
                            ))
                            .with_children(|p| cell(p, 26 + row * 3 + col, layout.slot[0]));
                        }
                    }
                    crate::furnace_ui::contents(p);
                    p.spawn((
                        CraftOutput(false),
                        placed(layout.result[0], layout.result[1]),
                    ))
                    .with_children(|p| cell(p, 35, 72.));
                    p.spawn((
                        CraftOutput(true),
                        placed(layout.remains[0], layout.remains[1]),
                    ))
                    .with_children(|p| {
                        cell(p, 36, 72.);
                        p.spawn((
                            Ellipsis,
                            crate::ui::centered_text("...", 24., 72.),
                            TextColor(Color::srgba(0., 0., 0., 0.25)),
                            Node {
                                width: Val::Px(72.),
                                height: Val::Px(72.),

                                ..placed(0., 0.)
                            },
                        ));
                    });
                });
            p.spawn((
                Info,
                label("", 16.),
                Node {
                    position_type: PositionType::Absolute,
                    bottom: Val::Px(94.),
                    max_width: Val::Percent(85.),
                    ..default()
                },
            ));
        });
}
impl Gesture {
    fn queue_move(
        &mut self,
        game: &Session,
        client: &mut Client,
        (origin, source): (usize, Slot),
        destination: usize,
        single: bool,
        split: bool,
    ) {
        if self.pending_move(origin).is_some() {
            return;
        }
        let target = game.inventory_slot(destination);
        let (from, to) = (origin as u8, destination as u8);
        let intent = if game.clothing_open && origin.max(destination) >= sc_world::clothing::FIRST {
            Intent::ClothingMove { from, to, source, target, single, split }
        } else if game.creative_inventory() {
            let (Some(from), Some(to)) = (game.creative_slot(origin), game.creative_slot(destination))
            else {
                return;
            };
            Intent::CreativeMove {
                from: from as u16,
                to: to as u16,
                source,
                target,
                single,
                split,
            }
        } else if from < 26 && to < 26 {
            Intent::InventoryMove { from, to, source, target, single, split }
        } else if game.bench.position.is_none() || game.bench.target.is_some() {
            Intent::ContainerMove {
                bench: game.bench.target.clone(),
                from,
                to,
                source,
                target,
                single,
                split,
            }
        } else {
            return;
        };

        if split || game.inventory.creative {
            client.queue(intent);
        } else if let Some(sequence) = client.queue_tracked(intent) {
            self.pending.push(PendingMove { sequence, from: origin, source, single });
        }
    }
}

type TitleFilter = (
    With<CraftTitle>,
    Without<Info>,
    Without<CraftInput>,
    Without<CraftOutput>,
);
type OutputFilter = (Without<CraftTitle>, Without<CraftInput>);
type InputFilter = (Without<CraftTitle>, Without<CraftOutput>);
#[allow(clippy::too_many_arguments)] // Independent Bevy UI queries.
pub fn crafting_labels(
    game: Res<Session>,
    locale: Res<sc_i18n::i18n::I18n>,
    panel: Option<Single<&crate::ui::panel_motion::Motion, With<Panel>>>,
    mut titles: Query<(&mut Text, &mut Node), TitleFilter>,
    mut outputs: Query<(&CraftOutput, &mut Node), OutputFilter>,
    mut inputs: Query<(&CraftInput, &mut Node), InputFilter>,
    mut message: Query<&mut Text, (With<Info>, Without<CraftTitle>)>,
    mut arrows: Query<(&CraftArrow, &mut Visibility)>,
    mut remains_labels: Query<&mut TextColor, With<Ellipsis>>,
) {
    if panel.is_some_and(|panel| !panel.open) {
        return;
    }
    let size = if game.bench.furnace {
        4
    } else {
        game.crafting.size
    };
    let Some(layout) = crate::crafting_ui::layout(size) else {
        return;
    };
    for (mut title, mut node) in &mut titles {
        let value = locale.text(match size {
            4 => "ui-furnace-title",
            3 => "ui-crafting-table",
            _ => "ui-crafting-hand",
        });
        sc_i18n::native_fonts::set_text(&mut title, &value);
        node.reborrow()
            .map_unchanged(|node| &mut node.left)
            .set_if_neq(Val::Px(layout.title_position[0]));
        node.reborrow()
            .map_unchanged(|node| &mut node.top)
            .set_if_neq(Val::Px(layout.title_position[1]));
    }
    for (input, mut node) in &mut inputs {
        node.reborrow()
            .map_unchanged(|node| &mut node.left)
            .set_if_neq(Val::Px(layout.grid[0] + 72. * (input.0 % 3) as f32));
        node.reborrow()
            .map_unchanged(|node| &mut node.top)
            .set_if_neq(Val::Px(layout.grid[1] + 72. * (input.0 / 3) as f32));
    }
    for (slot, mut node) in &mut outputs {
        let p = if slot.0 {
            layout.remains
        } else {
            layout.result
        };
        node.reborrow()
            .map_unchanged(|node| &mut node.left)
            .set_if_neq(Val::Px(p[0]));
        node.reborrow()
            .map_unchanged(|node| &mut node.top)
            .set_if_neq(Val::Px(p[1]));
    }
    for (arrow, mut visible) in &mut arrows {
        *visible = if arrow.0 == size {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    for mut color in &mut remains_labels {
        color.0 = Color::srgba(0., 0., 0., if size == 3 { 96. } else { 64. } / 255.);
    }
    for mut text in &mut message {
        let next = if game.bench.furnace {
            game.furnace.message.clone()
        } else {
            game.crafting.message.clone()
        }
        .unwrap_or_default();
        sc_i18n::native_fonts::set_text(&mut text, &next);
    }
}

pub fn cell(p: &mut ChildSpawnerCommands, i: usize, size: f32) {
    let scale = size / 72.;
    p.spawn((
        Cell(i),
        Node {
            width: Val::Px(size),
            height: Val::Px(size),
            border: UiRect::ZERO,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::NONE),
        BorderColor::all(Color::NONE),
    ))
    .with_children(|p| {
        p.spawn((
            crate::inventory_skin::Skin(if size < 72. {
                "hot-slot"
            } else if i < 10 {
                "short-slot"
            } else {
                "slot"
            }),
            Pickable::IGNORE,
        ));
        p.spawn((
            CellHighlight(i),
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                border: UiRect::all(Val::Px(1.)),
                ..default()
            },
            BorderColor::all(Color::NONE),
            BackgroundColor(Color::NONE),
        ));
        p.spawn((
            SplitLabel(i),
            crate::ui::text_effects::TextOutline,
            ZIndex(1),
            sc_i18n::i18n::Localized("ui-inventory-split"),
            crate::ui::text("Split", 12. * scale),
            TextColor(Color::srgb_u8(255, 64, 0)),
            Pickable::IGNORE,
            Visibility::Hidden,
            placed(2. * scale, 0.),
        ));
        p.spawn((
            CellImage(i),
            ImageNode::default(),
            Pickable::IGNORE,
            Node {
                width: Val::Px(size - 4.),
                height: Val::Px(size - 4.),
                ..default()
            },
        ));
        p.spawn((
            SlotOverlay(i),
            Pickable::IGNORE,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(3. * scale),
                top: Val::Px(3. * scale),
                height: Val::Px(14. * scale),
                ..default()
            },
        ))
        .queue(|mut entity: EntityWorldMut| {
            if let Some(assets) = entity.world().get_resource::<AssetServer>() {
                let image = assets.load("imported/Atlases/AtlasTexture.png");
                entity.insert(ImageNode::new(image));
            }
        });
        p.spawn((
            CellText(i),
            crate::ui::text("", 24. * scale),
            TextColor(Color::WHITE),
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(6. * scale),
                bottom: Val::Px(2. * scale),
                ..default()
            },
        ));
        crate::value_bar_ui::spawn(p, HealthBar(i), true);
    });
}
type Dialogs<'w> = (
    Option<Res<'w, crate::creative_ui::CategoryDialog>>,
    Option<Res<'w, crate::vital_stats_ui::DialogState>>,
    Option<Res<'w, crate::edit_ui::State>>,
);
// Read the ordered window event stream: the generic pointer backend folds all cursor moves
// into one frame position, which otherwise turns a fast press/move/release into a click at its end.
// Geometry comes from Bevy's computed layout, so resizing and DPI changes remain supported.
#[allow(clippy::too_many_arguments)] // Bevy system parameters.
pub fn input(
    mut events: MessageReader<WindowEvent>,
    mut commands: Commands,
    assets: Option<Res<AssetServer>>,
    window: Single<&Window, With<PrimaryWindow>>,
    cells: Query<(
        Entity,
        &Cell,
        &ComputedNode,
        &UiGlobalTransform,
        Option<&InheritedVisibility>,
    )>,
    active_panels: crate::ui::panel_motion::ActivePanel,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut game: ResMut<Session>,
    mut client: ResMut<Client>,
    mut gesture: ResMut<Gesture>,
    (dialog, stats_dialog, editor): Dialogs,
    ui_scale: Option<Res<UiScale>>,
    cameras: Query<&Transform, With<sc_client::Player>>,
    processing_cells: Query<
        (&ComputedNode, &UiGlobalTransform),
        With<crate::weapon_ui::ProcessingOnly>,
    >,
) {
    gesture.mouse_consumed = false;
    let creative_context = game
        .creative_inventory()
        .then_some((game.inventory.category, game.inventory.page));
    let page_changed = gesture.page != Some(game.page);
    if page_changed {
        gesture.shift = 0;
        gesture.alt = 0;
    }
    if page_changed
        || gesture.context != game.bench.target
        || gesture.creative_context != creative_context
        || gesture.clothing_context != game.clothing_open
        || gesture.weapon_context != game.weapon_edit
    {
        gesture.cancel_moves(&mut client);
        gesture.split = None;
        gesture.page = Some(game.page);
        gesture.context = game.bench.target.clone();
        gesture.creative_context = creative_context;
        gesture.clothing_context = game.clothing_open;
        gesture.weapon_context = game.weapon_edit;
    } else {
        gesture.sync_moves(&game, &mut client);
    }
    if editor.as_ref().is_some_and(|v| v.blocks())
        || (game.page == Page::Stats && stats_dialog.as_ref().is_some_and(|d| d.open()))
    {
        for event in events.read() {
            if let WindowEvent::CursorMoved(event) = event {
                gesture.mouse_cursor = event.position;
            }
        }
        gesture.pressed = None;
        gesture.shift = 0;
        gesture.alt = 0;
        return;
    }
    if dialog.as_ref().is_some_and(|d| d.open) {
        events.clear();
        gesture.pressed = None;
        gesture.split = None;
        return;
    }
    let play_sound = game.sound;
    let mut click = || {
        if play_sound && let Some(assets) = &assets {
            crate::ui::frontend::click(&mut commands, assets);
        }
    };
    let inventory_open = matches!(game.page, Page::Craft | Page::Stats);
    let playing = game.playing && crate::survival_hud::available(&game);
    if !inventory_open && !playing {
        gesture.pressed = None;
        gesture.split = None;
    }
    let valid: [bool; 96] =
        std::array::from_fn(|i| (inventory_open || i < 10) && game.slot_exists(i));
    let weapon_open = game.weapon_edit.is_some();
    let processing_only = |point: Vec2| {
        weapon_open
            && processing_cells.iter().any(|(node, transform)| {
                node.contains_point(*transform, point * window.scale_factor())
            })
    };
    let hit = |point: Vec2| {
        cells
            .iter()
            .find(|(entity, cell, node, transform, visible)| {
                visible.is_none_or(|v| v.get())
                    && valid.get(cell.0).copied().unwrap_or(false)
                    && node.contains_point(**transform, point * window.scale_factor())
                    && active_panels.contains(*entity)
            })
            .map(|(_, cell, _, _, _)| cell.0)
    };
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    let mut touch_scale = None;
    for event in events.read() {
        if let WindowEvent::CursorMoved(event) = event {
            gesture.mouse_cursor = event.position;
        }
        if let WindowEvent::KeyboardInput(event) = event
            && matches!(event.key_code, KeyCode::AltLeft | KeyCode::AltRight)
        {
            let bit = if event.key_code == KeyCode::AltLeft { 1 } else { 2 };
            if event.state == ButtonState::Pressed {
                gesture.alt |= bit;
            } else {
                gesture.alt &= !bit;
            }
            continue;
        }
        if matches!(
            event,
            WindowEvent::WindowFocused(WindowFocused { focused: false, .. })
                | WindowEvent::AppLifecycle(AppLifecycle::WillSuspend | AppLifecycle::Suspended)
        ) {
            gesture.cancel_moves(&mut client);
            gesture.shift = 0;
            gesture.alt = 0;
        }
        if !inventory_open && !playing {
            continue;
        }
        let touch_active = gesture
            .pressed
            .as_ref()
            .is_some_and(|press| matches!(press.pointer, SlotPointer::Touch(_)));
        let mouse_pressed = gesture.mouse_pressed();
        let mouse_start = inventory_open
            || (playing && (gesture.alt != 0 || crate::survival_hud::pointer_requested(&game, &keys)));
        let (point, button) = match event {
            WindowEvent::KeyboardInput(event)
                if inventory_open
                    && matches!(event.key_code, KeyCode::ShiftLeft | KeyCode::ShiftRight) =>
            {
                let bit = if event.key_code == KeyCode::ShiftLeft {
                    1
                } else {
                    2
                };
                if event.state == ButtonState::Pressed {
                    gesture.shift |= bit;
                } else {
                    gesture.shift &= !bit;
                }
                continue;
            }
            WindowEvent::CursorMoved(_) if (mouse_start || mouse_pressed) && !touch_active => {
                if mouse_pressed {
                    gesture.mouse_consumed = true;
                }
                (gesture.mouse_cursor, None)
            }
            WindowEvent::MouseButtonInput(event)
                if !touch_active
                    && matches!(event.button, MouseButton::Left | MouseButton::Right)
                    && match event.state {
                        ButtonState::Pressed => mouse_start && gesture.pressed.is_none(),
                        ButtonState::Released => mouse_pressed,
                    } =>
            {
                gesture.mouse_consumed = true;
                (
                    gesture.mouse_cursor,
                    Some((SlotPointer::Mouse(event.button), event.state)),
                )
            }
            WindowEvent::TouchInput(event) => {
                let pointer = SlotPointer::Touch(event.id);
                let owns_press = gesture
                    .pressed
                    .as_ref()
                    .is_some_and(|p| p.pointer == pointer);
                let button = match event.phase {
                    TouchPhase::Started if gesture.pressed.is_none() => {
                        Some((pointer, ButtonState::Pressed))
                    }
                    TouchPhase::Moved if owns_press => None,
                    TouchPhase::Ended if owns_press => Some((pointer, ButtonState::Released)),
                    TouchPhase::Canceled if owns_press => {
                        gesture.pressed = None;
                        continue;
                    }
                    _ => continue,
                };
                let point = event.position;
                #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
                let point = point
                    * *touch_scale.get_or_insert_with(crate::web_touch::position_scale);
                (point, button)
            }
            _ => continue,
        };
        gesture.cursor = point;
        if let Some(press) = gesture.pressed.as_mut()
            && point.distance(press.point) > 10. * ui_scale.as_ref().map_or(1., |scale| scale.0)
        {
            press.dragging = true;
        }
        if let Some((pointer, state)) = button {
            if state == ButtonState::Pressed {
                if processing_only(gesture.cursor) {
                    gesture.pressed = hit(gesture.cursor).and_then(|from| {
                        let host = game.inventory_slot(from);
                        let (stripped, detached) = (host.count > 0)
                            .then(|| sc_world::plugin_items::detach_attachment(host.value))??;
                        Some(Press {
                            from,
                            source: Slot { value: detached, count: 1 },
                            point: gesture.cursor,
                            since: time.elapsed_secs_f64(),
                            pointer,
                            dragging: false,
                            held: false,
                            attachment_host: Some((host, stripped)),
                        })
                    });
                    continue;
                }
                gesture.pressed = hit(gesture.cursor)
                    .filter(|&from| gesture.pending_move(from).is_none())
                    .map(|from| Press {
                        from,
                        source: game.inventory_slot(from),
                        point: gesture.cursor,
                        since: time.elapsed_secs_f64(),
                        pointer,
                        dragging: false,
                        held: false,
                        attachment_host: None,
                    });
            } else if gesture
                .pressed
                .as_ref()
                .is_some_and(|press| pointer == press.pointer)
                && let Some(press) = gesture.pressed.take()
            {
                let drop_direction = |cursor: Vec2| {
                    let camera = cameras.single().ok()?;
                    let (w, h) = (window.physical_width(), window.physical_height());
                    if w == 0 || h == 0 {
                        return None;
                    }
                    let viewport = Vec2::new(w as f32, h as f32);
                    let point = (cursor * window.scale_factor()).clamp(Vec2::ZERO, viewport - Vec2::ONE);
                    Some(sc_render::perspective::ray(
                        camera.translation.to_array(),
                        camera.forward().to_array(),
                        camera.up().to_array(),
                        viewport.to_array(),
                        point.to_array(),
                        1.,
                    ))
                };
                if let Some((expected, _)) = press.attachment_host {
                    if press.dragging {
                        let target = match hit(gesture.cursor) {
                            None => drop_direction(gesture.cursor)
                                .map(|direction| sc_world::protocol::DetachTarget::WorldDrop { direction }),
                            Some(to)
                                if !processing_only(gesture.cursor)
                                    && to < 26
                                    && to != press.from
                                    && game.inventory_slot(to).count == 0 =>
                            {
                                Some(sc_world::protocol::DetachTarget::Slot { to: to as u8 })
                            }
                            _ => None,
                        };
                        if let Some(target) = target {
                            client.queue(Intent::DetachAttachment {
                                slot: press.from as u8,
                                expected,
                                target,
                            });
                        }
                    }
                    continue;
                }
                let origin = (press.from, press.source);
                let single = press.single(gesture.split);
                let Some(to) = hit(gesture.cursor) else {
                    if press.dragging
                        && press.source.count > 0
                        && let Some((inventory, slot)) = game.world_drop_source(press.from)
                        && let Some(direction) = drop_direction(gesture.cursor)
                    {
                        client.queue(Intent::WorldDrop {
                            inventory,
                            slot,
                            expected: press.source,
                            single,
                            direction,
                        });
                    }
                    continue;
                };
                if press.dragging {
                    if processing_only(gesture.cursor)
                        && sc_world::item_processing::replacement(
                            game.inventory_slot(to),
                            press.source.value,
                        )
                        .is_none()
                    {
                        continue;
                    }
                    if press.from != to && press.source.count > 0 {
                        gesture.queue_move(&game, &mut client, origin, to, single, false);
                    }
                } else if !press.held && press.from == to {
                    if inventory_open
                        && (pointer.right()
                            || (matches!(pointer, SlotPointer::Mouse(_)) && gesture.shift != 0))
                        && press.source.count > 0
                    {
                        if let Some(target) = game.acquire_other_slot(press.from) {
                            gesture.queue_move(&game, &mut client, origin, target, false, true);
                        }
                    } else if gesture.split == Some(to) {
                        gesture.split = None;
                    } else if let Some(from) = gesture.split {
                        click();
                        // A failed split click still selects a short slot in
                        // the original Update. Read the observed bag only;
                        // the server owns actual transfers and selection.
                        let source = game.inventory_slot(from);
                        let target = game.inventory_slot(to);
                        if game.page == Page::Stats
                            && (source.count == 0
                                || (target.count > 0 && target.value != source.value)
                                || target.count >= game.inventory.capacity(to, source.value))
                        {
                            if game.selected != to {
                                game.selected = to;
                                click();
                            }
                            // A known no-op needs no transfer request. In
                            // particular it must not turn an ordinary click
                            // into a visible server-rejection notice.
                            continue;
                        }
                        gesture.queue_move(&game, &mut client, (from, source), to, true, true);
                    } else if to < 10 && game.selected != to {
                        game.selected = to;
                        click();
                    }
                }
            }
        }
    }
    // The press already passed the pointer and slot checks, including Alt on the hotbar.
    if let Some(press) = gesture.pressed.as_mut()
        && !press.held
        && !press.dragging
        && press.attachment_host.is_none()
        && press.source.count > 0
        && time.elapsed_secs_f64() - press.since > 0.5
    {
        press.held = true;
        let from = press.from;
        if gesture.split.replace(from) != Some(from) {
            click();
        }
    }
    if gesture
        .split
        .is_some_and(|i| game.inventory_slot(i).count == 0)
    {
        gesture.split = None;
    }
}
fn visible_slot(game: &Session, gesture: &Gesture, index: usize) -> Slot {
    let mut slot = game.inventory_slot(index);
    if let Some(stripped) = gesture.display_host_value(index, slot) {
        slot.value = stripped;
        return slot;
    }
    let drag = gesture
        .pressed
        .as_ref()
        .filter(|p| p.dragging && p.from == index && p.attachment_host.is_none())
        .map(|p| (p.source, p.single(gesture.split)))
        .or_else(|| gesture.pending_move(index).map(|m| (m.source, m.single)));
    if !game.inventory.creative && let Some((source, single)) = drag
        && slot == source
    {
        slot.count = if single { slot.count.saturating_sub(1) } else { 0 };
    }
    slot
}
#[derive(SystemParam)]
pub struct View<'w> {
    game: Res<'w, Session>,
    icons: Res<'w, Icons>,
    gesture: Res<'w, Gesture>,
    catalog: Res<'w, sc_world::catalog::Catalog>,
}

pub(crate) fn set_icon(mut node: Mut<ImageNode>, icon: Option<&IconRegion>, tint: Color) {
    let transparent = bevy::image::TRANSPARENT_IMAGE_HANDLE;
    let (image, rect, color) = match icon {
        Some(icon) => (&icon.image, Some(icon.rect), tint),
        None => (&transparent, None, Color::NONE),
    };
    if node.image != *image || node.rect != rect || node.color != color || node.texture_atlas.is_some()
    {
        *node = ImageNode { image: image.clone(), rect, color, ..default() };
    }
}

/// Static menu items share the inventory's projected atlas and flat texture fallback.
#[derive(Component)]
pub struct ItemIcon(pub u32);

pub fn menu_icons(
    mut all_nodes: Query<(&ItemIcon, &mut ImageNode)>,
    added_nodes: Query<Entity, Added<ItemIcon>>,
    mut targets: sc_render::item_icons::Targets,
    mut icons: ResMut<Icons>,
    catalog: Res<sc_world::catalog::Catalog>,
    mut applied_gen: Local<u64>,
) {
    if *applied_gen != icons.generation {
        *applied_gen = icons.generation;
        if all_nodes.is_empty() {
            return;
        }
        targets.cache_items(&mut icons, all_nodes.iter().map(|(item, _)| item.0));
        for (item, node) in &mut all_nodes {
            item_icon(node, item.0, &icons, &catalog);
        }
        return;
    }
    if added_nodes.is_empty() {
        return;
    }
    let values: Vec<_> = added_nodes
        .iter()
        .filter_map(|entity| all_nodes.get(entity).ok().map(|(item, _)| item.0))
        .collect();
    targets.cache_items(&mut icons, values.into_iter());
    for entity in &added_nodes {
        if let Ok((item, node)) = all_nodes.get_mut(entity) {
            item_icon(node, item.0, &icons, &catalog);
        }
    }
}

fn slot_icon(node: Mut<ImageNode>, slot: Slot, icons: &Icons, catalog: &sc_world::catalog::Catalog) {
    if slot.count == 0 {
        return set_icon(node, None, Color::NONE);
    }
    item_icon(node, slot.value, icons, catalog);
}

fn item_icon(node: Mut<ImageNode>, value: u32, icons: &Icons, catalog: &sc_world::catalog::Catalog) {
    let icon = icons.image(value);
    // Only values without a projected model use the flat block texture.
    if icon.is_some() || sc_render::draw_models::model(value).is_some() {
        return set_icon(node, icon, Color::WHITE);
    }
    let index = catalog.icon_slot(value);
    let tile = icons.tile_size;
    let min = UVec2::new(index % 16, index / 16).as_vec2() * tile;
    let block = IconRegion {
        image: icons.blocks.clone(),
        rect: Rect::from_corners(min, min + Vec2::splat(tile)),
    };
    set_icon(node, Some(&block), catalog.icon_tint(value));
}

fn slot_overlay(index: usize, slot: Slot) -> Option<(Rect, Color)> {
    let gray = Color::srgb_u8(160, 160, 160);
    if slot.count == 0 {
        None
    } else if !(64..96).contains(&index) && sc_world::food::rot_period(slot.value) > 0 {
        let tint = if sc_world::item_damage::get(slot.value) == 0 {
            gray
        } else {
            Color::srgb_u8(128, 64, 0)
        };
        Some((Rect::new(582., 219., 593., 233.), tint))
    } else if slot.value & 1023 == 216 {
        Some((Rect::new(567., 219., 580., 233.), gray))
    } else if crate::edit_ui::can_edit_item(index, slot) {
        Some((Rect::new(425., 227., 437., 241.), gray))
    } else {
        None
    }
}

pub fn display(
    view: View,
    panels: crate::ui::panel_motion::ActivePanel,
    mut cells: Query<(Entity, &Cell, &mut BorderColor, &mut Node), Without<HealthBar>>,
    mut images: Query<(Entity, &CellImage, &mut ImageNode), Without<SlotOverlay>>,
    mut overlays: Query<(Entity, &SlotOverlay, &mut Visibility, &mut ImageNode)>,
    mut counts: Query<(Entity, &CellText, &mut Text)>,
    mut bars: Query<(Entity, &HealthBar, &mut Node, &mut crate::value_bar_ui::Bar), Without<Cell>>,
) {
    let View {
        game,
        icons,
        gesture,
        catalog,
    } = view;
    let slot = |index| visible_slot(&game, &gesture, index);
    // A fading panel keeps the contents it displayed before the switch.
    for (_, cell, mut border, mut node) in cells.iter_mut().filter(|row| panels.contains(row.0)) {
        node.reborrow()
            .map_unchanged(|node| &mut node.display)
            .set_if_neq(
                if game.slot_exists(cell.0)
                    || (game.creative_inventory() && (64..96).contains(&cell.0))
                {
                    Display::Flex
                } else {
                    Display::None
                },
            );
        border.set_if_neq(BorderColor::all(Color::NONE));
    }
    for (_, cell, image) in images.iter_mut().filter(|row| panels.contains(row.0)) {
        slot_icon(image, slot(cell.0), &icons, &catalog);
    }
    for (_, cell, mut visibility, mut image) in overlays.iter_mut().filter(|row| panels.contains(row.0)) {
        if let Some((rect, color)) = slot_overlay(cell.0, slot(cell.0)) {
            visibility.set_if_neq(Visibility::Inherited);
            if image.rect != Some(rect) || image.color != color {
                image.rect = Some(rect);
                image.color = color;
            }
        } else {
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
    for (_, cell, mut text) in counts.iter_mut().filter(|row| panels.contains(row.0)) {
        let n = slot(cell.0).count;
        let next =
            if n > 1 && !(game.inventory.creative && (cell.0 < 26 || game.creative_inventory())) {
                n.to_string()
            } else {
                String::new()
            };
        sc_i18n::native_fonts::set_text(&mut text, &next);
    }
    for (_, cell, mut node, mut bar) in bars.iter_mut().filter(|row| panels.contains(row.0)) {
        let s = slot(cell.0);
        let remaining = durability(s.value);
        node.reborrow()
            .map_unchanged(|node| &mut node.display)
            .set_if_neq(if game.survival && s.count > 0 && remaining.is_some() {
                Display::Flex
            } else {
                Display::None
            });
        bar.value = remaining.unwrap_or(0.);
    }
}

#[derive(Component)]
pub struct DragRoot;
#[derive(Component)]
pub struct DragIcon;
#[derive(Component)]
pub struct DragName;
#[derive(Component)]
pub struct DragCount;
#[derive(Component)]
pub struct DragTarget;
#[derive(Resource, Default)]
pub struct DragDiagnostics {
    pub visible: bool,
    pub from: Option<usize>,
    pub count: u32,
    pub over: Option<usize>,
    pub origin: Vec2,
    pub target_ring: bool,
}
pub fn setup_drag(mut commands: Commands) {
    commands.init_resource::<DragDiagnostics>();
    commands
        .spawn((
            sc_client::bridge::WorldScoped,
            DragRoot,
            Visibility::Hidden,
            ZIndex(120),
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Px(160.),
                height: Val::Px(160.),
                ..default()
            },
        ))
        .with_children(|p| {
            p.spawn((
                DragIcon,
                Pickable::IGNORE,
                ImageNode::default(),
                Node {
                    width: Val::Px(160.),
                    height: Val::Px(160.),
                    ..placed(0., 0.)
                },
            ));
            p.spawn((
                DragName,
                Pickable::IGNORE,
                crate::ui::text("", 24.),
                TextLayout::justify(Justify::Center),
                TextColor(Color::WHITE),
                Node {
                    width: Val::Px(160.),
                    height: Val::Px(160.),
                    ..placed(0., 0.)
                },
            ));
            p.spawn((
                DragCount,
                Pickable::IGNORE,
                crate::ui::text("", 24.),
                bevy::text::LineHeight::Px(160.),
                TextColor(Color::WHITE),
                Node {
                    width: Val::Px(160.),
                    height: Val::Px(160.),
                    ..placed(0., 0.)
                },
            ));
        });
    commands
        .spawn((
            sc_client::bridge::WorldScoped,
            DragTarget,
            Visibility::Hidden,
            ZIndex(119),
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Px(160.),
                height: Val::Px(160.),
                ..default()
            },
        ))
        .with_child((crate::inventory_skin::Skin("drag-target"), Pickable::IGNORE));
}
type DragBox<'w, 's> = Single<
    'w,
    's,
    (&'static mut Visibility, &'static mut Node),
    (With<DragRoot>, Without<DragTarget>),
>;
type TargetBox<'w, 's> = Single<
    'w,
    's,
    (&'static mut Visibility, &'static mut Node),
    (With<DragTarget>, Without<DragRoot>),
>;
type SplitLabels<'w, 's> = Query<
    'w,
    's,
    (&'static SplitLabel, &'static mut Visibility),
    (Without<DragRoot>, Without<DragTarget>),
>;
#[derive(SystemParam)]
pub struct DragWidgets<'w, 's> {
    root: DragBox<'w, 's>,
    target: TargetBox<'w, 's>,
    image: Single<'w, 's, &'static mut ImageNode, With<DragIcon>>,
    name: Single<'w, 's, &'static mut Text, (With<DragName>, Without<DragCount>)>,
    count: Single<'w, 's, &'static mut Text, (With<DragCount>, Without<DragName>)>,
    highlights: Query<
        'w,
        's,
        (
            &'static CellHighlight,
            &'static mut BorderColor,
            &'static mut BackgroundColor,
        ),
    >,
    splits: SplitLabels<'w, 's>,
}
#[expect(
    clippy::too_many_arguments,
    reason = "Bevy UI resources and read-only dialog gating"
)]
pub fn drag_feedback(
    view: View,
    locale: Res<sc_i18n::i18n::I18n>,
    window: Single<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    cells: Query<(
        Entity,
        &Cell,
        &ComputedNode,
        &UiGlobalTransform,
        Option<&InheritedVisibility>,
    )>,
    mut widgets: DragWidgets,
    mut diagnostics: ResMut<DragDiagnostics>,
    stats_dialog: Option<Res<crate::vital_stats_ui::DialogState>>,
    editor: Option<Res<crate::edit_ui::State>>,
    panels: crate::ui::panel_motion::ActivePanel,
) {
    let View {
        game,
        icons,
        gesture,
        catalog,
    } = view;
    for (cell, mut border, mut fill) in &mut widgets.highlights {
        border.set_if_neq(BorderColor::all(if gesture.split == Some(cell.0) {
            Color::srgb_u8(255, 64, 0)
        } else if game.selected == cell.0 {
            Color::BLACK
        } else {
            Color::NONE
        }));
        fill.set_if_neq(BackgroundColor(if game.selected == cell.0 {
            Color::srgba(0., 0., 0., 80. / 255.)
        } else {
            Color::NONE
        }));
    }
    for (cell, mut visible) in &mut widgets.splits {
        visible.set_if_neq(if gesture.split == Some(cell.0) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    let press = gesture.pressed.as_ref().filter(|p| {
        p.dragging
            && !editor.as_ref().is_some_and(|v| v.blocks())
            && p.source.count > 0
            && (matches!(game.page, Page::Craft | Page::Stats)
                || (game.playing && crate::survival_hud::available(&game)))
            && !(game.page == Page::Stats && stats_dialog.as_ref().is_some_and(|d| d.open()))
    });
    let (root_visible, node) = &mut *widgets.root;
    root_visible.set_if_neq(if press.is_some() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    *diagnostics = DragDiagnostics::default();
    let Some(press) = press else {
        widgets.target.0.set_if_neq(Visibility::Hidden);
        return;
    };
    let cursor = gesture.cursor.clamp(
        Vec2::ZERO,
        Vec2::new(
            (window.width() - 1.).max(0.),
            (window.height() - 1.).max(0.),
        ),
    );
    // The pointer position is in logical window pixels. Absolute Node coordinates use
    // virtual root units, scaled by UiScale and DPI during layout.
    let ui_cursor = cursor / scale.0;
    node.reborrow()
        .map_unchanged(|node| &mut node.left)
        .set_if_neq(Val::Px(ui_cursor.x - 80.));
    node.reborrow()
        .map_unchanged(|node| &mut node.top)
        .set_if_neq(Val::Px(ui_cursor.y - 80.));
    let count = if press.single(gesture.split) {
        1
    } else {
        press.source.count
    };
    let name = locale.item_name(press.source.value, catalog.name(press.source.value));
    sc_i18n::native_fonts::set_text(&mut widgets.name, &name);
    let number = if game.inventory.creative {
        String::new()
    } else {
        count.to_string()
    };
    if widgets.count.0 != number {
        widgets.count.0 = number;
    }
    slot_icon(widgets.image.into_inner(), press.source, &icons, &catalog);
    let over = cells
        .iter()
        .find(|(entity, cell, node, transform, visible)| {
            panels.contains(*entity)
                && visible.is_none_or(|v| v.get())
                && game.slot_exists(cell.0)
                && node.contains_point(**transform, cursor * window.scale_factor())
        });
    // Original Draw uses process capacity >= 0. Every implemented inventory
    // returns a nonnegative processing capacity, including full/invalid targets.
    if let Some((_, _cell, node, transform, _)) = over {
        let center = transform.translation / (window.scale_factor() * scale.0);
        widgets.target.1.left = Val::Px(center.x - 80.);
        widgets.target.1.top = Val::Px(center.y - 80.);
        widgets.target.0.set_if_neq(Visibility::Inherited);
        let _ = node;
        diagnostics.target_ring = true;
    } else {
        widgets.target.0.set_if_neq(Visibility::Hidden);
    }
    diagnostics.visible = true;
    diagnostics.from = Some(press.from);
    diagnostics.count = count;
    diagnostics.over = over.map(|(_, cell, _, _, _)| cell.0);
    diagnostics.origin = ui_cursor - Vec2::splat(80.);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_sim::authority::{Config, Core};
    use sc_world::{catalog::Catalog, inventory::Inventory};
    use bevy::{
        input::{mouse::MouseButtonInput, touch::TouchInput},
        window::CursorMoved,
    };
    use std::time::Duration;

    #[test]
    #[ignore = "requires original imported block metadata"]
    fn batched_mouse_and_touch_drags_at_two_times_dpi_reach_authority() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("inventory.server.json");
        let mut core = Core::open(
            Config {
                natural_spawning: false,
                seed: 42,
                flat: true,
                survival: true,
                save: path.clone(),
                source: None,
            },
            Catalog::load(std::path::Path::new("assets")).unwrap(),
        )
        .unwrap();
        let (id, _) = core.join("UI regression".into(), None).unwrap();
        core.disconnect(id);
        core.local_owner = Some(id);
        let mut fixture_player = core.player(id).unwrap().saved();
        let inv = &mut fixture_player.view.inventory;
        inv.add_slot(0, 9, 5);
        inv.add_slot(2, 9, 39);
        core.put_player(fixture_player.view.id, fixture_player);
        let (host, io, resume, local_mods) = sc_server::server::start_local(core, None).unwrap();
        let (client, welcome) = Client::connect_local(
            host,
            io,
            Some(("Player".into(), false, String::new())),
            resume,
            local_mods,
        )
        .unwrap();
        let game = Session {
            allow_intro: false,
            page: Page::Craft,
            sound: false,
            ..Session::from_welcome(&welcome)
        };
        let mut app = App::new();
        app.insert_resource(game)
            .insert_resource(client)
            .insert_resource(Gesture::default())
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<sc_client::options::Options>()
            .insert_resource(Time::<()>::default())
            .add_message::<WindowEvent>()
            .add_systems(Update, (input, sc_client::client::send_input).chain());
        let mut window = Window::default();
        window.resolution.set_scale_factor_override(Some(2.));
        let window = app.world_mut().spawn((window, PrimaryWindow)).id();
        app.world_mut().spawn((
            Cell(1),
            ComputedNode {
                size: Vec2::splat(80.),
                ..default()
            },
            UiGlobalTransform::from_xy(400., 200.),
            InheritedVisibility::HIDDEN,
        ));
        for (slot, x) in [(0, 100.), (2, 200.), (3, 300.), (10, 400.)] {
            app.world_mut().spawn((
                Cell(slot),
                ComputedNode {
                    size: Vec2::splat(80.),
                    ..default()
                },
                UiGlobalTransform::from_xy(x * 2., 200.),
            ));
        }
        // All four native events arrive before a single frame, reproducing the observed lost drag.
        fn drag(app: &mut App, window: Entity, from: f32, to: f32, button: MouseButton) {
            send_events(
                app,
                [
                    WindowEvent::CursorMoved(CursorMoved {
                        window,
                        position: Vec2::new(from, 100.),
                        delta: None,
                    }),
                    WindowEvent::MouseButtonInput(MouseButtonInput {
                        window,
                        button,
                        state: ButtonState::Pressed,
                    }),
                    WindowEvent::CursorMoved(CursorMoved {
                        window,
                        position: Vec2::new(to, 100.),
                        delta: None,
                    }),
                    WindowEvent::MouseButtonInput(MouseButtonInput {
                        window,
                        button,
                        state: ButtonState::Released,
                    }),
                ],
            );
        }
        fn send_events(app: &mut App, events: impl IntoIterator<Item = WindowEvent>) {
            for event in events {
                app.world_mut().write_message(event);
            }
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_millis(40));
            app.update();
        }
        fn saved(
            path: &std::path::Path,
            id: u64,
            predicate: impl Fn(&Inventory) -> bool,
        ) -> Inventory {
            for _ in 0..100 {
                if let Ok(bytes) = std::fs::read(path)
                    && let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes)
                    && let Ok(inv) = serde_json::from_value::<Inventory>(
                        value["players"][id.to_string()]["view"]["inventory"].clone(),
                    )
                    && predicate(&inv)
                {
                    return inv;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("Native gesture did not reach authoritative saved slots");
        }

        drag(&mut app, window, 100., 200., MouseButton::Left);
        let inv = saved(&path, id, |v| v.slot(0).count == 4 && v.slot(2).count == 40);
        app.world_mut().resource_mut::<Session>().inventory = inv;
        drag(&mut app, window, 200., 300., MouseButton::Right);
        let inv = saved(&path, id, |v| v.slot(2).count == 39 && v.slot(3).count == 1);
        assert_eq!(inv.count(9), 44);
        app.world_mut().resource_mut::<Session>().inventory = inv;
        let touch = |id, phase, x| {
            WindowEvent::TouchInput(TouchInput {
                phase,
                position: Vec2::new(x, 100.),
                window,
                force: None,
                id,
            })
        };
        send_events(
            &mut app,
            [
                touch(1, TouchPhase::Started, 200.),
                touch(2, TouchPhase::Started, 300.),
                touch(2, TouchPhase::Ended, 300.),
                touch(1, TouchPhase::Ended, 400.),
            ],
        );
        let inv = saved(&path, id, |v| {
            v.slot(2).count == 0 && v.slot(10).count == 39
        });
        assert_eq!(inv.count(9), 44);
    }

    fn playing_app(survival: bool) -> (App, Entity) {
        let mut game = Session::from_welcome(&sc_client::client::Welcome::menu());
        game.started = true;
        game.resume();
        game.survival = survival;
        game.inventory = if survival {
            Inventory::default()
        } else {
            Inventory::creative()
        };
        game.inventory.add_slot(0, 9, 5);
        let mut client = Client::dormant();
        client.connected = true;
        let mut app = App::new();
        app.insert_resource(game)
            .insert_resource(client)
            .init_resource::<Gesture>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<bevy::input::mouse::AccumulatedMouseMotion>()
            .init_resource::<bevy::input::mouse::AccumulatedMouseScroll>()
            .insert_resource(sc_world::terrain::Terrain::new(42, true))
            .insert_resource(sc_world::throwable::Profiles::load().unwrap())
            .init_resource::<sc_client::options::Options>()
            .insert_resource(Time::<()>::default())
            .add_message::<WindowEvent>()
            .add_systems(Update, (input, crate::player_input::move_player).chain());
        let mut window = Window::default();
        window.resolution.set(800., 600.);
        let window = app.world_mut().spawn((window, PrimaryWindow)).id();
        app.world_mut()
            .spawn((sc_client::Player::default(), Transform::IDENTITY, GlobalTransform::IDENTITY));
        app.world_mut().spawn((
            Cell(0),
            ComputedNode {
                size: Vec2::splat(72.),
                ..default()
            },
            UiGlobalTransform::from_xy(100., 500.),
        ));
        (app, window)
    }

    fn step(app: &mut App, events: impl IntoIterator<Item = WindowEvent>) {
        for event in events {
            app.world_mut().write_message(event);
        }
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(20));
        app.update();
    }

    #[test]
    fn touch_hotbar_drag_out_drops_in_survival_and_creative_and_respects_multitouch_and_cancel() {
        for survival in [true, false] {
            let (mut app, window) = playing_app(survival);
            let touch = |id, phase, position| {
                WindowEvent::TouchInput(TouchInput {
                    phase,
                    position,
                    window,
                    force: None,
                    id,
                })
            };
            step(
                &mut app,
                [
                    touch(1, TouchPhase::Started, Vec2::new(100., 500.)),
                    touch(2, TouchPhase::Started, Vec2::new(300., 300.)),
                    touch(2, TouchPhase::Ended, Vec2::new(300., 300.)),
                    touch(1, TouchPhase::Moved, Vec2::new(100., 300.)),
                    touch(1, TouchPhase::Ended, Vec2::new(100., 300.)),
                ],
            );
            let pending = app.world().resource::<Client>().pending_intents();
            assert_eq!(pending.len(), 1);
            assert!(matches!(
                pending.back(),
                Some(Intent::WorldDrop {
                    inventory: sc_world::protocol::WorldDropSource::Bag,
                    slot: 0,
                    single: false,
                    ..
                })
            ));

            step(
                &mut app,
                [
                    touch(3, TouchPhase::Started, Vec2::new(100., 500.)),
                    touch(3, TouchPhase::Moved, Vec2::new(100., 300.)),
                    touch(3, TouchPhase::Canceled, Vec2::new(100., 300.)),
                ],
            );
            assert!(app.world().resource::<Gesture>().pressed.is_none());
            assert_eq!(app.world().resource::<Client>().pending_intents().len(), 1);
        }
    }

    #[test]
    fn alt_hold_splits_a_closed_hotbar_stack_and_next_click_moves_one() {
        for survival in [true, false] {
            let (mut app, window) = playing_app(survival);
            app.world_mut().spawn((
                Cell(1),
                ComputedNode { size: Vec2::splat(72.), ..default() },
                UiGlobalTransform::from_xy(172., 500.),
            ));
            let moved = |x| WindowEvent::CursorMoved(CursorMoved {
                window, position: Vec2::new(x, 500.), delta: None,
            });
            let button = |state| WindowEvent::MouseButtonInput(MouseButtonInput {
                window, button: MouseButton::Left, state,
            });
            let down = || button(ButtonState::Pressed);
            let up = || button(ButtonState::Released);

            // Holding a gameplay click over a slot must not start an inventory gesture.
            step(&mut app, [moved(100.), down()]);
            app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(550));
            step(&mut app, []);
            assert_eq!(app.world().resource::<Gesture>().split, None);
            step(&mut app, [up()]);

            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::AltLeft);
            step(&mut app, [moved(100.), down()]);
            assert_eq!(app.world().resource::<Gesture>().split, None);
            app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(550));
            step(&mut app, []);
            assert_eq!(app.world().resource::<Gesture>().split, Some(0));
            step(&mut app, [up()]);
            assert_eq!(app.world().resource::<Gesture>().split, Some(0));
            assert!(app.world().resource::<Client>().pending_intents().is_empty());

            step(&mut app, [moved(172.), down(), up()]);
            let pending = app.world().resource::<Client>().pending_intents();
            assert_eq!(pending.len(), 1);
            assert!(matches!(pending.back(),
                Some(Intent::InventoryMove { from: 0, to: 1, single: true, split: true, .. })
                | Some(Intent::CreativeMove { from: 0, to: 1, single: true, split: true, .. })
            ));
            step(&mut app, [moved(100.), down(), up()]);
            assert_eq!(app.world().resource::<Gesture>().split, None);
            assert_eq!(app.world().resource::<Client>().pending_intents().len(), 1);
        }
    }

    #[test]
    fn alt_mouse_hotbar_drag_out_and_early_alt_release() {
        let (mut app, window) = playing_app(true);
        let moved = |position| {
            WindowEvent::CursorMoved(CursorMoved {
                window,
                position,
                delta: None,
            })
        };
        let button = |btn, state| {
            WindowEvent::MouseButtonInput(MouseButtonInput {
                window,
                button: btn,
                state,
            })
        };
        let alt = |state| {
            WindowEvent::KeyboardInput(bevy::input::keyboard::KeyboardInput {
                key_code: KeyCode::AltLeft,
                logical_key: bevy::input::keyboard::Key::Alt,
                state,
                text: None,
                repeat: false,
                window,
            })
        };
        let mut expected = 0usize;

        // Without Alt, mouse drag on closed hotbar is ignored.
        step(
            &mut app,
            [
                moved(Vec2::new(100., 500.)),
                button(MouseButton::Left, ButtonState::Pressed),
                moved(Vec2::new(100., 300.)),
                button(MouseButton::Left, ButtonState::Released),
            ],
        );
        assert_eq!(app.world().resource::<Client>().pending_intents().len(), expected);

        // With Alt, left/right drag drop stack/single; right click does not quick-transfer;
        // a second mouse button press mid-drag does not clobber the active drag.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::AltLeft);
        for (btn, other, expect_single) in [
            (MouseButton::Left, MouseButton::Right, false),
            (MouseButton::Right, MouseButton::Left, true),
        ] {
            step(
                &mut app,
                [
                    moved(Vec2::new(100., 500.)),
                    button(btn, ButtonState::Pressed),
                    button(other, ButtonState::Pressed),
                    moved(Vec2::new(100., 300.)),
                    button(btn, ButtonState::Released),
                ],
            );
            expected += 1;
            let pending = app.world().resource::<Client>().pending_intents();
            assert_eq!(pending.len(), expected);
            assert!(matches!(
                pending.back(),
                Some(Intent::WorldDrop {
                    inventory: sc_world::protocol::WorldDropSource::Bag,
                    slot: 0,
                    single,
                    ..
                }) if *single == expect_single
            ));
        }
        step(
            &mut app,
            [
                moved(Vec2::new(100., 500.)),
                button(MouseButton::Right, ButtonState::Pressed),
                button(MouseButton::Right, ButtonState::Released),
            ],
        );
        assert_eq!(app.world().resource::<Client>().pending_intents().len(), expected);

        // Same-frame press before Alt release starts drag; releasing Alt early suppresses
        // digging and release-frame camera jump, then completes the drop cleanly.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::AltLeft);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        step(
            &mut app,
            [
                alt(ButtonState::Pressed),
                moved(Vec2::new(100., 500.)),
                button(MouseButton::Left, ButtonState::Pressed),
                alt(ButtonState::Released),
            ],
        );
        assert!(app.world().resource::<Gesture>().mouse_active());
        assert!(!app.world().resource::<Client>().input.dig);

        let before_yaw = app.world().resource::<Client>().input.yaw;
        app.world_mut()
            .resource_mut::<bevy::input::mouse::AccumulatedMouseMotion>()
            .delta = Vec2::new(40., 0.);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        step(
            &mut app,
            [
                moved(Vec2::new(100., 300.)),
                button(MouseButton::Left, ButtonState::Released),
            ],
        );
        expected += 1;
        assert!(app.world().resource::<Gesture>().mouse_active());
        assert_eq!(app.world().resource::<Client>().input.yaw, before_yaw);
        assert!(!app.world().resource::<Client>().input.dig);
        assert_eq!(app.world().resource::<Client>().pending_intents().len(), expected);

        // Next frame resumes normal gameplay control.
        step(&mut app, []);
        assert!(!app.world().resource::<Gesture>().mouse_active());
    }
}
