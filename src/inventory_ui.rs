//! Inventory presentation sends observed-slot intents. It never edits the client replica.
use crate::{Page, Session, client::Client, inventory::Slot, protocol::Intent};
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
pub struct CellImage(usize);
#[derive(Component)]
pub struct CellText(usize);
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
    cursor: Vec2,
    pressed: Option<Press>,
    split: Option<usize>,
    context: Option<crate::protocol::BenchTarget>,
    shift: u8,
    creative_context: Option<(usize, usize)>,
}
fn label(text: &str, size: f32) -> impl Bundle {
    (
        Text::new(text),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        Pickable::IGNORE,
    )
}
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
            p.spawn((
                Node {
                    width: Val::Px(layout.panel[0]),
                    height: Val::Px(layout.panel[1]),

                    ..default()
                },
                BackgroundColor(Color::srgb_u8(108, 103, 92)),
                Outline {
                    width: Val::Px(3.),
                    offset: Val::Px(-3.),
                    color: Color::srgb(0.42, 0.44, 0.40),
                },
            ))
            .with_children(|p| {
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
                        label("...", 24.),
                        TextLayout::justify(Justify::Center),
                        TextColor(Color::srgba(0., 0., 0., 0.25)),
                        Node {
                            width: Val::Px(72.),
                            height: Val::Px(72.),
                            padding: UiRect::top(Val::Px(22.)),
                            ..placed(0., 0.)
                        },
                    ));
                });
            });
            p.spawn(Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(12.),
                column_gap: Val::Px(2.),
                ..default()
            })
            .with_children(|p| {
                for i in 0..10 {
                    cell(p, i, 46.);
                }
            });
            p.spawn((
                Info,
                label("", 16.),
                Node {
                    position_type: PositionType::Absolute,
                    bottom: Val::Px(70.),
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
pub fn crafting_labels(
    game: Res<Session>,
    mut titles: Query<(&mut Text, &mut Node), TitleFilter>,
    mut outputs: Query<(&CraftOutput, &mut Node), OutputFilter>,
    mut inputs: Query<(&CraftInput, &mut Node), InputFilter>,
    mut message: Query<&mut Text, (With<Info>, Without<CraftTitle>)>,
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
        title.0 = layout.title.clone();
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
        text.0 = if game.bench.furnace {
            game.furnace.message.clone()
        } else {
            game.crafting.message.clone()
        }
        .unwrap_or_default();
    }
}

pub fn cell(p: &mut ChildSpawnerCommands, i: usize, size: f32) {
    p.spawn((
        Cell(i),
        Node {
            width: Val::Px(size),
            height: Val::Px(size),
            border: UiRect::all(Val::Px(2.)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::NONE),
        BorderColor::all(Color::srgb(0.5, 0.52, 0.47)),
    ))
    .with_children(|p| {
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
            label("", size / 3.),
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(2.),
                bottom: Val::Px(1.),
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
    window: Single<&Window, With<PrimaryWindow>>,
    cells: Query<(&Cell, &ComputedNode, &UiGlobalTransform)>,
    time: Res<Time>,
    mut game: ResMut<Session>,
    mut client: ResMut<Client>,
    mut gesture: ResMut<Gesture>,
    dialog: Option<Res<crate::creative_ui::CategoryDialog>>,
) {
    if dialog.as_ref().is_some_and(|d| d.open) {
        events.clear();
        gesture.pressed = None;
        gesture.split = None;
        return;
    }
    let creative_context = game
        .creative_inventory()
        .then_some((game.inventory.category, game.inventory.page));
    if gesture.context != game.bench.target || gesture.creative_context != creative_context {
        gesture.pressed = None;
        gesture.split = None;
        gesture.context = game.bench.target.clone();
        gesture.creative_context = creative_context;
    }
    let valid: [bool; 96] = std::array::from_fn(|i| game.slot_exists(i));
    let hit = |point: Vec2| {
        cells
            .iter()
            .find(|(cell, node, transform)| {
                valid.get(cell.0).copied().unwrap_or(false)
                    && node.contains_point(**transform, point * window.scale_factor())
            })
            .map(|(cell, _, _)| cell.0)
    };
    for event in events.read() {
        if let WindowEvent::CursorMoved(event) = event {
            gesture.cursor = event.position;
        }
        if game.page != Page::Craft {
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
                    && cursor.distance(press.point) > 10.
                {
                    press.dragging = true;
                }
            }
            WindowEvent::MouseButtonInput(event)
                if matches!(event.button, MouseButton::Left | MouseButton::Right) =>
            {
                if event.state == ButtonState::Pressed {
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
                        continue;
                    };
                    if press.dragging {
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
                        } else if to < 10 {
                            game.selected = to;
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
    if let Some(from) = split {
        gesture.split = Some(from);
    }
    if gesture
        .split
        .is_some_and(|i| game.inventory_slot(i).count == 0)
    {
        gesture.split = None;
    }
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
    mut counts: Query<(&CellText, &mut Text)>,
    mut bars: Query<(&HealthBar, &mut Node), Without<Cell>>,
) {
    let View {
        game,
        icons,
        gesture,
        catalog,
    } = view;
    **panel = if game.page == Page::Craft && !game.creative_inventory() && !game.clothing_open {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    if game.page != Page::Craft {
        return;
    }
    for (cell, mut border, mut node) in &mut cells {
        node.display = if game.slot_exists(cell.0)
            || (game.creative_inventory() && (64..96).contains(&cell.0))
        {
            Display::Flex
        } else {
            Display::None
        };
        *border = BorderColor::all(
            if (crate::clothing::FIRST..crate::clothing::FIRST + 4).contains(&cell.0) {
                Color::NONE
            } else if gesture.split == Some(cell.0) {
                Color::srgb(1., 0.72, 0.12)
            } else if cell.0 == game.selected {
                Color::WHITE
            } else {
                Color::srgb(0.5, 0.52, 0.47)
            },
        );
    }
    for (cell, mut image) in &mut images {
        let slot = game.inventory_slot(cell.0);
        let value = (slot.count > 0).then_some(slot.value);
        image.color = value.map_or(Color::NONE, |v| catalog.icon_tint(v));
        if let Some(value) = value {
            if let Some(icon) = icons.image(value) {
                image.color = Color::WHITE;
                image.image = icon.clone();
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
        let n = game.inventory_slot(cell.0).count;
        text.0 =
            if n > 1 && !(game.inventory.creative && (cell.0 < 26 || game.creative_inventory())) {
                n.to_string()
            } else {
                String::new()
            };
    }
    for (cell, mut node) in &mut bars {
        let s = game.inventory_slot(cell.0);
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
            life: None,
            clothing_open: false,
            crafting: Default::default(),
            furnace: Default::default(),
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
