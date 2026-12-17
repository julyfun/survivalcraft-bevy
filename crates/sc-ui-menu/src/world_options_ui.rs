//! Desktop layout only; switches and persistence belong to Settings and Library.
use super::*;
use crate::option_rows;
use bevy::ui_widgets::{
    Slider, SliderPrecision, SliderRange, SliderStep, SliderThumb, SliderValue, TrackClick,
    ValueChange,
};
use sc_core::noise::{BIOME_SIZES, ISLAND_SIZES, SURFACE_BLOCKS};
use sc_ui_hud::ui::pause;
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
    Terrain,
    Surface,
    Balance,
    JoinAccess,
}

impl Selector {
    pub(super) fn enabled(self, page: Page, browser: &Browser) -> bool {
        match self {
            Self::Mode => {
                page == Page::NewWorld || page == Page::Properties && browser.can_edit_mode()
            }
            Self::Terrain => page == Page::WorldOptions && browser.can_edit_terrain(),
            Self::Surface => Self::Terrain.enabled(page, browser) && browser.form.terrain >= 2,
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
    browser: &Browser,
    locale: &I18n,
) -> frontend::ModalDialog {
    let title = match selector {
        Selector::Mode => "ui-world-select-mode",
        Selector::Terrain => "ui-pause-stat-terrain",
        Selector::Surface => "ui-option-surface",
        Selector::Balance => "ui-world-select-balance",
        Selector::JoinAccess => "ui-world-select-join-access",
    };
    frontend::modal_list_dialog(
        commands,
        (Text::new(""), Localized(title)),
        620.,
        420.,
        |p| {
            let mut row = |name: String, description: String, action| {
                let disabled =
                    matches!(action, Action::Terrain(mode) if !browser.form.allows_terrain(mode));
                let node = Node {
                    width: Val::Percent(100.),
                    padding: UiRect::axes(px(14.), px(12.)),
                    flex_shrink: 0.,
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(4.),
                    ..default()
                };
                let mut button = p.spawn((Button, action, node, BackgroundColor(Color::NONE)));
                button.with_child((
                    text(&name, 30.),
                    TextColor(if disabled {
                        frontend::DISABLED_TEXT
                    } else {
                        Color::WHITE
                    }),
                    TextLayout::justify(Justify::Center),
                ));
                let description = if disabled {
                    button.insert(InteractionDisabled);
                    locale.text("ui-option-flat-creative")
                } else {
                    button.observe(activate);
                    description
                };
                if !description.is_empty() {
                    button.with_child((
                        text(&sc_ui_hud::ui::widen_word_spaces(description, locale), 18.),
                        TextColor(Color::srgb_u8(144, 144, 144)),
                        TextLayout::justify(Justify::Center),
                    ));
                }
            };
            match selector {
                Selector::Terrain => {
                    for (mode, key) in pause::TERRAIN_KEYS.into_iter().enumerate() {
                        row(locale.text(key), String::new(), Action::Terrain(mode as u8));
                    }
                }
                Selector::Surface => {
                    for id in SURFACE_BLOCKS {
                        row(
                            pause::block_name(locale, id),
                            String::new(),
                            Action::Surface(id),
                        );
                    }
                }
                Selector::Mode => {
                    use sc_world::world_browser::{EDIT_MODES, NEW_MODES};
                    let modes = if page == Page::Properties {
                        &EDIT_MODES[..]
                    } else {
                        &NEW_MODES[..]
                    };
                    for &mode in modes {
                        row(
                            locale.text(mode_key(mode)),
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
                            locale.text(key),
                            locale.text(&format!("{key}-description")),
                            Action::ChooseBalance(mode),
                        );
                    }
                }
                Selector::JoinAccess => {
                    for access in JoinAccess::ALL {
                        let key = join_access_key(access);
                        row(
                            locale.text(key),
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
enum WorldSlider {
    Days,
    Year,
    Temperature,
    Humidity,
    Biome,
    SeaLevel,
    Island(usize),
    Level,
    Roughness,
}

impl WorldSlider {
    fn label(self, form: &Settings, locale: &I18n) -> String {
        match self {
            Self::Island(i) => form.island[i].to_string(),
            Self::Level => form.terrain_level.to_string(),
            Self::Roughness => format!("{:.0}%", form.shore * 100.),
            Self::Days => form.year_days.to_string(),
            Self::Year => pause::season_name(locale, form.year, form.seasons),
            Self::Temperature => pause::offset(locale, form.temperature),
            Self::Humidity => pause::offset(locale, form.humidity),
            Self::Biome => format!("{}×", form.biome),
            Self::SeaLevel => pause::offset(locale, form.sea_level as f32),
        }
    }

    fn enabled(self, browser: &Browser) -> bool {
        match self {
            Self::Days => browser.can_edit_seasons() && browser.form.seasons,
            Self::Year => browser.can_edit_seasons(),
            Self::Island(_) => browser.can_edit_terrain() && matches!(browser.form.terrain, 1 | 3),
            Self::Level | Self::Roughness => {
                browser.can_edit_terrain() && browser.form.terrain >= 2
            }
            Self::Biome => browser.can_edit_terrain() && browser.form.terrain < 2,
            _ => browser.can_edit_terrain(),
        }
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
        let indexed = |key, values: &[f32], value| {
            (
                key,
                values.partition_point(|&v| v < value) as f32,
                0.,
                (values.len() - 1) as f32,
            )
        };
        let (key, value, min, max) = match self {
            Self::Island(i) => indexed(
                ["ui-option-island-ew", "ui-option-island-ns"][i],
                &ISLAND_SIZES,
                form.island[i],
            ),
            Self::Level => ("ui-option-level", form.terrain_level as f32, 2., 252.),
            Self::Roughness => ("ui-option-roughness", form.shore * 100., 0., 100.),
            Self::Days => indexed("ui-option-year-days", &YEAR_DAYS, form.year_days),
            Self::Year => (
                if browser.options_parent == Some(Page::NewWorld) {
                    "ui-option-initial-season"
                } else {
                    "ui-option-current-season"
                },
                form.year.min(MAX_YEAR),
                0.,
                MAX_YEAR,
            ),
            Self::Temperature => ("ui-pause-stat-temperature", form.temperature, -16., 16.),
            Self::Humidity => ("ui-pause-stat-humidity", form.humidity, -16., 16.),
            Self::Biome => indexed("ui-pause-stat-biome", &BIOME_SIZES, form.biome),
            Self::SeaLevel => ("ui-pause-stat-sea", form.sea_level as f32, 0., 16.),
        };
        option_rows::row(p, key, LABEL_COLOR, |p| {
            let gradient = self == Self::Year;
            let range = SliderRange::new(min, max);
            let left = percent(100. * range.thumb_position(value));
            let controls = (
                self,
                Slider {
                    track_click: TrackClick::Snap,
                    ..default()
                },
                range,
                SliderStep(if gradient { 0.001 } else { 1. }),
                SliderPrecision(if gradient { 3 } else { 0 }),
                SliderValue(value),
            );
            let track_node = Node {
                width: percent(100.),
                height: px(if gradient { 18. } else { 6. }),
                ..default()
            };
            let thumb = (self, frontend::slider_thumb_at(left));
            let mut slider = if gradient && enabled {
                option_rows::slider(
                    p,
                    controls,
                    (
                        track_node,
                        ImageNode {
                            image: assets.load(SEASON_GRADIENT),
                            image_mode: NodeImageMode::Stretch,
                            ..default()
                        },
                    ),
                    thumb,
                )
            } else {
                option_rows::slider(
                    p,
                    controls,
                    (
                        track_node,
                        BackgroundColor(if !enabled {
                            LABEL_COLOR
                        } else {
                            Color::srgb_u8(24, 112, 0)
                        }),
                    ),
                    thumb,
                )
            };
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
    sliders: Query<(&WorldSlider, &SliderRange)>,
    mut thumbs: Query<(&WorldSlider, &mut Node), With<SliderThumb>>,
    mut labels: Query<(&WorldSlider, &mut Text)>,
) {
    let Ok((&setting, range)) = sliders.get(event.source) else {
        return;
    };
    if !setting.enabled(&browser) {
        return;
    }
    let value = range.clamp(event.value);
    let value = if setting == WorldSlider::Year {
        value
    } else {
        value.round()
    };
    commands.entity(event.source).insert(SliderValue(value));
    match setting {
        WorldSlider::Island(i) => browser.form.island[i] = ISLAND_SIZES[value as usize],
        WorldSlider::Level => browser.form.terrain_level = value as i32,
        WorldSlider::Roughness => browser.form.shore = value / 100.,
        WorldSlider::Days => browser.form.year_days = YEAR_DAYS[value as usize],
        WorldSlider::Year => browser.form.year = value,
        WorldSlider::Temperature => browser.form.temperature = value,
        WorldSlider::Humidity => browser.form.humidity = value,
        WorldSlider::Biome => browser.form.biome = BIOME_SIZES[value as usize],
        WorldSlider::SeaLevel => browser.form.sea_level = value as i32,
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
        let form = &browser.form;
        option_rows::row(p, "ui-pause-stat-terrain", LABEL_COLOR, |p| {
            option_button(
                p,
                pause::TERRAIN_KEYS[form.terrain as usize],
                Action::OpenList(Selector::Terrain),
            );
        });
        for slider in [
            WorldSlider::Island(0),
            WorldSlider::Island(1),
            WorldSlider::Level,
            WorldSlider::Roughness,
        ] {
            slider.draw(p, browser, locale, assets);
        }
        for (key, id, action) in [
            (
                "ui-option-surface",
                form.terrain_block,
                Action::OpenList(Selector::Surface),
            ),
            ("ui-option-ocean", form.ocean_block, Action::Ocean),
        ] {
            option_rows::row(p, key, LABEL_COLOR, |p| {
                p.spawn((option_rows::button(), action))
                    .with_child(frontend::button_text(
                        &pause::block_name(locale, id),
                        option_rows::VALUE_SIZE,
                    ))
                    .observe(activate);
            });
        }
        for slider in [
            WorldSlider::Temperature,
            WorldSlider::Humidity,
            WorldSlider::Biome,
            WorldSlider::SeaLevel,
        ] {
            slider.draw(p, browser, locale, assets);
        }
        option_rows::row(p, "ui-option-seasons", LABEL_COLOR, |p| {
            option_button(
                p,
                crate::client_options::state_key(browser.form.seasons),
                Action::Seasons,
            );
        });
        WorldSlider::Days.draw(p, browser, locale, assets);
        WorldSlider::Year.draw(p, browser, locale, assets);
        for option in [PlayerOption::Respawn, PlayerOption::Mechanics] {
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
        option_rows::row(p, "ui-option-supernatural", LABEL_COLOR, |p| {
            option_button(
                p,
                crate::client_options::state_key(browser.form.supernatural),
                Action::Supernatural,
            );
        });
        if PlayerOption::FriendlyFire.available(&browser.form) {
            option_rows::row(p, label_key(PlayerOption::FriendlyFire), LABEL_COLOR, |p| {
                option_button(
                    p,
                    value_key(PlayerOption::FriendlyFire, &browser.form),
                    Action::PlayerOption(PlayerOption::FriendlyFire),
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
        let editable = !web_local && !browser.is_read_only();
        for (key, field, value, enabled) in [
            ("ui-option-max-players", Field::MaxPlayers, &browser.max_players, editable),
            (
                "ui-option-join-password",
                Field::JoinPassword,
                &browser.join_password,
                editable && form.join_access == JoinAccess::PasswordRequired,
            ),
        ] {
            let color = if enabled { LABEL_COLOR } else { Color::srgb_u8(100, 100, 100) };
            option_rows::row(p, key, color, |p| {
                text_field(p, field, value, px(option_rows::BUTTON_WIDTH), enabled);
            });
        }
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
