//! Original ChestWidget.xml: 614x382, two 4x4 grids. All transfers use normal observed-slot intents.
use crate::{Page, Session, bitmap_ui::BitmapText, i18n::Localized};
use bevy::prelude::*;
#[derive(Component)]
pub struct Panel;
pub fn setup(mut commands: Commands) {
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
                for (key, x) in [("ui-chest-title", 12.), ("ui-inventory-title", 306.)] {
                    p.spawn((
                        Localized(key),
                        BitmapText::new("", 24),
                        TextColor(Color::srgba(1., 1., 1., 192. / 255.)),
                        Pickable::IGNORE,
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(x),
                            top: Val::Px(14.),
                            ..default()
                        },
                    ));
                }
                for row in 0..4 {
                    for col in 0..4 {
                        for (x, first) in [(12., 26), (306., 10)] {
                            p.spawn(Node {
                                position_type: PositionType::Absolute,
                                left: Val::Px(x + col as f32 * 72.),
                                top: Val::Px(52. + row as f32 * 72.),
                                ..default()
                            })
                            .with_children(|p| {
                                crate::inventory_ui::cell(p, first + row * 4 + col, 72.)
                            });
                        }
                    }
                }
            });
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
pub fn update(game: Res<Session>, mut panel: Single<&mut Visibility, With<Panel>>) {
    **panel = if game.page == Page::Craft && game.bench.chest {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
}
