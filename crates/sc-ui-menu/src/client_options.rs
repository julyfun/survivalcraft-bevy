//! Client preferences. Simulation options are passed to the authority at creation.
use crate::option_rows;
use bevy::{
    input_focus::tab_navigation::{TabGroup, TabIndex},
    picking::hover::PointerCaptureMap,
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::{
        Activate, Button, ScrollArea, SliderDragState, SliderRange, SliderStep, SliderValue,
        ValueChange,
    },
    window::{MonitorSelection, PresentMode, PrimaryWindow, WindowMode},
};
use sc_client::options::{HorizonDistance, HorizonOptions, SHADERPACK};
use sc_client::{Page, Session};
use sc_i18n::i18n::{I18n, Localized};
use sc_ui_hud::ui::frontend::{self, ButtonStyle};
use sc_ui_hud::ui::panel_motion::Motion;

pub use sc_client::options::{Controls, Options, ViewDistance};

#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
#[wasm_bindgen::prelude::wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = window, js_name = loadGameViewDistance)]
    fn load_view_distance() -> Option<u16>;
    #[wasm_bindgen(js_namespace = window, js_name = saveGameViewDistance)]
    fn save_view_distance(meters: u16) -> bool;
    #[wasm_bindgen(js_namespace = window, js_name = loadGameTouchControls)]
    fn load_touch_controls() -> bool;
    #[wasm_bindgen(js_namespace = window, js_name = saveGameTouchControls)]
    fn save_touch_controls(touch: bool) -> bool;
    #[wasm_bindgen(js_namespace = window, js_name = gameIsMobile)]
    fn web_mobile() -> bool;
    #[wasm_bindgen(js_namespace = window, js_name = loadGameUiScale)]
    fn load_ui_scale() -> Option<f32>;
    #[wasm_bindgen(js_namespace = window, js_name = saveGameUiScale)]
    fn save_ui_scale(scale: f32) -> bool;
    #[wasm_bindgen(js_namespace = window, js_name = loadGameDarkAreaBrightness)]
    fn load_dark_area_brightness() -> Option<f32>;
    #[wasm_bindgen(js_namespace = window, js_name = saveGameDarkAreaBrightness)]
    fn save_dark_area_brightness(brightness: f32) -> bool;
    #[wasm_bindgen(js_namespace = window, js_name = loadGameMoveSensitivity)]
    fn load_move_sensitivity() -> Option<f32>;
    #[wasm_bindgen(js_namespace = window, js_name = saveGameMoveSensitivity)]
    fn save_move_sensitivity(value: f32) -> bool;
    #[wasm_bindgen(js_namespace = window, js_name = loadGameLookSensitivity)]
    fn load_look_sensitivity() -> Option<f32>;
    #[wasm_bindgen(js_namespace = window, js_name = saveGameLookSensitivity)]
    fn save_look_sensitivity(value: f32) -> bool;
    #[wasm_bindgen(js_namespace = window, js_name = gameFullscreenState)]
    fn browser_fullscreen_state() -> u8;
    #[wasm_bindgen(js_namespace = window, js_name = toggleGameFullscreen)]
    fn toggle_fullscreen();
    #[wasm_bindgen(js_namespace = window, js_name = loadGameLanguage)]
    pub fn load_web_language() -> Option<String>;
    #[wasm_bindgen(js_namespace = window, js_name = saveGameLanguage)]
    fn save_language(language: &str) -> bool;
    #[wasm_bindgen(js_namespace = window, js_name = loadGamePerformance)]
    fn load_performance() -> Option<bool>;
    #[wasm_bindgen(js_namespace = window, js_name = saveGamePerformance)]
    fn save_performance(value: bool) -> bool;
    #[wasm_bindgen(js_namespace = window, js_name = loadGameGraphicsOptions)]
    fn load_graphics_options() -> Option<String>;
    #[wasm_bindgen(js_namespace = window, js_name = saveGameGraphicsOptions)]
    fn save_graphics_options(value: &str) -> bool;
    #[wasm_bindgen(js_namespace = window, js_name = loadGameHorizon)]
    fn load_horizon() -> Option<String>;
    #[wasm_bindgen(js_namespace = window, js_name = saveGameHorizon)]
    fn save_horizon(value: &str) -> bool;
}

#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
pub fn load_web() -> Options {
    Options {
        performance: load_performance().unwrap_or(Options::default().performance),
        graphics: load_graphics_options()
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default(),
        horizon: load_horizon()
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default(),
        view_distance: load_view_distance()
            .and_then(ViewDistance::from_meters)
            .unwrap_or_default(),
        controls: if load_touch_controls() {
            Controls::Touch
        } else {
            Controls::Mouse
        },
        ui_scale: load_ui_scale(),
        dark_area_brightness: load_dark_area_brightness()
            .map_or(sc_world::lighting::DEFAULT_BRIGHTNESS, |v| v.clamp(0., 1.)),
        move_sensitivity: load_move_sensitivity().map_or(
            sc_client::sensitivity::DEFAULT,
            sc_client::sensitivity::sanitize,
        ),
        look_sensitivity: load_look_sensitivity().map_or(
            sc_client::sensitivity::DEFAULT,
            sc_client::sensitivity::sanitize,
        ),
        ..Options::default()
    }
}

const DESKTOP_FULLSCREEN: bool = cfg!(any(
    target_os = "windows",
    target_os = "macos",
    target_os = "linux"
));

fn vsync_enabled(options: &Options, window: Option<&Window>) -> bool {
    window.map_or(options.vsync, |window| {
        !matches!(
            window.present_mode,
            PresentMode::Immediate | PresentMode::AutoNoVsync
        )
    })
}

fn fullscreen_state(window: Option<&Window>) -> Option<bool> {
    if DESKTOP_FULLSCREEN {
        return window.map(|window| window.mode != WindowMode::Windowed);
    }
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    {
        let state = browser_fullscreen_state();
        (state != 0).then_some(state == 2)
    }
    #[cfg(not(all(target_arch = "wasm32", feature = "web-preview")))]
    None
}
#[derive(Component)]
struct PageRoot;

#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    #[default]
    Graphics,
    Controls,
    Interface,
    Audio,
    Mods,
}

impl Category {
    const ALL: [Self; 5] = [
        Self::Graphics,
        Self::Controls,
        Self::Interface,
        Self::Audio,
        Self::Mods,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Graphics => "ui-settings-graphics",
            Self::Controls => "ui-settings-controls",
            Self::Interface => "ui-settings-interface",
            Self::Audio => "ui-settings-audio",
            Self::Mods => "ui-settings-mods",
        }
    }
}

#[derive(Component)]
struct ModsSectionRoot;

#[derive(Resource)]
struct ModSettingsState {
    dirty: bool,
    inventory: sc_world::mods::LocalModInventory,
    cache: sc_world::mods::ModCacheStats,
    error: String,
}

impl Default for ModSettingsState {
    fn default() -> Self {
        Self {
            dirty: true,
            inventory: Default::default(),
            cache: Default::default(),
            error: String::new(),
        }
    }
}

#[derive(Component, Clone, Copy)]
enum ModAction {
    Refresh,
    OpenFolder,
    ClearCache,
    ToggleClientMod,
}

fn resolve_save_root(browser: Option<&crate::world_menu::Browser>) -> Option<std::path::PathBuf> {
    browser.map(|b| b.library.root.clone())
}

#[derive(Component)]
struct Section(Category);
#[derive(Component)]
struct ServerRow;

#[derive(Component)]
struct HorizonDebugRows;

#[derive(Component)]
struct GraphicsPageEntry((&'static str, &'static str));

#[derive(Component)]
struct SettingsScroll;

#[derive(Component)]
struct GraphicsDialog;

#[derive(Component)]
struct SaveFailureLabel;

#[derive(Resource, Default)]
struct SaveFailures(u16);

#[derive(Clone, Copy)]
#[repr(u16)]
enum SaveTarget {
    Options = 1,
    Distance = 2,
    Language = 4,
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    Performance = 256,
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    Horizon = 512,
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    Graphics = 1024,
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    Controls = 8,
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    Brightness = 16,
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    MoveSensitivity = 32,
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    LookSensitivity = 64,
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    UiScale = 128,
}

impl SaveFailures {
    fn record(&mut self, target: SaveTarget, saved: bool) {
        if saved {
            self.0 &= !(target as u16);
        } else {
            self.0 |= target as u16;
        }
    }
}

#[derive(Component, Clone, Copy)]
pub enum Toggle {
    Section(Category),
    SeedFill,
    ServerHorizon,
    HorizonList,
    ChooseHorizon(HorizonDistance),
    ChooseShader(&'static str),
    Controls,
    Performance,
    ResourcePack,
    Graphics {
        slot: &'static str,
        label: &'static str,
    },
    GraphicsPage {
        id: &'static str,
        label: &'static str,
    },
    Vsync,
    Language,
    Sound,
    Fullscreen,
    Back,
}

#[derive(Component, Clone, Copy)]
enum Setting {
    Distance,
    HorizonHalf,
    HorizonBaseStep,
    HorizonMaxStep,
    DarkAreaBrightness,
    MoveSensitivity,
    LookSensitivity,
    UiScale,
}

impl Setting {
    fn range(self) -> (f32, f32, f32) {
        match self {
            Self::Distance => (0., (ViewDistance::LEVELS.len() - 1) as f32, 1.),
            Self::HorizonHalf => (12., 256., 2.),
            Self::HorizonBaseStep => (0., (HorizonOptions::BASE_STEPS.len() - 1) as f32, 1.),
            Self::HorizonMaxStep => (0., (HorizonOptions::MAX_STEPS.len() - 1) as f32, 1.),
            Self::DarkAreaBrightness => (0., 10., 1.),
            Self::MoveSensitivity | Self::LookSensitivity => (0., 1., 0.05),
            Self::UiScale => (50., 100., 5.),
        }
    }

    fn value(self, options: &Options, ui_scale_percent: f32) -> f32 {
        match self {
            Self::Distance => options.view_distance.index() as f32,
            Self::HorizonHalf => f32::from(options.horizon.sanitized_half()),
            Self::HorizonBaseStep => HorizonOptions::BASE_STEPS
                .iter()
                .position(|&s| s == options.horizon.sanitized_base_step())
                .unwrap_or(0) as f32,
            Self::HorizonMaxStep => HorizonOptions::MAX_STEPS
                .iter()
                .position(|&s| s == options.horizon.sanitized_max_step())
                .unwrap_or(HorizonOptions::MAX_STEPS.len() - 1)
                as f32,
            Self::DarkAreaBrightness => (options.dark_area_brightness() * 10.).round(),
            Self::MoveSensitivity => options.move_sensitivity,
            Self::LookSensitivity => options.look_sensitivity,
            Self::UiScale => ui_scale_percent,
        }
    }
}

#[derive(Component)]
enum Label {
    Button(Toggle),
    Slider(Setting),
}

impl Label {
    fn name(&self) -> &'static str {
        match self {
            Self::Slider(Setting::Distance) => "ui-setting-view-distance",
            Self::Slider(Setting::HorizonHalf) => "ui-setting-horizon-half",
            Self::Slider(Setting::HorizonBaseStep) => "ui-setting-horizon-base-step",
            Self::Slider(Setting::HorizonMaxStep) => "ui-setting-horizon-max-step",
            Self::Slider(Setting::DarkAreaBrightness) => "ui-setting-dark-area-brightness",
            Self::Slider(Setting::MoveSensitivity) => "ui-setting-move-sensitivity",
            Self::Slider(Setting::LookSensitivity) => "ui-setting-look-sensitivity",
            Self::Slider(Setting::UiScale) => "ui-setting-ui-scale",
            Self::Button(Toggle::Controls) => "ui-setting-controls",
            Self::Button(Toggle::Language) => "ui-setting-language",
            Self::Button(Toggle::Performance) => "ui-setting-performance",
            Self::Button(Toggle::ResourcePack) => "ui-setting-resource-pack",
            Self::Button(Toggle::ServerHorizon) => "ui-setting-server-horizon",
            Self::Button(Toggle::SeedFill) => "ui-setting-seed-fill",
            Self::Button(Toggle::HorizonList) => "ui-setting-horizon-distance",
            Self::Button(Toggle::Graphics { label, .. }) => label,
            Self::Button(Toggle::GraphicsPage { label, .. }) => label,
            Self::Button(Toggle::Vsync) => "ui-setting-vsync",
            Self::Button(Toggle::Sound) => "ui-setting-sound",
            Self::Button(Toggle::Fullscreen) => "ui-setting-fullscreen",
            Self::Button(Toggle::Back | Toggle::Section(_) | Toggle::ChooseHorizon(_) | Toggle::ChooseShader(_)) => {
                unreachable!()
            }
        }
    }
}

fn setting_button(parent: &mut ChildSpawnerCommands, option: Toggle) {
    let label = Label::Button(option);
    option_rows::row(parent, label.name(), Color::WHITE, |p| {
        p.spawn((option_rows::button(), option, TabIndex(0)))
            .with_child((option_rows::value(), label));
    });
}

fn conditional_rows(
    parent: &mut ChildSpawnerCommands,
    marker: impl Bundle,
    children: impl FnOnce(&mut ChildSpawnerCommands),
) {
    parent
        .spawn((
            marker,
            Node {
                width: Val::Percent(100.),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(option_rows::GAP),
                ..default()
            },
        ))
        .with_children(children);
}

fn slider(parent: &mut ChildSpawnerCommands, setting: Setting, value: f32) {
    let (min, max, step) = setting.range();
    let label = Label::Slider(setting);
    option_rows::row(parent, label.name(), Color::WHITE, |p| {
        option_rows::slider(
            p,
            (
                SliderRange::new(min, max),
                SliderStep(step),
                SliderValue(value),
                setting,
            ),
            BackgroundColor(option_rows::TRACK_COLOR),
            true,
        )
        .observe(slide);
        p.spawn((
            sc_ui_hud::ui::label("", option_rows::LABEL_SIZE),
            label,
            Node {
                width: Val::Px(100.),
                max_width: Val::Percent(100.),
                ..default()
            },
        ));
    });
}

#[derive(Resource)]
pub struct ShaderLoading(u8);

impl ShaderLoading {
    pub(crate) const START: Self = Self(2);
}

// Extraction sees the previous render's queue, so allow the new materials to
// reach specialization before considering the switch complete.
fn track_shader_loading(
    mut main: ResMut<bevy::render::MainWorld>,
    pipelines: Res<bevy::render::render_resource::PipelineCache>,
    mut last: Local<Option<&'static str>>,
) {
    let graphics = &main.resource::<Options>().graphics;
    if graphics.slots().any(|(slot, _)| slot == SHADERPACK) {
        let current = graphics.selected(SHADERPACK).id;
        if last.replace(current).is_some_and(|old| old != current) {
            main.insert_resource(ShaderLoading::START);
            return;
        }
    }
    if let Some(mut loading) = main.get_resource_mut::<ShaderLoading>() {
        if pipelines.waiting_pipelines().next().is_some() {
            *loading = ShaderLoading::START;
        } else {
            loading.0 -= 1;
            if loading.0 == 0 {
                main.remove_resource::<ShaderLoading>();
            }
        }
    }
}

pub fn install(app: &mut App) {
    if let Some(render) = app.get_sub_app_mut(bevy::render::RenderApp) {
        render.add_systems(bevy::render::ExtractSchedule, track_shader_loading);
    }
    app.init_resource::<SaveFailures>()
        .init_resource::<ModSettingsState>()
        .init_resource::<sc_client::asset_pack::ResourcePacks>()
        .add_systems(Startup, setup)
        .add_systems(
            PostUpdate,
            option_rows::position_thumbs.before(bevy::ui::UiSystems::Layout),
        )
        .add_systems(
            Update,
            (
                update.before(sc_ui_hud::ui::navigation),
                draw,
                draw_mods,
                draw_save_failure,
            )
                .chain(),
        );
}

fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    locale: Res<I18n>,
    options: Res<Options>,
    packs: Res<sc_client::asset_pack::ResourcePacks>,
    layout: Res<sc_ui_hud::ui_layout::Settings>,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
) {
    commands.init_resource::<Category>();
    commands
        .spawn((
            PageRoot,
            frontend::screen(),
            GlobalZIndex(100),
            Visibility::Hidden,
            TabGroup::default(),
        ))
        .with_children(|p| {
            let back = frontend::sidebar(
                p,
                (Text::new(""), Localized("ui-menu-settings")),
                locale.text("ui-world-back"),
                &assets,
            );
            p.commands()
                .entity(back)
                .insert((Toggle::Back, TabIndex(0)));
            p.spawn(Node {
                flex_grow: 1.,
                flex_basis: Val::Px(0.),
                padding: UiRect::all(Val::Px(10.)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(10.),
                ..default()
            })
            .with_children(|p| {
                crate::tab_bar(
                    p,
                    Category::ALL.map(|c| (c.label(), Toggle::Section(c), c == Category::default())),
                    |_| {},
                );
                p.spawn(frontend::list_panel()).with_children(|p| {
                    let scroll = frontend::scroll_area(p, |p| {
                        for category in Category::ALL {
                            p.spawn((
                                Section(category),
                                Node {
                                    flex_shrink: 0.,
                                    padding: UiRect::vertical(Val::Px(10.)),
                                    row_gap: Val::Px(option_rows::GAP),
                                    flex_direction: FlexDirection::Column,
                                    ..default()
                                },
                            ))
                            .with_children(|p| match category {
                                Category::Graphics => {
                                    slider(
                                        p,
                                        Setting::Distance,
                                        options.view_distance.index() as f32,
                                    );
                                    if !packs.builtin.is_empty() {
                                        setting_button(p, Toggle::ResourcePack);
                                    }
                                    for (slot, label) in options.graphics.slots() {
                                        setting_button(p, Toggle::Graphics { slot, label });
                                        for page in options.graphics.pages_for(slot) {
                                            conditional_rows(
                                                p,
                                                GraphicsPageEntry(page.when),
                                                |p| {
                                                    setting_button(
                                                        p,
                                                        Toggle::GraphicsPage {
                                                            id: page.id,
                                                            label: page.label,
                                                        },
                                                    );
                                                },
                                            );
                                        }
                                    }
                                    setting_button(p, Toggle::HorizonList);
                                    conditional_rows(p, ServerRow, |p| {
                                        setting_button(p, Toggle::ServerHorizon);
                                    });
                                    setting_button(p, Toggle::SeedFill);
                                    conditional_rows(p, HorizonDebugRows, |p| {
                                        for setting in [
                                            Setting::HorizonHalf,
                                            Setting::HorizonBaseStep,
                                            Setting::HorizonMaxStep,
                                        ] {
                                            slider(
                                                p,
                                                setting,
                                                setting.value(&options, layout.scale * 100.),
                                            );
                                        }
                                    });
                                    slider(
                                        p,
                                        Setting::DarkAreaBrightness,
                                        (options.dark_area_brightness() * 10.).round(),
                                    );
                                    if DESKTOP_FULLSCREEN {
                                        setting_button(p, Toggle::Vsync);
                                    }
                                    setting_button(p, Toggle::Performance);
                                }
                                Category::Controls => {
                                    slider(p, Setting::MoveSensitivity, options.move_sensitivity);
                                    slider(p, Setting::LookSensitivity, options.look_sensitivity);
                                    setting_button(p, Toggle::Controls);
                                }
                                Category::Interface => {
                                    slider(p, Setting::UiScale, layout.scale * 100.);
                                    setting_button(p, Toggle::Language);
                                    if fullscreen_state(window.as_deref().copied()).is_some() {
                                        setting_button(p, Toggle::Fullscreen);
                                    }
                                }
                                Category::Audio => setting_button(p, Toggle::Sound),
                                Category::Mods => {
                                    p.spawn((
                                        ModsSectionRoot,
                                        Node {
                                            width: Val::Percent(100.),
                                            flex_direction: FlexDirection::Column,
                                            row_gap: Val::Px(option_rows::GAP),
                                            ..default()
                                        },
                                    ));
                                }
                            });
                        }
                    });
                    p.commands()
                        .entity(scroll)
                        .insert((ScrollArea, SettingsScroll));
                });
                p.spawn((
                    SaveFailureLabel,
                    Localized("ui-settings-save-failed"),
                    sc_ui_hud::ui::text("", 20.),
                    TextColor(Color::srgb(1., 0.3, 0.3)),
                    Node {
                        display: Display::None,
                        ..default()
                    },
                ));
            });
        });
    commands.add_observer(activate);
}

fn active(game: &Session) -> bool {
    !game.playing && game.page == Page::Settings && !frontend::transitioning(game)
}

fn save_horizon_options(options: &Options, failures: &mut SaveFailures) {
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    failures.record(
        SaveTarget::Horizon,
        serde_json::to_string(&options.horizon).is_ok_and(|json| save_horizon(&json)),
    );
    failures.record(SaveTarget::Options, options.save().is_ok());
}

fn toggle(
    option: Toggle,
    options: &mut Options,
    game: &mut Session,
    locale: &mut I18n,
    failures: &mut SaveFailures,
) {
    match option {
        Toggle::ServerHorizon | Toggle::SeedFill | Toggle::ChooseHorizon(_) => {
            match option {
                Toggle::ChooseHorizon(distance) => options.horizon.distance = distance,
                Toggle::ServerHorizon => options.horizon.use_server ^= true,
                _ => options.horizon.seed_fill ^= true,
            }
            save_horizon_options(options, failures);
            return;
        }
        Toggle::Performance => {
            options.performance = !options.performance;
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            failures.record(SaveTarget::Performance, save_performance(options.performance));
        }
        Toggle::Graphics { .. } | Toggle::ChooseShader(_) => {
            if let Toggle::ChooseShader(id) = option {
                options.graphics.select(SHADERPACK, id);
            } else if let Toggle::Graphics { slot, .. } = option {
                options.graphics.cycle(slot);
            }
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            failures.record(
                SaveTarget::Graphics,
                serde_json::to_string(&options.graphics)
                    .is_ok_and(|json| save_graphics_options(&json)),
            );
        }
        Toggle::Vsync => options.vsync = !options.vsync,
        Toggle::Controls => {
            options.controls = match options.controls {
                Controls::Mouse => Controls::Touch,
                Controls::Touch => Controls::Mouse,
            };
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            failures.record(
                SaveTarget::Controls,
                save_touch_controls(options.controls == Controls::Touch),
            );
        }
        Toggle::Language => {
            let saved = locale.cycle().is_ok();
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            let saved = saved && save_language(locale.code());
            failures.record(SaveTarget::Language, saved);
            return;
        }
        Toggle::Sound => {
            game.sound = !game.sound;
            return;
        }
        Toggle::Fullscreen
        | Toggle::ResourcePack
        | Toggle::Back
        | Toggle::Section(_)
        | Toggle::HorizonList
        | Toggle::GraphicsPage { .. } => return,
    }
    failures.record(SaveTarget::Options, options.save().is_ok());
}

#[expect(
    clippy::too_many_arguments,
    reason = "settings, window action and UI sound"
)]
fn activate(
    event: On<Activate>,
    buttons: Query<&Toggle, Without<InteractionDisabled>>,
    mut dialogs: Query<&mut Motion, With<GraphicsDialog>>,
    mut options: ResMut<Options>,
    packs: Res<sc_client::asset_pack::ResourcePacks>,
    mut game: ResMut<Session>,
    mut category: ResMut<Category>,
    mut locale: ResMut<I18n>,
    mut failures: ResMut<SaveFailures>,
    mut commands: Commands,
    assets: Res<AssetServer>,
    window: Option<Single<&mut Window, With<PrimaryWindow>>>,
) {
    if !active(&game) {
        return;
    }
    let Ok(&option) = buttons.get(event.entity) else {
        return;
    };
    let sound = game.sound;
    let choice = matches!(option, Toggle::ChooseHorizon(_) | Toggle::ChooseShader(_));
    let subpage_toggle = matches!(option, Toggle::Graphics { .. });
    if let Ok(mut dialog) = dialogs.single_mut() {
        if !dialog.open || !(choice || subpage_toggle || matches!(option, Toggle::Back)) {
            return;
        }
        if !subpage_toggle {
            dialog.open = false;
        }
        if matches!(option, Toggle::Back) {
            return;
        }
    } else if choice {
        return;
    }
    match option {
        Toggle::GraphicsPage { .. } | Toggle::HorizonList | Toggle::Graphics { slot: SHADERPACK, .. } => {
            let dialog = option_rows::selection_dialog(&mut commands, |p| match option {
                Toggle::GraphicsPage { id, .. } => {
                    for (slot, label) in options.graphics.page_slots(id) {
                        setting_button(p, Toggle::Graphics { slot, label });
                    }
                }
                Toggle::HorizonList => {
                    for distance in HorizonDistance::ALL {
                        let name = option_rows::distance_label(&locale, distance as i32);
                        option_rows::selection_row(
                            p, &locale, &name, String::new(), Toggle::ChooseHorizon(distance), false,
                        );
                    }
                }
                _ => {
                    for pack in options.graphics.choices(SHADERPACK) {
                        let selected = options.graphics.is_selected(SHADERPACK, pack.id);
                        option_rows::selection_row(
                            p, &locale, &locale.text(pack.label), String::new(),
                            Toggle::ChooseShader(pack.id), selected,
                        );
                    }
                }
            });
            commands.entity(dialog.backdrop).insert((Button, Toggle::Back));
            commands.entity(dialog.panel).insert(GraphicsDialog);
        }
        Toggle::Section(section) => {
            category.set_if_neq(section);
        }
        Toggle::Back => {
            let to = if game.started {
                Page::Pause
            } else {
                Page::Home
            };
            frontend::navigate_quietly(&mut game, to);
        }
        Toggle::Fullscreen => {
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            toggle_fullscreen();
            if DESKTOP_FULLSCREEN && let Some(mut window) = window {
                window.mode = if window.mode == WindowMode::Windowed {
                    WindowMode::BorderlessFullscreen(MonitorSelection::Current)
                } else {
                    WindowMode::Windowed
                };
            }
        }
        Toggle::Vsync => {
            let next = !vsync_enabled(&options, window.as_deref().map(|w| &**w));
            options.vsync = next;
            failures.record(SaveTarget::Options, options.save().is_ok());
            if DESKTOP_FULLSCREEN && let Some(mut window) = window {
                window.present_mode = options.present_mode();
            }
        }
        Toggle::ResourcePack => {
            options.resource_pack = packs.cycle_builtin(&options.resource_pack);
            failures.record(SaveTarget::Options, options.save().is_ok());
        }
        _ => toggle(option, &mut options, &mut game, &mut locale, &mut failures),
    }
    if sound || game.sound {
        frontend::click(&mut commands, &assets);
    }
}

fn save_sensitivity(
    setting: Setting,
    options: &mut Options,
    failures: &mut SaveFailures,
    value: f32,
) {
    let current = match setting {
        Setting::MoveSensitivity => options.move_sensitivity,
        Setting::LookSensitivity => options.look_sensitivity,
        _ => return,
    };
    if sc_client::sensitivity::sanitize(value) == current {
        return;
    }
    let result = match setting {
        Setting::MoveSensitivity => options.set_move_sensitivity(value),
        Setting::LookSensitivity => options.set_look_sensitivity(value),
        _ => unreachable!(),
    };
    failures.record(SaveTarget::Options, result.is_ok());
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    match setting {
        Setting::MoveSensitivity => failures.record(
            SaveTarget::MoveSensitivity,
            save_move_sensitivity(options.move_sensitivity),
        ),
        Setting::LookSensitivity => failures.record(
            SaveTarget::LookSensitivity,
            save_look_sensitivity(options.look_sensitivity),
        ),
        _ => unreachable!(),
    }
}

fn slide(
    event: On<ValueChange<f32>>,
    dialogs: Query<(), With<GraphicsDialog>>,
    settings: Query<(&Setting, &SliderValue)>,
    mut options: ResMut<Options>,
    mut feedback: option_rows::SliderFeedback,
    mut failures: ResMut<SaveFailures>,
    mut layout: ResMut<sc_ui_hud::ui_layout::Settings>,
) {
    if !active(&feedback.game) || !dialogs.is_empty() {
        return;
    }
    let Ok((&setting, displayed)) = settings.get(event.source) else {
        return;
    };
    let value = if matches!(setting, Setting::UiScale) {
        (event.value / 5.).round().clamp(10., 20.) * 5.
    } else {
        event.value
    };
    let changed = feedback.set(event.source, displayed.0, value);
    match setting {
        Setting::UiScale if event.is_final && value / 100. != layout.scale => {
            layout.scale = value / 100.;
            failures.record(
                SaveTarget::Options,
                options.set_ui_scale(layout.scale).is_ok(),
            );
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            failures.record(SaveTarget::UiScale, save_ui_scale(layout.scale));
        }
        _ if !changed => (),
        Setting::Distance => {
            failures.record(
                SaveTarget::Distance,
                options
                    .set_view_distance(ViewDistance::at(event.value as usize))
                    .is_ok(),
            );
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            failures.record(
                SaveTarget::Distance,
                save_view_distance(options.view_distance.0),
            );
        }
        Setting::DarkAreaBrightness => {
            let brightness = event.value / 10.;
            failures.record(
                SaveTarget::Options,
                options.set_dark_area_brightness(brightness).is_ok(),
            );
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            failures.record(
                SaveTarget::Brightness,
                save_dark_area_brightness(options.dark_area_brightness()),
            );
        }
        Setting::MoveSensitivity | Setting::LookSensitivity => {
            save_sensitivity(setting, &mut options, &mut failures, event.value);
        }
        Setting::HorizonHalf => {
            options.horizon.half = (event.value.round() as u16).clamp(12, 256);
            save_horizon_options(&options, &mut failures);
        }
        Setting::HorizonBaseStep => {
            let idx = (event.value.round() as usize).min(HorizonOptions::BASE_STEPS.len() - 1);
            options.horizon.base_step = HorizonOptions::BASE_STEPS[idx];
            save_horizon_options(&options, &mut failures);
        }
        Setting::HorizonMaxStep => {
            let idx = (event.value.round() as usize).min(HorizonOptions::MAX_STEPS.len() - 1);
            options.horizon.max_step = HorizonOptions::MAX_STEPS[idx];
            save_horizon_options(&options, &mut failures);
        }
        Setting::UiScale => {}
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "settings input, navigation, and mod refresh state"
)]
fn update(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut dialogs: Query<&mut Motion, With<GraphicsDialog>>,
    mut category: ResMut<Category>,
    mut mod_state: ResMut<ModSettingsState>,
    mut game: ResMut<Session>,
    mut options: ResMut<Options>,
    mut locale: ResMut<I18n>,
    mut failures: ResMut<SaveFailures>,
) {
    if let Ok(mut dialog) = dialogs.single_mut() {
        if game.page != Page::Settings || keys.clear_just_pressed(KeyCode::Escape) {
            dialog.open = false;
        }
        return;
    }
    if game.page != Page::Settings {
        category.set_if_neq(Category::default());
        failures.0 = 0;
        mod_state.dirty = true;
    }
    if !active(&game) {
        return;
    }
    let delta =
        i32::from(keys.just_pressed(KeyCode::Equal)) - i32::from(keys.just_pressed(KeyCode::Minus));
    if delta != 0 {
        let (min, max, step) = Setting::LookSensitivity.range();
        let steps = (options.look_sensitivity / step).round() + delta as f32;
        save_sensitivity(
            Setting::LookSensitivity,
            &mut options,
            &mut failures,
            (steps * step).clamp(min, max),
        );
    }
    for (key, option) in [
        (KeyCode::KeyL, Toggle::Language),
        (KeyCode::KeyP, Toggle::Performance),
        (KeyCode::KeyM, Toggle::Sound),
    ] {
        if keys.just_pressed(key) {
            toggle(option, &mut options, &mut game, &mut locale, &mut failures);
        }
    }
}

fn draw_save_failure(
    failures: Res<SaveFailures>,
    mut label: Single<&mut Node, With<SaveFailureLabel>>,
) {
    label.reborrow().map_unchanged(|node| &mut node.display).set_if_neq(
        if failures.0 == 0 { Display::None } else { Display::Flex }
    );
}

#[expect(clippy::too_many_arguments, reason = "Bevy observer parameters")]
fn activate_mod(
    event: On<Activate>,
    actions: Query<(&ModAction, Option<&crate::ModId>), Without<InteractionDisabled>>,
    game: Res<Session>,
    mut options: ResMut<Options>,
    mut mod_state: ResMut<ModSettingsState>,
    mut failures: ResMut<SaveFailures>,
    browser: Option<Res<crate::world_menu::Browser>>,
    mut commands: Commands,
    assets: Res<AssetServer>,
) {
    if !active(&game) {
        return;
    }
    let Ok((&action, mod_id)) = actions.get(event.entity) else {
        return;
    };
    let save_root = resolve_save_root(browser.as_deref());
    match action {
        ModAction::Refresh => {
            mod_state.error.clear();
            mod_state.dirty = true;
        }
        ModAction::OpenFolder => {
            if let Some(root) = &save_root {
                let next_error = crate::open_mods_folder(root).err().unwrap_or_default();
                if mod_state.error != next_error {
                    mod_state.error = next_error;
                    mod_state.dirty = true;
                }
            }
        }
        ModAction::ClearCache => {
            if game.started {
                return;
            }
            if let Some(root) = &save_root {
                mod_state.error = sc_world::mods::clear_mod_cache(&root.join("mod_cache"))
                    .err()
                    .unwrap_or_default();
                mod_state.dirty = true;
            }
        }
        ModAction::ToggleClientMod => {
            let Some(mod_id) = mod_id else {
                return;
            };
            if mod_state.inventory.installed.iter().any(|info| {
                info.manifest.id == mod_id.0
                    && info.manifest.kind == sc_world::mods::ModKind::ClientOnly
            }) {
                if !options.disabled_client_mods.remove(&mod_id.0) {
                    options.disabled_client_mods.insert(mod_id.0.clone());
                }
                failures.record(SaveTarget::Options, options.save().is_ok());
                mod_state.dirty = true;
            }
        }
    }
    if game.sound {
        frontend::click(&mut commands, &assets);
    }
}

#[expect(clippy::too_many_arguments, reason = "mod settings panel refresh")]
fn draw_mods(
    game: Res<Session>,
    category: Res<Category>,
    options: Res<Options>,
    locale: Res<I18n>,
    browser: Option<Res<crate::world_menu::Browser>>,
    mut packs: ResMut<sc_client::asset_pack::ResourcePacks>,
    mut mod_state: ResMut<ModSettingsState>,
    container: Single<Entity, With<ModsSectionRoot>>,
    mut commands: Commands,
) {
    if game.page != Page::Settings || *category != Category::Mods {
        return;
    }
    if !mod_state.dirty && !locale.is_changed() {
        return;
    }
    if mod_state.dirty {
        mod_state.dirty = false;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(root) = resolve_save_root(browser.as_deref()) {
            match sc_world::mods::inspect_local_mods(&root.join("mods")) {
                Ok(inventory) => {
                    packs.set_local_client_mods_from_inventory(&inventory);
                    mod_state.inventory = inventory;
                    mod_state.error.clear();
                }
                Err(error) => {
                    packs.local_client_mods.clear();
                    mod_state.inventory = Default::default();
                    mod_state.error = error;
                }
            }
            mod_state.cache = sc_world::mods::inspect_mod_cache(&root.join("mod_cache"));
        } else {
            packs.local_client_mods.clear();
            mod_state.inventory = Default::default();
            mod_state.cache = Default::default();
        }
    }
    let muted = Color::srgb_u8(160, 160, 160);
    let warn = Color::srgb(1., 0.35, 0.35);
    let started = game.started;
    let inventory = &mod_state.inventory;
    let cache = mod_state.cache;
    let error = &mod_state.error;
    let mut entity = commands.entity(*container);
    entity.despawn_children();
    entity.with_children(|p| {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (started, inventory, cache, error, muted, warn, &options, &locale);
            p.spawn((
                sc_ui_hud::ui::label("", 20.),
                Localized("ui-mods-web-unsupported"),
                TextColor(muted),
            ));
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if started {
                p.spawn((
                    sc_ui_hud::ui::label("", 18.),
                    Localized("ui-mods-in-world-notice"),
                    TextColor(Color::srgb(1., 0.85, 0.45)),
                ));
            }
            option_rows::row(p, "ui-mods-folder", Color::WHITE, |p| {
                if cfg!(any(target_os = "windows", target_os = "macos", target_os = "linux")) {
                    crate::mod_button(p, ModAction::OpenFolder, "ui-mods-open-folder", 180., 48., true)
                        .observe(activate_mod);
                }
                crate::mod_button(p, ModAction::Refresh, "ui-mods-refresh", 140., 48., true)
                    .observe(activate_mod);
            });
            let cache_text = if cache.packages == 0 {
                locale.text("ui-mods-cache-empty")
            } else {
                let mut args = fluent_bundle::FluentArgs::new();
                args.set("count", cache.packages);
                args.set("size", sc_world::world_browser::format_size(cache.total_bytes, 3));
                locale.format("ui-mods-cache-summary", Some(&args))
            };
            option_rows::row(p, "ui-mods-cache", Color::WHITE, |p| {
                p.spawn((sc_ui_hud::ui::label(&cache_text, 18.), TextColor(muted)));
                crate::mod_button(
                    p,
                    ModAction::ClearCache,
                    "ui-mods-cache-clear",
                    180.,
                    48.,
                    !started && cache.packages > 0,
                )
                .observe(activate_mod);
            });
            if !error.is_empty() {
                p.spawn((
                    sc_ui_hud::ui::label(&crate::mod_error_text(error, &locale), 18.),
                    TextColor(warn),
                ));
            }
            crate::mod_section_header(p, "ui-mods-client-group", Color::WHITE);
            let mut client_count = 0usize;
            for info in &inventory.installed {
                if info.manifest.kind != sc_world::mods::ModKind::ClientOnly {
                    continue;
                }
                client_count += 1;
                let id = info.manifest.id.clone();
                let enabled = !options.disabled_client_mods.contains(&id);
                let title = if info.manifest.display_name() == info.manifest.id {
                    format!("{}  v{}", info.manifest.id, info.manifest.version)
                } else {
                    format!(
                        "{} ({})  v{}",
                        info.manifest.display_name(),
                        info.manifest.id,
                        info.manifest.version
                    )
                };
                let sub = format!("[{}]", crate::short_hash(&info.full_hash));
                crate::mod_list_row(p, &title, &sub, muted, |p| {
                    crate::mod_button(
                        p,
                        (ModAction::ToggleClientMod, crate::ModId(id)),
                        state_key(enabled),
                        160.,
                        48.,
                        true,
                    )
                    .observe(activate_mod);
                });
            }
            if client_count == 0 {
                p.spawn((
                    sc_ui_hud::ui::label("", 18.),
                    Localized("ui-mods-client-empty"),
                    TextColor(muted),
                ));
            }
            crate::mod_section_header(p, "ui-mods-server-group", Color::WHITE);
            let mut server_count = 0usize;
            for info in &inventory.installed {
                if info.manifest.kind != sc_world::mods::ModKind::ServerClient {
                    continue;
                }
                server_count += 1;
                let title = format!("{}  v{}", info.manifest.id, info.manifest.version);
                crate::mod_list_row(p, &title, &crate::format_mod_meta(info, &locale), muted, |_| {});
            }
            if server_count == 0 {
                p.spawn((
                    sc_ui_hud::ui::label("", 18.),
                    Localized("ui-mods-server-empty"),
                    TextColor(muted),
                ));
            }
            if !inventory.broken.is_empty() {
                crate::mod_section_header(p, "ui-mods-broken-group", warn);
                for broken in &inventory.broken {
                    crate::mod_list_row(p, &broken.dir_name, &broken.error, warn, |_| {});
                }
            }
        }
    });
}

type RowNodes = (
    Or<(With<ServerRow>, With<HorizonDebugRows>, With<GraphicsPageEntry>)>,
    Without<Section>,
);

#[expect(
    clippy::too_many_arguments,
    reason = "settings screen components and current client preferences"
)]
fn draw(
    game: Res<Session>,
    (options, packs, category): (
        Res<Options>,
        Res<sc_client::asset_pack::ResourcePacks>,
        Res<Category>,
    ),
    layout: Res<sc_ui_hud::ui_layout::Settings>,
    captures: Res<PointerCaptureMap>,
    locale: Res<I18n>,
    client: Res<sc_client::client::Client>,
    mut commands: Commands,
    mut root: Single<&mut Visibility, With<PageRoot>>,
    mut scroll: Single<&mut ScrollPosition, With<SettingsScroll>>,
    mut sections: Query<(&mut Node, &Section)>,
    mut row_nodes: Query<(&mut Node, Option<&GraphicsPageEntry>), RowNodes>,
    mut tabs: Query<(&Toggle, &mut ButtonStyle)>,
    mut sliders: Query<(Entity, &Setting, &SliderValue, &mut SliderDragState)>,
    mut labels: Query<(&mut Text, &Label)>,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
) {
    let visible = game.page == Page::Settings;
    if visible && (**root == Visibility::Hidden || category.is_changed()) {
        scroll.y = 0.;
    }
    root.set_if_neq(if visible {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    let mut ui_scale_percent = layout.scale * 100.;
    for (entity, setting, value, mut drag) in &mut sliders {
        if matches!(setting, Setting::UiScale) {
            if drag.dragging {
                // Picking releases capture even when cancellation has no hovered widget.
                if visible
                    && *category == Category::Interface
                    && captures.0.values().any(|(target, _)| *target == entity)
                {
                    ui_scale_percent = value.0;
                    continue;
                }
                drag.dragging = false;
            }
        } else if !visible {
            continue;
        }
        let wanted = setting.value(&options, ui_scale_percent);
        if wanted != value.0 {
            commands.entity(entity).insert(SliderValue(wanted));
        }
    }
    if !visible {
        return;
    }
    let horizon_display = if options.horizon.distance == HorizonDistance::Off {
        Display::None
    } else {
        Display::Flex
    };
    for (node, entry) in &mut row_nodes {
        let show = match entry {
            Some(entry) => options.graphics.selected(entry.0.0).id == entry.0.1,
            None => horizon_display == Display::Flex,
        };
        node.map_unchanged(|n| &mut n.display)
            .set_if_neq(if show { Display::Flex } else { Display::None });
    }
    for (node, section) in &mut sections {
        node.map_unchanged(|node| &mut node.display)
            .set_if_neq(if section.0 == *category {
                Display::Flex
            } else {
                Display::None
            });
    }
    for (option, mut style) in &mut tabs {
        if let Toggle::Section(section) = option {
            style.set_if_neq(if *section == *category {
                ButtonStyle::Warm
            } else {
                ButtonStyle::Neutral
            });
        }
    }
    for (mut text, label) in &mut labels {
        let mut args = fluent_bundle::FluentArgs::new();
        let key = match label {
            Label::Slider(Setting::Distance) => {
                args.set("meters", i32::from(options.view_distance.0));
                if client.connected
                    && options.view_distance.mesh_radius() > client.mesh_radius_limit()
                {
                    args.set("limit", client.mesh_radius_limit() * 16);
                    "ui-setting-view-distance-limited"
                } else {
                    "ui-setting-distance-value"
                }
            }
            Label::Slider(Setting::HorizonHalf) => {
                args.set("value", i32::from(options.horizon.sanitized_half()));
                "ui-setting-number"
            }
            Label::Slider(Setting::HorizonBaseStep) => {
                args.set("meters", i32::from(options.horizon.sanitized_base_step()));
                "ui-setting-distance-value"
            }
            Label::Slider(Setting::HorizonMaxStep) => {
                args.set("meters", i32::from(options.horizon.sanitized_max_step()));
                "ui-setting-distance-value"
            }
            Label::Slider(Setting::DarkAreaBrightness) => {
                args.set(
                    "value",
                    (options.dark_area_brightness() * 10.).round() as i32,
                );
                "ui-setting-number"
            }
            Label::Slider(setting @ (Setting::MoveSensitivity | Setting::LookSensitivity)) => {
                args.set(
                    "value",
                    format!("{:.1}", setting.value(&options, ui_scale_percent) * 10.),
                );
                "ui-setting-number"
            }
            Label::Slider(Setting::UiScale) => {
                args.set("value", ui_scale_percent.round() as i32);
                "ui-setting-percent"
            }
            Label::Button(option) => match option {
                Toggle::Controls => match options.controls {
                    Controls::Mouse => "ui-setting-controls-mouse",
                    Controls::Touch => "ui-setting-controls-touch",
                },
                Toggle::Language => "ui-language-name",
                Toggle::Performance => state_key(options.performance),
                Toggle::ServerHorizon => state_key(options.horizon.use_server),
                Toggle::SeedFill => state_key(options.horizon.seed_fill),
                Toggle::HorizonList => {
                    if options.horizon.distance == HorizonDistance::Off {
                        state_key(false)
                    } else {
                        args.set("meters", options.horizon.distance as i32);
                        "ui-setting-distance-value"
                    }
                }
                Toggle::Graphics { slot, .. } => options.graphics.selected(slot).label,
                Toggle::ResourcePack => {
                    let vanilla = locale.text("ui-graphics-vanilla");
                    let value = packs.selected_label(&options.resource_pack, &vanilla);
                    sc_i18n::native_fonts::set_text(&mut text, value);
                    continue;
                }
                Toggle::GraphicsPage { .. } => "ui-setting-open",
                Toggle::Vsync => state_key(vsync_enabled(&options, window.as_deref().copied())),
                Toggle::Sound => state_key(game.sound),
                Toggle::Fullscreen => {
                    if fullscreen_state(window.as_deref().copied()) == Some(true) {
                        "ui-setting-fullscreen-exit"
                    } else {
                        "ui-setting-fullscreen-enter"
                    }
                }
                Toggle::Back | Toggle::Section(_) | Toggle::ChooseHorizon(_) | Toggle::ChooseShader(_) => continue,
            },
        };
        let value = locale.format(key, Some(&args));
        sc_i18n::native_fonts::set_text(&mut text, &value);
    }
}

pub(crate) fn state_key(on: bool) -> &'static str {
    if on { "ui-sound-on" } else { "ui-sound-off" }
}
#[cfg(test)]
#[test]
fn desktop_fullscreen_button_switches_the_primary_window_and_label() {
    if !DESKTOP_FULLSCREEN {
        return;
    }

    let mut game = Session::from_welcome(&sc_client::client::Welcome::menu());
    game.page = Page::Settings;
    game.sound = false;
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
        .init_asset::<Image>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<PointerCaptureMap>()
        .init_resource::<Options>()
        .insert_resource(game)
        .insert_resource(sc_client::client::Client::dormant())
        .insert_resource(sc_ui_hud::ui_layout::Settings::new(0.7))
        .insert_resource(I18n::new(Some("en-US"), None).unwrap());
    install(&mut app);
    let window = app
        .world_mut()
        .spawn((Window::default(), PrimaryWindow))
        .id();
    app.update();
    let button = app
        .world_mut()
        .query::<(Entity, &Toggle)>()
        .iter(app.world())
        .find_map(|(entity, option)| matches!(option, Toggle::Fullscreen).then_some(entity))
        .unwrap();

    assert_eq!(
        app.world().get::<Window>(window).unwrap().mode,
        WindowMode::Windowed
    );
    for (mode, label) in [
        (
            WindowMode::BorderlessFullscreen(MonitorSelection::Current),
            "Exit fullscreen",
        ),
        (WindowMode::Windowed, "Enter fullscreen"),
    ] {
        app.world_mut().trigger(Activate { entity: button });
        app.update();
        let actual = app.world().get::<Window>(window).unwrap();
        assert_eq!(actual.mode, mode);
        assert!(actual.decorations);
        assert!(
            app.world_mut()
                .query::<(&Text, &Label)>()
                .iter(app.world())
                .any(
                    |(text, kind)| matches!(kind, Label::Button(Toggle::Fullscreen))
                        && text.0 == label
                )
        );
    }
}

#[cfg(test)]
#[test]
fn ui_scale_drag_updates_the_slider_before_applying_and_saving() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("client-options.json");
    let options = Options::load(&path).unwrap();
    let default = if cfg!(any(target_os = "android", target_os = "ios")) {
        1.
    } else {
        0.7
    };
    assert_eq!(options.ui_scale(), default);
    let mut game = Session::from_welcome(&sc_client::client::Welcome::menu());
    game.page = Page::Settings;
    game.sound = false;
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
        .insert_resource(game)
        .insert_resource(options)
        .init_resource::<SaveFailures>()
        .insert_resource(sc_ui_hud::ui_layout::Settings::new(default));
    let slider = app
        .world_mut()
        .spawn((Setting::UiScale, SliderValue(default * 100.)))
        .observe(slide)
        .id();
    for (value, is_final, applied) in [
        (82_f32, false, default),
        (83., false, default),
        (83., true, 0.85),
    ] {
        app.world_mut().trigger(ValueChange {
            source: slider,
            value,
            is_final,
        });
        app.world_mut().flush();
        let world = app.world();
        assert_eq!(
            world.get::<SliderValue>(slider).unwrap().0,
            (value / 5.).round() * 5.
        );
        assert_eq!(
            world.resource::<sc_ui_hud::ui_layout::Settings>().scale,
            applied
        );
        assert_eq!(path.exists(), is_final);
    }
    assert_eq!(Options::load(&path).unwrap().ui_scale(), 0.85);
}

#[cfg(test)]
#[test]
fn client_preferences_round_trip_without_changing_language_or_worlds() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("client-options.json");
    let device_path = dir.path().join("view-distance.json");
    let mut options = Options::load(&path)
        .unwrap()
        .with_view_distance(device_path.clone());
    assert!(options.performance);
    assert_eq!(options.view_distance.0, 64);
    options.performance = false;
    options.set_view_distance(ViewDistance::at(100)).unwrap();
    options.save().unwrap();
    let loaded = Options::load(&path).unwrap();
    assert!(!loaded.performance);
    let legacy_path = dir.path().join("legacy-client-options.json");
    std::fs::write(
        &legacy_path,
        r#"{"performance":false,"debug_mode":true,"starter_chests":true}"#,
    )
    .unwrap();
    assert!(!Options::load(&legacy_path).unwrap().performance);
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert!(json.get("path").is_none());
    assert!(json.get("locale").is_none());
    assert!(json.get("view_distance").is_none());
    let another_library = dir.path().join("other/client-options.json");
    let mut loaded = Options::load(&another_library)
        .unwrap()
        .with_view_distance(device_path);
    assert_eq!(
        loaded.view_distance.mesh_radius() + 1,
        sc_world::protocol::MAX_VIEW_RADIUS
    );
    loaded.set_view_distance(ViewDistance::at(0)).unwrap();
    assert_eq!(loaded.view_distance.0, 32);
}

#[cfg(test)]
#[test]
fn conditional_graphics_row_wrappers_use_column_layout_so_centered_rows_align_on_wide_screens() {
    use sc_client::options::{Choice, GraphicsPage, SHADERPACK, SHADERPACK_LABEL};

    let mut game = Session::from_welcome(&sc_client::client::Welcome::menu());
    game.page = Page::Settings;
    let mut options = Options::default();
    options.graphics.register(
        SHADERPACK,
        SHADERPACK_LABEL,
        Choice {
            id: "complex",
            label: "ui-shaderpack-complex",
        },
    );
    options.graphics.register_page(GraphicsPage {
        id: "complex",
        label: "ui-complex-settings",
        when: (SHADERPACK, "complex"),
    });
    options.graphics.cycle(SHADERPACK);

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
        .init_asset::<Image>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<PointerCaptureMap>()
        .insert_resource(options)
        .insert_resource(game)
        .insert_resource(sc_client::client::Client::dormant())
        .insert_resource(sc_ui_hud::ui_layout::Settings::new(0.7))
        .insert_resource(I18n::new(Some("en-US"), None).unwrap());
    install(&mut app);
    app.world_mut()
        .spawn((Window::default(), PrimaryWindow));
    app.update();

    let world = app.world_mut();
    let mut query = world.query_filtered::<&Node, RowNodes>();
    let wrappers: Vec<_> = query.iter(world).collect();
    assert_eq!(wrappers.len(), 3);
    for node in wrappers {
        assert_eq!(node.flex_direction, FlexDirection::Column);
        assert_eq!(node.width, Val::Percent(100.));
        assert_eq!(node.row_gap, Val::Px(option_rows::GAP));
    }
}
