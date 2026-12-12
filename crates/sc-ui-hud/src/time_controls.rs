//! Desktop control adapter. Only the server changes calendar state.
use sc_client::{
    Page,
    Session,
    client::Client,
};
use sc_world::{
    protocol::Intent,
    world_rules::Mode,
};
use crate::survival_hud;
use bevy::{
    prelude::*,
    ui_widgets::{Activate, Button},
};
#[derive(Component)]
pub struct TimeButton;
#[derive(Component)]
pub struct TimeIcon;
#[derive(Resource, Default)]
pub struct MoreMenu(pub bool);
pub fn visible(game: &Session) -> bool {
    survival_hud::visible(game)
        && game.rules.mode == Mode::Creative
        && game.environment.mode == 0
        && !game.just_entered
}
pub fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    commands
        .spawn((
            TimeButton,
            Button,
            Name::new("Creative time of day"),
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(72.),
                top: Val::Px(8.),
                width: Val::Px(68.),
                height: Val::Px(64.),
                display: Display::None,
                ..default()
            },
            ZIndex(30),
        ))
        .with_children(|p| {
            p.spawn((
                TimeIcon,
                ImageNode {
                    image: assets.load("imported/Atlases/AtlasTexture.png"),
                    rect: Some(Rect::new(71., 389., 139., 453.)),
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
                sc_i18n::i18n::Localized("ui-time-button"),
                survival_hud::ControlLabel::Fixed("ui-time-button", "ui-touch-time-button"),
                TextFont {
                    font_size: FontSize::Px(15.),
                    ..default()
                },
                TextColor(Color::WHITE),
                TextShadow {
                    offset: Vec2::ONE,
                    color: Color::BLACK,
                },
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px(64.),
                    right: Val::Px(0.),
                    ..default()
                },
                Pickable::IGNORE,
            ));
        })
        .observe(activate);
}
fn blocked(
    voltage: Option<&crate::voltage_ui::State>,
    stats: Option<&crate::vital_stats_ui::DialogState>,
    category: Option<&crate::creative_ui::CategoryDialog>,
) -> bool {
    voltage.is_some_and(super::voltage_ui::State::blocks)
        || stats.is_some_and(super::vital_stats_ui::DialogState::open)
        || category.is_some_and(|d| d.open)
}
pub fn activate(
    event: On<Activate>,
    buttons: Query<(), With<TimeButton>>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    voltage: Option<Res<crate::voltage_ui::State>>,
    stats: Option<Res<crate::vital_stats_ui::DialogState>>,
    category: Option<Res<crate::creative_ui::CategoryDialog>>,
) {
    if buttons.contains(event.entity)
        && game.page != Page::Pause
        && visible(&game)
        && !blocked(voltage.as_deref(), stats.as_deref(), category.as_deref())
    {
        client.queue(Intent::CycleTime);
    }
}
pub fn keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    voltage: Option<Res<crate::voltage_ui::State>>,
    stats: Option<Res<crate::vital_stats_ui::DialogState>>,
    category: Option<Res<crate::creative_ui::CategoryDialog>>,
) {
    if keys.just_pressed(KeyCode::KeyT)
        && game.playing
        && visible(&game)
        && !blocked(voltage.as_deref(), stats.as_deref(), category.as_deref())
    {
        client.queue(Intent::CycleTime);
    }
}
pub fn update(
    game: Res<Session>,
    mut more: ResMut<MoreMenu>,
    mut buttons: Query<(&mut Node, Has<bevy::ui::Pressed>), With<TimeButton>>,
    mut icons: Query<&mut ImageNode, With<TimeIcon>>,
) {
    let visible = visible(&game);
    if !visible {
        more.0 = false;
    }
    for (mut node, pressed) in &mut buttons {
        node.reborrow()
            .map_unchanged(|node| &mut node.display)
            .set_if_neq(if more.0 { Display::Flex } else { Display::None });
        for mut image in &mut icons {
            image
                .reborrow()
                .map_unchanged(|image| &mut image.rect)
                .set_if_neq(Some(if pressed {
                    Rect::new(513., 397., 581., 461.)
                } else {
                    Rect::new(71., 389., 139., 453.)
                }));
        }
    }
}
pub fn notice(period: sc_world::calendar::Period, locale: &sc_i18n::i18n::I18n) -> String {
    locale.text(match period {
        sc_world::calendar::Period::Dawn => "ui-time-dawn",
        sc_world::calendar::Period::Noon => "ui-time-noon",
        sc_world::calendar::Period::Dusk => "ui-time-dusk",
        sc_world::calendar::Period::Midnight => "ui-time-midnight",
    })
}
