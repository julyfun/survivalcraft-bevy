//! ClothingWidget's body regions and inventory geometry from the original 614x382 panel.
use crate::{
    Page, Session, clothing, clothing_view,
    inventory_ui::{self, Cell, HealthBar},
};
use bevy::{prelude::*, ui_widgets::Button};
#[derive(Component)]
pub struct Panel;
#[derive(Component)]
pub struct Portrait;
#[derive(Component)]
pub struct Status;
fn node(x: f32, y: f32, width: f32, height: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(x),
        top: Val::Px(y),
        width: Val::Px(width),
        height: Val::Px(height),
        ..default()
    }
}
fn label(s: &str) -> impl Bundle {
    (
        Text::new(s),
        TextFont {
            font_size: FontSize::Px(24.),
            ..default()
        },
        Pickable::IGNORE,
    )
}
pub fn setup(mut commands: Commands) {
    commands
        .spawn((
            Panel,
            Visibility::Hidden,
            ZIndex(12),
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
                    width: Val::Px(614.),
                    height: Val::Px(382.),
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
                p.spawn((label("Body/Food"), node(108., 14., 170., 32.)));
                p.spawn((label("Inventory"), node(286., 14., 200., 32.)));
                p.spawn((
                    Portrait,
                    ImageNode {
                        color: Color::NONE,
                        ..default()
                    },
                    Pickable::IGNORE,
                    node(106., 52., 160., 288.),
                ));
                let mut y = 52.;
                for (slot, height) in [68., 83., 83., 54.].into_iter().enumerate() {
                    p.spawn((
                        Cell(clothing::FIRST + slot),
                        Button,
                        node(106., y, 160., height),
                        BorderColor::all(Color::NONE),
                    ))
                    .with_children(|p| {
                        p.spawn((
                            HealthBar(clothing::FIRST + slot),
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
                    y += height;
                }
                for row in 0..4 {
                    for col in 0..4 {
                        p.spawn(node(
                            286. + 72. * col as f32,
                            52. + 72. * row as f32,
                            72.,
                            72.,
                        ))
                        .with_children(|p| inventory_ui::cell(p, 10 + row * 4 + col, 72.));
                    }
                }
            });
            p.spawn(Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(12.),
                column_gap: Val::Px(2.),
                ..default()
            })
            .with_children(|p| {
                for i in 0..10 {
                    inventory_ui::cell(p, i, 46.);
                }
            });
            p.spawn((
                Status,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(16.),
                    ..default()
                },
                Node {
                    position_type: PositionType::Absolute,
                    bottom: Val::Px(70.),
                    ..default()
                },
                Pickable::IGNORE,
            ));
        });
}
pub fn update(
    game: Res<Session>,
    display: Res<clothing_view::Presentation>,
    mut panel: Single<&mut Visibility, With<Panel>>,
    mut portrait: Single<&mut ImageNode, With<Portrait>>,
    mut status: Single<&mut Text, With<Status>>,
) {
    **panel = if game.page == Page::Craft && game.clothing_open {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    if let Some(target) = &display.target {
        portrait.image = target.clone();
        portrait.color = Color::WHITE;
    }
    status.0 = game.notice.clone();
}
