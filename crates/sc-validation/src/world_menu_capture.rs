//! Private native acceptance through picking WindowEvents, keyboard events and
//! ordinary Button/TextInput adapters. No Core, Session or camera writes.
use sc_client::{
    Page,
    Session,
    client::Client,
};
use sc_world::world_browser::PlayerOption;
use sc_ui_menu::world_menu::{Action, Browser, Field};
use bevy::{
    input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
        mouse::MouseButtonInput,
    },
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::{CursorGrabMode, CursorMoved, CursorOptions, PrimaryWindow, WindowEvent},
};
#[derive(Clone, Copy, Debug)]
enum Step {
    Setup(sc_world::protocol::SetupState),
    Shot(&'static str),
    Menu(bool),
    Multiplayer,
    Resume,
    Click(Action),
    Select(usize),
    Edit(Field, &'static str),
    Page(Page),
    Playing(&'static str, u32, u8),
    Escape,
    Scroll(f32),
    Done,
}
fn steps() -> Vec<Step> {
    vec![
        Step::Shot("home"),
        Step::Menu(false),
        Step::Page(Page::Worlds),
        Step::Shot("empty"),
        Step::Click(Action::Back),
        Step::Page(Page::Home),
        Step::Shot("home-return"),
        Step::Menu(false),
        Step::Page(Page::Worlds),
        Step::Click(Action::New),
        Step::Page(Page::NewWorld),
        Step::Edit(Field::Name, "Cancelled"),
        Step::Click(Action::Back),
        Step::Page(Page::Worlds),
        Step::Shot("cancelled"),
        Step::Click(Action::New),
        Step::Page(Page::NewWorld),
        Step::Edit(Field::Name, " Bad"),
        Step::Shot("invalid-name"),
        Step::Edit(Field::Name, "Menu Alpha"),
        Step::Edit(Field::Seed, "42"),
        Step::Shot("new"),
        Step::Click(Action::Options),
        Step::Page(Page::WorldOptions),
        Step::Shot("normal-options"),
        Step::Click(Action::PlayerOption(PlayerOption::FriendlyFire)),
        Step::Shot("no-player-attacks"),
        Step::Click(Action::Back),
        Step::Page(Page::NewWorld),
        Step::Shot("options-return"),
        Step::Click(Action::Mode),
        Step::Shot("modes"),
        Step::Scroll(-6.),
        Step::Click(Action::Choose(1)),
        Step::Click(Action::Create),
        Step::Playing("Menu Alpha", 1552, 1),
        Step::Shot("alpha"),
        Step::Escape,
        Step::Page(Page::Pause),
        Step::Shot("pause-alpha"),
        Step::Resume,
        Step::Playing("Menu Alpha", 1552, 1),
        Step::Shot("resumed-alpha"),
        Step::Escape,
        Step::Page(Page::Pause),
        Step::Menu(true),
        Step::Page(Page::Home),
        Step::Shot("home-after-alpha"),
        Step::Menu(false),
        Step::Page(Page::Worlds),
        Step::Shot("saved"),
        Step::Select(0),
        Step::Shot("selected-alpha"),
        Step::Click(Action::Select(0)),
        Step::Playing("Menu Alpha", 1552, 1),
        Step::Shot("reloaded"),
        Step::Escape,
        Step::Menu(true),
        Step::Page(Page::Home),
        Step::Menu(false),
        Step::Page(Page::Worlds),
        Step::Click(Action::New),
        Step::Page(Page::NewWorld),
        Step::Edit(Field::Name, "Menu Beta"),
        Step::Edit(Field::Seed, "0"),
        Step::Click(Action::Mode),
        Step::Click(Action::Choose(0)),
        Step::Click(Action::Options),
        Step::Page(Page::WorldOptions),
        Step::Shot("creative-options"),
        Step::Click(Action::PlayerOption(PlayerOption::Respawn)),
        Step::Click(Action::PlayerOption(PlayerOption::Mechanics)),
        Step::Click(Action::PlayerOption(PlayerOption::FriendlyFire)),
        Step::Shot("creative-options-off"),
        Step::Escape,
        Step::Page(Page::NewWorld),
        Step::Click(Action::Create),
        Step::Playing("Menu Beta", 0, 0),
        Step::Shot("beta"),
        Step::Escape,
        Step::Page(Page::Pause),
        Step::Shot("pause-beta"),
        Step::Menu(true),
        Step::Page(Page::Home),
        Step::Menu(false),
        Step::Page(Page::Worlds),
        Step::Shot("two-worlds"),
        Step::Select(0),
        Step::Click(Action::Properties),
        Step::Page(Page::Properties),
        Step::Shot("beta-properties"),
        Step::Click(Action::Delete),
        Step::Shot("delete-question"),
        Step::Click(Action::CancelDelete),
        Step::Shot("delete-cancelled"),
        Step::Click(Action::Delete),
        Step::Escape,
        Step::Shot("delete-escaped"),
        Step::Click(Action::Delete),
        Step::Click(Action::ConfirmDelete),
        Step::Page(Page::Worlds),
        Step::Shot("deleted-beta"),
        Step::Select(0),
        Step::Click(Action::Play),
        Step::Playing("Menu Alpha", 1552, 1),
        Step::Shot("surviving-alpha"),
        Step::Escape,
        Step::Menu(true),
        Step::Page(Page::Home),
        Step::Menu(false),
        Step::Page(Page::Worlds),
        Step::Shot("survivor-saved"),
        Step::Done,
    ]
}
fn server_steps() -> Vec<Step> {
    vec![
        Step::Shot("home"),
        Step::Multiplayer,
        Step::Page(Page::Multiplayer),
        Step::Click(Action::ManageServers),
        Step::Shot("join"),
        Step::Edit(Field::Address, "not-an-address"),
        Step::Click(Action::AddServer),
        Step::Shot("invalid-address"),
        Step::Edit(Field::Address, "127.0.0.1:1"),
        Step::Click(Action::AddServer),
        Step::Shot("address-added"),
        Step::Click(Action::SelectServer(std::net::SocketAddr::from((
            [127, 0, 0, 1],
            1,
        )))),
        Step::Click(Action::RemoveServer),
        Step::Shot("local-return"),
        Step::Click(Action::Back),
        Step::Escape,
        Step::Shot("escape-return"),
        Step::Done,
    ]
}
fn setup_steps(kind: &str) -> Vec<Step> {
    if kind == "wait" {
        return vec![
            Step::Setup(sc_world::protocol::SetupState::Waiting),
            Step::Shot("waiting"),
            Step::Escape,
            Step::Page(Page::Multiplayer),
            Step::Shot("local-return"),
            Step::Done,
        ];
    }
    let mut steps = if kind == "create" {
        vec![
            Step::Page(Page::NewWorld),
            Step::Shot("new-server-world"),
            Step::Edit(Field::Name, "Shared Realm"),
            Step::Edit(Field::Seed, "42"),
            Step::Edit(Field::Password, "Capture password 42"),
            Step::Click(Action::Mode),
            Step::Click(Action::Choose(2)),
            Step::Click(Action::Options),
            Step::Page(Page::WorldOptions),
            Step::Shot("server-options"),
            Step::Click(Action::PlayerOption(PlayerOption::FriendlyFire)),
            Step::Click(Action::Back),
            Step::Page(Page::NewWorld),
            Step::Shot("server-form"),
            Step::Click(Action::Create),
        ]
    } else {
        Vec::new()
    };
    steps.extend([
        Step::Playing("Shared Realm", 1552, 2),
        Step::Shot("server-world"),
        Step::Escape,
        Step::Page(Page::Pause),
        Step::Menu(true),
        Step::Page(Page::Home),
        Step::Menu(false),
        Step::Page(Page::Worlds),
        Step::Shot("local-library"),
        Step::Done,
    ]);
    steps
}
fn properties_steps() -> Vec<Step> {
    vec![
        Step::Shot("home"),
        Step::Menu(false),
        Step::Page(Page::Worlds),
        Step::Click(Action::New),
        Step::Page(Page::NewWorld),
        Step::Edit(Field::Name, "Mode Alpha"),
        Step::Edit(Field::Seed, "42"),
        Step::Click(Action::Create),
        Step::Playing("Mode Alpha", 1552, 2),
        Step::Shot("normal-before"),
        Step::Escape,
        Step::Menu(true),
        Step::Page(Page::Home),
        Step::Menu(false),
        Step::Page(Page::Worlds),
        Step::Shot("normal-saved"),
        Step::Select(0),
        Step::Click(Action::Properties),
        Step::Page(Page::Properties),
        Step::Shot("properties-clean"),
        Step::Click(Action::Options),
        Step::Page(Page::WorldOptions),
        Step::Shot("properties-options"),
        Step::Click(Action::PlayerOption(PlayerOption::FriendlyFire)),
        Step::Click(Action::Back),
        Step::Page(Page::Properties),
        Step::Shot("options-draft"),
        Step::Click(Action::Back),
        Step::Shot("discard-options-question"),
        Step::Click(Action::Discard),
        Step::Page(Page::Worlds),
        Step::Select(0),
        Step::Click(Action::Properties),
        Step::Page(Page::Properties),
        Step::Edit(Field::Name, "Discarded"),
        Step::Click(Action::Back),
        Step::Shot("discard-question"),
        Step::Click(Action::KeepEditing),
        Step::Shot("kept-draft"),
        Step::Click(Action::Back),
        Step::Click(Action::Discard),
        Step::Page(Page::Worlds),
        Step::Select(0),
        Step::Click(Action::Properties),
        Step::Page(Page::Properties),
        Step::Edit(Field::Name, "Mode Creative"),
        Step::Click(Action::Mode),
        Step::Shot("edit-modes"),
        Step::Click(Action::Choose(0)),
        Step::Click(Action::Options),
        Step::Page(Page::WorldOptions),
        Step::Shot("properties-creative-options"),
        Step::Click(Action::PlayerOption(PlayerOption::Respawn)),
        Step::Click(Action::PlayerOption(PlayerOption::Mechanics)),
        Step::Click(Action::PlayerOption(PlayerOption::FriendlyFire)),
        Step::Shot("properties-options-off"),
        Step::Click(Action::Back),
        Step::Page(Page::Properties),
        Step::Click(Action::Apply),
        Step::Page(Page::Worlds),
        Step::Select(0),
        Step::Click(Action::Play),
        Step::Playing("Mode Creative", 1552, 0),
        Step::Shot("creative"),
        Step::Escape,
        Step::Menu(true),
        Step::Page(Page::Home),
        Step::Menu(false),
        Step::Page(Page::Worlds),
        Step::Shot("creative-saved"),
        Step::Select(0),
        Step::Click(Action::Properties),
        Step::Page(Page::Properties),
        Step::Edit(Field::Name, "Mode Normal"),
        Step::Click(Action::Mode),
        Step::Click(Action::Choose(2)),
        Step::Click(Action::Apply),
        Step::Page(Page::Worlds),
        Step::Select(0),
        Step::Click(Action::Play),
        Step::Playing("Mode Normal", 1552, 2),
        Step::Shot("normal-restored"),
        Step::Escape,
        Step::Menu(true),
        Step::Page(Page::Home),
        Step::Menu(false),
        Step::Page(Page::Worlds),
        Step::Shot("normal-restored-saved"),
        Step::Select(0),
        Step::Click(Action::Properties),
        Step::Page(Page::Properties),
        Step::Edit(Field::Name, "Adventure"),
        Step::Click(Action::Mode),
        Step::Scroll(-10.),
        Step::Click(Action::Choose(5)),
        Step::Click(Action::Apply),
        Step::Page(Page::Worlds),
        Step::Shot("adventure"),
        Step::Select(0),
        Step::Click(Action::Properties),
        Step::Page(Page::Properties),
        Step::Edit(Field::Name, "Adventure Name"),
        Step::Click(Action::Apply),
        Step::Page(Page::Worlds),
        Step::Shot("adventure-renamed"),
        Step::Select(0),
        Step::Click(Action::Properties),
        Step::Page(Page::Properties),
        Step::Click(Action::Mode),
        Step::Scroll(-6.),
        Step::Click(Action::Choose(4)),
        Step::Click(Action::Apply),
        Step::Page(Page::Worlds),
        Step::Select(0),
        Step::Click(Action::Properties),
        Step::Page(Page::Properties),
        Step::Click(Action::Mode),
        Step::Shot("cruel-locked"),
        Step::Edit(Field::Name, "Still Cruel"),
        Step::Click(Action::Apply),
        Step::Page(Page::Worlds),
        Step::Shot("cruel-renamed"),
        Step::Done,
    ]
}
#[derive(Resource, Default)]
pub struct Capture {
    pause_only: bool,
    server_entry: bool,
    server_setup: Option<String>,
    enabled: bool,
    properties: bool,
    readiness: bool,
    render_samples: Vec<serde_json::Value>,
    snapshot: Option<Vec<u8>>,
    editable_font_labels: usize,
    step: usize,
    phase: u32,
    pending: bool,
    images: std::collections::BTreeMap<String, String>,
    states: Vec<serde_json::Value>,
    owner: Option<u64>,
    loading_frames: u32,
    loading_pending: bool,
    loading_image: Option<String>,
}
impl Capture {
    pub fn pause_menu() -> Self {
        Self { enabled: true, pause_only: true, ..Default::default() }
    }

    pub fn new(
        enabled: bool,
        properties: bool,
        readiness: bool,
        server_entry: bool,
        server_setup: Option<String>,
    ) -> Self {
        Self {
            server_entry,
            server_setup,
            enabled,
            properties,
            readiness,
            ..Default::default()
        }
    }

    fn steps(&self) -> Vec<Step> {
        if self.pause_only {
            vec![Step::Escape, Step::Page(Page::Pause), Step::Shot("pause-start"),
                Step::Scroll(-40.), Step::Shot("pause-statistics-tail"), Step::Done]
        } else if let Some(kind) = &self.server_setup {
            setup_steps(kind)
        } else if self.server_entry {
            server_steps()
        } else if self.properties {
            properties_steps()
        } else {
            steps()
        }
    }
}
#[derive(Component)]
struct Shot(String, String);
#[derive(Component)]
struct LoadingShot;
type Targets<'w, 's> = Query<
    'w,
    's,
    (
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
        Option<&'static Action>,
        Option<&'static sc_ui_hud::ui::Action>,
        Option<&'static Field>,
    ),
>;
#[derive(bevy::ecs::system::SystemParam)]
pub struct TerrainView<'w> {
    landscape: Option<Res<'w, sc_render::render::Landscape>>,
    world: Res<'w, sc_world::terrain::Terrain>,
    readiness: Res<'w, sc_render::world_ready::Bridge>,
}
#[expect(
    clippy::too_many_arguments,
    reason = "read-only native UI observer and platform-event writers"
)]
pub fn drive(
    mut commands: Commands,
    mut state: ResMut<Capture>,
    game: Res<Session>,
    client: Res<Client>,
    browser: Res<Browser>,
    targets: Targets,
    mut events: MessageWriter<WindowEvent>,
    mut keyboard: MessageWriter<KeyboardInput>,
    mut wheel: MessageWriter<bevy::input::mouse::MouseWheel>,
    window: Single<(Entity, &Window, &CursorOptions), With<PrimaryWindow>>,
    scene: TerrainView,
    time: Res<Time>,
    locale: Res<sc_i18n::i18n::I18n>,
    mut exit: MessageWriter<AppExit>,
    seeds: Query<(&Text, Has<bevy::text::EditableText>), With<sc_ui_menu::world_menu::ReadOnlySeed>>,
    menu_info: Query<(&Text, &InheritedVisibility)>,
) {
    let landscape = &scene.landscape;
    let world = &scene.world;
    let readiness = &scene.readiness;
    if !state.enabled {
        return;
    }
    if game.page == Page::Loading {
        state.loading_frames += 1;
        if state.loading_frames >= 5 && !state.loading_pending && state.loading_image.is_none() {
            state.loading_pending = true;
            commands
                .spawn((Screenshot::primary_window(), LoadingShot))
                .observe(loading_captured);
        }
    }
    if state.readiness {
        state.render_samples.push(serde_json::json!({"time":time.elapsed_secs_f64(),"page":format!("{:?}",game.page),"playing":game.playing,"world":game.rules.name,"render":readiness.status()}));
    }
    let steps = state.steps();
    assert!(
        time.elapsed_secs() < 150.,
        "World menu native timeout at {:?}, phase {}, error {}",
        steps.get(state.step),
        state.phase,
        browser.error
    );
    if time.elapsed_secs() < 3. || state.pending || sc_ui_hud::ui::frontend::transitioning(&game) {
        return;
    }
    assert_eq!(window.2.grab_mode, CursorGrabMode::None);
    let step = steps[state.step];
    // Selection itself must not activate an already selected source-style row.
    // This helper only avoids an unnecessary click; activation tests use Click.
    let step = if let Step::Select(index) = step {
        if browser.selected == Some(index) {
            state.step += 1;
            state.phase = 0;
            return;
        }
        Step::Click(Action::Select(index))
    } else {
        step
    };
    state.phase += 1;
    if state.phase < 8 {
        return;
    }
    let position = targets
        .iter()
        .find(|(node, _, visible, action, menu, field)| {
            visible.get()
                && node.size().min_element() > 1.
                && match step {
                    Step::Click(target) => action.is_some_and(|a| *a == target),
                    Step::Resume => menu.is_some_and(|a| matches!(a, sc_ui_hud::ui::Action::Resume)),
                    Step::Multiplayer => {
                        menu.is_some_and(|a| matches!(a, sc_ui_hud::ui::Action::Multiplayer))
                    }
                    Step::Menu(leave) => menu.is_some_and(|a| {
                        matches!(
                            (leave, *a),
                            (true, sc_ui_hud::ui::Action::Leave) | (false, sc_ui_hud::ui::Action::Play)
                        )
                    }),
                    Step::Edit(target, _) => field.is_some_and(|f| *f == target),
                    _ => false,
                }
        })
        .map(|(_, transform, _, _, _, _)| transform.translation / window.1.scale_factor());
    let mouse = |events: &mut MessageWriter<WindowEvent>, pressed| {
        events.write(WindowEvent::MouseButtonInput(MouseButtonInput {
            window: window.0,
            button: MouseButton::Left,
            state: if pressed {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            },
        }));
    };
    let key =
        |writer: &mut MessageWriter<KeyboardInput>, code, logical, text: Option<&str>, pressed| {
            writer.write(KeyboardInput {
                window: window.0,
                key_code: code,
                logical_key: logical,
                text: text.map(Into::into),
                state: if pressed {
                    ButtonState::Pressed
                } else {
                    ButtonState::Released
                },
                repeat: false,
            });
        };
    let mut done = false;
    match step {
        Step::Shot(name) => {
            if name.starts_with("pause-") {
                assert_eq!(game.page, Page::Pause);
                let combat = locale.text("ui-pause-combat-statistics");
                if !menu_info.iter().any(|(text, visible)| visible.get() && text.0 == combat) {
                    return;
                }
                assert!(menu_info.iter().any(|(text, visible)| visible.get() && text.0 == "0 (0%)"));
                let row: Option<Vec<_>> = [
                    sc_ui_hud::ui::Action::Resume,
                    sc_ui_hud::ui::Action::Leave,
                    sc_ui_hud::ui::Action::Settings,
                ]
                .into_iter()
                .map(|expected| {
                    targets
                        .iter()
                        .find(|(n, _, v, _, a, _)| {
                            v.get()
                                && n.size().min_element() > 1.
                                && a.is_some_and(|a| {
                                    std::mem::discriminant(a) == std::mem::discriminant(&expected)
                                })
                        })
                        .map(|(node, transform, _, _, _, _)| (node.size(), transform.translation))
                })
                .collect();
                let Some(row) = row else { return };
                assert!(row.windows(2).all(|v| (v[0].1.y - v[1].1.y).abs() < 1.
                    && ((v[1].1.x - v[0].1.x) / v[0].0.x - 1.1).abs() < 0.01));
            }
            if matches!(
                name,
                "normal-options" | "no-player-attacks" | "properties-options"
            ) {
                assert_eq!(game.page, Page::WorldOptions);
                assert_ne!(browser.form.mode, 0);
                assert!(
                    !targets
                        .iter()
                        .any(|(_, _, visible, action, _, _)| visible.get()
                            && matches!(
                                action,
                                Some(Action::PlayerOption(
                                    PlayerOption::Respawn | PlayerOption::Mechanics
                                ))
                            ))
                );
            }
            if name == "options-return" {
                assert_eq!(game.page, Page::NewWorld);
                assert_eq!(String::from_utf16_lossy(&browser.form.name.0), "Menu Alpha");
                assert_eq!(String::from_utf16_lossy(&browser.form.seed.0), "42");
                assert!(!browser.form.friendly_fire);
            }
            if name == "selected-alpha" {
                assert_eq!(game.page, Page::Worlds);
                assert_eq!(browser.selected, Some(0));
                assert!(!client.connected);
            }
            if matches!(name, "creative-options-off" | "properties-options-off") {
                assert_eq!(game.page, Page::WorldOptions);
                assert_eq!(browser.form.mode, 0);
                assert!(
                    !browser.form.respawn && !browser.form.mechanics && !browser.form.friendly_fire
                );
            }
            if name == "options-draft" {
                assert!(!browser.form.friendly_fire);
                let path = browser.library.root.join("Worlds/World/world.server.json");
                let Some(saved): Option<serde_json::Value> =
                    sc_client::capture_output::read_report(&mut exit, path)
                else {
                    return;
                };
                assert_eq!(saved["world_settings"]["IsFriendlyFireEnabled"], true);
            }
            if game.page == Page::Properties {
                let Some((text, editable)) = sc_client::capture_output::require_result(
                    &mut exit,
                    "Read world properties seed field",
                    seeds.single(),
                ) else {
                    return;
                };
                assert!(!editable);
                assert_eq!(text.0, if state.properties { "42" } else { "0" });
            }
            if matches!(
                name,
                "delete-question" | "delete-cancelled" | "delete-escaped"
            ) {
                assert_eq!(
                    browser.delete_confirmation.is_some(),
                    name == "delete-question"
                );
                assert!(
                    browser
                        .library
                        .root
                        .join("Worlds/World1/world.server.json")
                        .is_file()
                );
                assert_eq!(browser.entries.len(), 2);
            }
            if matches!(name, "deleted-beta" | "survivor-saved") {
                assert_eq!(browser.entries.len(), 1);
                assert_eq!(browser.entries[0].name, "Menu Alpha");
                assert!(!browser.library.root.join("Worlds/World1").exists());
                assert!(
                    browser
                        .library
                        .root
                        .join("Worlds/World/world.server.json")
                        .is_file()
                );
                assert!(!client.connected);
                assert!(browser.error.is_empty(), "{}", browser.error);
            }
            if state.properties {
                if matches!(name, "discard-question" | "discard-options-question") {
                    assert!(browser.discard_open);
                }
                if name == "kept-draft" {
                    assert!(!browser.discard_open);
                    assert_eq!(String::from_utf16_lossy(&browser.form.name.0), "Discarded");
                }
                if name == "cruel-locked" {
                    assert!(!browser.mode_open);
                    assert_eq!(browser.form.mode, 4);
                }
                if matches!(
                    name,
                    "normal-saved"
                        | "creative-saved"
                        | "normal-restored-saved"
                        | "adventure"
                        | "adventure-renamed"
                        | "cruel-renamed"
                ) {
                    let path = browser.library.root.join("Worlds/World/world.server.json");
                    let Some(bytes) = sc_client::capture_output::require_result(
                        &mut exit,
                        "Cannot get bytes for world menu capture",
                        std::fs::read(&path),
                    ) else {
                        return;
                    };
                    let Some(saved): Option<serde_json::Value> =
                        sc_client::capture_output::require_result(
                            &mut exit,
                            "Cannot get saved for world menu capture",
                            serde_json::from_slice(&bytes),
                        )
                    else {
                        return;
                    };
                    let expected = match name {
                        "creative-saved" => 0,
                        "adventure" | "adventure-renamed" => 5,
                        "cruel-renamed" => 4,
                        _ => 2,
                    };
                    assert_eq!(saved["world_settings"]["GameMode"], expected);
                    assert_eq!(
                        saved["world_settings"]["IsFriendlyFireEnabled"],
                        name == "normal-saved"
                    );
                    assert_eq!(
                        saved["world_settings"]["IsAdventureRespawnAllowed"],
                        name != "creative-saved"
                    );
                    assert_eq!(
                        saved["world_settings"]["AreAdventureSurvivalMechanicsEnabled"],
                        name != "creative-saved"
                    );
                    let folder = browser.library.root.join("capture-stages");
                    if sc_client::capture_output::require_result(
                        &mut exit,
                        "Create world-menu capture directory",
                        std::fs::create_dir_all(&folder),
                    )
                    .is_none()
                    {
                        return;
                    }
                    if sc_client::capture_output::require_result(
                        &mut exit,
                        "Write captured world save",
                        sc_core::save::write_bytes_atomic(
                            &folder.join(format!("{name}.server.json")),
                            &bytes,
                        ),
                    )
                    .is_none()
                    {
                        return;
                    }
                    let snapshot = path.with_extension("adventure-restart.json");
                    if name == "adventure" {
                        let Some(data) = sc_client::capture_output::require_result(
                            &mut exit,
                            "Read initial adventure restart snapshot",
                            std::fs::read(&snapshot),
                        ) else {
                            return;
                        };
                        state.snapshot = Some(data);
                    }
                    if name == "adventure-renamed" {
                        let Some(original) = sc_client::capture_output::require_option(
                            &mut exit,
                            "Missing initial adventure restart snapshot",
                            state.snapshot.as_ref(),
                        ) else {
                            return;
                        };
                        let Some(renamed) = sc_client::capture_output::require_result(
                            &mut exit,
                            "Read renamed adventure restart snapshot",
                            std::fs::read(&snapshot),
                        ) else {
                            return;
                        };
                        assert_eq!(original, &renamed);
                    }
                    if name == "cruel-renamed" {
                        assert!(!snapshot.exists());
                    }
                }
            }
            if name == "home" || name.starts_with("home-after-") {
                assert!(!client.connected);
                assert!(!game.started);
                assert!(world.chunks.is_empty());
            }
            if name == "home" {
                assert!(!browser.library.root.exists());
            }
            if name.starts_with("home-after-") {
                assert!(
                    browser
                        .library
                        .root
                        .join("Worlds/World/world.server.json")
                        .is_file()
                );
            }
            if name == "invalid-name" {
                assert!(!browser.form.name.valid_name());
            }
            if name == "saved" {
                assert_eq!(browser.entries.len(), 1);
                assert!(!client.connected);
                assert!(landscape.as_ref().is_none_or(|l| l.meshes.is_empty()));
                assert!(world.chunks.is_empty());
            }
            if name == "two-worlds" {
                assert_eq!(browser.entries.len(), 2);
                assert!(!client.connected);
                assert!(world.chunks.is_empty());
            }
            state.states.push(serde_json::json!({"name":name,"connected":client.connected,"started":game.started,"playing":game.playing,"game_time":game.game_time,"world_elapsed":game.elapsed,"survival_days":game.elapsed/1200.,"world_seed":world.seed,"chunks":world.chunks.len(),"meshes":landscape.as_ref().map_or(0,|l|l.meshes.len()),"owner":client.id,"tick":client.tick,"rules":game.rules,"inventory_creative":game.inventory.creative,"entries":browser.entries.iter().map(|e|serde_json::json!({"name":e.name,"mode":e.mode,"players":e.players,"error":e.error})).collect::<Vec<_>>(),"form":browser.form}));
            let stamp = sc_client::capture_output::timestamp_nanos();
            let filename = format!(
                "{}-{}-{name}-{stamp}.png",
                if state.server_setup.is_some() {
                    "server-setup"
                } else if state.server_entry {
                    "server-entry"
                } else if state.properties {
                    "world-properties"
                } else {
                    "world-menu"
                },
                locale.code()
            );
            commands
                .spawn((Screenshot::primary_window(), Shot(name.into(), filename)))
                .observe(captured);
            state.pending = true;
        }
        Step::Click(_) | Step::Menu(_) | Step::Multiplayer | Step::Resume | Step::Edit(_, _) => {
            if state.phase <= 12 {
                let Some(position) = position else {
                    state.phase = 7;
                    return;
                };
                if state.phase == 8 {
                    events.write(WindowEvent::CursorMoved(CursorMoved {
                        window: window.0,
                        position,
                        delta: None,
                    }));
                }
                if state.phase == 10 {
                    mouse(&mut events, true);
                }
                if state.phase == 12 {
                    mouse(&mut events, false);
                }
            }
            if let Step::Edit(field, value) = step {
                if state.phase == 18 {
                    key(
                        &mut keyboard,
                        KeyCode::ControlLeft,
                        Key::Control,
                        None,
                        true,
                    );
                    key(
                        &mut keyboard,
                        KeyCode::KeyA,
                        Key::Character("a".into()),
                        None,
                        true,
                    );
                }
                if state.phase == 20 {
                    key(
                        &mut keyboard,
                        KeyCode::KeyA,
                        Key::Character("a".into()),
                        None,
                        false,
                    );
                    key(
                        &mut keyboard,
                        KeyCode::ControlLeft,
                        Key::Control,
                        None,
                        false,
                    );
                }
                if state.phase == 24 {
                    key(
                        &mut keyboard,
                        KeyCode::KeyX,
                        Key::Character(value.into()),
                        Some(value),
                        true,
                    );
                }
                if state.phase == 26 {
                    key(
                        &mut keyboard,
                        KeyCode::KeyX,
                        Key::Character(value.into()),
                        None,
                        false,
                    );
                }
                if state.phase >= 34 {
                    assert_eq!(
                        browser.field_value(field),
                        value,
                        "Normal TextInput did not update form"
                    );
                    done = true;
                }
            } else {
                done = state.phase >= 20;
            }
        }
        Step::Page(page) => done = game.page == page && !browser.busy(),
        Step::Playing(name, seed, mode) => {
            if game.playing
        && client.connected
        && landscape.as_ref().is_some_and(|l| l.meshes.len() >= 49)
        && client.tick > 5
    {
                if state.readiness {
                    assert!(
                        readiness.status().ready,
                        "world entered before terrain render confirmation"
                    );
                }
                assert_eq!(game.rules.name, name);
                assert_eq!(game.rules.mode as u8, mode);
                assert_eq!(world.seed, seed);
                assert_eq!(game.inventory.creative, mode == 0);
                if name.starts_with("Menu ") || name != "Mode Alpha" && state.properties {
                    assert!(!game.rules.friendly_fire);
                }
                if name == "Menu Beta" || name == "Mode Creative" {
                    assert!(!game.rules.adventure_respawn && !game.rules.survival_mechanics);
                }
                if name == "Menu Alpha" || state.properties {
                    if let Some(owner) = state.owner {
                        assert_eq!(client.id, owner);
                    } else {
                        state.owner = Some(client.id);
                    }
                }
                if state.properties {
                    assert_eq!(game.inventory.slot(1).count, if mode == 0 { 0 } else { 1 });
                }
                done = true;
            }
        }
        Step::Scroll(y) => {
            let pause = game.page == Page::Pause;
            if pause && state.phase == 8 {
                events.write(WindowEvent::CursorMoved(CursorMoved {
                    window: window.0,
                    position: Vec2::new(window.1.width(), window.1.height()) * 0.5,
                    delta: None,
                }));
            }
            if state.phase == if pause { 9 } else { 8 } {
                let event = bevy::input::mouse::MouseWheel {
                    window: window.0,
                    unit: bevy::input::mouse::MouseScrollUnit::Line,
                    phase: bevy::input::touch::TouchPhase::Moved,
                    x: 0.,
                    y,
                };
                events.write(WindowEvent::MouseWheel(event));
                wheel.write(event);
            }
            done = state.phase >= 20;
        }
        Step::Escape => {
            if state.phase == 8 {
                key(&mut keyboard, KeyCode::Escape, Key::Escape, None, true);
            }
            if state.phase == 10 {
                key(&mut keyboard, KeyCode::Escape, Key::Escape, None, false);
            }
            done = state.phase >= 20;
        }
        Step::Setup(wanted) => done = browser.setup_state() == Some(wanted),
        Step::Done => {
            let report = serde_json::json!({"locale":locale.code(),"images":state.images,"loading_image":state.loading_image,"states":state.states,"ordinary_picking_and_keyboard_events":true,"physical_input_claimed":false,"core_session_or_camera_injection":false,"worlds":browser.entries.len(),"properties":state.properties,"render_samples":state.render_samples,"editable_font_labels":state.editable_font_labels,"server_setup":state.server_setup});
            if !sc_client::capture_output::json(
                &mut exit,
                format!(
                    "validation/{}-native-{}.json",
                    if state.pause_only {
                        "pause-menu"
                    } else if state.server_setup.is_some() {
                        "server-setup"
                    } else if state.server_entry {
                        "server-entry"
                    } else if state.readiness {
                        "entry-world-menu"
                    } else if state.properties {
                        "world-properties"
                    } else {
                        "world-menu"
                    },
                    locale.code()
                ),
                &report,
            ) {
                return;
            }
            state.enabled = false;
            exit.write(AppExit::Success);
        }
        Step::Select(_) => unreachable!("selection adapted to an ordinary click above"),
    }
    if done {
        state.step += 1;
        state.phase = 0;
    }
}
fn loading_captured(
    event: On<ScreenshotCaptured>,
    shots: Query<(), With<LoadingShot>>,
    mut state: ResMut<Capture>,
    mut exit: MessageWriter<AppExit>,
) {
    if !shots.contains(event.entity) {
        return;
    }
    let Some(image) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot decode world menu capture screenshot",
        event.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
    let rgb = image.to_rgb8();
    let black = rgb
        .pixels()
        .filter(|p| p[0] < 5 && p[1] < 5 && p[2] < 5)
        .count();
    if black > (rgb.width() * rgb.height()) as usize * 9 / 10 && rgb.pixels().any(|p| p[1] > 35) {
        let stamp = sc_client::capture_output::timestamp_nanos();
        let filename = format!("world-loading-five-{stamp}.png");
        if sc_client::capture_output::require_result(
            &mut exit,
            "Cannot save world menu capture screenshot",
            image.save(format!("validation/{filename}")),
        )
        .is_none()
        {
            return;
        }
        state.loading_image = Some(filename);
    }
    state.loading_pending = false;
}
pub fn fonts(
    mut state: ResMut<Capture>,
    native: Res<sc_i18n::native_fonts::Fonts>,
    inputs: Query<(&bevy::text::EditableText, &TextFont)>,
) {
    if !state.enabled {
        return;
    }
    let mut count = 0;
    for (text, font) in &inputs {
        assert_eq!(
            font.font,
            native.0,
            "Editable field lost Pericles: {}",
            text.value()
        );
        count += 1;
    }
    state.editable_font_labels = count;
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut state: ResMut<Capture>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(image) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot decode world menu capture screenshot",
        event.image.clone().try_into_dynamic(),
    ) else {
        return;
    };
    // Shader/image preparation can outlive the first few native frames. A
    // completed readback alone is not evidence that the menu was rendered.
    if image
        .to_rgb8()
        .pixels()
        .filter(|p| p.0.iter().any(|c| *c > 20))
        .count()
        < 10_000
    {
        state.states.pop();
        state.pending = false;
        state.phase = 0;
        return;
    }
    let Some(shot) = sc_client::capture_output::require_result(
        &mut exit,
        "Cannot get shot for world menu capture",
        shots.get(event.entity),
    ) else {
        return;
    };
    if matches!(
        shot.0.as_str(),
        "alpha" | "reloaded" | "beta" | "normal-before" | "creative" | "normal-restored"
    ) || shot.0 == "surviving-alpha"
    {
        let rgb = image.to_rgb8();
        let ground = rgb
            .enumerate_pixels()
            .filter(|(x, y, p)| {
                *x < 3 * rgb.width() / 4
                    && *y > rgb.height() / 2
                    && *y < rgb.height() - 110
                    && ((u16::from(p[0]) * 10 > u16::from(p[2]) * 11
                        && u16::from(p[1]) * 10 > u16::from(p[2]) * 8)
                        || (u16::from(p[1]) * 10 > u16::from(p[2]) * 12
                            && u16::from(p[1]) * 10 > u16::from(p[0]) * 9))
            })
            .count();
        if ground < 5000 {
            state.states.pop();
            state.pending = false;
            state.phase = 0;
            return;
        }
    }
    if sc_client::capture_output::require_result(
        &mut exit,
        "Cannot save world menu capture screenshot",
        image.save(format!("validation/{}", shot.1)),
    )
    .is_none()
    {
        return;
    }
    state.images.insert(shot.0.clone(), shot.1.clone());
    state.pending = false;
    state.step += 1;
    state.phase = 0;
}
