//! Setup Player and Edit Player screen plus the Character Skin selection dialog.
use super::{
    Action, Browser, Field, PlayerErrorLabel, PlayerTarget, PreviewImage, SkinPreviewImage,
    activate, button, connection_error, edited, localized,
};
use sc_i18n::i18n::{I18n, Localized};
use sc_core::player_profile;
use sc_ui_hud::ui::{frontend, label as text};
use bevy::{
    prelude::*,
    text::{EditableText, TextCursorStyle},
    ui_widgets::{Button, TextInput},
};

pub(super) fn draw(
    p: &mut ChildSpawnerCommands,
    browser: &Browser,
    locale: &I18n,
    assets: &AssetServer,
    portrait: Option<&Handle<Image>>,
) {
    let Some(form) = &browser.player_setup else {
        return;
    };
    let is_edit = form.is_edit();
    p.spawn(Node {
        flex_grow: 1.,
        width: Val::Percent(100.),
        max_width: Val::Px(860.),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        column_gap: Val::Px(24.),
        ..default()
    })
    .with_children(|p| {
        let mut preview = p.spawn((
            PreviewImage,
            Node {
                width: Val::Px(150.),
                height: Val::Px(330.),
                flex_shrink: 0.,
                ..default()
            },
        ));
        if let Some(target) = portrait {
            preview.insert(ImageNode::new(target.clone()));
        }
        p.spawn(Node {
            flex_grow: 1.,
            flex_basis: Val::Px(0.),
            min_width: Val::Px(0.),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(12.),
            ..default()
        })
        .with_children(|p| {
            // Sex row
            row(p, "ui-player-sex", |p| {
                let sex_key = if form.female {
                    "ui-vitals-female"
                } else {
                    "ui-vitals-male"
                };
                button(p, sex_key, 280., Action::PlayerSex, false);
            });
            // Name row
            row(p, "ui-player-name", |p| {
                let mut input = p.spawn((
                    TextInput,
                    bevy::input_focus::tab_navigation::TabIndex(0),
                    Field::PlayerName,
                    EditableText::new(&form.name),
                    TextCursorStyle::default(),
                    TextFont::from_font_size(26.),
                    TextColor(Color::WHITE),
                    Node {
                        flex_grow: 1.,
                        flex_basis: Val::Px(0.),
                        min_width: Val::Px(200.),
                        height: Val::Px(48.),
                        padding: UiRect::horizontal(Val::Px(10.)),
                        border: UiRect::all(Val::Px(2.)),
                        ..default()
                    },
                    BackgroundColor(Color::srgb_u8(28, 29, 28)),
                    BorderColor::all(Color::srgb_u8(100, 104, 100)),
                ));
                input.observe(edited);
                #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
                input.observe(sc_ui_hud::web_touch::edit_text(
                    "ui-player-name",
                    false,
                ));
            });
            // Character Skin row
            row(p, "ui-player-skin", |p| {
                p.spawn((
                    text(player_profile::skin_name(&form.skin, form.female), 24.),
                    Node {
                        flex_grow: 1.,
                        ..default()
                    },
                ));
                ellipsis_button(p, Action::PlayerSkinOpen);
            });
            // Class description
            let desc_key = if form.female {
                "ui-player-female-description"
            } else {
                "ui-player-male-description"
            };
            p.spawn((
                sc_ui_hud::ui::text(
                    sc_ui_hud::ui::widen_word_spaces(locale.text(desc_key), locale),
                    18.,
                ),
                TextColor(Color::srgb_u8(150, 150, 150)),
                TextLayout::justify(Justify::Center),
                Node {
                    width: Val::Percent(100.),
                    margin: UiRect::top(Val::Px(10.)),
                    ..default()
                },
                Pickable::IGNORE,
            ));
            let status = connection_error(&browser.error, locale);
            p.spawn((
                PlayerErrorLabel,
                text(&status, 18.),
                TextColor(Color::srgb(1., 0.3, 0.3)),
            ));
        });
    });
    // Bottom action buttons
    p.spawn(Node {
        column_gap: Val::Px(20.),
        justify_content: JustifyContent::Center,
        margin: UiRect::bottom(Val::Px(6.)),
        ..default()
    })
    .with_children(|p| {
        if is_edit {
            button(p, "ui-world-apply", 240., Action::PlayerApply, true);
            button(p, "ui-player-delete", 240., Action::PlayerDelete, false);
        } else {
            p.spawn((
                Button,
                Action::PlayerPlay,
                frontend::button(310., 48., frontend::ButtonStyle::Green),
            ))
            .with_children(|p| frontend::label(p, "ui-player-play", 24.))
            .observe(activate);
        }
    });
    let _ = (assets, matches!(form.target, PlayerTarget::EnterLocal(_)));
}

pub(super) fn draw_skin_dialog(
    p: &mut ChildSpawnerCommands,
    browser: &Browser,
    portrait: Option<&sc_render::clothing_view::Presentation>,
) {
    let Some(form) = &browser.player_setup else {
        return;
    };
    if !form.skin_open {
        return;
    }
    let selected_id = player_profile::normalize_skin(&form.skin, form.female);
    let dialog = frontend::list_dialog(
        p,
        (Text::new(""), Localized("ui-player-select-skin")),
        540.,
        380.,
        |p| {
            for (slot, (index, skin)) in player_profile::SKINS
                .iter()
                .enumerate()
                .filter(|(_, skin)| skin.female == form.female)
                .enumerate()
            {
                let selected = skin.id == selected_id;
                p.spawn((
                    Button,
                    Action::PlayerSkinChoose(index),
                    Node {
                        width: Val::Percent(100.),
                        height: Val::Px(68.),
                        flex_shrink: 0.,
                        padding: UiRect::horizontal(Val::Px(12.)),
                        column_gap: Val::Px(16.),
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(if selected {
                        Color::srgba_u8(50, 150, 35, 90)
                    } else {
                        Color::NONE
                    }),
                ))
                .with_children(|p| {
                    p.spawn((
                        Node {
                            width: Val::Px(56.),
                            height: Val::Px(56.),
                            border: UiRect::all(Val::Px(1.)),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                        BorderColor::all(Color::WHITE.with_alpha(0.25)),
                        Pickable::IGNORE,
                    ))
                    .with_children(|p| {
                        let mut preview = p.spawn((
                            SkinPreviewImage(slot),
                            Node {
                                width: Val::Px(30.),
                                height: Val::Px(54.),
                                ..default()
                            },
                            Pickable::IGNORE,
                        ));
                        if let Some(target) = portrait.and_then(|p| p.skin_target(slot)) {
                            preview.insert(ImageNode::new(target.clone()));
                        }
                    });
                    p.spawn((
                        Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(2.),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|p| {
                        p.spawn(text(skin.name, 24.));
                        p.spawn((
                            text("64x64", 18.),
                            TextColor(Color::srgb_u8(128, 128, 128)),
                        ));
                    });
                })
                .observe(activate);
            }
        },
    );
    p.commands()
        .entity(dialog.backdrop)
        .insert((Button, Action::Back))
        .observe(activate);
}

fn row(
    p: &mut ChildSpawnerCommands,
    label_key: &'static str,
    content: impl FnOnce(&mut ChildSpawnerCommands),
) {
    p.spawn(Node {
        width: Val::Percent(100.),
        align_items: AlignItems::Center,
        column_gap: Val::Px(20.),
        ..default()
    })
    .with_children(|p| {
        p.spawn((
            localized(label_key, 20.),
            TextLayout::justify(Justify::Right),
            Node {
                width: Val::Px(170.),
                flex_shrink: 0.,
                ..default()
            },
        ));
        p.spawn(Node {
            flex_grow: 1.,
            flex_basis: Val::Px(0.),
            min_width: Val::Px(0.),
            align_items: AlignItems::Center,
            column_gap: Val::Px(12.),
            ..default()
        })
        .with_children(content);
    });
}

fn ellipsis_button(p: &mut ChildSpawnerCommands, action: Action) {
    p.spawn((
        Button,
        action,
        frontend::button(70., 48., frontend::ButtonStyle::Neutral),
    ))
    .with_children(|p| {
        p.spawn((text("...", 22.), frontend::shadow()));
    })
    .observe(activate);
}
