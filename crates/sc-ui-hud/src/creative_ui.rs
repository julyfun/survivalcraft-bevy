//! Creative inventory UI: 614x382 panel, 8x4 grid, categories and pages.
use crate::ui::{
    frontend,
    panel_motion::{Backdrop, Motion},
};
use sc_client::{
    Page,
    Session,
    client::Client,
};
use sc_i18n::i18n::Localized;
use sc_world::protocol::Intent;
use bevy::{
    input::mouse::{AccumulatedMouseScroll, MouseScrollUnit},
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
    Close,
    Select(usize),
}
#[derive(Resource, Default)]
pub struct CategoryDialog {
    pub open: bool,
}
#[derive(Component)]
pub struct Dialog;
#[derive(Component)]
pub struct DialogRoot;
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
fn arrow_button(
    p: &mut ChildSpawnerCommands,
    assets: &AssetServer,
    rect: Rect,
    action: Action,
) {
    p.spawn((
        Button,
        action,
        frontend::button(56., 60., frontend::ButtonStyle::Neutral),
    ))
    .with_child(frontend::arrow(assets, rect))
    .observe(activate);
}
type InventoryRoots = Or<(With<Panel>, With<DialogRoot>)>;
type InventoryMotions = Or<(With<Panel>, With<Dialog>)>;

pub fn mount(
    mut commands: Commands,
    assets: Res<AssetServer>,
    game: Res<Session>,
    roots: Query<Entity, InventoryRoots>,
    motions: Query<&Motion, InventoryMotions>,
) {
    if game.world_ui_page() != Page::Craft || !game.creative_inventory() {
        if motions
            .iter()
            .all(|motion| !motion.open && motion.progress() == 0.)
        {
            for entity in &roots {
                commands.entity(entity).despawn();
            }
        }
        return;
    }
    if !roots.is_empty() {
        return;
    }
    commands
        .spawn((
            Panel,
            Motion::opening(),
            Visibility::Hidden,
            crate::ui::INVENTORY_PANEL,
            Pickable::IGNORE,
            crate::ui::inventory_panel_root(),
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
                    arrow_button(p, &assets, frontend::ARROW_LEFT, Action::Category(-1));
                    arrow_button(p, &assets, frontend::ARROW_RIGHT, Action::Category(1));
                    p.spawn((
                        Button,
                        Action::Choose,
                        frontend::button(240., 60., frontend::ButtonStyle::Neutral),
                    ))
                    .with_child((
                        CategoryLabel,
                        label("Terrain", 24.),
                        crate::ui::text_effects::TextOutline,
                        TextLayout::no_wrap(),
                        TextColor(Color::srgb_u8(255, 250, 235)),
                    ))
                    .observe(activate);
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
                    arrow_button(p, &assets, frontend::ARROW_UP, Action::Page(-1));
                    arrow_button(p, &assets, frontend::ARROW_DOWN, Action::Page(1));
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
        .spawn((DialogRoot, ZIndex(45), frontend::screen(), Pickable::IGNORE))
        .with_children(|p| {
            let root = p.target_entity();
            let dialog = frontend::list_dialog(
                p,
                (Text::new(""), Localized("ui-creative-select-category")),
                420.,
                460.,
                |p| {
                    for (i, name) in sc_world::creative::catalog().categories.iter().enumerate() {
                        p.spawn((
                            Button,
                            Action::Select(i),
                            Node {
                                height: Val::Px(56.),
                                min_height: Val::Px(56.),
                                width: Val::Percent(100.),
                                flex_shrink: 0.,
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            BackgroundColor(Color::NONE),
                        ))
                        .with_children(|p| {
                            p.spawn((label(name, 24.), TextColor(category_color(name))));
                        })
                        .observe(activate);
                    }
                },
            );
            let mut commands = p.commands();
            commands
                .entity(dialog.root)
                .remove::<GlobalZIndex>()
                .insert((Dialog, Motion::dialog(), Visibility::Hidden));
            commands.entity(dialog.scroll).insert(CategoryList);
            commands
                .entity(dialog.backdrop)
                .insert((
                    Backdrop(dialog.root),
                    Visibility::Hidden,
                    Button,
                    Action::Close,
                ))
                .observe(activate);
            commands
                .entity(root)
                .insert_children(0, &[dialog.backdrop]);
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
#[expect(clippy::too_many_arguments, reason = "creative controls, modal and UI audio")]
fn activate(
    event: On<Activate>,
    actions: Query<&Action>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    mut dialog: ResMut<CategoryDialog>,
    voltage: Option<Res<crate::voltage_ui::State>>,
    mut commands: Commands,
    assets: Res<AssetServer>,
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
    let clicked = match *action {
        Action::Choose => {
            dialog.open = !dialog.open;
            true
        }
        Action::Close if dialog.open => {
            dialog.open = false;
            false
        }
        Action::Select(i) if dialog.open => {
            page(&mut client, i, 0);
            dialog.open = false;
            true
        }
        Action::Category(delta) if !dialog.open => {
            let i = (game.inventory.category as i32 + delta as i32)
                .clamp(0, sc_world::creative::catalog().categories.len() as i32 - 1)
                as usize;
            page(&mut client, i, 0);
            true
        }
        Action::Page(delta) if !dialog.open => {
            let i = (game.inventory.page as i32 + delta as i32).max(0) as usize;
            page(&mut client, game.inventory.category, i);
            true
        }
        _ => false,
    };
    if clicked && game.sound {
        frontend::click(&mut commands, &assets);
    }
}
#[allow(clippy::too_many_arguments)] // Bevy system parameters.
pub fn update(
    game: Res<Session>,
    mut panel: Single<&mut Motion, (With<Panel>, Without<Dialog>)>,
    mut modal: Single<&mut Motion, (With<Dialog>, Without<Panel>)>,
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
    list: Single<(&ComputedNode, &mut ScrollPosition), With<CategoryList>>,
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
        let (computed, mut position) = list.into_inner();
        let max_scroll = ((computed.content_size().y - computed.size().y)
            * computed.inverse_scale_factor())
        .max(0.);
        let step = match scroll.unit {
            MouseScrollUnit::Line => scroll.delta.y * 56.,
            MouseScrollUnit::Pixel => scroll.delta.y,
        };
        position.0.y = (position.0.y - step).clamp(0., max_scroll);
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

#[cfg(test)]
mod tests {
    use super::*;
    use sc_client::client::Welcome;
    use sc_world::world_rules::Mode;

    #[test]
    fn creative_panel_uses_bevelled_buttons_atlas_arrows_and_list_dialog() {
        let mut game = Session::from_welcome(&Welcome::menu());
        game.started = true;
        game.page = Page::Craft;
        game.rules.mode = Mode::Creative;
        game.survival = false;
        game.inventory.creative = true;
        let mut client = Client::dormant();
        client.connected = true;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<AudioSource>()
            .insert_resource(game)
            .insert_resource(client)
            .init_resource::<CategoryDialog>()
            .add_systems(Update, mount);
        app.update();

        let world = app.world_mut();
        assert_eq!(
            world
                .query::<&frontend::ButtonStyle>()
                .iter(world)
                .filter(|style| **style == frontend::ButtonStyle::Neutral)
                .count(),
            5
        );
        let arrow_rects: Vec<Rect> = world
            .query::<&ImageNode>()
            .iter(world)
            .filter_map(|img| img.rect)
            .collect();
        for rect in [
            frontend::ARROW_LEFT,
            frontend::ARROW_RIGHT,
            frontend::ARROW_UP,
            frontend::ARROW_DOWN,
        ] {
            assert!(arrow_rects.contains(&rect));
        }
        assert_eq!(
            world.query::<&frontend::AutoScrollbar>().iter(world).count(),
            1
        );
        assert_eq!(world.query::<&CategoryList>().iter(world).count(), 1);
        assert_eq!(world.query::<&GlobalZIndex>().iter(world).count(), 0);

        let dialog_root = world
            .query_filtered::<Entity, With<DialogRoot>>()
            .single(world)
            .unwrap();
        let dialog = world
            .query_filtered::<Entity, With<Dialog>>()
            .single(world)
            .unwrap();
        let backdrop = world
            .query_filtered::<Entity, With<Backdrop>>()
            .single(world)
            .unwrap();
        assert_eq!(world.get::<Pickable>(dialog_root), Some(&Pickable::IGNORE));
        assert!(world.get::<Motion>(dialog_root).is_none());
        assert_eq!(
            &**world.get::<Children>(dialog_root).unwrap(),
            &[backdrop, dialog]
        );

        let choose = world
            .query::<(Entity, &Action)>()
            .iter(world)
            .find_map(|(e, a)| matches!(a, Action::Choose).then_some(e))
            .unwrap();
        let close = world
            .query::<(Entity, &Action)>()
            .iter(world)
            .find_map(|(e, a)| matches!(a, Action::Close).then_some(e))
            .unwrap();
        world.trigger(Activate { entity: choose });
        assert!(world.resource::<CategoryDialog>().open);
        world.trigger(Activate { entity: close });
        assert!(!world.resource::<CategoryDialog>().open);
    }
}
