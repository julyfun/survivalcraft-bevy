use crate::ui::{frontend, panel_motion::Motion};
use bevy::{
    prelude::*,
    ui_widgets::{Activate, Button},
};
use sc_i18n::i18n::{I18n, Localized};
use std::cell::{Cell, RefCell};

thread_local! {
    static PENDING: RefCell<Option<String>> = const { RefCell::new(None) };
    static VISIBLE: Cell<bool> = const { Cell::new(false) };
}

#[derive(Component)]
pub struct Shade;
#[derive(Component)]
pub struct Card;
#[derive(Component)]
pub struct Message;

pub fn enqueue(message: &str) {
    PENDING.set(Some(message.to_owned()));
}

pub fn blocks_input() -> bool {
    VISIBLE.get() || PENDING.with_borrow(Option::is_some)
}

pub fn install(app: &mut App) {
    app.add_systems(Startup, spawn);
}

fn spawn(mut commands: Commands) {
    commands
        .spawn((
            Shade,
            GlobalZIndex(200),
            Visibility::Hidden,
            Pickable {
                should_block_lower: true,
                is_hoverable: true,
            },
            BackgroundColor(Color::NONE),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|root| {
            root.spawn((
                Card,
                Motion::dialog(),
                Visibility::Hidden,
                BackgroundColor(Color::srgb_u8(14, 15, 15)),
                BorderColor::all(Color::srgb_u8(135, 136, 133)),
                Node {
                    width: Val::Px(600.),
                    max_width: Val::Percent(94.),
                    height: Val::Px(250.),
                    border: UiRect::all(Val::Px(3.)),
                    border_radius: BorderRadius::all(Val::Px(10.)),
                    padding: UiRect::all(Val::Px(16.)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(8.),
                    ..default()
                },
            ))
            .with_children(|card| {
                card.spawn((
                    Localized("ui-web-error-title"),
                    crate::ui::text("", 32.),
                    Pickable::IGNORE,
                ));
                card.spawn((
                    Node {
                        width: Val::Percent(100.),
                        flex_grow: 1.,
                        overflow: Overflow::clip(),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Start,
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_child((
                    Message,
                    crate::ui::text("", 18.),
                    TextLayout::justify(Justify::Center),
                    TextColor(Color::srgb_u8(187, 188, 185)),
                    Node {
                        width: Val::Percent(100.),
                        height: Val::Percent(100.),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
                card.spawn((
                    Button,
                    frontend::button(150., 48., frontend::ButtonStyle::Neutral),
                ))
                .with_child((
                    crate::ui::text("OK", 32.),
                    frontend::shadow(),
                    Pickable::IGNORE,
                ))
                .observe(
                    |_: On<Activate>, mut card: Single<&mut Motion, With<Card>>| card.open = false,
                );
            });
        });
}

pub fn update(
    mut card: Single<&mut Motion, With<Card>>,
    mut shade: Single<(&mut Visibility, &mut BackgroundColor), With<Shade>>,
    mut label: Single<&mut Text, With<Message>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    locale: Res<I18n>,
) {
    if let Some(message) = PENDING.take() {
        let value = if message.starts_with("ui-") {
            locale.text(&message)
        } else {
            message
        };
        label.0 = value;
        card.open = true;
    }
    let active = card.open || card.progress() > 0.;
    VISIBLE.set(active);
    if active {
        for key in [KeyCode::Escape, KeyCode::Enter, KeyCode::NumpadEnter] {
            if keys.just_pressed(key) {
                card.open = false;
                keys.clear_just_pressed(key);
            }
        }
    }
    let (visibility, color) = &mut *shade;
    visibility.set_if_neq(if active {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    color.set_if_neq(BackgroundColor(Color::srgba(
        0.,
        0.,
        0.,
        0.65 * card.progress(),
    )));
}
