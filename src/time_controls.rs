//! Desktop control adapter. Only the server changes calendar state.
use crate::{Page, Session, client::Client, protocol::Intent, world_rules::Mode};
use bevy::{
    prelude::*,
    ui_widgets::{Activate, Button},
};
#[derive(Component)]
pub struct TimeButton;
#[derive(Component)]
pub struct TimeIcon;
pub fn visible(game: &Session) -> bool {
    game.started
        && game.rules.mode == Mode::Creative
        && game.environment.mode == 0
        && game.health > 0.
        && game.intro.is_none()
        && !game.just_entered
        && !game.sleep.as_ref().is_some_and(|s| s.blocked())
        && (game.playing || matches!(game.page, Page::Craft | Page::Stats))
}
pub fn pointer_requested(game: &Session, keys: &ButtonInput<KeyCode>) -> bool {
    visible(game)
        && game.playing
        && (keys.pressed(KeyCode::AltLeft) || keys.pressed(KeyCode::AltRight))
}
pub fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    commands
        .spawn((
            TimeButton,
            Button,
            Name::new("Creative time of day"),
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(8.),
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
                crate::i18n::Localized("ui-time-button"),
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
            p.spawn((
                Text::new(""),
                crate::i18n::Localized("ui-time-pointer-hint"),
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
                    top: Val::Px(85.),
                    right: Val::Px(0.),
                    width: Val::Px(170.),
                    justify_content: JustifyContent::End,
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
    voltage.is_some_and(|v| v.blocks())
        || stats.is_some_and(|s| s.open())
        || category.is_some_and(|d| d.open)
}
pub(crate) fn activate(
    event: On<Activate>,
    buttons: Query<(), With<TimeButton>>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    voltage: Option<Res<crate::voltage_ui::State>>,
    stats: Option<Res<crate::vital_stats_ui::DialogState>>,
    category: Option<Res<crate::creative_ui::CategoryDialog>>,
) {
    if buttons.contains(event.entity)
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
    mut buttons: Query<(&mut Node, Has<bevy::ui::Pressed>), With<TimeButton>>,
    mut icons: Query<&mut ImageNode, With<TimeIcon>>,
) {
    for (mut node, pressed) in &mut buttons {
        node.display = if visible(&game) {
            Display::Flex
        } else {
            Display::None
        };
        for mut image in &mut icons {
            image.rect = Some(if pressed {
                Rect::new(513., 397., 581., 461.)
            } else {
                Rect::new(71., 389., 139., 453.)
            });
        }
    }
}
pub fn notice(period: crate::calendar::Period, locale: &crate::i18n::I18n) -> String {
    locale.text(match period {
        crate::calendar::Period::Dawn => "ui-time-dawn",
        crate::calendar::Period::Noon => "ui-time-noon",
        crate::calendar::Period::Dusk => "ui-time-dusk",
        crate::calendar::Period::Midnight => "ui-time-midnight",
    })
}
