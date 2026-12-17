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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selector {
    Mode,
    Balance,
    JoinAccess,
}

impl Selector {
    pub(super) fn enabled(self, page: Page, browser: &Browser) -> bool {
        match self {
            Self::Mode => {
                page == Page::NewWorld || page == Page::Properties && browser.can_edit_mode()
            }
            Self::Balance => page == Page::WorldOptions,
            Self::JoinAccess => page == Page::WorldOptions && !browser.is_web_local_world(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BalanceMode {
    Preset(Preset),
    Custom,
}

impl From<&Balance> for BalanceMode {
    fn from(balance: &Balance) -> Self {
        match *balance {
            Balance::Preset(preset) => Self::Preset(preset),
            Balance::Custom { .. } => Self::Custom,
        }
    }
}

impl BalanceMode {
    fn key(self) -> &'static str {
        match self {
            Self::Preset(Preset::Sc24) => "ui-option-balance-sc24",
            Self::Preset(Preset::Sc25) => "ui-option-balance-sc25",
            Self::Custom => "ui-option-balance-custom",
        }
    }
}

fn join_access_key(access: JoinAccess) -> &'static str {
    match access {
        JoinAccess::Allowed => "ui-option-join-allowed",
        JoinAccess::PasswordRequired => "ui-option-join-password-required",
        JoinAccess::NotAllowed => "ui-option-join-not-allowed",
    }
}

pub(super) fn selection_dialog(
    commands: &mut Commands,
    selector: Selector,
    page: Page,
    form: &Settings,
    locale: &I18n,
) -> frontend::ModalDialog {
    let title = match selector {
        Selector::Mode => "ui-world-select-mode",
        Selector::Balance => "ui-world-select-balance",
        Selector::JoinAccess => "ui-world-select-join-access",
    };
    frontend::modal_list_dialog(
        commands,
        (Text::new(""), Localized(title)),
        620.,
        420.,
        |p| {
            let mut row = |key, description, action, selected| {
                let style = if selected {
                    frontend::ButtonStyle::Green
                } else {
                    frontend::ButtonStyle::Neutral
                };
                let node = Node {
                    width: Val::Percent(100.),
                    padding: UiRect::axes(px(14.), px(12.)),
                    margin: UiRect::bottom(px(4.)),
                    flex_shrink: 0.,
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(4.),
                    ..default()
                };
                p.spawn((Button, action, frontend::styled_button(node, style)))
                    .with_child((localized(key, 30.), TextLayout::justify(Justify::Center)))
                    .with_child((
                        Node {
                            max_width: Val::Percent(100.),
                            ..default()
                        },
                        Pickable::IGNORE,
                        children![(
                            sc_ui_hud::ui::text(
                                sc_ui_hud::ui::widen_word_spaces(description, locale),
                                18.,
                            ),
                            TextColor(Color::srgb_u8(225, 225, 225)),
                            TextLayout::justify(Justify::Center),
                            Pickable::IGNORE,
                        )],
                    ))
                    .observe(activate);
            };
            match selector {
                Selector::Mode => {
                    use sc_world::world_browser::{EDIT_MODES, NEW_MODES};
                    let modes = if page == Page::Properties {
                        &EDIT_MODES[..]
                    } else {
                        &NEW_MODES[..]
                    };
                    for &mode in modes {
                        row(
                            mode_key(mode),
                            locale.mode_description(Mode::ALL[mode as usize]),
                            Action::Choose(mode),
                            mode == form.mode,
                        );
                    }
                }
                Selector::Balance => {
                    use BalanceMode::{Custom, Preset as Base};
                    for mode in [Base(Preset::Sc24), Base(Preset::Sc25), Custom] {
                        let key = mode.key();
                        row(
                            key,
                            locale.text(&format!("{key}-description")),
                            Action::ChooseBalance(mode),
                            mode == BalanceMode::from(&form.balance),
                        );
                    }
                }
                Selector::JoinAccess => {
                    for access in JoinAccess::ALL {
                        let key = join_access_key(access);
                        row(
                            key,
                            locale.text(&format!("{key}-description")),
                            Action::ChooseJoinAccess(access),
                            access == form.join_access,
                        );
                    }
                }
            }
        },
    )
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
    let password_enabled = !web_local && browser.form.join_access == JoinAccess::PasswordRequired;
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
                    option_button(
                        p,
                        crate::client_options::state_key(on),
                        Action::Extension(option),
                    );
                });
            }
        }
        option_rows::row(p, "ui-option-balance", LABEL_COLOR, |p| {
            let mode = BalanceMode::from(&browser.form.balance);
            option_button(p, mode.key(), Action::OpenList(Selector::Balance));
        });
        if let Balance::Custom { base, .. } = browser.form.balance {
            let base_key = BalanceMode::Preset(base).key();
            option_rows::row(p, "ui-option-balance-base", LABEL_COLOR, |p| {
                option_button(p, base_key, Action::CycleBalanceBase);
            });
            let detail_key = if browser.is_read_only() {
                "ui-option-balance-view"
            } else {
                "ui-option-balance-edit"
            };
            option_rows::row(p, "ui-option-balance-weapons", LABEL_COLOR, |p| {
                option_button(p, detail_key, Action::OpenBalanceWeapons);
            });
        }
        option_rows::row(p, "ui-option-join-access", LABEL_COLOR, |p| {
            option_button(
                p,
                join_access_key(browser.form.join_access),
                Action::OpenList(Selector::JoinAccess),
            );
        });
        let password_enabled = password_enabled && !browser.is_read_only();
        let password_color = if password_enabled {
            LABEL_COLOR
        } else {
            Color::srgb_u8(100, 100, 100)
        };
        option_rows::row(p, "ui-option-join-password", password_color, |p| {
            text_field(
                p,
                Field::JoinPassword,
                &browser.join_password,
                px(option_rows::BUTTON_WIDTH),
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
        FieldDisplay::JoinDescription,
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
