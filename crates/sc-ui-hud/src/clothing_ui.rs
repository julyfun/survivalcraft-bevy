//! Clothing body regions and inventory geometry for the 614x382 panel.
use sc_client::{
    Page,
    Session,
};
use sc_world::clothing;
use sc_render::clothing_view;
use crate::inventory_ui::{self, Cell, HealthBar};
use bevy::{
    prelude::*,
    sprite::{BorderRect, TextureSlicer},
    ui_widgets::Button,
};
#[derive(Component)]
#[require(crate::ui::panel_motion::Motion)]
pub struct Panel;
#[derive(Component)]
pub struct Portrait;
const SLOT: f32 = 72.;
pub const BODY_WIDTH: f32 = 160.;
pub const BODY_HEIGHT: f32 = 4. * SLOT;
const BODY_LEFT: f32 = 106.;
const GRID_TOP: f32 = 52.;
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
pub fn setup(mut commands: Commands, assets: Res<AssetServer>) {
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
                crate::sleep_ui::button(p, &assets);
                crate::vital_stats_ui::entry(p, &assets);
                p.spawn((
                    crate::ui::label("Body/Food", 24.),
                    sc_i18n::i18n::Localized("ui-body-food-title"),
                    node(108., 14., 170., 32.),
                ));
                p.spawn((
                    crate::ui::label("Inventory", 24.),
                    sc_i18n::i18n::Localized("ui-inventory-title"),
                    node(286., 14., 200., 32.),
                ));
                p.spawn((
                    node(BODY_LEFT, GRID_TOP, BODY_WIDTH, BODY_HEIGHT),
                    Pickable::IGNORE,
                ))
                .with_child((
                    crate::inventory_skin::Skin("slot"),
                    crate::inventory_skin::SkinSize(Vec2::new(BODY_WIDTH, BODY_HEIGHT)),
                    ImageNode {
                        image_mode: NodeImageMode::Sliced(TextureSlicer {
                            border: BorderRect::all(6.),
                            ..default()
                        }),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
                p.spawn((
                    Portrait,
                    ImageNode {
                        color: Color::NONE,
                        ..default()
                    },
                    Pickable::IGNORE,
                    node(BODY_LEFT, GRID_TOP, BODY_WIDTH, BODY_HEIGHT),
                ));
                let mut y = GRID_TOP;
                for (slot, height) in [68., 83., 83., 54.].into_iter().enumerate() {
                    p.spawn((
                        Cell(clothing::FIRST + slot),
                        Button,
                        node(BODY_LEFT, y, BODY_WIDTH, height),
                        BorderColor::all(Color::NONE),
                    ))
                    .with_children(|p| {
                        crate::value_bar_ui::spawn(p, HealthBar(clothing::FIRST + slot), true);
                    });
                    y += height;
                }
                for row in 0..4 {
                    for col in 0..4 {
                        p.spawn(node(
                            286. + SLOT * col as f32,
                            GRID_TOP + SLOT * row as f32,
                            SLOT,
                            SLOT,
                        ))
                        .with_children(|p| inventory_ui::cell(p, 10 + row * 4 + col, 72.));
                    }
                }
            });
        });
}
pub fn update(
    game: Res<Session>,
    display: Res<clothing_view::Presentation>,
    mut panel: Single<&mut crate::ui::panel_motion::Motion, With<Panel>>,
    mut portrait: Single<&mut ImageNode, With<Portrait>>,
) {
    panel.open = game.world_ui_page() == Page::Craft && game.clothing_open;
    if let Some(target) = &display.target {
        if portrait.image != *target {
            portrait.image = target.clone();
        }
        if portrait.color != Color::WHITE {
            portrait.color = Color::WHITE;
        }
    }
}
