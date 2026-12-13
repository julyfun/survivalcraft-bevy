//! Desktop layout only; switches and persistence belong to Settings and Library.
use super::*;
pub(super) fn value_key(option: PlayerOption, form: &Settings) -> &'static str {
    match (option, option.value(form)) {
        (PlayerOption::Respawn, false) => "ui-option-not-allowed",
        (PlayerOption::FriendlyFire, false) => "ui-option-disallowed",
        (PlayerOption::Mechanics, true) => "ui-option-enabled",
        (PlayerOption::Mechanics, false) => "ui-option-disabled",
        (_, true) => "ui-option-allowed",
    }
}
fn label_key(option: PlayerOption) -> &'static str {
    match option {
        PlayerOption::Respawn => "ui-option-respawn",
        PlayerOption::Mechanics => "ui-option-mechanics",
        PlayerOption::FriendlyFire => "ui-option-friendly-fire",
    }
}
pub(super) fn join_access_key(access: sc_world::server_management::JoinAccess) -> &'static str {
    use sc_world::server_management::JoinAccess;
    match access {
        JoinAccess::Allowed => "ui-option-join-allowed",
        JoinAccess::PasswordRequired => "ui-option-join-password-required",
        JoinAccess::NotAllowed => "ui-option-join-not-allowed",
    }
}
pub(super) fn description_key(option: PlayerOption) -> &'static str {
    match option {
        PlayerOption::Respawn => "ui-option-respawn-description",
        PlayerOption::Mechanics => "ui-option-mechanics-description",
        PlayerOption::FriendlyFire => "ui-option-friendly-fire-description",
    }
}
pub(super) fn draw(
    p: &mut ChildSpawnerCommands,
    browser: &Browser,
    locale: &I18n,
    scroll: (MenuScroll, ScrollPosition),
) {
    let web_local = browser.is_web_local_world();
    let password_enabled = !web_local
        && browser.form.join_access == sc_world::server_management::JoinAccess::PasswordRequired;
    p.spawn((
        Node {
            width: Val::Percent(100.),
            max_width: Val::Px(1000.),
            flex_grow: 1.,
            flex_basis: Val::Px(0.),
            overflow: Overflow::scroll_y(),
            padding: UiRect::all(Val::Px(20.)),
            border: UiRect::all(Val::Px(2.)),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(6.),
            align_items: AlignItems::Center,
            ..default()
        },
        scroll,
        BackgroundColor(Color::srgba(0.05, 0.06, 0.04, 0.75)),
        BorderColor::all(Color::srgb_u8(100, 104, 100)),
    ))
    .with_children(|p| {
        for option in PlayerOption::ALL {
            if !option.available(&browser.form) {
                continue;
            }
            p.spawn(Node {
                column_gap: Val::Px(20.),
                align_items: AlignItems::Center,
                flex_shrink: 0.,
                ..default()
            })
            .with_children(|p| {
                p.spawn((
                    localized(label_key(option), 24.),
                    TextColor(Color::srgb_u8(160, 160, 160)),
                    Node {
                        width: Val::Px(410.),
                        ..default()
                    },
                ));
                button(
                    p,
                    value_key(option, &browser.form),
                    310.,
                    Action::PlayerOption(option),
                );
            });
        }
        p.spawn(Node {
            column_gap: Val::Px(20.),
            align_items: AlignItems::Center,
            flex_shrink: 0.,
            ..default()
        })
        .with_children(|p| {
            p.spawn((
                localized("ui-option-join-access", 24.),
                TextColor(Color::srgb_u8(160, 160, 160)),
                Node {
                    width: Val::Px(410.),
                    ..default()
                },
            ));
            button(
                p,
                join_access_key(browser.form.join_access),
                310.,
                Action::CycleJoinAccess,
            );
        });
        p.spawn(Node {
            column_gap: Val::Px(20.),
            align_items: AlignItems::Center,
            flex_shrink: 0.,
            ..default()
        })
        .with_children(|p| {
            p.spawn((
                localized("ui-option-join-password", 24.),
                TextColor(if password_enabled {
                    Color::srgb_u8(160, 160, 160)
                } else {
                    Color::srgb_u8(100, 100, 100)
                }),
                Node {
                    width: Val::Px(410.),
                    ..default()
                },
            ));
            inline_password_input(
                p,
                "ui-option-join-password",
                Field::JoinPassword,
                &browser.join_password,
                310.,
                password_enabled,
            );
        });
    });
    let description = browser
        .options_description
        .or(web_local.then_some("ui-option-join-access-web-disabled"))
        .map(|key| locale.text(key))
        .unwrap_or_default();
    p.spawn((
        text(&description, 20.),
        TextColor(Color::srgb_u8(160, 160, 160)),
        Node {
            height: Val::Px(80.),
            max_width: Val::Px(900.),
            margin: UiRect::vertical(Val::Px(10.)),
            flex_shrink: 0.,
            ..default()
        },
    ));
}
