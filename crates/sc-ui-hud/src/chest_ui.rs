//! Chest and dispenser inventory grids share observed-slot transfers.
use bevy::prelude::*;
use sc_client::{Page, Session};
use sc_i18n::i18n::Localized;
#[derive(Component)]
#[require(crate::ui::panel_motion::Motion)]
pub struct Panel;
#[derive(Component)]
pub struct ContainerTitle;
pub fn setup(mut commands: Commands) {
    commands
        .spawn((
            sc_client::bridge::WorldScoped,
            Panel,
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
                for (key, x) in [("ui-chest-title", 12.), ("ui-inventory-title", 306.)] {
                    let mut label = p.spawn((
                        Localized(key),
                        crate::ui::text("", 24.),
                        TextColor(Color::srgba(1., 1., 1., 192. / 255.)),
                        Pickable::IGNORE,
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(x),
                            top: Val::Px(14.),
                            ..default()
                        },
                    ));
                    if x == 12. {
                        label.insert(ContainerTitle);
                    }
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
        });
}
pub fn update(
    game: Res<Session>,
    mut title: Single<&mut Localized, With<ContainerTitle>>,
    mut panel: Single<&mut crate::ui::panel_motion::Motion, With<Panel>>,
) {
    panel.open = game.world_ui_page() == Page::Craft && game.bench.chest;
    let key = if game.chest.block() == 216 {
        "item-v-216"
    } else {
        "ui-chest-title"
    };
    if title.0 != key {
        title.0 = key;
    }
}
