//! Desktop HUD adapter. Slots and vital values are read from the server replica.
use crate::{Page, Session, client::Client, protocol::Intent};
use bevy::{
    prelude::*,
    ui_widgets::{Activate, Button},
};

#[derive(Component)]
pub struct InventoryButton;
#[derive(Component)]
pub struct InventoryIcon;
#[derive(Component)]
pub struct VitalHalf {
    food: bool,
    index: u8,
}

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
    commands
        .spawn((
            InventoryButton,
            Button,
            Name::new("Inventory and handcrafting"),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(8.),
                top: Val::Px(8.),
                width: Val::Px(64.),
                height: Val::Px(64.),
                display: Display::None,
                ..default()
            },
            ZIndex(30),
        ))
        .with_children(|p| {
            p.spawn((
                InventoryIcon,
                ImageNode {
                    image: atlas.clone(),
                    rect: Some(Rect::new(1., 587., 65., 651.)),
                    ..default()
                },
                Node {
                    width: Val::Percent(100.),
                    height: Val::Percent(100.),
                    ..default()
                },
                Pickable::IGNORE,
            ));
            p.spawn((
                Text::new(""),
                crate::i18n::Localized("ui-inventory-entry"),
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
                    top: Val::Px(66.),
                    width: Val::Px(160.),
                    ..default()
                },
                Pickable::IGNORE,
            ));
        })
        .observe(activate);
    // GameWidget.xml: ten 15x16 icons, negative spacing and independently lit halves.
    // Keep the center free for the existing thermometer/level display.
    for food in [false, true] {
        commands
            .spawn((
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
                for index in 0..20 {
                    let x = (index / 2) as f32 * if food { 13.5 } else { 14. }
                        + (index % 2) as f32 * 7.5;
                    let tx = 567. + (index % 2) as f32 * 7.5;
                    let ty = if food { 183. } else { 201. };
                    p.spawn((
                        VitalHalf { food, index },
                        ImageNode {
                            image: atlas.clone(),
                            rect: Some(Rect::new(tx, ty, tx + 7.5, ty + 16.)),
                            ..default()
                        },
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(x),
                            width: Val::Px(7.5),
                            height: Val::Px(16.),
                            ..default()
                        },
                        Visibility::Hidden,
                        Pickable::IGNORE,
                    ));
                }
            });
    }
}

pub(crate) fn activate(
    event: On<Activate>,
    buttons: Query<(), With<InventoryButton>>,
    mut game: ResMut<Session>,
    mut client: ResMut<Client>,
    voltage: Option<Res<crate::voltage_ui::State>>,
    stats: Option<Res<crate::vital_stats_ui::DialogState>>,
    category: Option<Res<crate::creative_ui::CategoryDialog>>,
) {
    if !buttons.contains(event.entity)
        || !available(&game)
        || voltage.is_some_and(|v| v.blocks())
        || stats.is_some_and(|s| s.open())
        || category.is_some_and(|d| d.open)
    {
        return;
    }
    if game.page == Page::Craft {
        game.resume();
    } else {
        game.open_bench(2);
    }
    client.queue(Intent::CloseCrafting);
}

pub fn update(
    game: Res<Session>,
    mut buttons: Query<(&mut Node, Has<bevy::ui::Pressed>), With<InventoryButton>>,
    mut images: Query<&mut ImageNode, (With<InventoryIcon>, Without<VitalHalf>)>,
    mut bars: Query<(&VitalHalf, &mut ImageNode, &mut Visibility), Without<InventoryIcon>>,
) {
    for (mut node, pressed) in &mut buttons {
        node.display = if available(&game) {
            Display::Flex
        } else {
            Display::None
        };
        for mut image in &mut images {
            image.rect = Some(if pressed || game.page == Page::Craft {
                Rect::new(133., 491., 197., 555.)
            } else {
                Rect::new(1., 587., 65., 651.)
            });
        }
    }
    let show = available(&game) && game.playing;
    for (half, mut image, mut visibility) in &mut bars {
        *visibility = if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        let value = if half.food { game.food } else { game.health };
        // ValueBarWidget.Draw uses Ceiling on each clamped half's fill value.
        let lit = (value.clamp(0., 1.) * 10. - half.index as f32 * 0.5) > 0.;
        image.color = if !lit {
            Color::srgb_u8(64, 64, 64)
        } else if half.food {
            Color::srgb_u8(150, 170, 190)
        } else {
            Color::srgb_u8(224, 24, 0)
        };
    }
}
