//! Desktop presentation adapter for the device-independent world library.
use crate::{
    Page, Session,
    client::{Client, Welcome},
    i18n::{I18n, Localized},
    world_browser::{PlayerOption, Settings},
    world_library::{Entry, Library},
};
use bevy::{
    input_focus::InputFocus,
    prelude::*,
    text::{EditableText, TextCursorStyle},
    ui::InteractionDisabled,
    ui_widgets::{Activate, Button, TextInput},
};
use std::{
    net::SocketAddr,
    path::PathBuf,
    sync::{
        Mutex,
        mpsc::{self, Receiver},
    },
    time::Instant,
};
#[path = "world_options_ui.rs"]
mod options;

pub enum Request {
    Connect(SocketAddr, String),
    Refresh,
    Create,
    CreateServer,
    Load(PathBuf),
    Leave,
    QuitToHome,
    Properties(PathBuf),
    Apply(Box<crate::world_library::Draft>, crate::world_rules::Rules),
    Delete(Entry),
}
enum Job {
    World(Box<(Client, Welcome)>),
    Listed(Result<(Vec<Entry>, String), String>),
    Properties(crate::world_library::Draft),
    Closed,
    ClosedToHome,
}
type JobResult = Result<Job, String>;
/// Only presentation intent survives loading. Player state continues to arrive
/// from the authoritative transport while the cover is up.
struct Destination {
    playing: bool,
    started: bool,
    page: Page,
    clothing: bool,
}
struct Worker {
    cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    receiver: Mutex<Receiver<JobResult>>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        if let Some(thread) = self.thread.take() {
            if let Some(cancel) = &self.cancel {
                cancel.store(true, std::sync::atomic::Ordering::Release);
                if thread.is_finished() {
                    let _ = thread.join();
                }
            } else {
                let _ = thread.join();
            }
        }
    }
}
struct RemoteSetup {
    status: Mutex<Receiver<(crate::protocol::SetupState, String)>>,
    requests: mpsc::SyncSender<Settings>,
    state: Option<crate::protocol::SetupState>,
    submitting: bool,
}
#[derive(Resource)]
pub struct Browser {
    setup: Option<RemoteSetup>,
    connect_open: bool,
    server_address: String,
    server_player: String,
    pub request: Option<Request>,
    pub library: Library,
    pub entries: Vec<Entry>,
    pub selected: Option<usize>,
    pub form: Settings,
    pub error: String,
    pub mode_open: bool,
    pub properties: Option<crate::world_library::Draft>,
    pub discard_open: bool,
    pub delete_confirmation: Option<Entry>,
    options_parent: Option<Page>,
    options_description: Option<PlayerOption>,
    worker: Option<Worker>,
    entering: Option<Instant>,
    destination: Option<Destination>,
    random: crate::noise::Random,
    bind: Option<SocketAddr>,
    started: Instant,
    drawn: Option<Page>,
    dirty: bool,
}
impl Browser {
    pub fn new(root: PathBuf, bind: Option<SocketAddr>) -> Self {
        Self {
            setup: None,
            connect_open: false,
            server_address: "127.0.0.1:40100".into(),
            server_player: if cfg!(target_os = "macos") {
                "MacPlayer"
            } else {
                "WinPlayer"
            }
            .into(),
            request: None,
            library: Library { root },
            entries: Vec::new(),
            selected: None,
            form: Default::default(),
            error: String::new(),
            mode_open: false,
            properties: None,
            discard_open: false,
            delete_confirmation: None,
            options_parent: None,
            options_description: None,
            worker: None,
            entering: None,
            destination: None,
            random: crate::noise::Random::new(9217),
            bind,
            started: Instant::now(),
            drawn: None,
            dirty: true,
        }
    }
    fn install_entries(&mut self, entries: Vec<Entry>) {
        let selected = self
            .selected
            .and_then(|index| self.entries.get(index))
            .map(|entry| entry.path.clone());
        self.entries = entries;
        self.selected =
            selected.and_then(|path| self.entries.iter().position(|entry| entry.path == path));
        self.dirty = true;
    }
    pub fn configure_server(&mut self, address: Option<SocketAddr>, name: &str) {
        if let Some(address) = address {
            self.server_address = address.to_string();
        }
        if name != "Player" {
            self.server_player = name.into();
        }
    }
    pub fn field_value(&self, field: Field) -> String {
        match field {
            Field::Address => self.server_address.clone(),
            Field::PlayerName => self.server_player.clone(),
            Field::Name => String::from_utf16_lossy(&self.form.name.0),
            Field::Seed => String::from_utf16_lossy(&self.form.seed.0),
        }
    }
    fn cancel_connection(&mut self) {
        if self.worker.as_ref().is_some_and(|w| w.cancel.is_some()) {
            self.worker = None;
        }
        if matches!(self.request, Some(Request::Connect(..))) {
            self.request = None;
        }
        if self.setup.is_some() {
            self.request = None;
        }
        self.setup = None;
        self.mode_open = false;
        self.options_parent = None;
        self.options_description = None;
        self.connect_open = false;
        self.error.clear();
        self.dirty = true;
    }
    pub fn setup_state(&self) -> Option<crate::protocol::SetupState> {
        self.setup.as_ref().and_then(|s| s.state)
    }
    pub fn busy(&self) -> bool {
        (self.worker.is_some()
            && !self.setup.as_ref().is_some_and(|s| {
                s.state == Some(crate::protocol::SetupState::Create) && !s.submitting
            }))
            || self.entering.is_some()
    }
    pub fn begin_entry(&mut self, game: &mut Session) {
        self.destination = Some(Destination {
            playing: game.playing,
            started: game.started,
            page: game.page,
            clothing: game.clothing_open,
        });
        self.entering = Some(Instant::now());
        game.playing = false;
        game.started = true;
        game.just_entered = false;
        game.page = Page::Loading;
    }
    fn cancel_entry(&mut self) -> bool {
        if self.entering.take().is_some() {
            self.destination = None;
            self.request = Some(Request::Leave);
            true
        } else {
            false
        }
    }
}
#[derive(Component)]
pub struct Root;
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Server,
    Connect,
    CancelConnect,
    Back,
    New,
    Select(usize),
    Play,
    Create,
    Mode,
    Choose(u8),
    Properties,
    Apply,
    Discard,
    KeepEditing,
    Delete,
    ConfirmDelete,
    CancelDelete,
    Options,
    PlayerOption(PlayerOption),
}
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Address,
    PlayerName,
    Name,
    Seed,
}
#[derive(Component)]
pub struct ErrorLabel;
#[derive(Component)]
pub struct SeedHint;
#[derive(Component)]
pub struct ReadOnlySeed;
#[derive(Component)]
pub struct CreateButton;

/// The worker owns the Client and file lease. The UI only receives a fully
/// handshaken transport; no mutable Core is exposed to presentation code.
pub fn lifecycle(world: &mut World) {
    let updates: Vec<_> = world
        .resource_mut::<Browser>()
        .setup
        .as_mut()
        // Only the receiver is protected: channel messages remain valid even
        // if an earlier exclusive UI operation unwound while holding it.
        .map(|setup| {
            setup
                .status
                .get_mut()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .try_iter()
                .collect()
        })
        .unwrap_or_default();
    for (state, error) in updates {
        world.resource_scope(|world, mut browser: Mut<Browser>| {
            let Some(setup) = &mut browser.setup else {
                return;
            };
            let first = setup.state.is_none();
            let promoted = setup.state == Some(crate::protocol::SetupState::Waiting)
                && state == crate::protocol::SetupState::Create;
            setup.state = Some(state);
            setup.submitting = state == crate::protocol::SetupState::Creating;
            browser.connect_open = false;
            browser.error = error;
            browser.dirty = true;
            let mut game = world.resource_mut::<Session>();
            if state == crate::protocol::SetupState::Create {
                if first || promoted {
                    let mut form = Settings::default();
                    form.enter_new(false, &mut browser.random);
                    browser.form = form;
                }
                game.page = Page::NewWorld;
            } else {
                browser.mode_open = false;
                game.page = Page::Worlds;
            }
        });
    }
    let result = {
        let mut browser = world.resource_mut::<Browser>();
        let received = browser.worker.as_mut().and_then(|receiver| {
            match receiver
                .receiver
                .get_mut()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .try_recv()
            {
                Ok(result) => Some(result),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some(Err("World worker terminated".into()))
                }
            }
        });
        if received.is_some() {
            browser.worker = None;
        }
        received
    };
    if let Some(result) = result {
        match result {
            Ok(Job::Listed(Ok((entries, warning)))) => {
                let mut browser = world.resource_mut::<Browser>();
                browser.install_entries(entries);
                if !warning.is_empty() {
                    browser.error = warning;
                }
            }
            Ok(Job::Listed(Err(error))) => {
                let mut browser = world.resource_mut::<Browser>();
                browser.error = error;
                browser.dirty = true;
            }
            Ok(Job::World(connection)) => {
                world.resource_mut::<Browser>().connect_open = false;
                world.resource_mut::<Browser>().setup = None;
                let (client, welcome) = *connection;
                crate::world_session::enter(world, client, welcome);
                world.resource_scope(|world, mut browser: Mut<Browser>| {
                    let mut game = world.resource_mut::<Session>();
                    game.resume();
                    browser.begin_entry(&mut game);
                });
            }
            Ok(Job::Properties(draft)) => {
                let rules = &draft.rules;
                let mut browser = world.resource_mut::<Browser>();
                browser.form = Settings {
                    name: rules.name.as_str().into(),
                    seed: draft.seed.as_str().into(),
                    mode: rules.mode as u8,
                    original_version: rules.original_serialization_version.clone(),
                    respawn: rules.adventure_respawn,
                    mechanics: rules.survival_mechanics,
                    friendly_fire: rules.friendly_fire,
                    ..Default::default()
                };
                browser.properties = Some(draft);
                browser.mode_open = false;
                browser.discard_open = false;
                browser.delete_confirmation = None;
                browser.dirty = true;
                world.resource_mut::<Session>().page = Page::Properties;
            }
            Ok(Job::Closed) => {
                world.resource_mut::<Session>().page = Page::Worlds;
                let mut browser = world.resource_mut::<Browser>();
                browser.request = Some(Request::Refresh);
                browser.dirty = true;
                browser.properties = None;
                browser.delete_confirmation = None;
            }
            Ok(Job::ClosedToHome) => {
                world.resource_mut::<Session>().page = Page::Home;
                let mut browser = world.resource_mut::<Browser>();
                browser.selected = None;
                browser.properties = None;
                browser.dirty = true;
            }
            Err(error) => {
                world.resource_mut::<Session>().page = Page::Worlds;
                let mut browser = world.resource_mut::<Browser>();
                let remote = browser.setup.take().is_some();
                browser.error = error;
                if !browser.connect_open && !remote {
                    browser.request = Some(Request::Refresh);
                }
                browser.dirty = true;
            }
        }
    }
    if world.resource::<Browser>().entering.is_some() {
        let client = world.resource::<Client>();
        if !client.connected && !client.reconnecting() {
            let mut browser = world.resource_mut::<Browser>();
            browser.entering = None;
            browser.destination = None;
            browser.request = Some(Request::Leave);
        } else if client.connected {
            let ready = world
                .resource::<crate::world_ready::Bridge>()
                .status()
                .ready;
            let mut browser = world.resource_mut::<Browser>();
            if ready
                && browser
                    .entering
                    .is_some_and(|entered| entered.elapsed().as_secs_f32() >= 1.)
            {
                browser.entering = None;
                let Some(destination) = browser.destination.take() else {
                    browser.error = "World entry destination is missing".into();
                    browser.request = Some(Request::Leave);
                    browser.dirty = true;
                    return;
                };
                let mut game = world.resource_mut::<Session>();
                if destination.playing {
                    game.resume();
                } else {
                    game.started = destination.started;
                    game.page = destination.page;
                }
                if destination.clothing {
                    game.open_bench(2);
                    game.clothing_open = true;
                }
            }
        }
    }
    let request = world.resource_mut::<Browser>().request.take();
    let Some(request) = request else { return };
    if matches!(request, Request::CreateServer) {
        let mut browser = world.resource_mut::<Browser>();
        let settings = browser.form.clone();
        if let Some(setup) = browser.setup.as_mut() {
            if setup.state == Some(crate::protocol::SetupState::Create) && !setup.submitting {
                match setup.requests.try_send(settings) {
                    Ok(()) => setup.submitting = true,
                    Err(_) => browser.error = "ui-server-setup-disconnected".into(),
                }
                browser.dirty = true;
            }
        } else {
            // A failed worker can be collected in the same frame as Create.
            // A server proposal never becomes a local-library creation request.
            browser.error = "ui-server-setup-disconnected".into();
            browser.dirty = true;
        }
        return;
    }
    if world.resource::<Browser>().busy() {
        return;
    }
    if let Request::Connect(address, name) = request {
        let credential = crate::server_connection::credentials(
            &world.resource::<Browser>().library.root,
            address,
            &name,
        );
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        let (status_tx, status_rx) = mpsc::sync_channel(16);
        let (request_tx, request_rx) = mpsc::sync_channel(1);
        let bridge = crate::server_connection::SetupChannel {
            status: status_tx,
            requests: request_rx,
        };
        let thread = std::thread::Builder::new()
            .name("Join server".into())
            .spawn(move || {
                let result = Client::remote_with_setup(
                    address,
                    name,
                    &credential,
                    Some(&worker_cancel),
                    Some(&bridge),
                )
                .map(|c| Job::World(Box::new(c)));
                let _ = tx.send(result);
            });
        let mut browser = world.resource_mut::<Browser>();
        match thread {
            Ok(thread) => {
                browser.setup = Some(RemoteSetup {
                    status: Mutex::new(status_rx),
                    requests: request_tx,
                    state: None,
                    submitting: false,
                });
                browser.worker = Some(Worker {
                    cancel: Some(cancel),
                    receiver: Mutex::new(rx),
                    thread: Some(thread),
                })
            }
            Err(e) => browser.error = e.to_string(),
        }
        browser.dirty = true;
        return;
    }
    let scanning = matches!(request, Request::Refresh);
    let quit_to_home = matches!(request, Request::QuitToHome);
    let catalog = world.resource::<crate::catalog::Catalog>().clone();
    let debug = world
        .get_resource::<crate::client_options::Options>()
        .filter(|o| o.debug_mode)
        .and_then(|_| world.get_resource::<crate::starter_supplies::Content>())
        .map(|c| c.0.clone());
    let (library, settings, elapsed, bind) = {
        let b = world.resource::<Browser>();
        (
            b.library.clone(),
            b.form.clone(),
            b.started.elapsed().as_millis() as u64,
            b.bind,
        )
    };
    let departing = if scanning {
        None
    } else if matches!(request, Request::Leave | Request::QuitToHome) {
        let client = std::mem::replace(&mut *world.resource_mut::<Client>(), Client::dormant());
        crate::world_session::clear(world);
        Some(client)
    } else {
        if world.resource::<Client>().connected {
            return;
        }
        world.resource_mut::<Session>().page = Page::Loading;
        None
    };
    let (tx, rx) = mpsc::sync_channel(1);
    let job = std::thread::Builder::new()
        .name("World lifecycle".into())
        .spawn(move || {
            let result = (|| {
                if let Some(mut client) = departing {
                    client.shutdown()?;
                    return Ok(if quit_to_home {
                        Job::ClosedToHome
                    } else {
                        Job::Closed
                    });
                }
                let (core, lease) = match request {
                    Request::Refresh => {
                        let warnings = crate::world_delete::recover(&library.root).join("\n");
                        return Ok(Job::Listed(
                            library.list().map(|entries| (entries, warnings)),
                        ));
                    }
                    Request::Delete(entry) => {
                        library.delete(&entry)?;
                        return Ok(Job::Closed);
                    }
                    Request::Properties(path) => {
                        return library.properties(&path, &catalog).map(Job::Properties);
                    }
                    Request::Apply(draft, rules) => {
                        library.apply_properties(&draft, rules, &catalog)?;
                        return Ok(Job::Closed);
                    }
                    Request::Create => library.create(settings, catalog, elapsed)?,
                    Request::Load(path) => library.load(&path, catalog)?,
                    _ => return Err("Invalid world lifecycle request".into()),
                };
                let mut core = core;
                core.simulation
                    .set_debug(debug.map(crate::debug_tools::Authority::new));
                Client::local_locked(core, bind, lease)
                    .map(|connection| Job::World(Box::new(connection)))
            })();
            let _ = tx.send(result);
        });
    match job {
        Ok(thread) => {
            let mut browser = world.resource_mut::<Browser>();
            browser.dirty = true;
            browser.worker = Some(Worker {
                cancel: None,
                receiver: Mutex::new(rx),
                thread: Some(thread),
            })
        }
        Err(error) => {
            world.resource_mut::<Browser>().error = error.to_string();
            world.resource_mut::<Session>().page = Page::Worlds;
        }
    }
}
fn text(value: &str, size: f32) -> impl Bundle {
    (
        Text::new(value),
        TextFont::from_font_size(size),
        Pickable::IGNORE,
    )
}
fn localized(key: &'static str, size: f32) -> impl Bundle {
    (text("", size), Localized(key))
}
fn button(
    p: &mut ChildSpawnerCommands,
    key: &'static str,
    width: f32,
    action: Action,
    green: bool,
) {
    let mut entity = p.spawn((
        Button,
        action,
        Node {
            width: Val::Px(width),
            height: Val::Px(60.),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border: UiRect::all(Val::Px(2.)),
            flex_shrink: 0.,
            ..default()
        },
        BackgroundColor(if green {
            Color::srgb_u8(50, 150, 35)
        } else {
            Color::srgb_u8(42, 43, 42)
        }),
        BorderColor::all(Color::srgb_u8(125, 128, 125)),
    ));
    if action == Action::Create {
        entity.insert(CreateButton);
    }
    entity.with_child(localized(key, 24.)).observe(activate);
}
fn field(p: &mut ChildSpawnerCommands, key: &'static str, field: Field, value: &str) {
    p.spawn(Node {
        align_items: AlignItems::Center,
        column_gap: Val::Px(20.),
        ..default()
    })
    .with_children(|p| {
        p.spawn((
            localized(key, 24.),
            Node {
                width: Val::Px(280.),
                ..default()
            },
        ));
        p.spawn(Node {
            width: Val::Px(400.),
            height: Val::Px(60.),
            position_type: PositionType::Relative,
            ..default()
        })
        .with_children(|p| {
            p.spawn((
                TextInput,
                bevy::input_focus::tab_navigation::TabIndex(
                    if matches!(field, Field::Name | Field::Address) {
                        0
                    } else {
                        1
                    },
                ),
                field,
                EditableText::new(value),
                TextCursorStyle::default(),
                TextFont::from_font_size(30.),
                TextColor(Color::WHITE),
                Node {
                    width: Val::Px(400.),
                    height: Val::Px(50.),
                    padding: UiRect::horizontal(Val::Px(10.)),
                    border: UiRect::all(Val::Px(2.)),
                    ..default()
                },
                BackgroundColor(Color::srgb_u8(28, 29, 28)),
                BorderColor::all(Color::srgb_u8(100, 104, 100)),
            ))
            .observe(edited);
            if field == Field::Seed {
                p.spawn((
                    SeedHint,
                    localized("ui-world-seed-hint", 18.),
                    TextColor(Color::srgb_u8(96, 96, 96)),
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(10.),
                        top: Val::Px(13.),
                        ..default()
                    },
                ));
            }
        });
    });
}
pub fn draw(
    mut commands: Commands,
    mut browser: ResMut<Browser>,
    game: Res<Session>,
    locale: Res<I18n>,
    roots: Query<Entity, With<Root>>,
    assets: Res<AssetServer>,
) {
    if locale.is_changed() {
        browser.dirty = true;
    }
    if browser.drawn == Some(game.page) && !browser.dirty {
        return;
    }
    browser.drawn = Some(game.page);
    browser.dirty = false;
    for root in &roots {
        commands.entity(root).despawn();
    }
    if !matches!(
        game.page,
        Page::Worlds | Page::NewWorld | Page::Properties | Page::WorldOptions | Page::Loading
    ) {
        return;
    }
    if game.page == Page::Loading {
        commands
            .spawn((
                Root,
                GlobalZIndex(100),
                BackgroundColor(Color::BLACK),
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.),
                    height: Val::Percent(100.),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(24.),
                    ..default()
                },
            ))
            .with_children(|p| {
                p.spawn(text(&locale.text("ui-world-loading"), 24.));
                crate::value_bar_ui::spawn(p, LoadingBar::default(), false);
            });
        return;
    }
    commands
        .spawn((
            Root,
            bevy::input_focus::tab_navigation::TabGroup::default(),
            GlobalZIndex(100),
            Node {
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                position_type: PositionType::Absolute,
                ..default()
            },
        ))
        .with_children(|p| {
            p.spawn((
                Node {
                    width: Val::Percent(100.),
                    height: Val::Percent(100.),
                    position_type: PositionType::Absolute,
                    ..default()
                },
                ImageNode {
                    image: assets.load("imported/Textures/Gui/Panorama.png"),
                    image_mode: NodeImageMode::Stretch,
                    ..default()
                },
                Pickable::IGNORE,
            ));
            p.spawn((
                Node {
                    width: Val::Px(64.),
                    height: Val::Percent(100.),
                    padding: UiRect::top(Val::Px(10.)),
                    ..default()
                },
                BackgroundColor(Color::srgb_u8(40, 90, 30)),
            ))
            .with_children(|p| button(p, "ui-world-back", 60., Action::Back, false));
            p.spawn(Node {
                flex_grow: 1.,
                flex_basis: Val::Px(0.),
                height: Val::Percent(100.),
                padding: UiRect::all(Val::Px(10.)),
                align_items: AlignItems::Center,
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(10.),
                ..default()
            })
            .with_children(|p| {
                let title = match game.page {
                    Page::Worlds if browser.setup_state().is_some() => locale.text(
                        if browser.setup_state() == Some(crate::protocol::SetupState::Creating) {
                            "ui-server-setup-creating"
                        } else {
                            "ui-server-setup-waiting"
                        },
                    ),
                    Page::Worlds if browser.busy() => locale.text("ui-world-scanning"),
                    Page::Worlds if browser.entries.is_empty() => locale.text("ui-world-none"),
                    Page::Worlds => {
                        let mut args = fluent_bundle::FluentArgs::new();
                        args.set("count", browser.entries.len());
                        args.set(
                            "size",
                            crate::world_browser::format_size(
                                browser.entries.iter().map(|e| e.bytes).sum(),
                                2,
                            ),
                        );
                        locale.format("ui-world-summary", Some(&args))
                    }
                    Page::NewWorld if browser.setup.is_some() => {
                        locale.text("ui-server-setup-title")
                    }
                    Page::NewWorld => locale.text("ui-world-new-title"),
                    Page::Properties => locale.text("ui-world-properties-title"),
                    Page::WorldOptions => locale.text("ui-world-options-title"),
                    _ => locale.text("ui-world-loading"),
                };
                p.spawn(text(&title, 30.));
                if game.page == Page::WorldOptions {
                    options::draw(p, &browser, &locale);
                } else if game.page == Page::Worlds
                    && browser.setup.as_ref().is_some_and(|s| s.state.is_some())
                {
                    p.spawn(Node {
                        flex_grow: 1.,
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    })
                    .with_children(|p| {
                        p.spawn(text(&locale.text("ui-server-setup-hint"), 24.));
                    });
                } else if game.page == Page::Worlds {
                    p.spawn((
                        Node {
                            width: Val::Percent(100.),
                            flex_grow: 1.,
                            flex_basis: Val::Px(0.),
                            flex_direction: FlexDirection::Column,
                            overflow: Overflow::scroll_y(),
                            border: UiRect::all(Val::Px(2.)),
                            ..default()
                        },
                        ScrollPosition::default(),
                        BackgroundColor(Color::srgba(0.05, 0.06, 0.04, 0.75)),
                        BorderColor::all(Color::srgb_u8(100, 104, 100)),
                    ))
                    .with_children(|p| {
                        if browser.busy() {
                            p.spawn(localized("ui-world-scanning", 24.));
                        } else if browser.entries.is_empty() {
                            p.spawn(localized("ui-world-empty", 24.));
                        }
                        for (index, entry) in browser.entries.iter().enumerate() {
                            p.spawn((
                                Button,
                                Action::Select(index),
                                Node {
                                    width: Val::Percent(100.),
                                    height: Val::Px(56.),
                                    flex_shrink: 0.,
                                    padding: UiRect::horizontal(Val::Px(15.)),
                                    align_items: AlignItems::Center,
                                    column_gap: Val::Px(10.),
                                    ..default()
                                },
                                BackgroundColor(if browser.selected == Some(index) {
                                    Color::srgba_u8(10, 70, 0, 180)
                                } else {
                                    Color::NONE
                                }),
                            ))
                            .with_children(|p| {
                                p.spawn((
                                    ImageNode {
                                        image: assets.load("imported/Atlases/AtlasTexture.png"),
                                        rect: Some(Rect::new(265., 557., 329., 621.)),
                                        ..default()
                                    },
                                    Node {
                                        width: Val::Px(56.),
                                        height: Val::Px(56.),
                                        flex_shrink: 0.,
                                        ..default()
                                    },
                                    Pickable::IGNORE,
                                ));
                                p.spawn(Node {
                                    flex_direction: FlexDirection::Column,
                                    justify_content: JustifyContent::Center,
                                    flex_grow: 1.,
                                    min_width: Val::Px(0.),
                                    ..default()
                                })
                                .with_children(|p| {
                                    p.spawn(text(&entry.name, 24.));
                                    let details = if entry.error.is_some() {
                                        locale.text("ui-world-damaged")
                                    } else {
                                        let mut args = fluent_bundle::FluentArgs::new();
                                        args.set("mode", locale.mode_name(entry.mode));
                                        args.set("players", entry.players.max(1));
                                        args.set(
                                            "size",
                                            crate::world_browser::format_size(entry.bytes, 3),
                                        );
                                        let saved: chrono::DateTime<chrono::Local> =
                                            entry.saved.into();
                                        args.set(
                                            "saved",
                                            saved
                                                .format(if locale.code() == "zh-CN" {
                                                    "%Y-%m-%d %H:%M"
                                                } else {
                                                    "%d %b %Y %H:%M"
                                                })
                                                .to_string(),
                                        );
                                        locale.format("ui-world-details", Some(&args))
                                    };
                                    p.spawn((
                                        text(&details, 16.),
                                        TextColor(Color::srgb_u8(160, 160, 160)),
                                    ));
                                });
                            })
                            .observe(activate);
                        }
                    });
                    p.spawn((
                        ErrorLabel,
                        text(&browser.error, 20.),
                        TextColor(Color::srgb(1., 0.3, 0.3)),
                    ));
                    p.spawn(Node {
                        column_gap: Val::Px(12.),
                        justify_content: JustifyContent::Center,
                        ..default()
                    })
                    .with_children(|p| {
                        button(p, "ui-world-play", 240., Action::Play, true);
                        button(p, "ui-world-new", 240., Action::New, false);
                        button(p, "ui-world-properties", 70., Action::Properties, false);
                        button(p, "ui-server-join", 220., Action::Server, false);
                        if browser
                            .selected
                            .and_then(|i| browser.entries.get(i))
                            .is_some_and(|e| e.error.is_some())
                        {
                            button(p, "ui-world-delete", 100., Action::Delete, false);
                        }
                    });
                } else if matches!(game.page, Page::NewWorld | Page::Properties) {
                    p.spawn(Node {
                        flex_grow: 1.,
                        justify_content: JustifyContent::Center,
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(12.),
                        ..default()
                    })
                    .with_children(|p| {
                        field(
                            p,
                            "ui-world-name",
                            Field::Name,
                            &String::from_utf16_lossy(&browser.form.name.0),
                        );
                        if game.page == Page::NewWorld {
                            field(
                                p,
                                "ui-world-seed",
                                Field::Seed,
                                &String::from_utf16_lossy(&browser.form.seed.0),
                            );
                        } else {
                            p.spawn(Node {
                                column_gap: Val::Px(20.),
                                align_items: AlignItems::Center,
                                ..default()
                            })
                            .with_children(|p| {
                                p.spawn((
                                    localized("ui-world-seed", 24.),
                                    Node {
                                        width: Val::Px(280.),
                                        ..default()
                                    },
                                ));
                                p.spawn((
                                    ReadOnlySeed,
                                    text(&String::from_utf16_lossy(&browser.form.seed.0), 24.),
                                    Node {
                                        width: Val::Px(400.),
                                        ..default()
                                    },
                                    TextColor(Color::srgb_u8(160, 160, 160)),
                                ));
                            });
                        }
                        p.spawn(Node {
                            column_gap: Val::Px(20.),
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|p| {
                            p.spawn((
                                localized("ui-world-mode", 24.),
                                Node {
                                    width: Val::Px(280.),
                                    ..default()
                                },
                            ));
                            let key = mode_key(browser.form.mode);
                            button(p, key, 310., Action::Mode, false);
                        });
                        p.spawn(Node {
                            column_gap: Val::Px(20.),
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|p| {
                            p.spawn((
                                localized("ui-world-options", 24.),
                                Node {
                                    width: Val::Px(280.),
                                    ..default()
                                },
                            ));
                            button(p, "ui-world-options-open", 310., Action::Options, false);
                        });
                        p.spawn((
                            text(
                                &locale.mode_description(
                                    crate::world_rules::Mode::ALL[browser.form.mode as usize],
                                ),
                                20.,
                            ),
                            Node {
                                max_width: Val::Px(700.),
                                margin: UiRect::vertical(Val::Px(20.)),
                                ..default()
                            },
                        ));
                        p.spawn((
                            ErrorLabel,
                            text("", 20.),
                            TextColor(Color::srgb(1., 0.2, 0.2)),
                        ));
                    });
                    if game.page == Page::NewWorld {
                        button(p, "ui-world-create", 310., Action::Create, true);
                    } else {
                        p.spawn(Node {
                            column_gap: Val::Px(20.),
                            ..default()
                        })
                        .with_children(|p| {
                            button(p, "ui-world-apply", 310., Action::Apply, true);
                            button(p, "ui-world-delete", 210., Action::Delete, false);
                        });
                    }
                }
            });
            if browser.mode_open && matches!(game.page, Page::NewWorld | Page::Properties) {
                p.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Percent(100.),
                        height: Val::Percent(100.),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0., 0., 0., 0.6)),
                ))
                .with_children(|p| {
                    p.spawn((
                        Node {
                            width: Val::Px(750.),
                            height: Val::Px(420.),
                            flex_direction: FlexDirection::Column,
                            overflow: Overflow::scroll_y(),
                            ..default()
                        },
                        ScrollPosition::default(),
                        BackgroundColor(Color::srgb_u8(24, 25, 24)),
                    ))
                    .with_children(|p| {
                        for &mode in if game.page == Page::Properties {
                            &crate::world_browser::EDIT_MODES[..]
                        } else {
                            &crate::world_browser::NEW_MODES[..]
                        } {
                            p.spawn((
                                Button,
                                Action::Choose(mode),
                                Node {
                                    height: Val::Px(140.),
                                    width: Val::Percent(100.),
                                    padding: UiRect::all(Val::Px(15.)),
                                    flex_shrink: 0.,
                                    flex_direction: FlexDirection::Column,
                                    ..default()
                                },
                            ))
                            .with_children(|p| {
                                p.spawn(localized(mode_key(mode), 26.));
                                p.spawn(text(
                                    &locale.mode_description(
                                        crate::world_rules::Mode::ALL[mode as usize],
                                    ),
                                    20.,
                                ));
                            })
                            .observe(activate);
                        }
                    });
                });
            }
            if browser.connect_open {
                connection_form(p, &browser, &locale);
            }
            if browser.discard_open || browser.delete_confirmation.is_some() {
                p.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Percent(100.),
                        height: Val::Percent(100.),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0., 0., 0., 0.7)),
                ))
                .with_children(|p| {
                    p.spawn((
                        Node {
                            width: Val::Px(700.),
                            padding: UiRect::all(Val::Px(25.)),
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(20.),
                            ..default()
                        },
                        BackgroundColor(Color::srgb_u8(24, 25, 24)),
                    ))
                    .with_children(|p| {
                        if let Some(entry) = &browser.delete_confirmation {
                            let mut args = fluent_bundle::FluentArgs::new();
                            args.set("name", entry.name.clone());
                            p.spawn(localized("ui-world-delete-title", 30.));
                            p.spawn(text(
                                &locale.format("ui-world-delete-message", Some(&args)),
                                24.,
                            ));
                        } else {
                            p.spawn(localized("ui-world-discard-title", 30.));
                            p.spawn(localized("ui-world-discard-message", 24.));
                        }
                        p.spawn(Node {
                            column_gap: Val::Px(20.),
                            justify_content: JustifyContent::Center,
                            ..default()
                        })
                        .with_children(|p| {
                            if browser.delete_confirmation.is_some() {
                                button(
                                    p,
                                    "ui-world-delete-yes",
                                    240.,
                                    Action::ConfirmDelete,
                                    false,
                                );
                                button(p, "ui-world-delete-no", 240., Action::CancelDelete, true);
                            } else {
                                button(p, "ui-world-discard", 240., Action::Discard, false);
                                button(p, "ui-world-keep", 240., Action::KeepEditing, true);
                            }
                        });
                    });
                });
            }
        });
}
fn connection_form(p: &mut ChildSpawnerCommands, browser: &Browser, locale: &I18n) {
    p.spawn((
        GlobalZIndex(110),
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.),
            height: Val::Percent(100.),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0., 0., 0., 0.7)),
    ))
    .with_children(|p| {
        p.spawn((
            Node {
                width: Val::Px(800.),
                padding: UiRect::all(Val::Px(25.)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(20.),
                ..default()
            },
            BackgroundColor(Color::srgb_u8(24, 25, 24)),
        ))
        .with_children(|p| {
            p.spawn(localized("ui-server-join", 30.));
            p.spawn(localized("ui-server-description", 20.));
            field(
                p,
                "ui-server-address",
                Field::Address,
                &browser.server_address,
            );
            field(
                p,
                "ui-server-player",
                Field::PlayerName,
                &browser.server_player,
            );
            let status = if browser.busy() {
                locale.text("ui-server-connecting")
            } else {
                connection_error(&browser.error, locale)
            };
            p.spawn((
                text(&status, 20.),
                TextColor(if browser.busy() {
                    Color::WHITE
                } else {
                    Color::srgb(1., 0.3, 0.3)
                }),
            ));
            p.spawn(Node {
                column_gap: Val::Px(20.),
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|p| {
                button(p, "ui-server-connect", 240., Action::Connect, true);
                button(p, "ui-server-cancel", 240., Action::CancelConnect, false);
            });
        });
    });
}
fn connection_error(error: &str, locale: &I18n) -> String {
    let key = match error {
        "" => return String::new(),
        "Protocol version mismatch" => "ui-server-incompatible",
        "Invalid resume credential" => "ui-server-credential-error",
        "Player is already connected" => "ui-server-already-connected",
        "Server is full" => "ui-server-full",
        "Server handshake timed out" => "ui-server-timeout",
        e if e.starts_with("ui-server-") => e,
        _ => return format!("{}: {error}", locale.text("ui-server-failed")),
    };
    locale.text(key)
}
fn mode_key(mode: u8) -> &'static str {
    [
        "ui-mode-creative",
        "ui-mode-harmless",
        "ui-mode-survival",
        "ui-mode-challenging",
        "ui-mode-cruel",
        "ui-mode-adventure",
    ][mode as usize]
}
fn activate(
    event: On<Activate>,
    actions: Query<&Action>,
    mut browser: ResMut<Browser>,
    mut game: ResMut<Session>,
) {
    let Ok(action) = actions.get(event.entity) else {
        return;
    };
    if browser.connect_open {
        match action {
            Action::Back | Action::CancelConnect => browser.cancel_connection(),
            Action::Connect if !browser.busy() => {
                match crate::server_connection::address(&browser.server_address) {
                    Err(key) => browser.error = key.into(),
                    Ok(_) if !crate::server_connection::valid_name(&browser.server_player) => {
                        browser.error = "ui-server-invalid-player".into()
                    }
                    Ok(address) => {
                        browser.error.clear();
                        browser.request = Some(Request::Connect(
                            address,
                            browser.server_player.trim().into(),
                        ));
                    }
                }
            }
            _ => {}
        }
        browser.dirty = true;
        return;
    }
    if browser.busy() {
        if *action == Action::Back
            && !browser.cancel_entry()
            && (game.page == Page::Worlds || browser.setup.is_some())
        {
            back(&mut browser, &mut game);
        }
        return;
    }
    if (browser.mode_open && !matches!(action, Action::Choose(_) | Action::Back))
        || (browser.discard_open && !matches!(action, Action::Discard | Action::KeepEditing))
        || (browser.delete_confirmation.is_some()
            && !matches!(
                action,
                Action::ConfirmDelete | Action::CancelDelete | Action::Back
            ))
    {
        return;
    }
    match *action {
        Action::Server if game.page == Page::Worlds => {
            browser.connect_open = true;
            browser.error.clear();
        }
        Action::Back => back(&mut browser, &mut game),
        Action::New if browser.entries.len() < crate::world_library::MAX_WORLDS => {
            browser.selected = None;
            let mut form = Settings::default();
            form.enter_new(false, &mut browser.random);
            browser.form = form;
            browser.error.clear();
            game.page = Page::NewWorld;
        }
        Action::Properties => {
            if let Some(entry) = browser
                .selected
                .and_then(|index| browser.entries.get(index))
                .filter(|entry| entry.error.is_none())
            {
                browser.request = Some(Request::Properties(entry.path.clone()));
            }
        }
        Action::Apply => {
            if browser.form.name.valid_name()
                && changed(&browser)
                && let Ok(rules) = browser.form.rules()
                && let Some(draft) = browser.properties.take()
            {
                browser.request = Some(Request::Apply(Box::new(draft), rules));
            }
        }
        Action::Discard => {
            browser.discard_open = false;
            browser.properties = None;
            game.page = Page::Worlds;
        }
        Action::KeepEditing => browser.discard_open = false,
        Action::Delete => {
            browser.delete_confirmation = browser
                .selected
                .and_then(|i| browser.entries.get(i))
                .cloned();
        }
        Action::CancelDelete => browser.delete_confirmation = None,
        Action::ConfirmDelete => {
            if let Some(entry) = browser.delete_confirmation.take() {
                browser.error.clear();
                browser.request = Some(Request::Delete(entry));
            }
        }
        Action::Select(index) if index < browser.entries.len() => {
            if browser.selected == Some(index) {
                play_selected(&mut browser);
            } else {
                browser.selected = Some(index);
                browser.error.clear();
            }
        }
        Action::Play => play_selected(&mut browser),
        Action::Options if matches!(game.page, Page::NewWorld | Page::Properties) => {
            browser.options_parent = Some(game.page);
            browser.options_description = None;
            game.page = Page::WorldOptions;
        }
        Action::PlayerOption(option) if game.page == Page::WorldOptions => {
            if option.toggle(&mut browser.form) {
                browser.options_description = Some(option);
            }
        }
        Action::Create if browser.form.name.valid_name() => {
            browser.error.clear();
            browser.request = Some(if browser.setup.is_some() {
                Request::CreateServer
            } else {
                Request::Create
            });
        }
        Action::Mode => {
            if game.page != Page::Properties
                || browser
                    .properties
                    .as_ref()
                    .is_some_and(|draft| draft.rules.mode != crate::world_rules::Mode::Cruel)
            {
                browser.mode_open = true;
            }
        }
        Action::Choose(mode) => {
            browser.form.mode = mode;
            browser.mode_open = false;
        }
        _ => {}
    }
    browser.dirty = true;
}
fn play_selected(browser: &mut Browser) {
    if let Some(entry) = browser.selected.and_then(|i| browser.entries.get(i)) {
        if let Some(error) = &entry.error {
            browser.error = error.clone();
        } else {
            browser.error.clear();
            browser.request = Some(Request::Load(entry.path.clone()));
        }
    }
}
fn changed(browser: &Browser) -> bool {
    browser
        .properties
        .as_ref()
        .is_some_and(|draft| browser.form.rules().is_ok_and(|rules| rules != draft.rules))
}
fn back(browser: &mut Browser, game: &mut Session) {
    if browser.connect_open {
        browser.cancel_connection();
    } else if browser.delete_confirmation.take().is_some() {
        // Cancel only the confirmation; preserve edits on the properties page.
    } else if browser.mode_open {
        browser.mode_open = false;
    } else if browser.discard_open {
        browser.discard_open = false;
    } else if game.page == Page::WorldOptions {
        game.page = browser.options_parent.take().unwrap_or(Page::Worlds);
    } else if browser.setup.is_some() {
        browser.cancel_connection();
        game.page = Page::Worlds;
    } else if game.page == Page::Properties && changed(browser) {
        browser.discard_open = true;
    } else {
        game.page = if matches!(game.page, Page::NewWorld | Page::Properties) {
            Page::Worlds
        } else {
            Page::Home
        };
    }
    browser.dirty = true;
}

fn edited(
    event: On<bevy::text::TextEditChange>,
    mut inputs: Query<(&Field, &mut EditableText)>,
    mut browser: ResMut<Browser>,
) {
    let Ok((field, mut editable)) = inputs.get_mut(event.event_target()) else {
        return;
    };
    let value = editable.value().to_string();
    if matches!(field, Field::Address | Field::PlayerName) {
        let value: String = value
            .chars()
            .filter(|c| !c.is_control())
            .take(if *field == Field::Address { 64 } else { 32 })
            .collect();
        if *field == Field::Address {
            browser.server_address = value.clone();
        } else {
            browser.server_player = value.clone();
        }
        if editable.value() != value.as_str() {
            editable.editor_mut().set_text(&value);
        }
        return;
    }
    let units: Vec<_> = value.encode_utf16().collect();
    let target = if *field == Field::Name {
        &mut browser.form.name
    } else {
        &mut browser.form.seed
    };
    // A UTF-16 truncation can split a surrogate. The UTF-8 editor displays a
    // replacement glyph, but that projection must not silently change the seed.
    if value == String::from_utf16_lossy(&target.0) {
        return;
    }
    target.set(&units);
    if units.len() > crate::world_browser::TEXT_LIMIT {
        editable
            .editor_mut()
            .set_text(&String::from_utf16_lossy(&target.0));
    }
}
#[expect(clippy::too_many_arguments, reason = "client form adapter resources")]
pub fn refresh(
    mut commands: Commands,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut browser: ResMut<Browser>,
    mut game: ResMut<Session>,
    focus: Res<InputFocus>,
    inputs: Query<(Entity, &Field)>,
    locale: Res<I18n>,
    mut labels: Query<&mut Text, With<ErrorLabel>>,
    mut create: Query<&mut Node, With<CreateButton>>,
    mut hint: Query<&mut Visibility, With<SeedHint>>,
    mut scroll: Query<&mut ScrollPosition>,
    wheel: Res<bevy::input::mouse::AccumulatedMouseScroll>,
    mut buttons: Query<(
        Entity,
        &Action,
        &mut BackgroundColor,
        Has<InteractionDisabled>,
    )>,
) {
    if !matches!(
        game.page,
        Page::Worlds | Page::NewWorld | Page::Properties | Page::WorldOptions | Page::Loading
    ) {
        return;
    }
    for (entity, action, mut color, disabled) in &mut buttons {
        let enabled = match action {
            Action::Server => !browser.busy(),
            Action::Connect => !browser.busy(),
            Action::Play | Action::Properties => {
                !browser.busy()
                    && browser
                        .selected
                        .and_then(|index| browser.entries.get(index))
                        .is_some_and(|entry| entry.error.is_none())
            }
            Action::New => {
                !browser.busy() && browser.entries.len() < crate::world_library::MAX_WORLDS
            }
            Action::Create => !browser.busy() && browser.form.name.valid_name(),
            Action::Apply => browser.form.name.valid_name() && changed(&browser),
            Action::Mode if game.page == Page::Properties => browser
                .properties
                .as_ref()
                .is_some_and(|draft| draft.rules.mode != crate::world_rules::Mode::Cruel),
            _ => continue,
        };
        if enabled && disabled {
            commands.entity(entity).remove::<InteractionDisabled>();
        }
        if !enabled && !disabled {
            commands.entity(entity).insert(InteractionDisabled);
        }
        color.0 = if !enabled {
            Color::srgb_u8(26, 27, 26)
        } else if matches!(
            action,
            Action::Play | Action::Apply | Action::Connect | Action::Create
        ) {
            Color::srgb_u8(50, 150, 35)
        } else {
            Color::srgb_u8(42, 43, 42)
        };
    }
    if keys.just_pressed(KeyCode::Escape) {
        if game.page == Page::Loading {
            browser.cancel_entry();
        } else {
            back(&mut browser, &mut game);
            browser.dirty = true;
        }
        // Returning Worlds -> Home must not also trigger Home's quit handler
        // later in this same frame. Each page consumes the navigation it owns.
        keys.clear_just_pressed(KeyCode::Escape);
    }
    if matches!(game.page, Page::NewWorld | Page::Properties) {
        for mut label in &mut labels {
            label.0 = if !browser.error.is_empty() {
                connection_error(&browser.error, &locale)
            } else if browser.form.name.valid_name() {
                String::new()
            } else {
                locale.text("ui-world-invalid-name")
            };
        }
        for mut node in &mut create {
            node.display = if browser.form.name.valid_name() {
                Display::Flex
            } else {
                Display::None
            };
        }
        let seed_focused = inputs
            .iter()
            .any(|(entity, field)| *field == Field::Seed && focus.get() == Some(entity));
        for mut visible in &mut hint {
            *visible = if browser.form.new_status(seed_focused).blank_seed_visible {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        }
    }
    for mut position in &mut scroll {
        position.y = (position.y - wheel.delta.y * 40.).max(0.);
    }
    // Drop focus before hidden/despawned text fields can keep consuming input.
    if !matches!(game.page, Page::NewWorld | Page::Properties)
        && !browser.connect_open
        && focus.get().is_some_and(|entity| inputs.get(entity).is_ok())
    {
        commands.queue(|world: &mut World| world.resource_mut::<InputFocus>().clear());
    }
}

#[cfg(test)]
mod loading_tests {
    use super::*;
    fn action(app: &mut App, action: Action) {
        let entity = app
            .world_mut()
            .spawn((Button, action))
            .observe(activate)
            .id();
        app.world_mut().trigger(Activate { entity });
    }
    #[test]
    fn frontend_remote_setup_reuses_form_preserves_rejected_draft_and_never_creates_locally() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("client-only");
        let (status_tx, status_rx) = mpsc::sync_channel(16);
        let (requests, proposals) = mpsc::sync_channel(1);
        let mut browser = Browser::new(root.clone(), None);
        browser.form = Settings {
            name: "Shared Realm".into(),
            seed: "42".into(),
            ..Default::default()
        };
        browser.setup = Some(RemoteSetup {
            status: Mutex::new(status_rx),
            requests,
            state: Some(crate::protocol::SetupState::Create),
            submitting: false,
        });
        let draft = browser.form.clone();
        let mut game = Session::from_welcome(&Welcome::menu());
        game.page = Page::NewWorld;
        let mut app = App::new();
        app.insert_resource(browser).insert_resource(game);
        action(&mut app, Action::Options);
        assert_eq!(app.world().resource::<Session>().page, Page::WorldOptions);
        action(&mut app, Action::Back);
        assert_eq!(app.world().resource::<Session>().page, Page::NewWorld);
        action(&mut app, Action::Create);
        lifecycle(app.world_mut());
        assert_eq!(proposals.try_recv().unwrap(), draft);
        assert!(
            app.world()
                .resource::<Browser>()
                .setup
                .as_ref()
                .unwrap()
                .submitting
        );
        status_tx
            .send((crate::protocol::SetupState::Creating, String::new()))
            .unwrap();
        status_tx
            .send((
                crate::protocol::SetupState::Create,
                "ui-server-setup-failed".into(),
            ))
            .unwrap();
        lifecycle(app.world_mut());
        assert_eq!(app.world().resource::<Browser>().form, draft);
        assert_eq!(app.world().resource::<Session>().page, Page::NewWorld);
        assert!(
            !app.world()
                .resource::<Browser>()
                .setup
                .as_ref()
                .unwrap()
                .submitting
        );
        // A Create click followed by Back in the same frame must not leak a
        // local-library request after the remote connection has been canceled.
        action(&mut app, Action::Create);
        action(&mut app, Action::Back);
        assert!(app.world().resource::<Browser>().request.is_none());
        assert!(app.world().resource::<Browser>().setup.is_none());
        assert_eq!(app.world().resource::<Session>().page, Page::Worlds);
        assert!(!root.exists());
        // Model the worker failing between the click and lifecycle dispatch.
        // No Catalog or Client resource exists here: entering local creation
        // would panic before it could touch the protected library directory.
        app.world_mut().resource_mut::<Browser>().request = Some(Request::CreateServer);
        lifecycle(app.world_mut());
        assert_eq!(
            app.world().resource::<Browser>().error,
            "ui-server-setup-disconnected"
        );
        assert!(!root.exists());
    }
    #[test]
    fn frontend_join_server_validates_then_cancel_preserves_the_local_selection() {
        let dir = tempfile::tempdir().unwrap();
        let mut browser = Browser::new(dir.path().join("untouched"), None);
        browser.selected = Some(0);
        browser.entries.push(Entry {
            path: "local-world".into(),
            name: "Local".into(),
            mode: crate::world_rules::Mode::Survival,
            saved: std::time::UNIX_EPOCH,
            bytes: 100,
            players: 1,
            error: None,
        });
        let mut game = Session::from_welcome(&Welcome::menu());
        game.page = Page::Worlds;
        let mut app = App::new();
        app.insert_resource(browser).insert_resource(game);
        action(&mut app, Action::Server);
        assert!(app.world().resource::<Browser>().connect_open);
        app.world_mut().resource_mut::<Browser>().server_address = "invalid".into();
        action(&mut app, Action::Connect);
        assert_eq!(
            app.world().resource::<Browser>().error,
            "ui-server-invalid-address"
        );
        assert!(app.world().resource::<Browser>().request.is_none());
        {
            let mut b = app.world_mut().resource_mut::<Browser>();
            b.server_address = "127.0.0.1:40100".into();
            b.server_player = "  UI Player  ".into();
        }
        action(&mut app, Action::Connect);
        assert!(
            matches!(app.world().resource::<Browser>().request, Some(Request::Connect(_, ref name)) if name == "UI Player")
        );
        action(&mut app, Action::CancelConnect);
        let b = app.world().resource::<Browser>();
        assert!(!b.connect_open);
        assert!(b.request.is_none());
        assert_eq!(b.selected, Some(0));
        assert_eq!(b.entries[0].name, "Local");
        assert!(!b.library.root.exists());
        assert_eq!(app.world().resource::<Session>().page, Page::Worlds);
        action(&mut app, Action::Server);
        action(&mut app, Action::Back);
        assert!(!app.world().resource::<Browser>().connect_open);
    }
    #[test]
    fn frontend_player_options_match_actual_original_visibility_clicks_and_labels() {
        let reference: serde_json::Value = serde_json::from_slice(include_bytes!(
            "../tests/fixtures/world-options-reference.json"
        ))
        .unwrap();
        let locale = I18n::new(Some("en-US"), None).unwrap();
        assert_eq!(reference["cases"].as_array().unwrap().len(), 20);
        for row in reference["cases"].as_array().unwrap() {
            let bits = row["initial"].as_u64().unwrap();
            let mut form = Settings {
                mode: row["mode"].as_u64().unwrap() as u8,
                respawn: bits & 1 != 0,
                mechanics: bits & 2 != 0,
                friendly_fire: bits & 4 != 0,
                ..default()
            };
            let option = match row["action"].as_str().unwrap() {
                "respawn" => Some(PlayerOption::Respawn),
                "mechanics" => Some(PlayerOption::Mechanics),
                "friendly" => Some(PlayerOption::FriendlyFire),
                _ => None,
            };
            if let Some(option) = option {
                assert!(option.toggle(&mut form));
            }
            let actual = u8::from(form.respawn)
                + 2 * u8::from(form.mechanics)
                + 4 * u8::from(form.friendly_fire);
            assert_eq!(actual, row["flags"].as_u64().unwrap() as u8, "{row}");
            for (i, option) in PlayerOption::ALL.into_iter().enumerate() {
                assert_eq!(
                    locale.text(options::value_key(option, &form)),
                    row["labels"][i].as_str().unwrap(),
                    "{row}"
                );
                assert_eq!(
                    option.available(&form),
                    option == PlayerOption::FriendlyFire || row["creative_panel"] == true
                );
            }
            if form.mode != 0 {
                let before = form.clone();
                assert!(!PlayerOption::Respawn.toggle(&mut form));
                assert!(!PlayerOption::Mechanics.toggle(&mut form));
                assert_eq!(form, before);
            }
        }
    }
    #[test]
    fn frontend_selected_row_activates_only_on_its_next_click_and_never_loads_damage() {
        let mut browser = Browser::new(PathBuf::new(), None);
        for name in ["first", "second"] {
            browser.entries.push(Entry {
                path: PathBuf::from(name),
                name: name.into(),
                mode: crate::world_rules::Mode::Survival,
                saved: std::time::UNIX_EPOCH,
                bytes: 1,
                players: 1,
                error: None,
            });
        }
        let mut app = App::new();
        app.insert_resource(browser)
            .insert_resource(Session::from_welcome(&Welcome::menu()));
        action(&mut app, Action::Select(999));
        assert!(app.world().resource::<Browser>().selected.is_none());
        for index in [0, 1] {
            action(&mut app, Action::Select(index));
            let browser = app.world().resource::<Browser>();
            assert_eq!(browser.selected, Some(index));
            assert!(browser.request.is_none());
        }
        action(&mut app, Action::Select(1));
        assert!(
            matches!(app.world_mut().resource_mut::<Browser>().request.take(), Some(Request::Load(p)) if p == std::path::Path::new("second"))
        );
        app.world_mut().resource_mut::<Browser>().entries[1].error = Some("Damaged fixture".into());
        action(&mut app, Action::Select(1));
        let browser = app.world().resource::<Browser>();
        assert!(browser.request.is_none());
        assert_eq!(browser.error, "Damaged fixture");
    }
    #[test]
    fn frontend_options_return_preserves_new_form_and_unsaved_properties_can_be_discarded() {
        for parent in [Page::NewWorld, Page::Properties] {
            let dir = tempfile::tempdir().unwrap();
            let mut browser = Browser::new(dir.path().join("library"), None);
            browser.form = Settings {
                name: "Draft kept".into(),
                seed: "42".into(),
                mode: 0,
                original_version: "2.4".into(),
                ..default()
            };
            let mut original = None;
            if parent == Page::Properties {
                let catalog =
                    crate::catalog::Catalog::load(std::path::Path::new("assets")).unwrap();
                let (core, lease) = browser
                    .library
                    .create(browser.form.clone(), catalog.clone(), 1)
                    .unwrap();
                let path = core.storage.save.clone();
                drop(core);
                drop(lease);
                original = Some((path.clone(), std::fs::read(&path).unwrap()));
                browser.properties = Some(browser.library.properties(&path, &catalog).unwrap());
            }
            let mut expected = browser.form.clone();
            expected.friendly_fire = false;
            let mut game = Session::from_welcome(&Welcome::menu());
            game.page = parent;
            let mut app = App::new();
            app.insert_resource(browser).insert_resource(game);
            action(&mut app, Action::Options);
            assert_eq!(app.world().resource::<Session>().page, Page::WorldOptions);
            action(&mut app, Action::PlayerOption(PlayerOption::FriendlyFire));
            action(&mut app, Action::Back);
            assert_eq!(app.world().resource::<Session>().page, parent);
            assert_eq!(app.world().resource::<Browser>().form, expected);
            if let Some((path, bytes)) = original {
                action(&mut app, Action::Back);
                assert!(app.world().resource::<Browser>().discard_open);
                action(&mut app, Action::KeepEditing);
                assert_eq!(app.world().resource::<Browser>().form, expected);
                action(&mut app, Action::Back);
                action(&mut app, Action::Discard);
                assert_eq!(app.world().resource::<Session>().page, Page::Worlds);
                assert_eq!(std::fs::read(path).unwrap(), bytes);
            } else {
                assert!(!app.world().resource::<Browser>().library.root.exists());
            }
        }
    }
    #[test]
    fn frontend_delete_confirmation_cancels_and_preserves_the_exact_selected_revision() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("broken.server.json");
        std::fs::write(&path, b"damaged save").unwrap();
        let mut browser = Browser::new(dir.path().into(), None);
        browser.entries = browser.library.list().unwrap();
        browser.selected = Some(0);
        let mut app = App::new();
        app.insert_resource(browser)
            .insert_resource(Session::from_welcome(&Welcome::menu()));
        let mut activate_button = |action| {
            let entity = app
                .world_mut()
                .spawn((Button, action))
                .observe(activate)
                .id();
            app.world_mut().trigger(Activate { entity });
        };
        activate_button(Action::Delete);
        assert!(
            app.world()
                .resource::<Browser>()
                .delete_confirmation
                .is_some()
        );
        // Ordinary underlying controls cannot activate through a confirmation.
        let entity = app
            .world_mut()
            .spawn((Button, Action::Play))
            .observe(activate)
            .id();
        app.world_mut().trigger(Activate { entity });
        assert!(app.world().resource::<Browser>().request.is_none());
        for action in [Action::CancelDelete, Action::Delete, Action::ConfirmDelete] {
            let entity = app
                .world_mut()
                .spawn((Button, action))
                .observe(activate)
                .id();
            app.world_mut().trigger(Activate { entity });
            assert!(path.is_file()); // The presentation never deletes files.
            if action == Action::CancelDelete {
                assert!(
                    app.world()
                        .resource::<Browser>()
                        .delete_confirmation
                        .is_none()
                );
                assert!(app.world().resource::<Browser>().request.is_none());
            }
        }
        let browser = app.world().resource::<Browser>();
        assert!(browser.delete_confirmation.is_none());
        let Some(Request::Delete(selected)) = &browser.request else {
            panic!("no confirmed deletion request")
        };
        assert_eq!(selected.path, path);
        assert_eq!(selected.bytes, 12);
        assert!(selected.error.is_some()); // Corrupt saves can still be managed.
    }
    #[test]
    fn frontend_scanning_is_background_read_only_and_errors_do_not_retry_forever() {
        for invalid in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().join("library");
            if invalid {
                std::fs::write(&root, b"not a directory").unwrap();
            }
            let mut world = World::new();
            world.insert_resource(Session::from_welcome(&Welcome::menu()));
            world.resource_mut::<Session>().page = Page::Worlds;
            world.insert_resource(Client::dormant());
            world.insert_resource(
                crate::catalog::Catalog::load(std::path::Path::new("assets")).unwrap(),
            );
            let mut browser = Browser::new(root.clone(), None);
            browser.request = Some(Request::Refresh);
            world.insert_resource(browser);
            lifecycle(&mut world);
            assert!(world.resource::<Browser>().busy());
            assert_eq!(world.resource::<Session>().page, Page::Worlds);
            for _ in 0..1000 {
                lifecycle(&mut world);
                if !world.resource::<Browser>().busy() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            let browser = world.resource::<Browser>();
            assert!(!browser.busy() && browser.request.is_none());
            assert_eq!(!browser.error.is_empty(), invalid);
            assert!(!root.is_dir());
            assert!(!world.resource::<Client>().connected);
        }
    }

    #[test]
    fn loading_retains_only_presentation_intent_and_can_cancel() {
        for presentation in 0..3 {
            let mut game = Session::from_welcome(&Welcome::menu());
            if presentation == 1 {
                game.resume();
            }
            if presentation == 2 {
                game.open_bench(2);
                game.clothing_open = true;
            }
            let expected = (game.playing, game.started, game.page, game.clothing_open);
            let mut browser = Browser::new(PathBuf::new(), None);
            browser.begin_entry(&mut game);
            assert!(!game.playing && game.started && !game.just_entered);
            assert_eq!(game.page, Page::Loading);
            let destination = browser.destination.as_ref().unwrap();
            assert_eq!(
                (
                    destination.playing,
                    destination.started,
                    destination.page,
                    destination.clothing
                ),
                expected
            );
            // A newer authoritative replica arriving under the loading cover
            // must survive cancellation; Destination never stores player data.
            game.health = 0.375;
            game.selected = 3;
            assert!(browser.cancel_entry());
            assert!(!browser.busy() && browser.destination.is_none());
            assert!(matches!(browser.request, Some(Request::Leave)));
            assert!(!browser.cancel_entry());
            assert_eq!((game.health, game.selected), (0.375, 3));
        }
    }
}

#[derive(Component, Default)]
pub struct LoadingBar {
    shown: f32,
}
/// Progress follows actual connection, CPU mesh and GPU readiness, never a timer.
pub fn loading_progress(
    client: Res<Client>,
    ready: Res<crate::world_ready::Bridge>,
    mut bars: Query<(&mut crate::value_bar_ui::Bar, &mut LoadingBar)>,
) {
    if bars.is_empty() {
        return;
    }
    let status = ready.loading_status();
    let value = if !client.connected {
        0.
    } else if status.ready {
        1.
    } else if status.cpu_ready {
        0.6 + 0.2 * (status.gpu_meshes as f32 / status.required_meshes.max(1) as f32).min(1.)
    } else {
        0.2 + 0.4 * (status.total_meshes as f32 / 49.).min(1.)
    };
    for (mut bar, mut progress) in &mut bars {
        progress.shown = progress.shown.max(value);
        bar.value = progress.shown;
    }
}
