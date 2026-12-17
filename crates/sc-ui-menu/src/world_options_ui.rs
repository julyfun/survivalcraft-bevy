//! Desktop layout only; switches and persistence belong to Settings and Library.
use super::*;
use crate::option_rows;
use bevy::ui_widgets::{
    Slider, SliderPrecision, SliderRange, SliderStep, SliderThumb, SliderValue, TrackClick,
    ValueChange,
};
use sc_world::calendar::{MAX_YEAR, YEAR_DAYS};

pub(super) const SEASON_GRADIENT: &str = "imported/Textures/Gui/SeasonsSlider.png";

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
            let mut row = |key, description, action| {
                let node = Node {
                    width: Val::Percent(100.),
                    padding: UiRect::axes(px(14.), px(12.)),
                    flex_shrink: 0.,
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(4.),
                    ..default()
                };
                p.spawn((Button, action, node, BackgroundColor(Color::NONE)))
                    .with_child((localized(key, 30.), TextLayout::justify(Justify::Center)))
                    .with_child((
                        text(&sc_ui_hud::ui::widen_word_spaces(description, locale), 18.),
                        TextColor(Color::srgb_u8(144, 144, 144)),
                        TextLayout::justify(Justify::Center),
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

#[derive(Component, Clone, Copy, PartialEq)]
enum SeasonSlider {
    Days,
    Year,
}

impl SeasonSlider {
    fn label(self, form: &Settings, locale: &I18n) -> String {
        match self {
            Self::Days => form.year_days.to_string(),
            Self::Year => sc_ui_hud::ui::pause::season_name(locale, form.year, form.seasons),
        }
    }

    fn enabled(self, browser: &Browser) -> bool {
        browser.can_edit_seasons() && (self == Self::Year || browser.form.seasons)
    }

    fn draw(
        self,
        p: &mut ChildSpawnerCommands,
        browser: &Browser,
        locale: &I18n,
        assets: &AssetServer,
    ) {
        let form = &browser.form;
        let enabled = self.enabled(browser);
        let (key, value, max, precision) = match self {
            Self::Days => (
                "ui-option-year-days",
                YEAR_DAYS.partition_point(|&days| days < form.year_days) as f32,
                (YEAR_DAYS.len() - 1) as f32,
                0,
            ),
            Self::Year => (
                if browser.options_parent == Some(Page::NewWorld) {
                    "ui-option-initial-season"
                } else {
                    "ui-option-current-season"
                },
                form.year.min(MAX_YEAR),
                MAX_YEAR,
                3,
            ),
        };
        option_rows::row(p, key, LABEL_COLOR, |p| {
            let gradient = self == Self::Year;
            let mut slider = option_rows::slider(
                p,
                (
                    self,
                    Slider {
                        track_click: TrackClick::Snap,
                        ..default()
                    },
                    SliderRange::new(0., max),
                    SliderStep(if gradient { 0.001 } else { 1. }),
                    SliderPrecision(precision),
                    SliderValue(value),
                ),
                (
                    Node {
                        width: percent(100.),
                        height: px(if gradient { 18. } else { 6. }),
                        ..default()
                    },
                    if !enabled {
                        ImageNode::solid_color(LABEL_COLOR)
                    } else if gradient {
                        ImageNode::new(assets.load(SEASON_GRADIENT))
                    } else {
                        ImageNode::solid_color(Color::srgb_u8(24, 112, 0))
                    },
                ),
                (self, frontend::slider_thumb_at(percent(100. * value / max))),
            );
            if enabled {
                slider.observe(slide);
            } else {
                slider.insert(InteractionDisabled);
            }
            p.spawn((
                self,
                text(&self.label(form, locale), option_rows::LABEL_SIZE),
                TextColor(if enabled {
                    Color::WHITE
                } else {
                    frontend::DISABLED_TEXT
                }),
                Node {
                    width: px(130.),
                    flex_shrink: 0.,
                    ..default()
                },
            ));
        });
    }
}

fn slide(
    event: On<ValueChange<f32>>,
    mut browser: ResMut<Browser>,
    locale: Res<I18n>,
    mut commands: Commands,
    sliders: Query<(&SeasonSlider, &SliderRange)>,
    mut thumbs: Query<(&SeasonSlider, &mut Node), With<SliderThumb>>,
    mut labels: Query<(&SeasonSlider, &mut Text)>,
) {
    let Ok((&setting, range)) = sliders.get(event.source) else {
        return;
    };
    if !setting.enabled(&browser) {
        return;
    }
    let value = range.clamp(event.value);
    commands.entity(event.source).insert(SliderValue(value));
    match setting {
        SeasonSlider::Days => browser.form.year_days = YEAR_DAYS[value.round() as usize],
        SeasonSlider::Year => browser.form.year = value,
    }
    for (&key, mut thumb) in &mut thumbs {
        if key == setting {
            thumb.left = percent(100. * range.thumb_position(value));
        }
    }
    for (&key, mut label) in &mut labels {
        if key == setting {
            sc_i18n::native_fonts::set_text(&mut label, &setting.label(&browser.form, &locale));
        }
    }
}

pub(super) fn draw(
    p: &mut ChildSpawnerCommands,
    browser: &Browser,
    locale: &I18n,
    assets: &AssetServer,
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
        option_rows::row(p, "ui-option-seasons", LABEL_COLOR, |p| {
            option_button(
                p,
                crate::client_options::state_key(browser.form.seasons),
                Action::Seasons,
            );
        });
        SeasonSlider::Days.draw(p, browser, locale, assets);
        SeasonSlider::Year.draw(p, browser, locale, assets);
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
