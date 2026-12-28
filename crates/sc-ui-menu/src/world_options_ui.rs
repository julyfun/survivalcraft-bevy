//! Desktop layout only; switches and persistence belong to Settings and Library.
use super::*;
use crate::{client_options::state_key, option_rows};
use bevy::ui_widgets::{SliderRange, SliderStep, SliderValue, ValueChange};
use sc_world::geography::{
    BIOME_SIZES, ISLAND_SIZES, SURFACE_BLOCKS, is_flat_terrain, is_island_terrain,
};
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
        (PlayerOption::ShareMap, false) => "ui-option-disabled",
        (PlayerOption::ShareMap, true) => "ui-option-enabled",
        (_, true) => "ui-option-allowed",
    }
}
fn label_key(option: PlayerOption) -> &'static str {
    match option {
        PlayerOption::Respawn => "ui-option-respawn",
        PlayerOption::Mechanics => "ui-option-mechanics",
        PlayerOption::FriendlyFire => "ui-option-friendly-fire",
        PlayerOption::ShareMap => "ui-option-share-map",
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WorldOptionsTab {
    #[default]
    Terrain,
    Rules,
    Multiplayer,
    Mods,
}

impl WorldOptionsTab {
    pub const ALL: [Self; 4] = [Self::Terrain, Self::Rules, Self::Multiplayer, Self::Mods];

    pub(super) fn label_key(self) -> &'static str {
        match self {
            Self::Terrain => "ui-world-options-tab-terrain",
            Self::Rules => "ui-world-options-tab-rules",
            Self::Multiplayer => "ui-world-options-tab-multiplayer",
            Self::Mods => "ui-world-options-tab-mods",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selector {
    Mode,
    Terrain,
    Surface,
    LiveTerrain,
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
            Self::LiveTerrain | Self::Balance => page == Page::WorldOptions,
            Self::JoinAccess => page == Page::WorldOptions && !browser.is_web_local_world(),
        }
    }
}

fn preset_key(preset: Preset) -> &'static str {
    match preset {
        Preset::Sc24 => "ui-option-balance-sc24",
        Preset::Sc25 => "ui-option-balance-sc25",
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
    option_rows::selection_dialog(commands, |p| {
        let mut row = |name: String, description: String, action| {
            let disabled =
                matches!(action, Action::Terrain(mode) if !browser.form.allows_terrain(mode));
            let description = if disabled {
                locale.text("ui-option-flat-creative")
            } else {
                description
            };
            option_rows::selection_row(p, locale, &name, description, action, disabled)
                .observe(activate);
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
            Selector::LiveTerrain => {
                for distance in LiveDistance::ALL {
                    row(
                        option_rows::distance_label(locale, distance as i32),
                        String::new(),
                        Action::ChooseLiveTerrain(distance),
                    );
                }
            }
            Selector::Balance => {
                for preset in Preset::ALL {
                    let key = preset_key(preset);
                    row(
                        locale.text(key),
                        locale.text(&format!("{key}-description")),
                        Action::ChooseBalance(preset),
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
    })
}

pub(super) fn description_key(option: PlayerOption) -> &'static str {
    match option {
        PlayerOption::Respawn => "ui-option-respawn-description",
        PlayerOption::Mechanics => "ui-option-mechanics-description",
        PlayerOption::FriendlyFire => "ui-option-friendly-fire-description",
        PlayerOption::ShareMap => "ui-option-share-map-description",
    }
}

fn label_color(enabled: bool) -> Color {
    if enabled {
        LABEL_COLOR
    } else {
        Color::srgb_u8(100, 100, 100)
    }
}

fn button_row(
    p: &mut ChildSpawnerCommands,
    browser: &Browser,
    label: &'static str,
    action: Action,
    value: impl Bundle,
) {
    let enabled = action.option_enabled(Page::WorldOptions, browser);
    option_rows::row(p, label, label_color(enabled), |p| {
        p.spawn((option_rows::button(), action))
            .with_child(value)
            .observe(activate);
    });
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

    fn applicable(self, form: &Settings) -> bool {
        match self {
            Self::Days => form.seasons,
            Self::Island(_) => is_island_terrain(form.terrain),
            Self::Level | Self::Roughness => is_flat_terrain(form.terrain),
            Self::Biome => !is_flat_terrain(form.terrain),
            Self::Year | Self::Temperature | Self::Humidity | Self::SeaLevel => true,
        }
    }

    fn editable(self, browser: &Browser) -> bool {
        match self {
            Self::Days | Self::Year => browser.can_edit_seasons(),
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
        if !self.applicable(form) {
            return;
        }
        let enabled = self.editable(browser);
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
        option_rows::row(p, key, label_color(enabled), |p| {
            let gradient = self == Self::Year;
            let range = SliderRange::new(min, max);
            let controls = (
                self,
                range,
                SliderStep(if gradient { 0.001 } else { 1. }),
                SliderValue(value),
            );
            let mut slider = if gradient && enabled {
                option_rows::slider(
                    p,
                    controls,
                    ImageNode::new(assets.load(SEASON_GRADIENT)).with_mode(NodeImageMode::Stretch),
                    enabled,
                )
            } else {
                let color = if enabled {
                    option_rows::TRACK_COLOR
                } else {
                    LABEL_COLOR
                };
                option_rows::slider(p, controls, BackgroundColor(color), enabled)
            };
            if enabled {
                slider.observe(slide);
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
                    max_width: percent(100.),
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
    mut feedback: option_rows::SliderFeedback,
    sliders: Query<(&WorldSlider, &SliderRange, &SliderValue)>,
    mut labels: Query<(&WorldSlider, &mut Text)>,
) {
    if browser.selector.is_some() {
        return;
    }
    let Ok((&setting, range, displayed)) = sliders.get(event.source) else {
        return;
    };
    if !setting.applicable(&browser.form) || !setting.editable(&browser) {
        return;
    }
    let mut value = range.clamp(event.value);
    let changed = if setting == WorldSlider::Year {
        feedback.set_silently(event.source, displayed.0, value)
    } else {
        value = value.round();
        feedback.set(event.source, displayed.0, value)
    };
    if !changed {
        return;
    }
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
    creatures: &sc_world::creatures::CreatureDefs,
    scroll: (MenuScroll, ScrollPosition),
) {
    let tab = browser.options_tab;
    let web_local = browser.is_web_local_world();
    crate::tab_bar(
        p,
        WorldOptionsTab::ALL.map(|item| (item.label_key(), Action::WorldOptionsTab(item), item == tab)),
        |mut button| {
            button.observe(activate);
        },
    );
    p.spawn((frontend::list_panel(), scroll))
        .with_children(|p| {
            p.spawn(Node {
                width: percent(100.),
                flex_grow: 1.,
                flex_shrink: 0.,
                padding: UiRect::all(px(16.)),
                flex_direction: FlexDirection::Column,
                row_gap: px(option_rows::GAP),
                ..default()
            })
            .with_children(|p| {
                let button = |p: &mut ChildSpawnerCommands, label, key, action| {
                    button_row(
                        p,
                        browser,
                        label,
                        action,
                        (option_rows::value(), Localized(key)),
                    );
                };
                let form = &browser.form;
                match tab {
                    WorldOptionsTab::Terrain => {
                        button(
                            p,
                            "ui-pause-stat-terrain",
                            pause::TERRAIN_KEYS[form.terrain as usize],
                            Action::OpenList(Selector::Terrain),
                        );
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
                            button_row(
                                p,
                                browser,
                                key,
                                action,
                                frontend::button_text(&pause::block_name(locale, id), option_rows::VALUE_SIZE),
                            );
                        }
                        for slider in [
                            WorldSlider::Temperature,
                            WorldSlider::Humidity,
                            WorldSlider::Biome,
                            WorldSlider::SeaLevel,
                        ] {
                            slider.draw(p, browser, locale, assets);
                        }
                        button(
                            p,
                            "ui-option-seasons",
                            state_key(form.seasons),
                            Action::Seasons,
                        );
                        WorldSlider::Days.draw(p, browser, locale, assets);
                        WorldSlider::Year.draw(p, browser, locale, assets);
                    }
                    WorldOptionsTab::Rules => {
                        let player_option = |p: &mut ChildSpawnerCommands, option: PlayerOption| {
                            if option.available(form) {
                                button(
                                    p,
                                    label_key(option),
                                    value_key(option, form),
                                    Action::PlayerOption(option),
                                );
                            }
                        };
                        player_option(p, PlayerOption::Respawn);
                        player_option(p, PlayerOption::Mechanics);
                        button(
                            p,
                            "ui-option-supernatural",
                            state_key(form.supernatural),
                            Action::Supernatural,
                        );
                        player_option(p, PlayerOption::FriendlyFire);
                        player_option(p, PlayerOption::ShareMap);
                        button(
                            p,
                            "ui-option-balance",
                            match form.balance.matching_preset(creatures) {
                                Ok(Some(preset)) => preset_key(preset),
                                Ok(None) => "ui-option-balance-custom",
                                Err(_) => "ui-operation-failed",
                            },
                            Action::OpenList(Selector::Balance),
                        );
                        button(
                            p,
                            "ui-option-balance-weapons",
                            "ui-option-balance-details",
                            Action::OpenBalanceWeapons,
                        );
                    }
                    WorldOptionsTab::Multiplayer => {
                        button(
                            p,
                            "ui-option-join-access",
                            join_access_key(form.join_access),
                            Action::OpenList(Selector::JoinAccess),
                        );
                        let editable = !web_local && !browser.is_read_only();
                        for (key, field, value, enabled) in [
                            (
                                "ui-option-max-players",
                                Field::MaxPlayers,
                                &browser.max_players,
                                editable,
                            ),
                            (
                                "ui-option-join-password",
                                Field::JoinPassword,
                                &browser.join_password,
                                editable && form.join_access == JoinAccess::PasswordRequired,
                            ),
                        ] {
                            option_rows::row(p, key, label_color(enabled), |p| {
                                text_field(p, field, value, percent(100.), enabled);
                            });
                        }
                        let live = form.live_terrain;
                        button_row(
                            p,
                            browser,
                            "ui-option-live-distance",
                            Action::OpenList(Selector::LiveTerrain),
                            frontend::button_text(
                                &option_rows::distance_label(locale, live as i32),
                                option_rows::VALUE_SIZE,
                            ),
                        );
                        if browser.options_parent == Some(Page::Properties) {
                            button(
                                p,
                                "ui-saved-characters",
                                "ui-character-management",
                                Action::ManageCharacters,
                            );
                        }
                    }
                    WorldOptionsTab::Mods => {
                        for option in sc_world::extensions::options() {
                            let on = option.enabled(&form.extensions);
                            if option.enabled(&browser.capabilities)
                                && (on || !form.extensions.contains_key(option.id))
                            {
                                button(p, option.label, state_key(on), Action::Extension(option));
                            }
                        }
                        world_mods_ui::draw_section(p, browser, locale);
                    }
                }
            });
        });
    match tab {
        WorldOptionsTab::Terrain => {
            if browser.server_world().is_some() {
                error_label(p);
            }
        }
        WorldOptionsTab::Rules | WorldOptionsTab::Multiplayer => {
            if browser.server_world().is_some() {
                error_label(p);
            }
            let description = browser
                .options_description
                .or((tab == WorldOptionsTab::Multiplayer && web_local)
                    .then_some("ui-option-join-access-web-disabled"))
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
        WorldOptionsTab::Mods => {
            if let Some(key) = browser.options_description {
                p.spawn((
                    text(&locale.text(key), option_rows::LABEL_SIZE),
                    TextColor(LABEL_COLOR),
                    Node {
                        max_width: Val::Px(900.),
                        margin: UiRect::vertical(Val::Px(10.)),
                        flex_shrink: 0.,
                        ..default()
                    },
                ));
            }
            world_mods_ui::draw_error(p, browser, locale);
        }
    }
}
