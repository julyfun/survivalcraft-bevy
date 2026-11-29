use crate::i18n::{I18n, Localized};
use crate::{Page, Session};
use bevy::{
    picking::hover::Hovered,
    prelude::*,
    ui_widgets::{Activate, Button},
};
use fluent_bundle::FluentArgs;

#[derive(Component)]
pub struct Menu;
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
    Leave,
    Content,
    Settings,
    Help,
}

fn label(value: &str, size: f32) -> impl Bundle {
    (
        Text::new(value),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(Color::WHITE),
    )
}

pub fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    let root = Node {
        width: Val::Percent(100.),
        height: Val::Percent(100.),
        position_type: PositionType::Absolute,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        flex_direction: FlexDirection::Column,
        ..default()
    };
    commands.spawn((root.clone(), Menu)).with_children(|p| {
        p.spawn((
            Node {
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                position_type: PositionType::Absolute,
                ..default()
            },
            ImageNode {
                image: assets.load("imported/Textures/Gui/Panorama.png"),
                // Bevy 0.20 Auto preserves image aspect; the menu fills the window.
                image_mode: NodeImageMode::Stretch,
                ..default()
            },
        ));
        p.spawn((
            Node {
                width: Val::Percent(76.),
                max_width: Val::Px(800.),
                aspect_ratio: Some(8.),
                margin: UiRect::bottom(Val::Px(8.)),
                ..default()
            },
            ImageNode::new(assets.load("imported/Textures/Gui/Logo.png")),
        ));
        p.spawn((
            Text::new("2.4.40.8  /  Bevy 0.20.1"),
            TextFont {
                font_size: FontSize::Px(17.),
                ..default()
            },
            TextColor(Color::srgb(0.45, 0.85, 0.4)),
        ));
        p.spawn((Node {
            height: Val::Percent(11.),
            ..default()
        },));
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
                width: Val::Percent(72.),
                max_width: Val::Px(640.),
                justify_content: JustifyContent::Center,
                column_gap: Val::Px(18.),
                margin: UiRect::vertical(Val::Px(4.)),
                ..default()
            })
            .with_children(|p| {
                for (title, action) in row {
                    p.spawn((
                        Button,
                        Hovered::default(),
                        action,
                        Node {
                            width: Val::Percent(47.),
                            height: Val::Px(49.),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            border: UiRect::all(Val::Px(2.)),
                            ..default()
                        },
                        BorderColor::all(Color::srgb(0.55, 0.56, 0.55)),
                        BackgroundColor(Color::srgba(0.18, 0.19, 0.18, 0.96)),
                    ))
                    .with_child((label("", 25.), Localized(title)))
                    .observe(activate);
                }
            });
        }
        p.spawn((
            Button,
            Action::Leave,
            LeaveButton,
            Node {
                height: Val::Px(45.),
                padding: UiRect::horizontal(Val::Px(20.)),
                ..default()
            },
        ))
        .with_child((label("", 20.), Localized("ui-world-leave")))
        .observe(activate);
        p.spawn((
            MenuText,
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(18.),
                ..default()
            },
            TextLayout::justify(Justify::Center),
            Node {
                max_width: Val::Percent(85.),
                margin: UiRect::top(Val::Px(18.)),
                ..default()
            },
        ));
    });
    commands
        .spawn((root, Hud, Visibility::Hidden))
        .with_children(|p| {
            p.spawn((Crosshair, label("+", 22.)));
            p.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    bottom: Val::Px(78.),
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
    match action {
        Action::Play if client.connected => game.resume(),
        Action::Play => {
            game.page = Page::Worlds;
            browser.request = Some(crate::world_menu::Request::Refresh);
        }
        Action::Leave => {
            if game.started {
                browser.request = Some(crate::world_menu::Request::Leave);
            }
        }
        Action::Help => game.page = Page::Help,
        Action::Content => game.page = Page::Content,
        Action::Settings => game.page = Page::Settings,
    }
}
#[allow(clippy::too_many_arguments)] // Bevy system parameters.
pub fn refresh(
    game: Res<Session>,
    locale: Res<I18n>,
    cat: Res<crate::catalog::Catalog>,
    mut menus: Query<&mut Visibility, (With<Menu>, Without<Hud>)>,
    mut hud: Query<&mut Visibility, (With<Hud>, Without<Menu>)>,
    mut info: Query<&mut Text, (With<MenuText>, Without<ItemName>)>,
    mut selected: Query<&mut Text, (With<ItemName>, Without<MenuText>)>,
    mut leave: Query<&mut Node, With<LeaveButton>>,
) {
    for mut node in &mut leave {
        node.display = if game.started {
            Display::Flex
        } else {
            Display::None
        };
    }
    for mut v in &mut menus {
        *v = if game.playing
            || matches!(
                game.page,
                Page::Craft
                    | Page::Stats
                    | Page::Worlds
                    | Page::NewWorld
                    | Page::Properties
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
            Page::Craft | Page::Stats => String::new(),
            Page::Worlds | Page::NewWorld | Page::Properties | Page::Loading => String::new(),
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
