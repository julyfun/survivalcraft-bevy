//! Desktop adapter for server-owned debug intents.
use sc_client::{
    Page,
    Session,
    client::Client,
};
use sc_world::{
    debug_tools::Action,
    protocol::Intent,
};
use bevy::{
    prelude::*,
    ui_widgets::{Activate, Button},
};
#[derive(Component)]
pub struct Panel;
#[derive(Component)]
pub struct Level;
#[derive(Component, Clone, Copy)]
pub enum Control {
    Run(Action),
    Close,
}
pub fn setup(mut commands: Commands) {
    commands
        .spawn((
            Panel,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                display: Display::None,
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(18.),
                ..default()
            },
            GlobalZIndex(80),
            BackgroundColor(Color::srgba(0.04, 0.05, 0.04, 0.94)),
        ))
        .with_children(|p| {
            p.spawn((
                Text::new(""),
                sc_i18n::i18n::Localized("ui-debug-title"),
                TextFont {
                    font_size: FontSize::Px(32.),
                    ..default()
                },
            ));
            p.spawn((
                Level,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(24.),
                    ..default()
                },
            ));
            for (control, label) in [
                (Control::Run(Action::Supplies), "ui-debug-supplies"),
                (Control::Run(Action::LevelUp), "ui-debug-level-up"),
                (Control::Run(Action::LevelDown), "ui-debug-level-down"),
                (Control::Close, "ui-debug-close"),
            ] {
                p.spawn((
                    control,
                    Button,
                    Node {
                        width: Val::Px(420.),
                        height: Val::Px(52.),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.18, 0.20, 0.16)),
                ))
                .with_children(|b| {
                    b.spawn((
                        Text::new(""),
                        sc_i18n::i18n::Localized(label),
                        Pickable::IGNORE,
                    ));
                })
                .observe(activate);
            }
        });
}
fn activate(
    event: On<Activate>,
    controls: Query<&Control>,
    mut client: ResMut<Client>,
    mut game: ResMut<Session>,
) {
    if game.page != Page::Debug || !client.debug_access {
        return;
    }
    if let Ok(control) = controls.get(event.entity) {
        match *control {
            Control::Run(action) => client.queue(Intent::Debug(action)),
            Control::Close => game.resume(),
        }
    }
}
pub fn navigation(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut game: ResMut<Session>,
    mut client: ResMut<Client>,
) {
    if game.page == Page::Debug {
        if !client.connected || !client.debug_access || game.health <= 0. {
            game.resume();
            return;
        }
        if keys.just_pressed(KeyCode::F3) || keys.just_pressed(KeyCode::Escape) {
            keys.clear_just_pressed(KeyCode::Escape);
            keys.clear_just_pressed(KeyCode::F3);
            game.resume();
            return;
        }
        let action = if keys.just_pressed(KeyCode::Equal) || keys.just_pressed(KeyCode::NumpadAdd) {
            Some(Action::LevelUp)
        } else if keys.just_pressed(KeyCode::Minus) || keys.just_pressed(KeyCode::NumpadSubtract) {
            Some(Action::LevelDown)
        } else {
            None
        };
        if let Some(action) = action {
            client.queue(Intent::Debug(action));
        }
    } else if keys.just_pressed(KeyCode::F3)
        && client.debug_access
        && game.playing
        && game.health > 0.
        && game.intro.is_none()
        && !game.sleep.as_ref().is_some_and(sc_world::sleep::View::blocked)
    {
        game.playing = false;
        game.page = Page::Debug;
        client.input.active = false;
        client.queue(Intent::CloseCrafting);
    }
}
pub fn update(
    game: Res<Session>,
    locale: Res<sc_i18n::i18n::I18n>,
    mut panel: Single<&mut Node, With<Panel>>,
    mut label: Single<&mut Text, With<Level>>,
) {
    panel
        .reborrow()
        .map_unchanged(|node| &mut node.display)
        .set_if_neq(if game.page == Page::Debug {
            Display::Flex
        } else {
            Display::None
        });
    let mut args = fluent_bundle::FluentArgs::new();
    args.set("level", format!("{:.0}", game.personal_crafting.level));
    let value = locale.format("ui-debug-level", Some(&args));
    sc_i18n::native_fonts::set_text(&mut label, &value);
}
