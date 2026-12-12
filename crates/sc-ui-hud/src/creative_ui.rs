//! Creative inventory UI: 614x382 panel, 8x4 grid, categories and pages.
use sc_client::{
    Page,
    Session,
    client::Client,
};
use sc_world::protocol::Intent;
use bevy::{
    input::mouse::AccumulatedMouseScroll,
    prelude::*,
    ui_widgets::{Activate, Button},
    window::PrimaryWindow,
};
#[derive(Component)]
pub struct Panel;
#[derive(Component)]
pub struct Grid;
#[derive(Component)]
pub struct CategoryLabel;
#[derive(Component)]
pub struct PageLabel;
#[derive(Component, Clone, Copy)]
enum Action {
    Category(i8),
    Page(i8),
    Choose,
    Select(usize),
}
#[derive(Resource, Default)]
pub struct CategoryDialog {
    pub open: bool,
}
#[derive(Component)]
pub struct Dialog;
#[derive(Component)]
pub struct CategoryList;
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
fn button(p: &mut ChildSpawnerCommands, text: &str, width: f32, action: Action) {
    p.spawn((
        Button,
        action,
        Node {
            width: Val::Px(width),
            height: Val::Px(60.),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(Val::Px(2.)),
            ..default()
        },
        BackgroundColor(Color::srgb(0.18, 0.19, 0.18)),
        BorderColor::all(Color::srgb(0.5, 0.52, 0.47)),
    ))
    .with_children(|p| {
        if matches!(action, Action::Choose) {
            p.spawn((CategoryLabel, label(text, 24.)));
        } else {
            p.spawn(label(text, 24.));
        }
    })
    .observe(activate);
}
type InventoryRoots = Or<(With<Panel>, With<Dialog>)>;

pub fn mount(
    mut commands: Commands,
    game: Res<Session>,
    roots: Query<(Entity, &crate::ui::panel_motion::Motion), InventoryRoots>,
) {
    if game.world_ui_page() != Page::Craft || !game.creative_inventory() {
        if roots
            .iter()
            .all(|(_, motion)| !motion.open && motion.progress() == 0.)
        {
            for (entity, _) in &roots {
                commands.entity(entity).despawn();
            }
        }
        return;
    }
    if !roots.is_empty() {
        return;
    }
    let root = crate::ui::inventory_panel_root();
    commands
        .spawn((
            Panel,
            crate::ui::panel_motion::Motion::opening(),
            Visibility::Hidden,
            crate::ui::INVENTORY_PANEL,
            Pickable::IGNORE,
            root.clone(),
        ))
        .with_children(|p| {
            p.spawn(Node {
                width: Val::Px(614.),
                height: Val::Px(382.),
                ..default()
            })
            .with_children(|p| {
                p.spawn((
                    crate::inventory_skin::Skin("inventory-panel"),
                    Pickable::IGNORE,
                ));
                p.spawn(Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(8.),
                    top: Val::Px(5.),
                    width: Val::Px(598.),
                    height: Val::Px(60.),
                    ..default()
                })
                .with_children(|p| {
                    button(p, "<", 56., Action::Category(-1));
                    button(p, ">", 56., Action::Category(1));
                    button(p, "Terrain", 240., Action::Choose);
                    p.spawn((
                        PageLabel,
                        label("1/1", 18.),
                        Node {
                            width: Val::Px(134.),
                            height: Val::Px(60.),
                            align_self: AlignSelf::Center,
                            padding: UiRect::top(Val::Px(18.)),
                            ..default()
                        },
                        TextLayout::justify(Justify::Center),
                    ));
                    button(p, "^", 56., Action::Page(-1));
                    button(p, "v", 56., Action::Page(1));
                });
                p.spawn((
                    Grid,
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(19.),
                        top: Val::Px(69.),
                        width: Val::Px(576.),
                        height: Val::Px(288.),
                        flex_wrap: FlexWrap::Wrap,
                        ..default()
                    },
                ))
                .with_children(|p| {
                    for i in 0..32 {
                        crate::inventory_ui::cell(p, 64 + i, 72.);
                    }
                });
            });
        });
    commands
        .spawn((
            Dialog,
            crate::ui::panel_motion::Motion::dialog(),
            Visibility::Hidden,
            ZIndex(45),
            root,
        ))
        .with_children(|p| {
            p.spawn((
                CategoryList,
                ScrollPosition::default(),
                Node {
                    width: Val::Px(400.),
                    height: Val::Px(504.),
                    overflow: Overflow::scroll_y(),
                    flex_direction: FlexDirection::Column,
                    ..default()
                },
                BackgroundColor(Color::srgb(0.18, 0.19, 0.18)),
            ))
            .with_children(|p| {
                for (i, name) in sc_world::creative::catalog().categories.iter().enumerate() {
                    p.spawn((
                        Button,
                        Action::Select(i),
                        Node {
                            height: Val::Px(56.),
                            min_height: Val::Px(56.),
                            width: Val::Percent(100.),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.18, 0.19, 0.18)),
                    ))
                    .with_children(|p| {
                        p.spawn((label(name, 24.), TextColor(category_color(name))));
                    })
                    .observe(activate);
                }
            });
        });
}
fn category_color(name: &str) -> Color {
    match name {
        "Minerals" => Color::srgb_u8(128, 128, 128),
        "Electrics" => Color::srgb_u8(128, 140, 255),
        "Plants" => Color::srgb_u8(64, 160, 64),
        "Weapons" => Color::srgb_u8(255, 128, 112),
        _ => Color::WHITE,
    }
}
fn page(client: &mut Client, category: usize, value: usize) {
    client.queue(Intent::CreativePage {
        category: category as u16,
        page: value as u16,
    });
}
fn activate(
    event: On<Activate>,
    actions: Query<&Action>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    mut dialog: ResMut<CategoryDialog>,
    voltage: Option<Res<crate::voltage_ui::State>>,
) {
    if voltage.as_ref().is_some_and(|v| v.blocks()) {
        return;
    }
    if game.page != Page::Craft || !game.creative_inventory() {
        return;
    }
    let Ok(action) = actions.get(event.entity) else {
        return;
    };
    match *action {
        Action::Choose => dialog.open = !dialog.open,
        Action::Select(i) if dialog.open => {
            page(&mut client, i, 0);
            dialog.open = false;
        }
        Action::Category(delta) if !dialog.open => {
            let i = (game.inventory.category as i32 + delta as i32)
                .clamp(0, sc_world::creative::catalog().categories.len() as i32 - 1)
                as usize;
            page(&mut client, i, 0);
        }
        Action::Page(delta) if !dialog.open => {
            let i = (game.inventory.page as i32 + delta as i32).max(0) as usize;
            page(&mut client, game.inventory.category, i);
        }
        _ => {}
    }
}
#[allow(clippy::too_many_arguments)] // Bevy system parameters.
pub fn update(
    game: Res<Session>,
    mut panel: Single<&mut crate::ui::panel_motion::Motion, (With<Panel>, Without<Dialog>)>,
    mut modal: Single<&mut crate::ui::panel_motion::Motion, (With<Dialog>, Without<Panel>)>,
    mut dialog: ResMut<CategoryDialog>,
    mut categories: Query<&mut Text, (With<CategoryLabel>, Without<PageLabel>)>,
    mut pages: Query<&mut Text, (With<PageLabel>, Without<CategoryLabel>)>,
) {
    panel.open = game.world_ui_page() == Page::Craft && game.creative_inventory();
    modal.open = panel.open && dialog.open;
    if !panel.open {
        dialog.open = false;
        return;
    }
    let data = sc_world::creative::catalog();
    for mut t in &mut categories {
        t.0 = data
            .categories
            .get(game.inventory.category)
            .cloned()
            .unwrap_or_default();
    }
    let n = sc_world::creative::pages(game.inventory.category);
    for mut t in &mut pages {
        t.0 = if n > 0 {
            format!("{}/{}", game.inventory.page + 1, n)
        } else {
            String::new()
        };
    }
}
#[allow(clippy::too_many_arguments)] // Bevy system parameters.
pub fn input(
    game: Res<Session>,
    keys: Res<ButtonInput<KeyCode>>,
    scroll: Res<AccumulatedMouseScroll>,
    window: Single<&Window, With<PrimaryWindow>>,
    grid: Single<(&ComputedNode, &UiGlobalTransform), With<Grid>>,
    dialog: Res<CategoryDialog>,
    mut list: Single<&mut ScrollPosition, With<CategoryList>>,
    mut client: ResMut<Client>,
    voltage: Option<Res<crate::voltage_ui::State>>,
) {
    if voltage.as_ref().is_some_and(|v| v.blocks()) {
        return;
    }
    if game.page != Page::Craft || !game.creative_inventory() {
        return;
    }
    if dialog.open {
        list.0.y = (list.0.y - scroll.delta.y * 56.).clamp(
            0.,
            (sc_world::creative::catalog().categories.len() as f32 * 56. - 504.).max(0.),
        );
        return;
    }
    let delta = i32::from(keys.just_pressed(KeyCode::ArrowRight))
        - i32::from(keys.just_pressed(KeyCode::ArrowLeft));
    if delta != 0 {
        page(
            &mut client,
            (game.inventory.category as i32 + delta)
                .clamp(0, sc_world::creative::catalog().categories.len() as i32 - 1)
                as usize,
            0,
        );
    }
    if scroll.delta.y != 0.
        && window
            .cursor_position()
            .is_some_and(|p| grid.0.contains_point(*grid.1, p * window.scale_factor()))
    {
        page(
            &mut client,
            game.inventory.category,
            (game.inventory.page as i32 - scroll.delta.y as i32).max(0) as usize,
        );
    }
}
