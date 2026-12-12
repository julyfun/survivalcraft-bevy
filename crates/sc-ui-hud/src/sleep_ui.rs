//! Client-only sleep controls and read-only original overlay layout.
use sc_client::{
    Page,
    Session,
};
use sc_world::sleep::{Message, Notice};
use bevy::{
    prelude::*,
    ui_widgets::{Activate, Button},
};
#[derive(Component)]
pub struct SleepButton;
#[derive(Component)]
pub struct Line(pub bool);
pub fn button(p: &mut ChildSpawnerCommands, assets: &AssetServer) {
    p.spawn((
        SleepButton,
        Button,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(29.),
            top: Val::Px(196.),
            width: Val::Px(70.),
            height: Val::Px(60.),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(Val::Px(1.)),
            ..default()
        },
        BackgroundColor(Color::NONE),
        BorderColor::all(Color::NONE),
    ))
    .with_child((
        crate::inventory_skin::Skin("vital-button"),
        Pickable::IGNORE,
    ))
    .with_child((
        ImageNode {
            image: assets.load("imported/Atlases/AtlasTexture.png"),
            rect: Some(Rect::new(1., 653., 41., 693.)),
            ..default()
        },
        Node {
            width: Val::Px(40.),
            height: Val::Px(40.),
            ..default()
        },
        Pickable::IGNORE,
    ))
    .observe(activate);
}
fn activate(
    event: On<Activate>,
    buttons: Query<(), With<SleepButton>>,
    game: Res<Session>,
    mut client: ResMut<sc_client::client::Client>,
    voltage: Option<Res<crate::voltage_ui::State>>,
    mut commands: Commands,
    assets: Option<Res<AssetServer>>,
) {
    if voltage.as_ref().is_some_and(|v| v.blocks()) {
        return;
    }
    if buttons.contains(event.entity)
        && game.page == Page::Craft
        && game.clothing_open
        && !game.sleep.as_ref().is_some_and(sc_world::sleep::View::blocked)
    {
        client.queue(sc_world::protocol::Intent::Sleep);
        if game.sound
            && let Some(assets) = assets
        {
            crate::ui::frontend::click(&mut commands, &assets);
        }
    }
}
pub fn notice(reason: Notice, locale: &sc_i18n::i18n::I18n) -> String {
    locale.text(match reason {
        Notice::DryLand => "ui-sleep-dry-land",
        Notice::Uncomfortable => "ui-sleep-uncomfortable",
        Notice::NotTired => "ui-sleep-not-tired",
        Notice::TooWet => "ui-sleep-too-wet",
        Notice::Shelter => "ui-sleep-shelter",
        Notice::Faint => "ui-sleep-faint",
        Notice::Falling => "ui-sleep-falling",
        Notice::VeryTired => "ui-sleep-very-tired",
        Notice::Tired => "ui-sleep-tired",
        Notice::Exhausted => "ui-sleep-exhausted",
        Notice::WetWake => "ui-sleep-wet-wake",
        Notice::EarlyWake => "ui-sleep-early-wake",
    })
}
pub fn setup(mut commands: Commands) {
    for floating in [false, true] {
        let mut label = commands.spawn((
            Line(floating),
            crate::ui::text("", if floating { 32. } else { 18. }),
            Node {
                position_type: PositionType::Absolute,
                ..default()
            },
            UiTransform::from_translation(Val2::percent(-50., if floating { -50. } else { 0. })),
            Visibility::Hidden,
            Pickable::IGNORE,
            ZIndex(0),
        ));
        if !floating {
            label.insert(crate::ui::text_effects::TextOutline);
        }
    }
}
pub fn close_panels(
    mut game: ResMut<Session>,
    mut gesture: ResMut<crate::inventory_ui::Gesture>,
    mut dialog: ResMut<crate::creative_ui::CategoryDialog>,
) {
    if game.sleep.as_ref().is_some_and(sc_world::sleep::View::blocked) {
        if matches!(game.page, Page::Craft | Page::Stats) {
            game.resume();
        }
        *gesture = Default::default();
        dialog.open = false;
    }
}
pub fn update(
    game: Res<Session>,
    locale: Res<sc_i18n::i18n::I18n>,
    time: Res<Time<Real>>,
    window: Single<&Window>,
    scale: Res<UiScale>,
    mut lines: Query<(&Line, &mut Text, &mut TextColor, &mut Node, &mut Visibility)>,
) {
    for (kind, mut text, mut color, mut node, mut visibility) in &mut lines {
        let (message, factor) = game.sleep.as_ref().map_or((None, 0.), |s| {
            if kind.0 {
                (s.floating, s.floating_factor)
            } else {
                (s.message, s.message_factor)
            }
        });
        let visible = game.started
            && game.page == Page::Home
            && game.playing
            && message.is_some()
            && factor > 0.01;
        visibility.set_if_neq(if visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
        let value = message.map_or_else(String::new, |m| {
            locale.text(match m {
                Message::Sleep => "ui-sleep-zzz",
                Message::Faint => "ui-sleep-aaa",
                Message::Wake => "ui-sleep-wake-prompt",
                Message::Unconscious => "ui-sleep-unconscious",
            })
        });
        sc_i18n::native_fonts::set_text(&mut text, &value);
        if !visible {
            continue;
        }
        if kind.0 {
            let clock = time.elapsed_secs_f64();
            node.left = Val::Percent(50. + 7. * (1.7300000190734863 * clock).sin() as f32);
            node.top = Val::Percent(50. + 7. * (1.1200000047683716 * clock).cos() as f32);
            color.set_if_neq(TextColor(Color::srgba(factor, factor, factor, factor)));
        } else {
            node.reborrow()
                .map_unchanged(|node| &mut node.left)
                .set_if_neq(Val::Percent(50.));
            node.map_unchanged(|node| &mut node.bottom)
                .set_if_neq(Val::Px(25. / (scale.0 * window.scale_factor())));
            color.set_if_neq(TextColor(Color::srgba(
                128. / 255. * factor,
                128. / 255. * factor,
                128. / 255. * factor,
                factor,
            )));
        }
    }
}
