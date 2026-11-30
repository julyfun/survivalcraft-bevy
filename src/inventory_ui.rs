//! Inventory presentation sends observed-slot intents. It never edits the client replica.
#[cfg(test)]
#[path = "stats_inventory_tests.rs"]
mod stats_inventory_tests;
#[cfg(test)]
#[path = "ui_feedback_tests.rs"]
mod ui_feedback_tests;
use crate::{
    Page, Session, bitmap_ui::BitmapText, client::Client, inventory::Slot, protocol::Intent,
};
use bevy::{
    ecs::system::SystemParam,
    input::ButtonState,
    prelude::*,
    window::{PrimaryWindow, WindowEvent},
};

#[derive(Component)]
pub struct Panel;
#[derive(Component)]
pub struct Cell(pub usize);
#[derive(Component)]
pub struct CellImage(pub(crate) usize);
#[derive(Component)]
pub struct CellText(pub usize);
#[derive(Component)]
pub struct HealthBar(pub usize);
#[derive(Component)]
pub struct Info;
#[derive(Clone)]
struct Press {
    from: usize,
    source: Slot,
    bench: Option<crate::protocol::BenchTarget>,
    point: Vec2,
    since: f64,
    button: MouseButton,
    dragging: bool,
    held: bool,
}
#[derive(Resource, Default)]
pub struct Gesture {
    clothing_context: bool,
    page: Option<Page>,
    cursor: Vec2,
    pressed: Option<Press>,
    split: Option<usize>,
    context: Option<crate::protocol::BenchTarget>,
    shift: u8,
    creative_context: Option<(usize, usize)>,
    weapon_context: Option<crate::weapon_editor::Binding>,
}
fn label(text: &str, size: f32) -> impl Bundle {
    (
        BitmapText::new(text, if size >= 20. { 24 } else { 12 }),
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
pub fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let layout = crate::crafting_ui::layout(2);
    let arrows: Vec<_> = crate::crafting_ui::layouts()
        .iter()
        .map(|v| (v.size, images.add(crate::crafting_ui::arrow(v))))
        .collect();
    commands.init_resource::<Gesture>();
    commands
        .spawn((
            Panel,
            Visibility::Hidden,
            ZIndex(11),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.025, 0.02, 0.55)),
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
                    for (size, image) in &arrows {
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
                        crate::i18n::Localized("ui-inventory-title"),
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
                            BitmapText::centered("...", 24),
                            TextColor(Color::srgba(0., 0., 0., 0.25)),
                            Node {
                                width: Val::Px(72.),
                                height: Val::Px(72.),

                                ..placed(0., 0.)
                            },
                        ));
                    });
                });
            p.spawn(Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(0.),
                ..default()
            })
            .with_children(|p| {
                for i in 0..10 {
                    cell(p, i, 72.);
                }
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
fn queue_move(game: &Session, client: &mut Client, intent: Intent) {
    if let Intent::ContainerMove {
        bench,
        from,
        to,
        source,
        target,
        single,
        split,
    } = intent
    {
        if game.clothing_open
            && (from as usize >= crate::clothing::FIRST || to as usize >= crate::clothing::FIRST)
        {
            client.queue(Intent::ClothingMove {
                from,
                to,
                source,
                target,
                single,
                split,
            });
            return;
        }
        if game.creative_inventory() {
            if let (Some(from), Some(to)) = (
                game.creative_slot(from as usize),
                game.creative_slot(to as usize),
            ) {
                client.queue(Intent::CreativeMove {
                    from: from as u16,
                    to: to as u16,
                    source,
                    target,
                    single,
                    split,
                });
            }
            return;
        }
        if from < 26 && to < 26 {
            client.queue(Intent::InventoryMove {
                from,
                to,
                source,
                target,
                single,
                split,
            });
        } else if game.bench.position.is_none() || bench.is_some() {
            client.queue(Intent::ContainerMove {
                bench,
                from,
                to,
                source,
                target,
                single,
                split,
            });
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
    locale: Res<crate::i18n::I18n>,
    mut titles: Query<(&mut BitmapText, &mut Node), TitleFilter>,
    mut outputs: Query<(&CraftOutput, &mut Node), OutputFilter>,
    mut inputs: Query<(&CraftInput, &mut Node), InputFilter>,
    mut message: Query<&mut BitmapText, (With<Info>, Without<CraftTitle>)>,
    mut arrows: Query<(&CraftArrow, &mut Visibility)>,
    mut remains_labels: Query<&mut TextColor, With<Ellipsis>>,
) {
    let size = if game.bench.furnace {
        4
    } else {
        game.crafting.size
    };
    let layout = crate::crafting_ui::layout(size);
    for (mut title, mut node) in &mut titles {
        let value = locale.text(match size {
            4 => "ui-furnace-title",
            3 => "ui-crafting-table",
            _ => "ui-crafting-hand",
        });
        if title.value != value {
            title.value = value;
        }
        node.left = Val::Px(layout.title_position[0]);
        node.top = Val::Px(layout.title_position[1]);
    }
    for (input, mut node) in &mut inputs {
        node.left = Val::Px(layout.grid[0] + 72. * (input.0 % 3) as f32);
        node.top = Val::Px(layout.grid[1] + 72. * (input.0 / 3) as f32);
    }
    for (slot, mut node) in &mut outputs {
        let p = if slot.0 {
            layout.remains
        } else {
            layout.result
        };
        node.left = Val::Px(p[0]);
        node.top = Val::Px(p[1]);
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
        if text.value != next {
            text.value = next;
        }
    }
}

pub fn cell(p: &mut ChildSpawnerCommands, i: usize, size: f32) {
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
            crate::i18n::Localized("ui-inventory-split"),
            BitmapText {
                scale: size / 72.,
                ..BitmapText::new("Split", 12)
            },
            TextColor(Color::srgb_u8(255, 64, 0)),
            Pickable::IGNORE,
            Visibility::Hidden,
            placed(2. * size / 72., 0.),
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
            CellText(i),
            BitmapText {
                scale: size / 72.,
                ..BitmapText::new("", 24)
            },
            TextColor(Color::WHITE),
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(6. * size / 72.),
                bottom: Val::Px(2. * size / 72.),
                ..default()
            },
        ));
        p.spawn((
            HealthBar(i),
            Pickable::IGNORE,
            BackgroundColor(Color::srgb(0.25, 0.85, 0.2)),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(2.),
                bottom: Val::Px(1.),
                height: Val::Px(3.),
                ..default()
            },
        ));
    });
}
// Read the ordered native event stream: the generic pointer backend folds all cursor moves
// into one frame position, which otherwise turns a fast press/move/release into a click at its end.
// Geometry comes from Bevy's computed layout, so resizing and DPI changes remain supported.
#[allow(clippy::too_many_arguments)] // Bevy system parameters.
pub fn input(
    mut events: MessageReader<WindowEvent>,
    mut commands: Commands,
    assets: Option<Res<AssetServer>>,
    window: Single<&Window, With<PrimaryWindow>>,
    cells: Query<(
        &Cell,
        &ComputedNode,
        &UiGlobalTransform,
        Option<&InheritedVisibility>,
    )>,
    time: Res<Time>,
    mut game: ResMut<Session>,
    mut client: ResMut<Client>,
    mut gesture: ResMut<Gesture>,
    dialog: Option<Res<crate::creative_ui::CategoryDialog>>,
    stats_dialog: Option<Res<crate::vital_stats_ui::DialogState>>,
    voltage: Option<Res<crate::voltage_ui::State>>,
    ui_scale: Option<Res<UiScale>>,
    cameras: Query<&GlobalTransform, With<crate::Player>>,
    processing_cells: Query<
        (&ComputedNode, &UiGlobalTransform),
        With<crate::weapon_ui::ProcessingOnly>,
    >,
) {
    // ComponentGui clears the split source when the modal panel changes;
    // ordinary help dialogs clear input while retaining that source.
    if gesture.page != Some(game.page) {
        gesture.pressed = None;
        gesture.split = None;
        gesture.shift = 0;
        gesture.page = Some(game.page);
    }
    if gesture.weapon_context != game.weapon_edit {
        gesture.pressed = None;
        gesture.split = None;
        gesture.weapon_context = game.weapon_edit;
    }
    if voltage.as_ref().is_some_and(|v| v.blocks())
        || (game.page == Page::Stats && stats_dialog.as_ref().is_some_and(|d| d.open()))
    {
        for event in events.read() {
            if let WindowEvent::CursorMoved(event) = event {
                gesture.cursor = event.position;
            }
        }
        gesture.pressed = None;
        gesture.shift = 0;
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
            crate::player::sound(&mut commands, assets, "imported/Audio/UI/ButtonClick.wav");
        }
    };
    let creative_context = game
        .creative_inventory()
        .then_some((game.inventory.category, game.inventory.page));
    if gesture.context != game.bench.target
        || gesture.creative_context != creative_context
        || gesture.clothing_context != game.clothing_open
    {
        gesture.pressed = None;
        gesture.split = None;
        gesture.context = game.bench.target.clone();
        gesture.creative_context = creative_context;
        gesture.clothing_context = game.clothing_open;
    }
    let valid: [bool; 96] = std::array::from_fn(|i| game.slot_exists(i));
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
            .find(|(cell, node, transform, visible)| {
                visible.is_none_or(|v| v.get())
                    && valid.get(cell.0).copied().unwrap_or(false)
                    && node.contains_point(**transform, point * window.scale_factor())
            })
            .map(|(cell, _, _, _)| cell.0)
    };
    for event in events.read() {
        if let WindowEvent::CursorMoved(event) = event {
            gesture.cursor = event.position;
        }
        if !matches!(game.page, Page::Craft | Page::Stats) {
            gesture.pressed = None;
            gesture.split = None;
            continue;
        }
        match event {
            WindowEvent::KeyboardInput(event)
                if matches!(event.key_code, KeyCode::ShiftLeft | KeyCode::ShiftRight) =>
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
            }
            WindowEvent::CursorMoved(_) => {
                let cursor = gesture.cursor;
                if let Some(press) = gesture.pressed.as_mut()
                    && cursor.distance(press.point)
                        > 10. * ui_scale.as_ref().map_or(1., |scale| scale.0)
                {
                    press.dragging = true;
                }
            }
            WindowEvent::MouseButtonInput(event)
                if matches!(event.button, MouseButton::Left | MouseButton::Right) =>
            {
                if event.state == ButtonState::Pressed {
                    if processing_only(gesture.cursor) {
                        gesture.pressed = None;
                        continue;
                    }
                    gesture.pressed = hit(gesture.cursor).map(|from| Press {
                        from,
                        source: game.inventory_slot(from),
                        bench: game.bench.target.clone(),
                        point: gesture.cursor,
                        since: time.elapsed_secs_f64(),
                        button: event.button,
                        dragging: false,
                        held: false,
                    });
                } else if let Some(press) = gesture.pressed.take()
                    && event.button == press.button
                {
                    if press.bench != game.bench.target {
                        continue;
                    }
                    let Some(to) = hit(gesture.cursor) else {
                        if press.dragging
                            && press.source.count > 0
                            && let Some((inventory, slot)) = game.world_drop_source(press.from)
                            && let Ok(camera) = cameras.single()
                            && window.physical_width() > 0
                            && window.physical_height() > 0
                        {
                            let viewport = Vec2::new(
                                window.physical_width() as f32,
                                window.physical_height() as f32,
                            );
                            let point = (gesture.cursor * window.scale_factor())
                                .clamp(Vec2::ZERO, viewport - Vec2::ONE);
                            let direction = crate::perspective::ray(
                                camera.translation().to_array(),
                                camera.forward().to_array(),
                                camera.up().to_array(),
                                viewport.to_array(),
                                point.to_array(),
                                1.,
                            );
                            client.queue(Intent::WorldDrop {
                                inventory,
                                slot,
                                expected: press.source,
                                single: press.button == MouseButton::Right
                                    || gesture.split == Some(press.from),
                                direction,
                            });
                        }
                        continue;
                    };
                    if press.dragging {
                        if processing_only(gesture.cursor)
                            && crate::item_processing::replacement(
                                game.inventory_slot(to),
                                press.source.value,
                            )
                            .is_none()
                        {
                            continue;
                        }
                        if press.from != to && press.source.count > 0 {
                            queue_move(
                                &game,
                                &mut client,
                                Intent::ContainerMove {
                                    bench: game.bench.target.clone(),
                                    from: press.from as u8,
                                    to: to as u8,
                                    source: press.source,
                                    target: game.inventory_slot(to),
                                    single: press.button == MouseButton::Right
                                        || gesture.split == Some(press.from),
                                    split: false,
                                },
                            );
                        }
                    } else if !press.held && press.from == to {
                        if (event.button == MouseButton::Right || gesture.shift != 0)
                            && press.source.count > 0
                        {
                            if let Some(target) = game.acquire_other_slot(press.from) {
                                queue_move(
                                    &game,
                                    &mut client,
                                    Intent::ContainerMove {
                                        bench: game.bench.target.clone(),
                                        from: press.from as u8,
                                        to: target as u8,
                                        source: press.source,
                                        target: game.inventory_slot(target),
                                        single: false,
                                        split: true,
                                    },
                                );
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
                            queue_move(
                                &game,
                                &mut client,
                                Intent::ContainerMove {
                                    bench: game.bench.target.clone(),
                                    from: from as u8,
                                    to: to as u8,
                                    source: game.inventory_slot(from),
                                    target: game.inventory_slot(to),
                                    single: true,
                                    split: true,
                                },
                            );
                        } else if to < 10 && game.selected != to {
                            game.selected = to;
                            click();
                        }
                    }
                }
            }
            WindowEvent::WindowFocused(e) if !e.focused => {
                gesture.pressed = None;
                gesture.shift = 0;
            }
            _ => {}
        }
    }
    let split = gesture
        .pressed
        .as_mut()
        .filter(|p| !p.dragging && p.source.count > 0 && time.elapsed_secs_f64() - p.since > 0.5)
        .map(|p| {
            p.held = true;
            p.from
        });
    if let Some(from) = split
        && gesture.split != Some(from)
    {
        gesture.split = Some(from);
        click();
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
    if !game.inventory.creative
        && let Some(press) = gesture
            .pressed
            .as_ref()
            .filter(|p| p.dragging && p.from == index && p.source.count > 0)
    {
        slot.count = if press.button == MouseButton::Right || gesture.split == Some(index) {
            slot.count.saturating_sub(1)
        } else {
            0
        };
    }
    slot
}
#[derive(SystemParam)]
pub struct View<'w> {
    game: Res<'w, Session>,
    icons: Res<'w, crate::item_models::Icons>,
    gesture: Res<'w, Gesture>,
    catalog: Res<'w, crate::catalog::Catalog>,
}
pub fn display(
    view: View,
    mut panel: Single<&mut Visibility, With<Panel>>,
    mut cells: Query<(&Cell, &mut BorderColor, &mut Node), Without<HealthBar>>,
    mut images: Query<(&CellImage, &mut ImageNode)>,
    mut counts: Query<(&CellText, &mut BitmapText)>,
    mut bars: Query<(&HealthBar, &mut Node), Without<Cell>>,
) {
    let View {
        game,
        icons,
        gesture,
        catalog,
    } = view;
    **panel = if game.page == Page::Craft
        && !game.creative_inventory()
        && !game.clothing_open
        && game.weapon_edit.is_none()
        && !game.bench.chest
    {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for (cell, mut border, mut node) in &mut cells {
        node.display = if game.slot_exists(cell.0)
            || (game.creative_inventory() && (64..96).contains(&cell.0))
        {
            Display::Flex
        } else {
            Display::None
        };
        *border = BorderColor::all(Color::NONE);
    }
    for (cell, mut image) in &mut images {
        let slot = visible_slot(&game, &gesture, cell.0);
        let value = (slot.count > 0).then_some(slot.value);
        image.color = value.map_or(Color::NONE, |v| catalog.icon_tint(v));
        if let Some(value) = value {
            if let Some(icon) = icons.image(value) {
                image.color = Color::WHITE;
                image.image = icon.clone();
                image.texture_atlas = None;
            } else if crate::draw_models::model(value).is_some() {
                // A canonical 3D icon is still being rendered. Never flash a
                // different flat block texture into a newly populated slot.
                image.color = Color::NONE;
                image.texture_atlas = None;
            } else {
                image.image = icons.blocks.clone();
                image.texture_atlas = Some(TextureAtlas {
                    layout: icons.layout.clone(),
                    index: catalog.icon_slot(value) as usize,
                });
            }
        }
    }
    for (cell, mut text) in &mut counts {
        let n = visible_slot(&game, &gesture, cell.0).count;
        let next =
            if n > 1 && !(game.inventory.creative && (cell.0 < 26 || game.creative_inventory())) {
                n.to_string()
            } else {
                String::new()
            };
        if text.value != next {
            text.value = next;
        }
    }
    for (cell, mut node) in &mut bars {
        let s = visible_slot(&game, &gesture, cell.0);
        let p = crate::item_damage::properties(s.value);
        node.display = if game.survival && s.count > 0 && p.durability > 0 {
            Display::Flex
        } else {
            Display::None
        };
        node.width = Val::Percent(if p.durability > 0 {
            90. * (1. - crate::item_damage::get(s.value) as f32 / p.durability as f32).clamp(0., 1.)
        } else {
            0.
        });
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
                BitmapText {
                    anchor: Vec2::new(0.5, 0.),
                    autosize: false,
                    ..BitmapText::new("", 24)
                },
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
                BitmapText {
                    anchor: Vec2::new(0., 0.5),
                    autosize: false,
                    ..BitmapText::new("", 24)
                },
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
    name: Single<'w, 's, &'static mut BitmapText, (With<DragName>, Without<DragCount>)>,
    count: Single<'w, 's, &'static mut BitmapText, (With<DragCount>, Without<DragName>)>,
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
    locale: Res<crate::i18n::I18n>,
    window: Single<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    cells: Query<(
        &Cell,
        &ComputedNode,
        &UiGlobalTransform,
        Option<&InheritedVisibility>,
    )>,
    mut widgets: DragWidgets,
    mut diagnostics: ResMut<DragDiagnostics>,
    stats_dialog: Option<Res<crate::vital_stats_ui::DialogState>>,
    voltage: Option<Res<crate::voltage_ui::State>>,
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
            && !voltage.as_ref().is_some_and(|v| v.blocks())
            && p.source.count > 0
            && matches!(game.page, Page::Craft | Page::Stats)
            && !(game.page == Page::Stats && stats_dialog.as_ref().is_some_and(|d| d.open()))
    });
    let (root_visible, node) = &mut *widgets.root;
    **root_visible = if press.is_some() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    *widgets.target.0 = Visibility::Hidden;
    *diagnostics = DragDiagnostics::default();
    let Some(press) = press else { return };
    let cursor = gesture.cursor.clamp(
        Vec2::ZERO,
        Vec2::new(
            (window.width() - 1.).max(0.),
            (window.height() - 1.).max(0.),
        ),
    );
    // CursorMoved is in logical window pixels. Absolute Node coordinates use
    // virtual root units, scaled by UiScale and DPI during layout.
    let ui_cursor = cursor / scale.0;
    node.left = Val::Px(ui_cursor.x - 80.);
    node.top = Val::Px(ui_cursor.y - 80.);
    let count = if press.button == MouseButton::Right || gesture.split == Some(press.from) {
        1
    } else {
        press.source.count
    };
    let name = locale.item_name(press.source.value, catalog.name(press.source.value));
    if widgets.name.value != name {
        widgets.name.value = name;
    }
    let number = if game.inventory.creative {
        String::new()
    } else {
        count.to_string()
    };
    if widgets.count.value != number {
        widgets.count.value = number;
    }
    let image = &mut *widgets.image;
    image.color = Color::WHITE;
    if let Some(icon) = icons.image(press.source.value) {
        image.image = icon.clone();
        image.texture_atlas = None;
    } else {
        image.image = icons.blocks.clone();
        image.color = catalog.icon_tint(press.source.value);
        image.texture_atlas = Some(TextureAtlas {
            layout: icons.layout.clone(),
            index: catalog.icon_slot(press.source.value) as usize,
        });
    }
    let over = cells.iter().find(|(cell, node, transform, visible)| {
        visible.is_none_or(|v| v.get())
            && game.slot_exists(cell.0)
            && node.contains_point(**transform, cursor * window.scale_factor())
    });
    // Original Draw uses process capacity >= 0. Every implemented inventory
    // returns a nonnegative processing capacity, including full/invalid targets.
    if let Some((_cell, node, transform, _)) = over {
        let center = transform.translation / (window.scale_factor() * scale.0);
        widgets.target.1.left = Val::Px(center.x - 80.);
        widgets.target.1.top = Val::Px(center.y - 80.);
        *widgets.target.0 = Visibility::Inherited;
        let _ = node;
        diagnostics.target_ring = true;
    }
    diagnostics.visible = true;
    diagnostics.from = Some(press.from);
    diagnostics.count = count;
    diagnostics.over = over.map(|(cell, _, _, _)| cell.0);
    diagnostics.origin = ui_cursor - Vec2::splat(80.);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        authority::{Config, Core},
        catalog::Catalog,
        craft::Bench,
        inventory::Inventory,
    };
    use bevy::{input::mouse::MouseButtonInput, window::CursorMoved};
    use std::time::Duration;

    #[test]
    #[ignore = "requires original imported block metadata"]
    fn batched_native_drag_at_two_times_dpi_reaches_authority() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("inventory.server.json");
        let mut core = Core::open(
            Config {
                natural_spawning: false,
                seed: 42,
                flat: true,
                survival: true,
                save: path.clone(),
                legacy: None,
                source: None,
            },
            Catalog::load(std::path::Path::new("assets")).unwrap(),
        )
        .unwrap();
        let (id, _) = core.join("UI regression".into(), None).unwrap();
        core.disconnect(id);
        core.local_owner = Some(id);
        let inv = &mut core.players.get_mut(&id).unwrap().view.inventory;
        inv.add_slot(0, 9, 5);
        inv.add_slot(2, 9, 39);
        let (client, welcome) = Client::local(core, None).unwrap();
        let game = Session {
            stats: None,
            rules: Default::default(),
            lightning: None,
            game_time: 0.,
            weather: Default::default(),
            environment: Default::default(),
            survival: true,
            inventory: welcome.you.inventory,
            bench: Bench::default(),
            personal_crafting: Default::default(),
            clothes: Default::default(),
            vitals: Default::default(),
            metabolism: None,
            sickness: None,
            sleep: None,
            life: None,
            clothing_open: false,
            weapon_edit: None,
            crafting: Default::default(),
            furnace: Default::default(),
            chest: Default::default(),
            health: 1.,
            food: 1.,
            air: 1.,
            intro: None,
            allow_intro: false,
            mining: None,
            poking: 0.,
            dig_time: 0.,
            playing: false,
            started: true,
            just_entered: false,
            page: Page::Craft,
            selected: 0,
            elapsed: 0.,
            save_now: false,
            sensitivity: 1.,
            sound: false,
            notice: String::new(),
        };
        let mut app = App::new();
        app.insert_resource(game)
            .insert_resource(client)
            .insert_resource(Gesture::default())
            .insert_resource(Time::<()>::default())
            .add_message::<WindowEvent>()
            .add_systems(Update, (input, crate::client::send_input).chain());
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
        for (slot, x) in [(0, 100.), (2, 200.), (3, 300.)] {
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
            for event in [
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
            ] {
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
    }
}
