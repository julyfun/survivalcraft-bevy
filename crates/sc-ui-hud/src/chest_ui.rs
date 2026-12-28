//! Chest and dispenser inventory grids share observed-slot transfers.
use crate::{
    edit_ui::rect,
    ui::{centered_text, frontend},
};
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, Button};
use sc_client::{Page, Session, client::Client};
use sc_i18n::i18n::Localized;
use sc_world::{
    chest::Dispenser,
    protocol::{DispenserAction, Intent},
    terrain::Terrain,
};
#[derive(Component)]
#[require(crate::ui::panel_motion::Motion)]
pub struct Panel;
#[derive(Component)]
pub struct ContainerTitle;
#[derive(Component)]
pub struct Controls;
#[derive(Component)]
pub struct Tick;
#[derive(Component)]
pub struct Action(DispenserAction);

fn activate(
    event: On<Activate>,
    actions: Query<&Action>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    mut commands: Commands,
    assets: Res<AssetServer>,
) {
    if game.page != Page::Craft || !game.bench.chest || game.chest.block() != 216 {
        return;
    }
    let (Some(target), Ok(action)) = (&game.bench.target, actions.get(event.entity)) else {
        return;
    };
    client.queue(Intent::EditDispenser {
        target: target.clone(),
        action: action.0,
    });
    if game.sound {
        frontend::click(&mut commands, &assets);
    }
}

fn controls(p: &mut ChildSpawnerCommands, assets: &AssetServer) {
    p.spawn((
        Controls,
        rect(12., 200., 288., 160.),
        Visibility::Hidden,
        Pickable::IGNORE,
    ))
    .with_children(|p| {
        for (action, key, y) in [
            (DispenserAction::Dispense, "ui-dispenser-drop", 0.),
            (DispenserAction::Shoot, "ui-dispenser-shoot", 60.),
        ] {
            p.spawn((
                Button,
                Action(action),
                frontend::bevel(
                    Node {
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..rect(70., y + 6., 148., 48.)
                    },
                    frontend::ButtonStyle::Neutral,
                ),
            ))
            .observe(activate)
            .with_child((
                Localized(key),
                centered_text("", 32., 40.),
                frontend::shadow(),
                Pickable::IGNORE,
            ));
        }
        p.spawn((
            Button,
            Action(DispenserAction::ToggleDrops),
            Node {
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                column_gap: Val::Px(10.),
                ..rect(0., 120., 288., 44.)
            },
        ))
        .observe(activate)
        .with_children(|p| {
            p.spawn((
                Node {
                    width: Val::Px(32.),
                    height: Val::Px(32.),
                    border: UiRect::all(Val::Px(2.)),
                    ..default()
                },
                BorderColor::all(Color::srgb_u8(128, 128, 128)),
                BackgroundColor(Color::srgba(0., 0., 0., 0.5)),
                Pickable::IGNORE,
            ))
            .with_child((
                Tick,
                ImageNode {
                    rect: Some(Rect::new(141., 425., 205., 489.)),
                    ..ImageNode::new(assets.load("imported/Atlases/AtlasTexture.png"))
                },
                rect(-1., -1., 30., 30.),
                Pickable::IGNORE,
            ));
            p.spawn((Localized("ui-dispenser-accept"), crate::ui::label("", 18.)));
        });
    });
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
                controls(p, &assets);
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
    world: Res<Terrain>,
    mut controls: Single<&mut Visibility, (With<Controls>, Without<Tick>)>,
    mut tick: Single<&mut Visibility, With<Tick>>,
    mut modes: Query<(&Action, &mut BorderColor)>,
    mut title: Single<&mut Localized, With<ContainerTitle>>,
    mut panel: Single<&mut crate::ui::panel_motion::Motion, With<Panel>>,
) {
    panel.open = game.world_ui_page() == Page::Craft && game.bench.chest;
    let dispenser = game.chest.block() == 216;
    let settings = game
        .bench
        .target
        .as_ref()
        .filter(|_| panel.open && dispenser)
        .and_then(|t| Dispenser::read(world.value(t.cell.into())));
    **controls = if settings.is_some() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    if let Some(settings) = settings {
        **tick = if settings.accepts_drops {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        for (action, mut edges) in &mut modes {
            let selected = match action.0 {
                DispenserAction::Dispense => !settings.shoot,
                DispenserAction::Shoot => settings.shoot,
                DispenserAction::ToggleDrops => continue,
            };
            edges.set_if_neq(
                frontend::ButtonStyle::Neutral
                    .finish(false, selected, false)
                    .1,
            );
        }
    }
    let key = if dispenser {
        "item-v-216"
    } else {
        "ui-chest-title"
    };
    if title.0 != key {
        title.0 = key;
    }
}
