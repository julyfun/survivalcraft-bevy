//! Desktop layout only; switches and persistence belong to Settings and Library.
use super::*;
use crate::option_rows;

const LABEL_COLOR: Color = Color::srgb_u8(128, 128, 128);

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

fn option_button(p: &mut ChildSpawnerCommands, key: &'static str, action: Action) {
    p.spawn((option_rows::button(), action))
        .with_child((option_rows::value(), Localized(key)))
        .observe(activate);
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
            row_gap: Val::Px(option_rows::GAP),
            align_items: AlignItems::Center,
            ..default()
        },
        scroll,
        BackgroundColor(Color::srgba(0.05, 0.06, 0.04, 0.75)),
        BorderColor::all(Color::srgb_u8(100, 104, 100)),
    ))
    .with_children(|p| {
        if browser.options_parent == Some(Page::Properties) {
            option_rows::row(p, "ui-saved-characters", LABEL_COLOR, |p| {
                option_button(p, "ui-character-management", Action::ManageCharacters);
            });
        }
        for option in PlayerOption::ALL {
            if !option.available(&browser.form) {
                continue;
            }
            option_rows::row(p, label_key(option), LABEL_COLOR, |p| {
                option_button(
                    p,
                    value_key(option, &browser.form),
                    Action::PlayerOption(option),
                );
            });
        }
        for option in sc_world::extensions::options() {
            let on = option.enabled(&browser.form.extensions);
            if option.enabled(&browser.capabilities)
                && (on || !browser.form.extensions.contains_key(option.id))
            {
                option_rows::row(p, option.label, LABEL_COLOR, |p| {
                    option_button(p, crate::client_options::state_key(on), Action::Extension(option));
                });
            }
        }
        option_rows::row(p, "ui-option-join-access", LABEL_COLOR, |p| {
            option_button(
                p,
                join_access_key(browser.form.join_access),
                Action::CycleJoinAccess,
            );
        });
        let password_color = if password_enabled {
            LABEL_COLOR
        } else {
            Color::srgb_u8(100, 100, 100)
        };
        option_rows::row(p, "ui-option-join-password", password_color, |p| {
            inline_password_input(
                p,
                "ui-server-join-password",
                Field::JoinPassword,
                &browser.join_password,
                option_rows::BUTTON_WIDTH,
                password_enabled,
            );
        });
    });
    if browser.server_world().is_some() {
        error_label(p);
    }
    let description = browser
        .options_description
        .or(web_local.then_some("ui-option-join-access-web-disabled"))
        .map(|key| locale.text(key))
        .unwrap_or_default();
    p.spawn((
        text(&description, option_rows::LABEL_SIZE),
        TextColor(LABEL_COLOR),
        Node {
            height: Val::Px(80.),
            max_width: Val::Px(900.),
            margin: UiRect::vertical(Val::Px(10.)),
            flex_shrink: 0.,
            ..default()
        },
    ));
}
