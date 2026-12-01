use crate::i18n::{I18n, Localized};
use crate::{Page, Session};
use bevy::{
    picking::hover::Hovered,
    prelude::*,
    ui_widgets::{Activate, Button},
};
use fluent_bundle::FluentArgs;
#[cfg(test)]
#[path = "frontend_tests.rs"]
mod frontend_tests;

#[derive(Component)]
pub struct Menu;
#[derive(Component)]
pub struct PauseMenu;
#[derive(Component)]
pub struct Hud;
#[derive(Component)]
pub struct Crosshair;
#[derive(Component)]
pub struct MenuText;
#[derive(Component)]
pub struct ItemName;
#[derive(Component)]
pub struct LeaveButton;
#[derive(Component, Clone, Copy)]
pub enum Action {
    Play,
    Resume,
    Leave,
    Content,
    Settings,
    Help,
    More,
}

#[derive(Resource, Default)]
pub struct PauseState {
    more: bool,
}
#[derive(Component)]
pub struct MoreOptions;
fn pause_button(p: &mut ChildSpawnerCommands, title: &'static str, action: Action) {
    let mut b = p.spawn((
        Button,
        Hovered::default(),
        action,
        Node {
            width: Val::Px(160.),
            height: Val::Px(60.),
            flex_shrink: 0.,
            margin: UiRect::horizontal(Val::Px(8.)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
    ));
    if matches!(action, Action::Leave) {
        b.insert(LeaveButton);
    }
    b.with_child((
        crate::inventory_skin::Skin("pause-button"),
        Pickable::IGNORE,
    ));
    if matches!(action, Action::More) {
        b.with_child(label("...", 32.));
    } else {
        b.with_child((label("", 32.), Localized(title)));
    }
    b.observe(activate);
}

fn label(value: &str, size: f32) -> impl Bundle {
    (
        Text::new(value),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        Pickable::IGNORE,
    )
}

fn gap(p: &mut ChildSpawnerCommands) {
    p.spawn(Node {
        flex_grow: 1.,
        flex_basis: Val::Px(0.),
        ..default()
    });
}
fn menu_button(p: &mut ChildSpawnerCommands, title: &'static str, action: Action) {
    let mut button = p.spawn((
        Button,
        Hovered::default(),
        action,
        Node {
            width: Val::Px(310.),
            height: Val::Px(60.),
            flex_shrink: 0.,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border: UiRect::all(Val::Px(2.)),
            ..default()
        },
        BorderColor::all(Color::srgb_u8(125, 128, 125)),
        BackgroundColor(Color::srgb_u8(42, 43, 42)),
    ));
    if matches!(action, Action::Leave) {
        button.insert(LeaveButton);
    }
    button
        .with_child((label("", 24.), Localized(title)))
        .observe(activate);
}
fn menu_info(p: &mut ChildSpawnerCommands) {
    p.spawn((
        MenuText,
        label("", 18.),
        TextLayout::justify(Justify::Center),
        Node {
            max_width: Val::Percent(90.),
            margin: UiRect::top(Val::Px(10.)),
            ..default()
        },
    ));
}

/// Read-only world duration from the authoritative clock, independent of the
/// session-local clock and creative changes to the sun's clock offset.
pub(crate) fn pause_info(game: &Session, locale: &I18n) -> String {
    let mut args = FluentArgs::new();
    args.set("days", format!("{:.1}", (game.elapsed / 1200.).max(0.)));
    let days = locale.format("ui-pause-days", Some(&args));
    if game.notice.is_empty() {
        days
    } else {
        format!("{days}\n{}", game.notice)
    }
}

pub fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    commands.init_resource::<PauseState>();
    let root = Node {
        width: Val::Percent(100.),
        height: Val::Percent(100.),
        position_type: PositionType::Absolute,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        flex_direction: FlexDirection::Column,
        ..default()
    };
    // MainMenuScreen: four equal flexible gaps, 800x100 logo and 310x60 buttons.
    // This root belongs only to the disconnected front door, never to pause.
    commands
        .spawn((root.clone(), Menu, GlobalZIndex(50)))
        .with_children(|p| {
            p.spawn((
                Node {
                    width: Val::Percent(100.),
                    height: Val::Percent(100.),
                    position_type: PositionType::Absolute,
                    ..default()
                },
                ImageNode {
                    image: assets.load("imported/Textures/Gui/Panorama.png"),
                    image_mode: NodeImageMode::Stretch,
                    ..default()
                },
                Pickable::IGNORE,
            ));
            gap(p);
            p.spawn(Node {
                align_items: AlignItems::Center,
                flex_direction: FlexDirection::Column,
                ..default()
            })
            .with_children(|p| {
                p.spawn((
                    Node {
                        width: Val::Px(800.),
                        max_width: Val::Percent(94.),
                        height: Val::Px(100.),
                        margin: UiRect::bottom(Val::Px(5.)),
                        ..default()
                    },
                    ImageNode::new(assets.load("imported/Textures/Gui/Logo.png")),
                    Pickable::IGNORE,
                ));
                p.spawn((
                    label("Version 2.4.40.8", 17.),
                    TextColor(Color::srgb_u8(64, 192, 64)),
                ));
            });
            gap(p);
            // Reserve the source MOTD slot without inventing network announcements.
            p.spawn(Node {
                height: Val::Px(60.),
                flex_shrink: 0.,
                ..default()
            });
            gap(p);
            for row in [
                [
                    ("ui-menu-play", Action::Play),
                    ("ui-menu-content", Action::Content),
                ],
                [
                    ("ui-menu-settings", Action::Settings),
                    ("ui-menu-help", Action::Help),
                ],
            ] {
                p.spawn(Node {
                    justify_content: JustifyContent::Center,
                    column_gap: Val::Px(20.),
                    margin: UiRect::vertical(Val::Px(4.)),
                    ..default()
                })
                .with_children(|p| {
                    for (title, action) in row {
                        menu_button(p, title, action);
                    }
                });
            }
            gap(p);
            p.spawn((
                label("", 16.),
                Localized("ui-home-credit"),
                TextColor(Color::srgb_u8(64, 192, 64)),
                Node {
                    margin: UiRect::vertical(Val::Px(4.)),
                    ..default()
                },
            ));
            menu_info(p);
        });
    // GameMenuDialog: information area, 10px gap, then three horizontal buttons.
    commands
        .spawn((root.clone(), Menu, PauseMenu, GlobalZIndex(50)))
        .with_children(|p| {
            p.spawn(Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(10.),
                max_width: Val::Percent(94.),
                ..default()
            })
            .with_children(|p| {
                p.spawn(Node {
                    width: Val::Px(528.),
                    min_height: Val::Px(80.),
                    padding: UiRect::axes(Val::Px(10.), Val::Px(5.)),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..default()
                })
                .with_children(|p| {
                    p.spawn((crate::inventory_skin::Skin("pause-info"), Pickable::IGNORE));
                    menu_info(p);
                });
                p.spawn(Node {
                    justify_content: JustifyContent::Center,
                    ..default()
                })
                .with_children(|p| {
                    pause_button(p, "ui-menu-resume", Action::Resume);
                    pause_button(p, "ui-world-leave", Action::Leave);
                    pause_button(p, "", Action::More);
                });
                p.spawn((
                    MoreOptions,
                    Node {
                        justify_content: JustifyContent::Center,
                        display: Display::None,
                        ..default()
                    },
                ))
                .with_children(|p| {
                    pause_button(p, "ui-menu-settings", Action::Settings);
                    pause_button(p, "ui-menu-help", Action::Help);
                });
            });
        });
    commands
        .spawn((root, Hud, Visibility::Hidden))
        .with_children(|p| {
            p.spawn((Crosshair, label("+", 22.)));
            p.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    bottom: Val::Px(114.),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.04, 0.05, 0.04, 0.72)),
                ItemName,
                label("", 17.),
            ));
            p.spawn(Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(0.),
                ..default()
            })
            .with_children(|p| {
                for i in 0..10 {
                    crate::inventory_ui::cell(p, i, 72.);
                }
            });
        });
}

pub fn buttons(mut buttons: Query<(&Hovered, &mut BackgroundColor), Changed<Hovered>>) {
    for (hovered, mut bg) in &mut buttons {
        bg.0 = if hovered.get() {
            Color::srgb(0.34, 0.36, 0.34)
        } else {
            Color::srgb(0.18, 0.19, 0.18)
        };
    }
}
fn activate(
    event: On<Activate>,
    actions: Query<&Action>,
    mut pause: Option<ResMut<PauseState>>,
    mut game: ResMut<Session>,
    client: Res<crate::client::Client>,
    mut browser: ResMut<crate::world_menu::Browser>,
    voltage: Option<Res<crate::voltage_ui::State>>,
) {
    if voltage.as_ref().is_some_and(|v| v.blocks()) {
        return;
    }
    if game.playing {
        return;
    }
    let Ok(action) = actions.get(event.entity) else {
        return;
    };
    if !matches!(action, Action::More)
        && let Some(pause) = pause.as_mut()
    {
        pause.more = false;
    }
    match action {
        Action::More => {
            if let Some(pause) = pause.as_mut() {
                pause.more = !pause.more;
            }
        }
        Action::Resume if client.connected && game.started => game.resume(),
        Action::Play if !game.started => {
            browser.error.clear();
            game.page = Page::Worlds;
            browser.request = Some(crate::world_menu::Request::Refresh);
        }
        Action::Leave => {
            if game.started {
                browser.request = Some(crate::world_menu::Request::QuitToHome);
            }
        }
        Action::Help => game.page = Page::Help,
        Action::Content => game.page = Page::Content,
        Action::Settings => game.page = Page::Settings,
        _ => {}
    }
}
type MenuVisibility<'w, 's> =
    Query<'w, 's, (&'static mut Visibility, Has<PauseMenu>), (With<Menu>, Without<Hud>)>;
#[allow(clippy::too_many_arguments)] // Bevy system parameters.
pub fn refresh(
    game: Res<Session>,
    locale: Res<I18n>,
    cat: Res<crate::catalog::Catalog>,
    mut menus: MenuVisibility,
    mut hud: Query<&mut Visibility, (With<Hud>, Without<Menu>)>,
    mut info: Query<&mut Text, (With<MenuText>, Without<ItemName>)>,
    mut selected: Query<&mut Text, (With<ItemName>, Without<MenuText>)>,
    mut leave: Query<&mut Node, (With<LeaveButton>, Without<MoreOptions>)>,
    mut options: Query<&mut Node, (With<MoreOptions>, Without<LeaveButton>)>,
    pause: Option<Res<PauseState>>,
) {
    for mut node in &mut options {
        node.display = if pause.as_ref().is_some_and(|p| p.more) {
            Display::Flex
        } else {
            Display::None
        };
    }
    for mut node in &mut leave {
        node.display = if game.started {
            Display::Flex
        } else {
            Display::None
        };
    }
    for (mut v, pause) in &mut menus {
        *v = if pause != game.started
            || game.playing
            || matches!(
                game.page,
                Page::Craft
                    | Page::Settings
                    | Page::Stats
                    | Page::Debug
                    | Page::Worlds
                    | Page::NewWorld
                    | Page::Properties
                    | Page::WorldOptions
                    | Page::Loading
            ) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
    for mut v in &mut hud {
        *v = if game.playing
            && game.health > 0.
            && game.intro.is_none()
            && !game.sleep.as_ref().is_some_and(|s| s.factor > 0.)
        {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    for mut t in &mut info {
        let s = match game.page {
            Page::Home => game.notice.clone(),
            Page::Pause => pause_info(&game, &locale),
            Page::Craft | Page::Stats | Page::Debug => String::new(),
            Page::Worlds
            | Page::NewWorld
            | Page::Properties
            | Page::WorldOptions
            | Page::Loading => String::new(),
            Page::Help => locale.text("ui-controls-help"),
            Page::Content => {
                let mut args = FluentArgs::new();
                args.set("blocks", cat.blocks.len());
                args.set("recipes", cat.recipes.len());
                locale.format("ui-content-count", Some(&args))
            }
            Page::Settings => {
                let mut args = FluentArgs::new();
                args.set("sensitivity", format!("{:.1}", game.sensitivity));
                args.set(
                    "sound",
                    locale.text(if game.sound {
                        "ui-sound-on"
                    } else {
                        "ui-sound-off"
                    }),
                );
                args.set("language", locale.text("ui-language-name"));
                locale.format("ui-settings", Some(&args))
            }
        };
        if t.0 != s {
            t.0 = s;
        }
    }
    for mut t in &mut selected {
        let held = game.held().map_or_else(
            || locale.text("ui-empty-hand"),
            |v| locale.item_name(v, cat.name(v)),
        );
        let label = if game.survival {
            let held = if game.held().is_some() {
                let mut args = FluentArgs::new();
                args.set("item", held);
                args.set("count", game.inventory.slot(game.selected).count);
                locale.format("ui-held-count", Some(&args))
            } else {
                held
            };
            let mut args = FluentArgs::new();
            args.set("health", format!("{:.0}", game.health * 100.));
            args.set("food", format!("{:.0}", game.food * 100.));
            args.set("held", held);
            locale.format("ui-health-food-held", Some(&args))
        } else {
            held
        };
        if t.0 != label {
            t.0 = label;
        }
    }
}

/// Consume only menu navigation before the gameplay Escape handler runs.
pub fn navigation(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut game: ResMut<Session>,
    client: Res<crate::client::Client>,
    mut exit: MessageWriter<AppExit>,
    pause: Option<ResMut<PauseState>>,
) {
    if game.playing || !keys.just_pressed(KeyCode::Escape) {
        return;
    }
    if game.page == Page::Pause
        && let Some(mut pause) = pause
        && pause.more
    {
        pause.more = false;
        keys.clear_just_pressed(KeyCode::Escape);
        return;
    }
    match game.page {
        Page::Content | Page::Settings | Page::Help => {
            game.page = if game.started {
                Page::Pause
            } else {
                Page::Home
            }
        }
        Page::Pause if client.connected => game.resume(),
        Page::Home if !game.started => {
            exit.write(AppExit::Success);
        }
        _ => return,
    }
    keys.clear_just_pressed(KeyCode::Escape);
}
