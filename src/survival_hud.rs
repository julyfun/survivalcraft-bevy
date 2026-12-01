//! Desktop HUD adapter. Slots and vital values are read from the server replica.
use crate::{Page, Session, client::Client, protocol::Intent};
use bevy::{
    prelude::*,
    ui_widgets::{Activate, Button},
};

#[derive(Component)]
pub struct InventoryButton;
#[derive(Component)]
pub struct SelfViewButton;
#[derive(Component)]
pub struct ActionButton;
#[derive(Component)]
pub struct ActionLabel;
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Inventory,
    SelfView,
    Action,
}
#[derive(Component)]
pub struct InventoryIcon(pub Panel);
#[derive(Component)]
pub struct VitalHalf {
    food: bool,
    index: u8,
}
#[derive(Component)]
pub struct VitalRoot;

pub fn available(game: &Session) -> bool {
    game.started
        && game.health > 0.
        && game.intro.is_none()
        && !game.sleep.as_ref().is_some_and(|s| s.blocked())
        && (game.playing || game.page == Page::Craft)
}

/// Mouse release is shared by desktop HUD controls in every game mode.
pub fn pointer_requested(game: &Session, keys: &ButtonInput<KeyCode>) -> bool {
    available(game)
        && game.playing
        && (keys.pressed(KeyCode::AltLeft) || keys.pressed(KeyCode::AltRight))
}

pub fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    let atlas = assets.load("imported/Atlases/AtlasTexture.png");
    for panel in [Panel::SelfView, Panel::Inventory, Panel::Action] {
        let mut button = commands.spawn((
            panel,
            Button,
            Name::new("Inventory and handcrafting"),
            Node {
                position_type: PositionType::Absolute,
                left: if panel == Panel::Action {
                    Val::Auto
                } else {
                    Val::Px(8.)
                },
                right: if panel == Panel::Action {
                    Val::Px(8.)
                } else {
                    Val::Auto
                },
                top: Val::Px(match panel {
                    Panel::SelfView => 8.,
                    Panel::Inventory => 78.,
                    Panel::Action => 218.,
                }),
                width: Val::Px(64.),
                height: Val::Px(64.),
                display: Display::None,
                ..default()
            },
            ZIndex(30),
        ));
        if panel == Panel::SelfView {
            button.insert(SelfViewButton);
        } else if panel == Panel::Inventory {
            button.insert(InventoryButton);
        } else {
            button.insert(ActionButton);
        }
        button
            .with_children(|p| {
                p.spawn((
                    InventoryIcon(panel),
                    ImageNode {
                        image: atlas.clone(),
                        rect: Some(icon_rect(panel, false)),
                        ..default()
                    },
                    Node {
                        width: Val::Percent(100.),
                        height: Val::Percent(100.),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
                let mut label = p.spawn((
                    Text::new(""),
                    crate::i18n::Localized(if panel == Panel::Action {
                        "ui-action-entry"
                    } else if panel == Panel::SelfView {
                        "ui-self-view-entry"
                    } else {
                        "ui-inventory-entry"
                    }),
                    TextFont {
                        font_size: FontSize::Px(13.),
                        ..default()
                    },
                    TextColor(Color::WHITE),
                    TextShadow {
                        offset: Vec2::ONE,
                        color: Color::BLACK,
                    },
                    Node {
                        position_type: PositionType::Absolute,
                        top: Val::Px(16.),
                        left: if panel == Panel::Action {
                            Val::Auto
                        } else {
                            Val::Px(72.)
                        },
                        right: if panel == Panel::Action {
                            Val::Px(72.)
                        } else {
                            Val::Auto
                        },
                        width: Val::Px(240.),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
                if panel == Panel::Action {
                    label.insert(ActionLabel);
                }
            })
            .observe(activate);
    }
    // GameWidget.xml: ten 15x16 icons, negative spacing and independently lit halves.
    // Keep the center free for the existing thermometer/level display.
    for food in [false, true] {
        commands
            .spawn((
                VitalRoot,
                Visibility::Hidden,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(50.),
                    bottom: Val::Px(76.),
                    width: Val::Px(142.),
                    height: Val::Px(16.),
                    ..default()
                },
                UiTransform::from_translation(Val2::px(if food { 80. } else { -218. }, 0.)),
                ZIndex(3),
                Pickable::IGNORE,
            ))
            .with_children(|p| {
                for index in 0..10 {
                    let x = index as f32 * if food { 13.5 } else { 14. };
                    let tx = 567.;
                    let ty = if food { 183. } else { 201. };
                    p.spawn((
                        ImageNode {
                            image: atlas.clone(),
                            rect: Some(Rect::new(tx, ty, tx + 15., ty + 16.)),
                            color: Color::srgb_u8(64, 64, 64),
                            ..default()
                        },
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(x),
                            width: Val::Px(15.),
                            height: Val::Px(16.),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|icon| {
                        // A complete background covers the center even when the
                        // half-filled overlay is clipped at a fractional DPI pixel.
                        // Two separately rounded 7.5px image nodes leave a seam.
                        icon.spawn((
                            VitalHalf { food, index },
                            Node {
                                position_type: PositionType::Absolute,
                                width: Val::Px(15.),
                                height: Val::Px(16.),
                                overflow: Overflow::clip(),
                                ..default()
                            },
                            Pickable::IGNORE,
                        ))
                        .with_children(|fill| {
                            fill.spawn((
                                ImageNode {
                                    image: atlas.clone(),
                                    rect: Some(Rect::new(tx, ty, tx + 15., ty + 16.)),
                                    color: if food {
                                        Color::srgb_u8(150, 170, 190)
                                    } else {
                                        Color::srgb_u8(224, 24, 0)
                                    },
                                    ..default()
                                },
                                Node {
                                    min_width: Val::Px(15.),
                                    width: Val::Px(15.),
                                    height: Val::Px(16.),
                                    ..default()
                                },
                                Pickable::IGNORE,
                            ));
                        });
                    });
                }
            });
    }
}

pub(crate) fn activate(
    event: On<Activate>,
    buttons: Query<(Has<InventoryButton>, Has<SelfViewButton>, Has<ActionButton>)>,
    mut game: ResMut<Session>,
    mut client: ResMut<Client>,
    voltage: Option<Res<crate::voltage_ui::State>>,
    stats: Option<Res<crate::vital_stats_ui::DialogState>>,
    category: Option<Res<crate::creative_ui::CategoryDialog>>,
) {
    let Ok((inventory, self_view, action)) = buttons.get(event.entity) else {
        return;
    };
    if (!inventory && !self_view && !action)
        || !available(&game)
        || voltage.is_some_and(|v| v.blocks())
        || stats.is_some_and(|s| s.open())
        || category.is_some_and(|d| d.open)
    {
        return;
    }
    if action {
        if crate::weapon_editor::supported(game.inventory.slot(game.selected).value) {
            crate::weapon_ui::open(&mut game, &mut client);
        } else if game.playing {
            client.input.toggle_crouch = true;
        }
        return;
    }
    if game.page == Page::Craft && game.clothing_open == self_view {
        game.resume();
    } else {
        game.open_bench(2);
        game.clothing_open = self_view;
    }
    client.queue(Intent::CloseCrafting);
}

pub fn update(
    game: Res<Session>,
    mut buttons: Query<(&Panel, &mut Node, Has<bevy::ui::Pressed>)>,
    mut images: Query<(&InventoryIcon, &mut ImageNode), Without<VitalHalf>>,
    mut bars: Query<(&VitalHalf, &mut Node), Without<Panel>>,
    mut roots: Query<&mut Visibility, With<VitalRoot>>,
    mut labels: Query<&mut crate::i18n::Localized, With<ActionLabel>>,
) {
    let weapon = crate::weapon_editor::supported(game.inventory.slot(game.selected).value);
    for mut label in &mut labels {
        let key = if weapon {
            "ui-action-load"
        } else {
            "ui-action-sneak"
        };
        if label.0 != key {
            label.0 = key;
        }
    }
    for (panel, mut node, pressed) in &mut buttons {
        node.display = if available(&game) && (*panel != Panel::Action || game.playing) {
            Display::Flex
        } else {
            Display::None
        };
        for (icon, mut image) in &mut images {
            if icon.0 == *panel {
                image.rect = Some(
                    if *panel == Panel::Action
                        && crate::weapon_editor::supported(game.inventory.slot(game.selected).value)
                    {
                        if pressed {
                            Rect::new(133., 557., 197., 621.)
                        } else {
                            Rect::new(199., 557., 263., 621.)
                        }
                    } else {
                        icon_rect(
                            *panel,
                            pressed
                                || (game.page == Page::Craft
                                    && game.clothing_open == (*panel == Panel::SelfView)),
                        )
                    },
                );
            }
        }
    }
    let show = available(&game) && game.playing;
    for mut visibility in &mut roots {
        *visibility = if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    for (half, mut node) in &mut bars {
        let value = if half.food { game.food } else { game.health };
        let remaining = value.clamp(0., 1.) * 10. - half.index as f32;
        node.width = Val::Px(if remaining > 0.5 {
            15.
        } else if remaining > 0. {
            7.5
        } else {
            0.
        });
    }
}
fn icon_rect(panel: Panel, pressed: bool) -> Rect {
    match (panel, pressed) {
        (Panel::Inventory, false) => Rect::new(1., 587., 65., 651.),
        (Panel::Inventory, true) => Rect::new(133., 491., 197., 555.),
        (Panel::SelfView, false) => Rect::new(67., 521., 131., 585.),
        (Panel::SelfView, true) => Rect::new(331., 529., 395., 593.),
        (Panel::Action, false) => Rect::new(273., 425., 337., 489.),
        (Panel::Action, true) => Rect::new(529., 529., 593., 593.),
    }
}
