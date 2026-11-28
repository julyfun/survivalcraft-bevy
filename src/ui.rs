use crate::i18n::{I18n, Localized};
use crate::{Page, Session, render::tile};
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
pub struct MenuText;
#[derive(Component)]
pub struct HotSlot(pub usize);
#[derive(Component)]
pub struct SlotIcon(pub usize);
#[derive(Component)]
pub struct HotCount(pub usize);
#[derive(Component)]
pub struct HotHealth(pub usize);
#[derive(Component)]
pub struct ItemName;
#[derive(Component, Clone, Copy)]
pub enum Action {
    Play,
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

pub fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut layouts: ResMut<Assets<TextureAtlasLayout>>,
) {
    let root = Node {
        width: Val::Percent(100.),
        height: Val::Percent(100.),
        position_type: PositionType::Absolute,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        flex_direction: FlexDirection::Column,
        ..default()
    };
    let atlas = assets.load("imported/Textures/Blocks.png");
    let layout = layouts.add(TextureAtlasLayout::from_grid(
        UVec2::splat(32),
        16,
        16,
        None,
        None,
    ));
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
            p.spawn(label("+", 22.));
            p.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    bottom: Val::Px(68.),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.04, 0.05, 0.04, 0.72)),
                ItemName,
                label("", 17.),
            ));
            p.spawn(Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(12.),
                column_gap: Val::Px(2.),
                ..default()
            })
            .with_children(|p| {
                for i in 0..crate::inventory::HOT_SLOTS {
                    let id = 0;
                    p.spawn((
                        HotSlot(i),
                        Node {
                            width: Val::Px(46.),
                            height: Val::Px(46.),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            border: UiRect::all(Val::Px(2.)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.12, 0.12, 0.12, 0.78)),
                        BorderColor::all(Color::WHITE),
                    ))
                    .with_children(|p| {
                        p.spawn((
                            HotCount(i),
                            label("", 12.),
                            Node {
                                position_type: PositionType::Absolute,
                                right: Val::Px(2.),
                                bottom: Val::Px(1.),
                                ..default()
                            },
                        ));
                        p.spawn((
                            HotHealth(i),
                            BackgroundColor(Color::srgb(0.25, 0.85, 0.2)),
                            Node {
                                position_type: PositionType::Absolute,
                                left: Val::Px(2.),
                                bottom: Val::Px(1.),
                                height: Val::Px(3.),
                                ..default()
                            },
                        ));
                        p.spawn((
                            SlotIcon(i),
                            ImageNode::from_atlas_image(
                                atlas.clone(),
                                TextureAtlas {
                                    layout: layout.clone(),
                                    index: tile(id, if id == 8 { 0 } else { 4 }) as usize,
                                },
                            ),
                            Node {
                                width: Val::Px(42.),
                                height: Val::Px(42.),
                                ..default()
                            },
                        ));
                        p.spawn((
                            label(&((i + 1) % 10).to_string(), 11.),
                            Node {
                                position_type: PositionType::Absolute,
                                left: Val::Px(2.),
                                top: Val::Px(0.),
                                ..default()
                            },
                        ));
                    });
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
pub fn inventory_counts(
    game: Res<Session>,
    mut counts: Query<(&HotCount, &mut Text)>,
    mut bars: Query<(&HotHealth, &mut Node)>,
) {
    for (cell, mut text) in &mut counts {
        let n = game.inventory.slot(cell.0).count;
        text.0 = if game.survival && n > 1 {
            n.to_string()
        } else {
            String::new()
        };
    }
    for (cell, mut node) in &mut bars {
        let s = game.inventory.slot(cell.0);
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
fn activate(
    event: On<Activate>,
    actions: Query<&Action>,
    mut game: ResMut<Session>,
    client: Res<crate::client::Client>,
) {
    if game.playing {
        return;
    }
    let Ok(action) = actions.get(event.entity) else {
        return;
    };
    match action {
        Action::Play if client.connected => game.resume(),
        Action::Play => {}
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
    item_icons: Res<crate::item_models::Icons>,
    mut icons: Query<(&SlotIcon, &mut ImageNode)>,
    mut menus: Query<&mut Visibility, (With<Menu>, Without<Hud>)>,
    mut hud: Query<&mut Visibility, (With<Hud>, Without<Menu>)>,
    mut info: Query<&mut Text, (With<MenuText>, Without<ItemName>)>,
    mut selected: Query<&mut Text, (With<ItemName>, Without<MenuText>)>,
    mut slots: Query<(&HotSlot, &mut BorderColor)>,
) {
    for mut v in &mut menus {
        *v = if game.playing || game.page == Page::Craft {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
    for mut v in &mut hud {
        *v = if game.playing && game.health > 0. && game.intro.is_none() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    for mut t in &mut info {
        let s = match game.page {
            Page::Home => game.notice.clone(),
            Page::Craft => String::new(),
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
    for (slot, mut image) in &mut icons {
        let value = game.inventory.item(slot.0);
        image.color = value.map_or(Color::NONE, |v| cat.icon_tint(v));
        if let Some(value) = value {
            if let Some(icon) = item_icons.image(value) {
                image.color = Color::WHITE;
                image.image = icon.clone();
                image.texture_atlas = None;
                continue;
            }
            image.image = item_icons.blocks.clone();
            if image.texture_atlas.is_none() {
                image.texture_atlas = Some(TextureAtlas {
                    layout: item_icons.layout.clone(),
                    index: 0,
                });
            }
            if let Some(atlas) = image.texture_atlas.as_mut() {
                atlas.index = cat.icon_slot(value) as usize;
            }
        }
    }
    for (slot, mut border) in &mut slots {
        *border = BorderColor::all(if game.selected == slot.0 {
            Color::WHITE
        } else {
            Color::srgb(0.4, 0.4, 0.4)
        });
    }
}
