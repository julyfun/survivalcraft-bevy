//! Shared presentation for the world library.
use sc_client::{
    Page,
    Session,
    client::{Client, Welcome},
};
use sc_i18n::i18n::{I18n, Localized};
use sc_ui_hud::ui::{frontend, label as text};
use sc_world::world_browser::{PlayerOption, Settings};
use sc_server::world_library::{Entry, Library};
use bevy::{
    input_focus::InputFocus,
    platform::time::Instant,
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
};
#[path = "world_options_ui.rs"]
mod options;
#[path = "player_setup_ui.rs"]
mod player_setup;
#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
#[path = "web_worlds.rs"]
pub mod web;

#[derive(Clone)]
pub enum PlayerTarget {
    EnterLocal(PathBuf),
    EnterServer(SocketAddr),
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    EnterWeb(SocketAddr),
    EditLocal,
    EditServer(SocketAddr, [u8; 16]),
}
#[derive(Clone)]
pub struct PlayerForm {
    pub target: PlayerTarget,
    pub name: String,
    pub female: bool,
    pub skin: String,
    pub skin_open: bool,
    pub delete_open: bool,
}
impl PlayerForm {
    pub fn is_edit(&self) -> bool {
        matches!(
            self.target,
            PlayerTarget::EditLocal | PlayerTarget::EditServer(..)
        )
    }
    fn new(target: PlayerTarget, name: Option<&str>, female: bool, skin: Option<&str>) -> Self {
        let name = name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| sc_core::player_profile::default_name(female))
            .to_string();
        let skin = sc_core::player_profile::normalize_skin(skin.unwrap_or(""), female).to_string();
        Self {
            target,
            name,
            female,
            skin,
            skin_open: false,
            delete_open: false,
        }
    }
    fn toggle_sex(&mut self) {
        let old_default = sc_core::player_profile::default_name(self.female);
        self.female = !self.female;
        if self.name.trim().is_empty() || self.name.trim() == old_default {
            self.name = sc_core::player_profile::default_name(self.female).into();
        }
        self.skin = sc_core::player_profile::default_skin(self.female).into();
    }
}

pub enum Request {
    Connect(SocketAddr, String, bool, String),
    ConnectNew(SocketAddr, String, bool, String),
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    ConnectWeb(SocketAddr, String),
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    ResumeWeb(SocketAddr, Option<String>),
    Refresh,
    Create,
    CreateServer,
    Load(PathBuf, Option<(String, bool, String)>),
    Leave,
    QuitToHome,
    Properties(PathBuf),
    Apply(
        Box<sc_server::world_library::Draft>,
        sc_world::world_rules::Rules,
        Option<String>,
    ),
    ApplyPlayer(
        Box<sc_server::world_library::Draft>,
        sc_sim::authority::edit::PlayerEdit,
    ),
    Delete(Entry),
}
impl Request {
    fn busy_key(&self) -> &'static str {
        match self {
            Self::Refresh => "ui-world-scanning",
            Self::Properties(_) => "ui-busy-loading-properties",
            Self::Apply(_, _, _) | Self::Leave | Self::QuitToHome => "ui-busy-saving-world",
            Self::ApplyPlayer(_, edit) => match edit {
                sc_sim::authority::edit::PlayerEdit::Delete => "ui-busy-deleting-player",
                sc_sim::authority::edit::PlayerEdit::Update { .. }
                | sc_sim::authority::edit::PlayerEdit::Rename(_, _) => "ui-busy-saving-player",
            },
            Self::Delete(_) => "ui-busy-deleting-world",
            Self::Create => "ui-busy-creating-world",
            Self::Load(_, _) => "ui-busy-loading-world",
            Self::Connect(..) | Self::ConnectNew(..) | Self::CreateServer => "ui-server-connecting",
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            Self::ConnectWeb(..) | Self::ResumeWeb(..) => "ui-server-connecting",
        }
    }
}
enum Job {
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    WebWorld(u32),
    World(Box<(Client, Welcome)>),
    CreatedLocal(PathBuf),
    Listed(Result<(Vec<Entry>, String), String>),
    Properties(sc_server::world_library::Draft),
    Closed,
    ClosedToHome,
}
type JobResult = Result<Job, String>;
/// Only presentation intent survives loading. Player state continues to arrive
/// from the authoritative transport while the cover is up.
struct Destination {
    scene_ready: bool,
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
    status: Mutex<Receiver<(sc_world::protocol::SetupState, String)>>,
    requests: mpsc::SyncSender<(Settings, String, Option<String>)>,
    state: Option<sc_world::protocol::SetupState>,
    submitting: bool,
}
#[derive(Resource)]
pub struct Browser {
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    storage: web::Storage,
    setup: Option<RemoteSetup>,
    server_create: Option<SocketAddr>,
    pub player_setup: Option<PlayerForm>,
    server_address: String,
    server_player: String,
    server_password: String,
    server_password_open: bool,
    pub(crate) join_password: String,
    join_password_prompt: Option<SocketAddr>,
    server_properties: Option<(SocketAddr, sc_server::server_management::WorldInfo)>,
    server_delete: Option<ServerDelete>,
    pub request: Option<Request>,
    pub library: Library,
    pub entries: Vec<Entry>,
    pub selected: Option<usize>,
    pub form: Settings,
    pub error: String,
    pub mode_open: bool,
    pub properties: Option<sc_server::world_library::Draft>,
    pub discard_open: bool,
    pub delete_confirmation: Option<Entry>,
    options_parent: Option<Page>,
    pub(crate) options_description: Option<&'static str>,
    worker: Option<Worker>,
    worker_label: Option<&'static str>,
    entering: Option<Instant>,
    destination: Option<Destination>,
    random: sc_core::noise::Random,
    bind: Option<SocketAddr>,
    started: Instant,
    drawn: Option<Page>,
    dirty: bool,
}
impl Browser {
    pub fn new(root: PathBuf, bind: Option<SocketAddr>) -> Self {
        Self {
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            storage: web::Storage::default(),
            setup: None,
            server_create: None,
            player_setup: None,
            server_address: "127.0.0.1:40100".into(),
            server_player: if cfg!(target_os = "macos") {
                "MacPlayer"
            } else {
                "WinPlayer"
            }
            .into(),
            server_password: String::new(),
            server_password_open: false,
            join_password: String::new(),
            join_password_prompt: None,
            server_properties: None,
            server_delete: None,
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
            worker_label: None,
            entering: None,
            destination: None,
            random: sc_core::noise::Random::new(9217),
            bind,
            started: Instant::now(),
            drawn: None,
            dirty: true,
        }
    }
    pub fn open(&mut self, game: &mut Session) {
        self.error.clear();
        frontend::navigate(game, Page::Worlds);
        #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
        self.storage.directory(false);
        #[cfg(not(all(target_arch = "wasm32", feature = "web-preview")))]
        {
            self.request = Some(Request::Refresh);
        }
    }
    fn directory_ready(&self) -> bool {
        #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
        return self.storage.ready;
        #[cfg(not(all(target_arch = "wasm32", feature = "web-preview")))]
        true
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
    fn open_player_setup(&mut self, game: &mut Session, form: PlayerForm) {
        game.player_female = form.female;
        game.player_skin.clone_from(&form.skin);
        self.player_setup = Some(form);
        self.error.clear();
        self.dirty = true;
        frontend::navigate_quietly(game, Page::PlayerSetup);
    }
    fn open_server_create(&mut self, game: &mut Session, address: SocketAddr) {
        let mut form = Settings::default();
        form.enter_new(false, &mut self.random);
        self.form = form;
        self.server_create = Some(address);
        self.server_address = address.to_string();
        self.server_password.clear();
        self.join_password.clear();
        self.mode_open = false;
        self.error.clear();
        self.dirty = true;
        frontend::navigate_quietly(game, Page::NewWorld);
    }
    pub(crate) fn is_creating_server(&self, address: SocketAddr) -> bool {
        self.server_create == Some(address)
    }
    pub(crate) fn finish_server_create(
        &mut self,
        game: &mut Session,
        address: SocketAddr,
        saved_name: Option<&str>,
    ) {
        self.server_create = None;
        self.server_password.clear();
        self.join_password.clear();
        self.mode_open = false;
        #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
        let form = PlayerForm::new(PlayerTarget::EnterWeb(address), saved_name, false, None);
        #[cfg(not(all(target_arch = "wasm32", feature = "web-preview")))]
        let form = PlayerForm::new(PlayerTarget::EnterServer(address), saved_name, false, None);
        self.open_player_setup(game, form);
    }
    fn is_server_new_world(&self) -> bool {
        self.setup.is_some() || self.server_create.is_some()
    }
    pub(crate) fn is_web_local_world(&self) -> bool {
        cfg!(all(target_arch = "wasm32", feature = "web-preview"))
            && !self.is_server_new_world()
            && self.server_properties.is_none()
    }
    fn original_join_access(&self) -> Option<sc_world::server_management::JoinAccess> {
        self.server_properties
            .as_ref()
            .map(|(_, world)| world.rules.join_access)
            .or_else(|| self.properties.as_ref().map(|draft| draft.rules.join_access))
    }
    fn has_join_password_edit(&self) -> bool {
        !self.join_password.is_empty()
            && self.form.join_access == sc_world::server_management::JoinAccess::PasswordRequired
    }
    fn validate_join_password_for_save(&self) -> Result<(), String> {
        use sc_world::server_management::{JoinAccess, valid_password};
        if self.form.join_access != JoinAccess::PasswordRequired {
            return Ok(());
        }
        if self.join_password.is_empty() {
            if self.original_join_access() == Some(JoinAccess::PasswordRequired) {
                return Ok(());
            }
            return Err("ui-server-join-password-required".into());
        }
        if !valid_password(&self.join_password) {
            return Err("ui-server-join-password-length".into());
        }
        Ok(())
    }
    fn take_join_password_for_save(&mut self) -> Result<Option<String>, String> {
        self.validate_join_password_for_save()?;
        if !self.has_join_password_edit() {
            self.join_password.clear();
            return Ok(None);
        }
        Ok(Some(std::mem::take(&mut self.join_password)))
    }
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    pub fn prompt_web_name(&mut self, game: &mut Session, address: SocketAddr, name: Option<&str>) {
        self.open_player_setup(
            game,
            PlayerForm::new(PlayerTarget::EnterWeb(address), name, false, None),
        );
    }
    pub fn field_value(&self, field: Field) -> String {
        match field {
            Field::Address => self.server_address.clone(),
            Field::PlayerName => self
                .player_setup
                .as_ref()
                .map_or_else(|| self.server_player.clone(), |f| f.name.clone()),
            Field::Password => self.server_password.clone(),
            Field::JoinPassword => self.join_password.clone(),
            Field::Name => String::from_utf16_lossy(&self.form.name.0),
            Field::Seed => String::from_utf16_lossy(&self.form.seed.0),
        }
    }
    fn cancel_connection(&mut self) {
        if self.worker.as_ref().is_some_and(|w| w.cancel.is_some()) {
            self.worker = None;
        }
        if matches!(self.request, Some(Request::Connect(..) | Request::ConnectNew(..))) {
            self.request = None;
        }
        if self.setup.is_some() {
            self.request = None;
        }
        self.setup = None;
        self.server_create = None;
        self.server_password.clear();
        self.join_password.clear();
        self.join_password_prompt = None;
        self.mode_open = false;
        self.options_parent = None;
        self.options_description = None;
        self.player_setup = None;
        self.error.clear();
        self.dirty = true;
    }
    pub fn setup_state(&self) -> Option<sc_world::protocol::SetupState> {
        self.setup.as_ref().and_then(|s| s.state)
    }
    pub fn setup_bridge(&mut self) -> sc_server::server_connection::SetupChannel {
        let (status, receiver) = mpsc::sync_channel(16);
        let (requests, proposals) = mpsc::sync_channel(1);
        self.setup = Some(RemoteSetup {
            status: Mutex::new(receiver),
            requests,
            state: None,
            submitting: false,
        });
        sc_server::server_connection::SetupChannel {
            status,
            requests: proposals,
        }
    }
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    fn can_edit_mode(&self) -> bool {
        self.server_properties
            .as_ref()
            .map(|(_, world)| &world.rules)
            .or_else(|| self.properties.as_ref().map(|draft| &draft.rules))
            .is_some_and(|rules| rules.mode != sc_world::world_rules::Mode::Cruel)
    }

    pub fn end_server_properties(&mut self) {
        self.server_properties = None;
        self.server_delete = None;
        self.player_setup = None;
        self.server_password.clear();
        self.join_password.clear();
        self.dirty = true;
        self.server_password_open = false;
    }

    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    pub fn finish_web_setup(&mut self) {
        self.setup = None;
        self.server_password.clear();
        self.dirty = true;
    }
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    pub fn has_remote_setup(&self) -> bool {
        self.setup.is_some()
    }
    pub fn busy(&self) -> bool {
        #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
        if self.storage.pending {
            return true;
        }
        self.setup.as_ref().is_some_and(|setup| setup.submitting)
            || (self.worker.is_some()
                && !self.setup.as_ref().is_some_and(|s| {
                    s.state == Some(sc_world::protocol::SetupState::Create) && !s.submitting
                }))
            || self.entering.is_some()
    }
    pub fn busy_key(&self) -> Option<&'static str> {
        if self.setup.as_ref().is_some_and(|setup| setup.submitting) {
            Some("ui-server-setup-creating")
        } else if self.busy() {
            self.worker_label.or(Some("ui-world-loading"))
        } else {
            None
        }
    }
    pub fn begin_entry(&mut self, game: &mut Session) {
        self.destination = Some(Destination {
            scene_ready: false,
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
    fn entry_ready(&mut self, ready: bool) -> bool {
        let ready = ready
            && self
                .entering
                .is_some_and(|entered| entered.elapsed().as_secs_f32() >= 1.);
        // The render bridge can invalidate its acknowledgement as soon as the
        // fade changes the page. Keep the verified view through that handoff.
        self.destination.as_mut().map_or(ready, |destination| {
            destination.scene_ready |= ready;
            destination.scene_ready
        })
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
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub struct MenuScroll(Page);
#[derive(Component)]
pub struct BusyDialog;
#[derive(Component)]
pub struct BusyLabel;
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum MenuDialog {
    Mode(Page),
    Skin(bool),
    JoinPassword,
    ServerPassword,
    PlayerDelete,
    ServerDelete(ServerDelete),
    WorldDelete,
    Discard,
}
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    Directory,
    Back,
    CloseDialog,
    New,
    Select(usize),
    SelectServer(SocketAddr),
    PlayServer,
    ServerProperties,
    ManageServers,
    AddServer,
    RemoveServer,
    RefreshServers,
    EditPlayer,
    PlayerSex,
    PlayerSkinOpen,
    PlayerSkinChoose(usize),
    PlayerPlay,
    PlayerApply,
    PlayerDelete,
    ConfirmServerEdit,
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
    CycleJoinAccess,
    ConfirmJoinPassword,
}
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Address,
    PlayerName,
    Password,
    JoinPassword,
    Name,
    Seed,
}
#[derive(Component)]
pub struct ErrorLabel;
#[derive(Component)]
pub struct PlayerErrorLabel;
#[derive(Component)]
pub struct PreviewImage;
#[derive(Component)]
pub struct SkinPreviewImage(pub usize);
#[derive(Component)]
pub struct SeedHint;
#[derive(Component)]
pub struct ReadOnlySeed;
#[derive(Component)]
pub struct CreateButton;
#[derive(Component)]
struct PasswordMask(Field);
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ServerDelete {
    Character,
    World,
}

/// The worker owns the Client and file lease. The UI only receives a fully
/// handshaken transport; no mutable Core is exposed to presentation code.
pub fn on_menu_action(
    event: On<sc_client::bridge::WorldMenuActionEvent>,
    mut game: ResMut<Session>,
    mut browser: ResMut<Browser>,
) {
    match event.0 {
        sc_client::bridge::WorldMenuRequest::Open => browser.open(&mut game),
        sc_client::bridge::WorldMenuRequest::Refresh => browser.request = Some(Request::Refresh),
        sc_client::bridge::WorldMenuRequest::QuitToHome => {
            browser.request = Some(Request::QuitToHome);
        }
    }
}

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
            let promoted = setup.state == Some(sc_world::protocol::SetupState::Waiting)
                && state == sc_world::protocol::SetupState::Create;
            setup.state = Some(state);
            setup.submitting = state == sc_world::protocol::SetupState::Creating;
            browser.player_setup = None;
            browser.error = error;
            browser.dirty = true;
            let mut game = world.resource_mut::<Session>();
            if state == sc_world::protocol::SetupState::Create {
                if first || promoted {
                    let mut form = Settings::default();
                    form.enter_new(false, &mut browser.random);
                    browser.form = form;
                }
                game.page = Page::NewWorld;
            } else {
                browser.mode_open = false;
                game.page = Page::Multiplayer;
            }
        });
    }
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    let result = web::poll(world);
    #[cfg(not(all(target_arch = "wasm32", feature = "web-preview")))]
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
            browser.worker_label = None;
        }
        received
    };
    if let Some(result) = result {
        world.resource_mut::<Browser>().worker_label = None;
        match result {
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            Ok(Job::WebWorld(transport)) => {
                world.resource_scope(|world, mut online: Mut<crate::web_multiplayer::Online>| {
                    online.start_local(transport, &mut world.resource_mut::<Session>());
                });
            }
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
                world.resource_mut::<Browser>().player_setup = None;
                world.resource_mut::<Browser>().setup = None;
                let (client, welcome) = *connection;
                if let Some(hooks) = world.get_resource::<sc_client::bridge::WorldSessionHooks>().copied() {
                (hooks.enter)(world, client, welcome);
            }
                world.resource_scope(|world, mut browser: Mut<Browser>| {
                    let mut game = world.resource_mut::<Session>();
                    game.resume();
                    browser.begin_entry(&mut game);
                });
            }
            Ok(Job::CreatedLocal(path)) => {
                world.resource_scope(|world, mut browser: Mut<Browser>| {
                    let mut game = world.resource_mut::<Session>();
                    let form = PlayerForm::new(PlayerTarget::EnterLocal(path), None, false, None);
                    browser.open_player_setup(&mut game, form);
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
                    join_access: rules.join_access,
                    ..Default::default()
                };
                browser.properties = Some(draft);
                browser.join_password.clear();
                browser.mode_open = false;
                browser.discard_open = false;
                browser.delete_confirmation = None;
                browser.dirty = true;
                frontend::navigate_quietly(&mut world.resource_mut::<Session>(), Page::Properties);
            }
            Ok(Job::Closed) => {
                frontend::fade_to(&mut world.resource_mut::<Session>(), Page::Worlds);
                let mut browser = world.resource_mut::<Browser>();
                browser.request = Some(Request::Refresh);
                browser.dirty = true;
                browser.properties = None;
                browser.player_setup = None;
                browser.delete_confirmation = None;
            }
            Ok(Job::ClosedToHome) => {
                frontend::fade_to(&mut world.resource_mut::<Session>(), Page::Home);
                let mut browser = world.resource_mut::<Browser>();
                browser.selected = None;
                browser.properties = None;
                browser.player_setup = None;
                browser.dirty = true;
            }
            Err(error) => {
                let remote = world.resource::<Browser>().setup.is_some();
                let retry_address = if remote && error == "Invalid resume credential" {
                    sc_server::server_connection::address(&world.resource::<Browser>().server_address)
                        .ok()
                } else {
                    None
                };
                if let Some(address) = retry_address {
                    if let Some(mut directory) =
                        world.get_resource_mut::<crate::server_directory::Directory>()
                    {
                        directory.online.remove(&address);
                        directory.refresh();
                        frontend::fade_to(&mut world.resource_mut::<Session>(), Page::Multiplayer);
                        let mut browser = world.resource_mut::<Browser>();
                        browser.setup = None;
                        browser.player_setup = None;
                        browser.server_password.clear();
                        browser.error = error;
                        browser.dirty = true;
                    } else {
                        world.resource_scope(|world, mut browser: Mut<Browser>| {
                            browser.setup = None;
                            browser.server_password.clear();
                            let name = (browser.server_player != "Player")
                                .then_some(browser.server_player.as_str())
                                .map(str::to_owned);
                            let form = PlayerForm::new(
                                PlayerTarget::EnterServer(address),
                                name.as_deref(),
                                false,
                                None,
                            );
                            browser.open_player_setup(&mut world.resource_mut::<Session>(), form);
                            browser.error = error;
                        });
                    }
                } else {
                    frontend::fade_to(
                        &mut world.resource_mut::<Session>(),
                        if remote {
                            Page::Multiplayer
                        } else {
                            Page::Worlds
                        },
                    );
                    let mut browser = world.resource_mut::<Browser>();
                    browser.setup = None;
                    browser.player_setup = None;
                    browser.server_password.clear();
                    browser.join_password.clear();
                    if remote
                        && (error == "ui-server-join-password-required"
                            || error == "ui-server-join-password-invalid")
                        && let Ok(address) = browser.server_address.parse::<SocketAddr>()
                    {
                        browser.join_password_prompt = Some(address);
                    }
                    browser.error = error;
                    if !cfg!(target_arch = "wasm32") && !remote {
                        browser.request = Some(Request::Refresh);
                    }
                    browser.dirty = true;
                }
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
                .resource::<sc_render::world_ready::Bridge>()
                .status()
                .ready;
            if world.resource_mut::<Browser>().entry_ready(ready) {
                let mut browser = world.resource_mut::<Browser>();
                let Some(destination) = browser.destination.take() else {
                    browser.entering = None;
                    browser.error = "World entry destination is missing".into();
                    browser.request = Some(Request::Leave);
                    browser.dirty = true;
                    return;
                };
                let mut game = world.resource_mut::<Session>();
                if !frontend::fade_to(&mut game, destination.page) {
                    world.resource_mut::<Browser>().destination = Some(destination);
                    return;
                }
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
                world.resource_mut::<Browser>().entering = None;
            }
        }
    }
    let request = world.resource_mut::<Browser>().request.take();
    let Some(request) = request else { return };
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    if matches!(request, Request::ResumeWeb(..) | Request::ConnectWeb(..)) {
        let address = match &request {
            Request::ResumeWeb(address, _) | Request::ConnectWeb(address, _) => *address,
            _ => unreachable!(),
        };
        let Some(route) = world
            .resource::<crate::server_directory::Directory>()
            .web_route(address)
        else {
            let mut browser = world.resource_mut::<Browser>();
            browser.error = "ui-server-not-registered".into();
            browser.mark_dirty();
            return;
        };
        match request {
            Request::ResumeWeb(address, name) => {
                world.resource_scope(|world, mut online: Mut<crate::web_multiplayer::Online>| {
                    world.resource_scope(|world, mut browser: Mut<Browser>| {
                        online.join(
                            address,
                            route,
                            name,
                            &mut browser,
                            &mut world.resource_mut::<Session>(),
                        );
                    });
                });
            }
            Request::ConnectWeb(address, name) => {
                let setup = world.resource_mut::<Browser>().setup_bridge();
                world.resource_scope(|world, mut online: Mut<crate::web_multiplayer::Online>| {
                    online.join_new(
                        address,
                        route,
                        name,
                        setup,
                        &mut world.resource_mut::<Session>(),
                    );
                });
            }
            _ => unreachable!(),
        }
        return;
    }
    if matches!(request, Request::CreateServer) {
        let mut browser = world.resource_mut::<Browser>();
        let settings = browser.form.clone();
        if browser.setup.is_none() {
            browser.error = "ui-server-setup-disconnected".into();
            browser.dirty = true;
            return;
        }
        let password = std::mem::take(&mut browser.server_password);
        if !sc_world::server_management::valid_password(&password) {
            browser.error = "ui-server-password-length".into();
            browser.dirty = true;
            return;
        }
        let join_password = match browser.take_join_password_for_save() {
            Ok(join_password) => join_password,
            Err(error) => {
                browser.error = error;
                browser.dirty = true;
                return;
            }
        };
        if let Some(setup) = browser.setup.as_mut() {
            if setup.state == Some(sc_world::protocol::SetupState::Create) && !setup.submitting {
                match setup.requests.try_send((settings, password, join_password)) {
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
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    if matches!(request, Request::QuitToHome) {
        world
            .resource_mut::<crate::web_multiplayer::Online>()
            .leave();
        return;
    }
    if world.resource::<Browser>().busy() {
        return;
    }
    if matches!(request, Request::Load(..))
        && !frontend::fade_to(&mut world.resource_mut::<Session>(), Page::Loading)
    {
        world.resource_mut::<Browser>().request = Some(request);
        return;
    }
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    web::run(world, request);
    #[cfg(not(all(target_arch = "wasm32", feature = "web-preview")))]
    run_desktop(world, request);
}

#[cfg(not(all(target_arch = "wasm32", feature = "web-preview")))]
fn run_desktop(world: &mut World, request: Request) {
    if let Request::Connect(address, name, female, skin)
    | Request::ConnectNew(address, name, female, skin) = &request
    {
        let (address, name, female, skin) = (*address, name.clone(), *female, skin.clone());
        let use_token = matches!(request, Request::Connect(..));
        let root = &world.resource::<Browser>().library.root;
        let credential = world
            .get_resource::<crate::server_directory::Directory>()
            .map(|directory| directory.credentials_path(root, address))
            .unwrap_or_else(|| sc_server::server_connection::server_credentials(root, address));
        let legacy = sc_server::server_connection::credentials(root, address, &name);
        let join_password = {
            let mut browser = world.resource_mut::<Browser>();
            let value = std::mem::take(&mut browser.join_password);
            (!value.is_empty()).then_some(value)
        };
        let update_name = use_token
            && world
                .get_resource::<crate::server_directory::Directory>()
                .and_then(|directory| directory.player_name(address))
                .is_some_and(|saved| saved == name);
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        let bridge = world.resource_mut::<Browser>().setup_bridge();
        let thread = std::thread::Builder::new()
            .name("Join server".into())
            .spawn(move || {
                let token_file = if credential.exists() {
                    &credential
                } else {
                    &legacy
                };
                let token = if use_token || !credential.exists() {
                    sc_server::server_connection::read_token(token_file)
                } else {
                    Ok(None)
                };
                let result = token
                    .as_ref()
                    .map_err(Clone::clone)
                    .and_then(|token| {
                        Client::remote_with_join_password(
                            address,
                            (name, update_name, female, skin),
                            &credential,
                            token.clone(),
                            join_password,
                            Some(&worker_cancel),
                            Some(&bridge),
                        )
                    })
                    .map(|c| Job::World(Box::new(c)));
                if result
                    .as_ref()
                    .err()
                    .is_some_and(|error| error == "Invalid resume credential")
                    && let Ok(Some(rejected)) = token
                    && sc_server::server_connection::read_token(token_file)
                        .ok()
                        .flatten()
                        .as_ref()
                        == Some(&rejected)
                {
                    let _ = std::fs::remove_file(token_file);
                }
                let _ = tx.send(result);
            });
        let label = "ui-server-connecting";
        let mut browser = world.resource_mut::<Browser>();
        match thread {
            Ok(thread) => {
                browser.worker_label = Some(label);
                browser.worker = Some(Worker {
                    cancel: Some(cancel),
                    receiver: Mutex::new(rx),
                    thread: Some(thread),
                })
            }
            Err(e) => {
                browser.setup = None;
                browser.worker_label = None;
                browser.error = e.to_string();
            }
        }
        browser.dirty = true;
        return;
    }
    let scanning = matches!(request, Request::Refresh);
    let quit_to_home = matches!(request, Request::QuitToHome);
    let label = request.busy_key();
    let catalog = world.resource::<sc_world::catalog::Catalog>().clone();
    let create_join_password = if matches!(request, Request::Create) {
        match world
            .resource_mut::<Browser>()
            .take_join_password_for_save()
        {
            Ok(password) => password,
            Err(error) => {
                let mut browser = world.resource_mut::<Browser>();
                browser.error = error;
                browser.dirty = true;
                return;
            }
        }
    } else {
        None
    };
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
        if let Some(hooks) = world.get_resource::<sc_client::bridge::WorldSessionHooks>().copied() {
        (hooks.clear)(world);
    }
        Some(client)
    } else {
        if world.resource::<Client>().connected {
            return;
        }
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
                let (core, lease, profile) = match request {
                    Request::Refresh => {
                        let warnings = sc_server::world_delete::recover(&library.root).join("\n");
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
                    Request::Apply(draft, rules, join_password) => {
                        library.apply_properties(&draft, rules, join_password.as_deref(), &catalog)?;
                        return Ok(Job::Closed);
                    }
                    Request::ApplyPlayer(draft, edit) => {
                        let deleted = matches!(edit, sc_sim::authority::edit::PlayerEdit::Delete);
                        library.apply_player(&draft, edit, &catalog)?;
                        return if deleted {
                            Ok(Job::Closed)
                        } else {
                            library.properties(draft.path(), &catalog).map(Job::Properties)
                        };
                    }
                    Request::Create => {
                        let (core, _lease) = library.create(
                            settings,
                            create_join_password.as_deref(),
                            catalog,
                            elapsed,
                        )?;
                        return Ok(Job::CreatedLocal(core.storage.save));
                    }
                    Request::Load(path, profile) => {
                        let (core, lease) = library.load(&path, catalog)?;
                        (core, lease, profile)
                    }
                    _ => return Err("Invalid world lifecycle request".into()),
                };
                #[cfg(not(target_arch = "wasm32"))]
                let bind = bind.or_else(|| {
                    (core.join_policy().access()
                        != sc_world::server_management::JoinAccess::NotAllowed)
                        .then(|| std::net::SocketAddr::from(([0, 0, 0, 0], 0)))
                });
                Client::local_locked_with_profile(core, bind, lease, profile)
                    .map(|connection| Job::World(Box::new(connection)))
            })();
            let _ = tx.send(result);
        });
    match job {
        Ok(thread) => {
            let mut browser = world.resource_mut::<Browser>();
            browser.dirty = true;
            browser.worker_label = Some(label);
            browser.worker = Some(Worker {
                cancel: None,
                receiver: Mutex::new(rx),
                thread: Some(thread),
            })
        }
        Err(error) => {
            let mut browser = world.resource_mut::<Browser>();
            browser.worker_label = None;
            browser.error = error.to_string();
            world.resource_mut::<Session>().page = Page::Worlds;
        }
    }
}
fn localized(key: &'static str, size: f32) -> impl Bundle {
    (text("", size), Localized(key))
}

fn mode_description(locale: &I18n, mode: u8) -> impl Bundle {
    let description = locale.mode_description(sc_world::world_rules::Mode::ALL[mode as usize]);
    (
        sc_ui_hud::ui::text(sc_ui_hud::ui::widen_word_spaces(description, locale), 20.),
        TextColor(Color::srgb_u8(185, 185, 185)),
        Pickable::IGNORE,
    )
}
fn button(p: &mut ChildSpawnerCommands, key: &'static str, width: f32, action: Action) {
    let style = match action {
        Action::Play | Action::PlayServer | Action::Create | Action::Apply => {
            frontend::ButtonStyle::Green
        }
        _ => frontend::ButtonStyle::Neutral,
    };
    let mut entity = p.spawn((Button, action, frontend::button(width, 48., style)));
    if action == Action::Create {
        entity.insert(CreateButton);
    }
    entity
        .with_children(|p| frontend::label(p, key, 21.))
        .observe(activate);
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
        inline_password_input(p, key, field, value, 400., true);
    });
}
fn inline_password_input(
    p: &mut ChildSpawnerCommands,
    key: &'static str,
    field: Field,
    value: &str,
    width: f32,
    enabled: bool,
) {
    let masked = matches!(field, Field::Password | Field::JoinPassword);
    let mask_char = if field == Field::JoinPassword { "*" } else { "•" };
    p.spawn(Node {
        width: Val::Px(width),
        height: Val::Px(if enabled { 60. } else { 50. }),
        position_type: PositionType::Relative,
        align_items: AlignItems::Center,
        ..default()
    })
    .with_children(|p| {
        if !enabled {
            p.spawn((
                Node {
                    width: Val::Px(width),
                    height: Val::Px(50.),
                    padding: UiRect::horizontal(Val::Px(10.)),
                    border: UiRect::all(Val::Px(2.)),
                    ..default()
                },
                BackgroundColor(Color::srgb_u8(20, 21, 20)),
                BorderColor::all(Color::srgb_u8(62, 64, 62)),
            ));
            return;
        }
        let mut input = p.spawn((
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
            TextColor(if masked { Color::NONE } else { Color::WHITE }),
            Node {
                width: Val::Px(width),
                height: Val::Px(50.),
                padding: UiRect::horizontal(Val::Px(10.)),
                border: UiRect::all(Val::Px(2.)),
                ..default()
            },
            BackgroundColor(Color::srgb_u8(28, 29, 28)),
            BorderColor::all(Color::srgb_u8(100, 104, 100)),
        ));
        input.observe(edited);
        #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
        input.observe(sc_ui_hud::web_touch::edit_text(key, masked));
        #[cfg(not(all(target_arch = "wasm32", feature = "web-preview")))]
        let _ = key;
        if masked {
            p.spawn((
                PasswordMask(field),
                text(&mask_char.repeat(value.chars().count()), 24.),
                Node {
                    position_type: PositionType::Absolute,
                    left: px(12.),
                    top: px(10.),
                    max_width: px(width - 20.),
                    overflow: Overflow::clip(),
                    ..default()
                },
            ));
        }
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
}
fn sidebar_title(page: Page, browser: &Browser, locale: &I18n) -> String {
    match page {
        Page::Worlds if browser.setup_state().is_some() => locale.text(
            if browser.setup_state() == Some(sc_world::protocol::SetupState::Creating) {
                "ui-server-setup-creating"
            } else {
                "ui-server-setup-waiting"
            },
        ),
        Page::Worlds if browser.entries.is_empty() => locale.text("ui-world-none"),
        Page::Worlds => {
            let mut args = fluent_bundle::FluentArgs::new();
            args.set("count", browser.entries.len());
            args.set(
                "size",
                sc_world::world_browser::format_size(
                    browser.entries.iter().map(|entry| entry.bytes).sum(),
                    2,
                ),
            );
            locale.format("ui-world-summary", Some(&args))
        }
        Page::NewWorld if browser.is_server_new_world() => locale.text("ui-server-setup-title"),
        Page::NewWorld => locale.text("ui-world-new-title"),
        Page::Properties => locale.text("ui-world-properties-title"),
        Page::WorldOptions => locale.text("ui-world-options-title"),
        Page::PlayerSetup => locale.text(
            if browser
                .player_setup
                .as_ref()
                .is_some_and(PlayerForm::is_edit)
            {
                "ui-player-edit"
            } else {
                "ui-player-setup"
            },
        ),
        Page::Multiplayer => locale.text("ui-menu-multiplayer"),
        Page::ManageServers => locale.text("ui-server-manage"),
        _ => locale.text("ui-world-loading"),
    }
}

fn world_details(entry: &Entry, locale: &I18n) -> String {
    if entry.error.is_some() {
        return locale.text("ui-world-damaged");
    }
    let mut args = fluent_bundle::FluentArgs::new();
    args.set("mode", locale.mode_name(entry.mode));
    args.set("players", entry.players.max(1));
    args.set("size", sc_world::world_browser::format_size(entry.bytes, 3));
    let saved: chrono::DateTime<chrono::Local> = entry.saved.into();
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
}

fn world_row(
    p: &mut ChildSpawnerCommands,
    assets: &AssetServer,
    action: Action,
    selected: bool,
    name: &str,
    details: &str,
    detail_color: Color,
) {
    p.spawn((
        Button,
        action,
        Node {
            width: percent(100.),
            height: px(56.),
            flex_shrink: 0.,
            padding: UiRect::horizontal(px(15.)),
            align_items: AlignItems::Center,
            column_gap: px(10.),
            ..default()
        },
        BackgroundColor(if selected {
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
                width: px(56.),
                height: px(56.),
                flex_shrink: 0.,
                ..default()
            },
            Pickable::IGNORE,
        ));
        p.spawn(Node {
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::Center,
            flex_grow: 1.,
            min_width: px(0.),
            ..default()
        })
        .with_children(|p| {
            p.spawn(text(name, 24.));
            p.spawn((text(details, 18.), TextColor(detail_color)));
        });
    })
    .observe(activate);
}

fn server_list(
    p: &mut ChildSpawnerCommands,
    directory: &crate::server_directory::Directory,
    browser: &Browser,
    locale: &I18n,
    assets: &AssetServer,
    scroll: (MenuScroll, ScrollPosition),
) {
    let managing = scroll.0 == MenuScroll(Page::ManageServers);
    if managing {
        field(
            p,
            "ui-server-address",
            Field::Address,
            &browser.server_address,
        );
    }
    p.spawn(frontend::list_panel())
        .insert(scroll)
        .with_children(|p| {
        if !managing && !directory.has_any_world() {
            p.spawn(localized(
                if directory.scanning() {
                    "ui-server-discovering"
                } else {
                    "ui-server-list-empty"
                },
                24.,
            ));
        }
        let join_password_suffix = |access| {
            if access == sc_world::server_management::JoinAccess::PasswordRequired {
                format!(" | {}", locale.text("ui-option-join-password-required"))
            } else {
                String::new()
            }
        };
        let version_label = |version: u32| {
            let mut args = fluent_bundle::FluentArgs::new();
            args.set("version", version);
            locale.format("ui-server-version", Some(&args))
        };
        let incompatible_color = Color::srgb_u8(224, 108, 108);
        let spawn_server_row = |p: &mut ChildSpawnerCommands,
                                address: SocketAddr,
                                entry: Option<&sc_server::server_connection::Inspection>| {
            use sc_server::server_connection::Inspection;
            let endpoint = directory
                .label(address)
                .map_or_else(|| address.to_string(), |key| locale.text(key));
            let (name, detail, color) = match entry {
                Some(Inspection::Compatible(status)) => match status.world.as_ref() {
                    Some(world) => (
                        if world.rules.name.is_empty() {
                            endpoint.clone()
                        } else {
                            world.rules.name.clone()
                        },
                        format!(
                            "{} | {}{} | {} | {} | {address}",
                            locale.mode_name(world.rules.mode),
                            locale.text(if world.joined {
                                "ui-server-world-joined"
                            } else {
                                "ui-server-world-new-character"
                            }),
                            join_password_suffix(world.rules.join_access),
                            version_label(status.version),
                            endpoint
                        ),
                        if world.joined {
                            Color::srgb_u8(124, 197, 114)
                        } else {
                            Color::srgb_u8(217, 181, 108)
                        },
                    ),
                    None => (
                        endpoint,
                        format!(
                            "{} | {} | {address}",
                            locale.text("ui-server-world-uncreated"),
                            version_label(status.version)
                        ),
                        Color::srgb_u8(153, 180, 221),
                    ),
                },
                Some(Inspection::Incompatible(version)) => (
                    endpoint,
                    format!(
                        "{} | {} | {address}",
                        locale.text("ui-server-version-incompatible"),
                        version_label(*version)
                    ),
                    incompatible_color,
                ),
                Some(Inspection::LegacyIncompatible) => (
                    endpoint,
                    format!(
                        "{} | {address}",
                        locale.text("ui-server-version-incompatible")
                    ),
                    incompatible_color,
                ),
                None => (endpoint, address.to_string(), Color::srgb_u8(160, 160, 160)),
            };
            world_row(
                p,
                assets,
                Action::SelectServer(address),
                directory.selected == Some(address),
                &name,
                &detail,
                color,
            );
        };
        if managing {
            for &address in directory.addresses() {
                spawn_server_row(p, address, directory.online.get(&address));
            }
        } else {
            #[cfg(not(target_arch = "wasm32"))]
            for (&address, beacon) in &directory.lan {
                let name = if beacon.name.is_empty() {
                    address.to_string()
                } else {
                    beacon.name.clone()
                };
                let compatible = beacon.version == sc_world::protocol::VERSION;
                let (detail, color) = if compatible {
                    (
                        format!(
                            "{} | {}{} | {} | {address}",
                            locale.text("ui-server-lan"),
                            locale.mode_name(beacon.mode),
                            join_password_suffix(beacon.join_access),
                            version_label(beacon.version),
                        ),
                        Color::srgb_u8(124, 197, 114),
                    )
                } else {
                    (
                        format!(
                            "{} | {} | {} | {address}",
                            locale.text("ui-server-lan"),
                            locale.text("ui-server-version-incompatible"),
                            version_label(beacon.version),
                        ),
                        incompatible_color,
                    )
                };
                world_row(
                    p,
                    assets,
                    Action::SelectServer(address),
                    directory.selected == Some(address),
                    &name,
                    &detail,
                    color,
                );
            }
            for (&address, entry) in &directory.online {
                if directory.is_lan(address) {
                    continue;
                }
                spawn_server_row(p, address, Some(entry));
            }
        }
    });
    p.spawn((
        ErrorLabel,
        text(&connection_error(&browser.error, locale), 20.),
        TextColor(Color::srgb(1., 0.3, 0.3)),
    ));
    p.spawn(Node {
        width: percent(100.),
        column_gap: px(8.),
        align_items: AlignItems::FlexStart,
        ..default()
    })
    .with_children(|p| {
        if managing {
            button(p, "ui-server-add", 160., Action::AddServer);
            button(p, "ui-server-remove", 160., Action::RemoveServer);
        } else {
            p.spawn(Node {
                flex_grow: 1.,
                column_gap: px(8.),
                row_gap: px(8.),
                flex_wrap: FlexWrap::Wrap,
                ..default()
            })
            .with_children(|p| {
                button(p, "ui-world-play", 132., Action::PlayServer);
                button(p, "ui-server-manage", 190., Action::ManageServers);
                button(
                    p,
                    "ui-server-list-refresh",
                    132.,
                    Action::RefreshServers,
                );
            });
            button(
                p,
                "ui-world-properties",
                52.,
                Action::ServerProperties,
            );
        }
    });
}

fn active_busy_key(
    game: &Session,
    browser: &Browser,
    directory: Option<&crate::server_directory::Directory>,
) -> Option<&'static str> {
    if game.page == Page::Loading {
        return None;
    }
    browser
        .busy_key()
        .or_else(|| directory.and_then(crate::server_directory::Directory::busy_key))
}

fn sync_busy_dialog(
    commands: &mut Commands,
    message: Option<String>,
    dialog: Option<Single<&mut sc_ui_hud::ui::panel_motion::Motion, With<BusyDialog>>>,
    labels: &mut Query<&mut Text, With<BusyLabel>>,
) {
    let open = message.is_some();
    if let Some(mut motion) = dialog {
        if motion.open != open {
            motion.open = open;
        }
        if let Some(message) = message {
            for mut label in labels {
                if label.0 != message {
                    label.0.clone_from(&message);
                }
            }
        }
        return;
    }
    let Some(message) = message else { return };
    let mut dialog_entity = Entity::PLACEHOLDER;
    let backdrop = commands
        .spawn((
            sc_ui_hud::ui::panel_motion::Backdrop(Entity::PLACEHOLDER),
            GlobalZIndex(120),
            bevy::input_focus::tab_navigation::TabGroup::modal(),
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|p| {
            dialog_entity = p
                .spawn((
                    BusyDialog,
                    sc_ui_hud::ui::panel_motion::Motion::dialog(),
                    Node {
                        width: Val::Px(600.),
                        max_width: Val::Percent(94.),
                        height: Val::Px(240.),
                        padding: UiRect::all(Val::Px(16.)),
                        border: UiRect::all(Val::Px(3.)),
                        border_radius: BorderRadius::all(Val::Px(10.)),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::SpaceEvenly,
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    BackgroundColor(Color::BLACK),
                    BorderColor::all(Color::srgb_u8(128, 128, 128)),
                ))
                .with_children(|p| {
                    p.spawn((
                        BusyLabel,
                        text(&message, 24.),
                        TextLayout::justify(Justify::Center),
                    ));
                    sc_ui_hud::value_bar_ui::spawn(p, sc_ui_hud::value_bar_ui::BusyBar, false);
                })
                .id();
        })
        .id();
    commands
        .entity(backdrop)
        .insert(sc_ui_hud::ui::panel_motion::Backdrop(dialog_entity));
    if let Ok(mut entity) = commands.get_entity(dialog_entity) {
        let mut motion = sc_ui_hud::ui::panel_motion::Motion::dialog();
        motion.open = true;
        entity.insert(motion);
    }
}

fn active_menu_dialog(game: &Session, browser: &Browser) -> Option<MenuDialog> {
    if browser.mode_open && matches!(game.page, Page::NewWorld | Page::Properties) {
        Some(MenuDialog::Mode(game.page))
    } else if game.page == Page::PlayerSetup
        && let Some(form) = &browser.player_setup
        && form.skin_open
    {
        Some(MenuDialog::Skin(form.female))
    } else if browser.join_password_prompt.is_some() {
        Some(MenuDialog::JoinPassword)
    } else if browser.server_password_open {
        Some(MenuDialog::ServerPassword)
    } else if browser
        .player_setup
        .as_ref()
        .is_some_and(|form| form.delete_open)
    {
        Some(MenuDialog::PlayerDelete)
    } else if let Some(kind) = browser.server_delete {
        Some(MenuDialog::ServerDelete(kind))
    } else if browser.delete_confirmation.is_some() {
        Some(MenuDialog::WorldDelete)
    } else if browser.discard_open {
        Some(MenuDialog::Discard)
    } else {
        None
    }
}

fn sync_menu_dialogs(
    commands: &mut Commands,
    game: &Session,
    browser: &Browser,
    locale: &I18n,
    rebuild: bool,
    portrait: Option<&sc_render::clothing_view::Presentation>,
    dialogs: &mut Query<
        (Entity, &MenuDialog, &mut sc_ui_hud::ui::panel_motion::Motion),
        Without<BusyDialog>,
    >,
) {
    let desired = active_menu_dialog(game, browser);
    let mut matched = false;
    for (entity, kind, mut motion) in dialogs {
        if Some(*kind) == desired && !rebuild && !matched {
            matched = true;
        } else {
            motion.open = false;
            commands.entity(entity).remove::<MenuDialog>();
        }
    }
    if matched {
        return;
    }
    let Some(kind) = desired else { return };
    let dialog = match kind {
        MenuDialog::Mode(page) => frontend::modal_list_dialog(
            commands,
            (Text::new(""), Localized("ui-world-select-mode")),
            620.,
            420.,
            |p| {
                for &mode in if page == Page::Properties {
                    &sc_world::world_browser::EDIT_MODES[..]
                } else {
                    &sc_world::world_browser::NEW_MODES[..]
                } {
                    p.spawn((
                        Button,
                        Action::Choose(mode),
                        Node {
                            width: Val::Percent(100.),
                            padding: UiRect::axes(Val::Px(14.), Val::Px(12.)),
                            flex_shrink: 0.,
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Center,
                            row_gap: Val::Px(4.),
                            ..default()
                        },
                        BackgroundColor(Color::NONE),
                    ))
                    .with_children(|p| {
                        p.spawn((
                            localized(mode_key(mode), 30.),
                            TextLayout::justify(Justify::Center),
                        ));
                        let description = locale.mode_description(
                            sc_world::world_rules::Mode::ALL[mode as usize],
                        );
                        p.spawn((
                            sc_ui_hud::ui::text(
                                sc_ui_hud::ui::widen_word_spaces(description, locale),
                                18.,
                            ),
                            TextColor(Color::srgb_u8(144, 144, 144)),
                            TextLayout::justify(Justify::Center),
                            Pickable::IGNORE,
                        ));
                    })
                    .observe(activate);
                }
            },
        ),
        MenuDialog::Skin(_) => {
            let Some(form) = browser.player_setup.as_ref() else {
                return;
            };
            player_setup::spawn_skin_dialog(commands, form, portrait)
        }
        _ => {
            let dialog = frontend::modal_dialog(
                commands,
                Node {
                    width: Val::Px(800.),
                    max_width: Val::Percent(98.),
                    padding: UiRect::all(Val::Px(25.)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(20.),
                    ..default()
                },
                |p| {
                    match kind {
                        MenuDialog::JoinPassword => {
                            p.spawn(localized("ui-server-join-password-prompt", 24.));
                        }
                        MenuDialog::ServerPassword => {
                            p.spawn(localized("ui-server-edit-password-required", 24.));
                            if browser
                                .server_properties
                                .as_ref()
                                .is_some_and(|(_, world)| !world.managed)
                            {
                                p.spawn(localized("ui-server-password-unconfigured", 20.));
                            }
                        }
                        MenuDialog::PlayerDelete => {
                            p.spawn(localized("ui-player-delete", 30.));
                            p.spawn(localized("ui-player-delete-confirm", 24.));
                        }
                        MenuDialog::ServerDelete(kind) => {
                            p.spawn(localized(
                                if kind == ServerDelete::Character {
                                    "ui-server-delete-character"
                                } else {
                                    "ui-world-delete"
                                },
                                30.,
                            ));
                            p.spawn(localized(
                                if kind == ServerDelete::Character {
                                    "ui-server-delete-character-confirm"
                                } else {
                                    "ui-server-delete-world-confirm"
                                },
                                24.,
                            ));
                        }
                        MenuDialog::WorldDelete => {
                            if let Some(entry) = &browser.delete_confirmation {
                                let mut args = fluent_bundle::FluentArgs::new();
                                args.set("name", entry.name.clone());
                                p.spawn(localized("ui-world-delete-title", 30.));
                                p.spawn(text(
                                    &locale.format("ui-world-delete-message", Some(&args)),
                                    24.,
                                ));
                            }
                        }
                        MenuDialog::Discard => {
                            p.spawn(localized("ui-world-discard-title", 30.));
                            p.spawn(localized("ui-world-discard-message", 24.));
                        }
                        MenuDialog::Mode(_) | MenuDialog::Skin(_) => unreachable!(),
                    }
                    if kind == MenuDialog::JoinPassword {
                        field(
                            p,
                            "ui-server-join-password",
                            Field::JoinPassword,
                            &browser.join_password,
                        );
                    } else if matches!(
                        kind,
                        MenuDialog::ServerPassword
                            | MenuDialog::ServerDelete(ServerDelete::World)
                    ) {
                        field(
                            p,
                            "ui-server-password",
                            Field::Password,
                            &browser.server_password,
                        );
                    }
                    if matches!(
                        kind,
                        MenuDialog::JoinPassword
                            | MenuDialog::ServerPassword
                            | MenuDialog::ServerDelete(_)
                    ) {
                        p.spawn((
                            ErrorLabel,
                            text("", 20.),
                            TextColor(Color::srgb(1., 0.2, 0.2)),
                        ));
                    }
                    p.spawn(Node {
                        column_gap: Val::Px(20.),
                        justify_content: JustifyContent::Center,
                        ..default()
                    })
                    .with_children(|p| match kind {
                        MenuDialog::JoinPassword => {
                            button(p, "ui-world-play", 240., Action::ConfirmJoinPassword);
                            button(p, "ui-server-cancel", 240., Action::Back);
                        }
                        MenuDialog::ServerPassword => {
                            button(p, "ui-world-apply", 240., Action::ConfirmServerEdit);
                            button(p, "ui-server-cancel", 240., Action::Back);
                        }
                        MenuDialog::WorldDelete
                        | MenuDialog::ServerDelete(_)
                        | MenuDialog::PlayerDelete => {
                            button(p, "ui-world-delete-yes", 240., Action::ConfirmDelete);
                            button(p, "ui-world-delete-no", 240., Action::CancelDelete);
                        }
                        MenuDialog::Discard => {
                            button(p, "ui-world-discard", 240., Action::Discard);
                            button(p, "ui-world-keep", 240., Action::KeepEditing);
                        }
                        MenuDialog::Mode(_) | MenuDialog::Skin(_) => unreachable!(),
                    });
                },
            );
            commands
                .entity(dialog.panel)
                .insert(BackgroundColor(Color::srgb_u8(24, 25, 24)));
            dialog
        }
    };
    if matches!(kind, MenuDialog::Mode(_) | MenuDialog::Skin(_)) {
        commands
            .entity(dialog.backdrop)
            .insert((Button, Action::CloseDialog))
            .observe(activate);
    }
    commands.entity(dialog.panel).insert(kind);
}

#[expect(clippy::too_many_arguments, reason = "Bevy UI draw resources")]
pub fn draw(
    mut commands: Commands,
    mut browser: ResMut<Browser>,
    game: Res<Session>,
    locale: Res<I18n>,
    roots: Query<Entity, With<Root>>,
    assets: Res<AssetServer>,
    directory: Option<Res<crate::server_directory::Directory>>,
    portrait: Option<Res<sc_render::clothing_view::Presentation>>,
    busy_dialog: Option<Single<&mut sc_ui_hud::ui::panel_motion::Motion, With<BusyDialog>>>,
    mut menu_dialogs: Query<
        (Entity, &MenuDialog, &mut sc_ui_hud::ui::panel_motion::Motion),
        Without<BusyDialog>,
    >,
    mut busy_labels: Query<&mut Text, With<BusyLabel>>,
    scrolls: Query<(&MenuScroll, &ScrollPosition)>,
) {
    sync_busy_dialog(
        &mut commands,
        active_busy_key(&game, &browser, directory.as_deref()).map(|key| locale.text(key)),
        busy_dialog,
        &mut busy_labels,
    );
    if browser.drawn.is_some_and(|prev| prev != game.page) {
        browser.mode_open = false;
        if let Some(form) = browser.player_setup.as_mut() {
            form.skin_open = false;
        }
    }
    sync_menu_dialogs(
        &mut commands,
        &game,
        &browser,
        &locale,
        locale.is_changed(),
        portrait.as_deref(),
        &mut menu_dialogs,
    );
    if locale.is_changed() {
        browser.dirty = true;
    }
    if browser.drawn == Some(game.page) && !browser.dirty {
        return;
    }
    let scroll_key = MenuScroll(game.page);
    let scroll = (
        scroll_key,
        scrolls
            .iter()
            .find_map(|(key, pos)| (*key == scroll_key).then(|| pos.clone()))
            .unwrap_or_default(),
    );
    browser.drawn = Some(game.page);
    browser.dirty = false;
    for root in &roots {
        commands.entity(root).despawn();
    }
    if !matches!(
        game.page,
        Page::Worlds
            | Page::Multiplayer
            | Page::ManageServers
            | Page::NewWorld
            | Page::Properties
            | Page::WorldOptions
            | Page::PlayerSetup
            | Page::Loading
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
                sc_ui_hud::value_bar_ui::spawn(p, LoadingBar::default(), false);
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
            let back = frontend::sidebar(
                p,
                Text::new(sidebar_title(game.page, &browser, &locale)),
                locale.text("ui-world-back"),
                &assets,
            );
            p.commands()
                .entity(back)
                .insert(Action::Back)
                .observe(activate);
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
                if game.page == Page::WorldOptions {
                    options::draw(p, &browser, &locale, scroll);
                } else if game.page == Page::PlayerSetup {
                    player_setup::draw(
                        p,
                        &browser,
                        &locale,
                        &assets,
                        portrait.as_ref().and_then(|p| p.target.as_ref()),
                    );
                } else if game.page == Page::Multiplayer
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
                } else if matches!(game.page, Page::Multiplayer | Page::ManageServers) {
                    if let Some(directory) = directory.as_deref() {
                        server_list(p, directory, &browser, &locale, &assets, scroll);
                    }
                } else if game.page == Page::Worlds {
                    p.spawn(frontend::list_panel())
                        .insert(scroll)
                        .with_children(|p| {
                        if !browser.directory_ready() {
                            p.spawn(localized("ui-world-directory-hint", 24.));
                        } else if browser.entries.is_empty() && !browser.busy() {
                            p.spawn(localized("ui-world-empty", 24.));
                        }
                        for (index, entry) in browser.entries.iter().enumerate() {
                            world_row(
                                p,
                                &assets,
                                Action::Select(index),
                                browser.selected == Some(index),
                                &entry.name,
                                &world_details(entry, &locale),
                                Color::srgb_u8(160, 160, 160),
                            );
                        }
                    });
                    p.spawn((
                        ErrorLabel,
                        text(&browser.error, 20.),
                        TextColor(Color::srgb(1., 0.3, 0.3)),
                    ));
                    p.spawn(Node {
                        width: Val::Percent(100.),
                        column_gap: Val::Px(8.),
                        align_items: AlignItems::FlexStart,
                        ..default()
                    })
                    .with_children(|p| {
                        p.spawn(Node {
                            flex_grow: 1.,
                            flex_basis: Val::Px(0.),
                            min_width: Val::Px(0.),
                            column_gap: Val::Px(8.),
                            row_gap: Val::Px(8.),
                            flex_wrap: FlexWrap::Wrap,
                            ..default()
                        })
                        .with_children(|p| {
                            button(p, "ui-world-play", 132., Action::Play);
                            button(p, "ui-world-new", 148., Action::New);
                            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
                            button(p, "ui-world-directory", 244., Action::Directory);
                            if browser
                                .selected
                                .and_then(|i| browser.entries.get(i))
                                .is_some_and(|e| e.error.is_some())
                            {
                                button(p, "ui-world-delete", 100., Action::Delete);
                            }
                        });
                        button(p, "ui-world-properties", 52., Action::Properties);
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
                            if browser.is_server_new_world() {
                                field(
                                    p,
                                    "ui-server-password",
                                    Field::Password,
                                    &browser.server_password,
                                );
                            }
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
                            button(p, key, 310., Action::Mode);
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
                            button(p, "ui-world-options-open", 310., Action::Options);
                        });
                        p.spawn((
                            mode_description(&locale, browser.form.mode),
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
                        button(p, "ui-world-create", 310., Action::Create);
                    } else {
                        p.spawn(Node {
                            column_gap: Val::Px(20.),
                            ..default()
                        })
                        .with_children(|p| {
                            button(p, "ui-world-apply", 190., Action::Apply);
                            button(p, "ui-player-edit", 210., Action::EditPlayer);
                            let can_delete = browser
                                .server_properties
                                .as_ref()
                                .is_none_or(|(_, world)| world.managed);
                            if can_delete {
                                button(p, "ui-world-delete", 180., Action::Delete);
                            }
                        });
                    }
                }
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
        "ui-world-invalid-name" => error,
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
#[expect(clippy::too_many_arguments, reason = "Bevy observer parameters")]
fn activate(
    event: On<Activate>,
    actions: Query<(&Action, Has<InteractionDisabled>)>,
    active_panels: sc_ui_hud::ui::panel_motion::ActivePanel,
    mut commands: Commands,
    assets: Option<Res<AssetServer>>,
    mut browser: ResMut<Browser>,
    mut game: ResMut<Session>,
    mut directory: Option<ResMut<crate::server_directory::Directory>>,
) {
    if frontend::transitioning(&game) || !active_panels.contains(event.entity) {
        return;
    }
    let Ok((action, false)) = actions.get(event.entity) else {
        return;
    };
    let sound = game.sound;
    let click = |commands: &mut Commands| {
        if sound && let Some(assets) = assets.as_deref() {
            frontend::click(commands, assets);
        }
    };
    if browser.busy() {
        if *action == Action::Back {
            if browser.cancel_entry() {
                click(&mut commands);
            } else if game.page == Page::Worlds
                || game.page == Page::PlayerSetup
                || browser.setup.is_some()
            {
                back(&mut browser, &mut game);
                click(&mut commands);
            }
        }
        return;
    }
    let skin_open = browser
        .player_setup
        .as_ref()
        .is_some_and(|form| form.skin_open);
    let player_delete_open = browser
        .player_setup
        .as_ref()
        .is_some_and(|form| form.delete_open);
    if (browser.mode_open && !matches!(action, Action::Choose(_) | Action::CloseDialog | Action::Back))
        || (skin_open && !matches!(action, Action::PlayerSkinChoose(_) | Action::CloseDialog | Action::Back))
        || (browser.discard_open && !matches!(action, Action::Discard | Action::KeepEditing))
        || (browser.server_password_open
            && !matches!(action, Action::ConfirmServerEdit | Action::Back))
        || (browser.join_password_prompt.is_some()
            && !matches!(action, Action::ConfirmJoinPassword | Action::Back))
        || (browser.server_properties.is_some()
            && directory.as_ref().is_some_and(|directory| directory.busy()))
        || ((browser.delete_confirmation.is_some()
            || browser.server_delete.is_some()
            || player_delete_open)
            && !matches!(
                action,
                Action::ConfirmDelete | Action::CancelDelete | Action::Back
            ))
    {
        return;
    }
    match *action {
        #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
        Action::Directory if game.page == Page::Worlds => {
            browser.error.clear();
            browser.selected = None;
            browser.storage.directory(true);
        }
        Action::SelectServer(address)
            if matches!(game.page, Page::Multiplayer | Page::ManageServers) =>
        {
            if let Some(directory) = directory.as_deref_mut() {
                if directory.selected == Some(address) && game.page == Page::Multiplayer {
                    play_server(&mut browser, directory, &mut game);
                } else {
                    directory.selected = Some(address);
                }
            }
        }
        Action::PlayServer if game.page == Page::Multiplayer => {
            if let Some(directory) = directory.as_deref() {
                play_server(&mut browser, directory, &mut game);
            }
        }
        Action::ConfirmJoinPassword if game.page == Page::Multiplayer => {
            if let Some(address) = browser.join_password_prompt {
                if !sc_world::server_management::valid_password(&browser.join_password) {
                    browser.error = "ui-server-join-password-length".into();
                } else if let Some(directory) = directory.as_deref() {
                    browser.join_password_prompt = None;
                    browser.error.clear();
                    play_server_with_password(&mut browser, directory, &mut game, address);
                }
            }
        }
        Action::ManageServers if game.page == Page::Multiplayer => {
            if let Some(directory) = directory.as_deref_mut() {
                directory.enter_managing();
            }
            browser.server_address.clear();
            browser.error.clear();
            frontend::navigate_quietly(&mut game, Page::ManageServers);
        }
        Action::RefreshServers if game.page == Page::Multiplayer => {
            if let Some(directory) = directory.as_deref_mut() {
                directory.refresh();
            }
        }
        Action::AddServer | Action::RemoveServer if game.page == Page::ManageServers => {
            if let Some(directory) = directory.as_deref_mut() {
                let root = &browser.library.root;
                let result = if *action == Action::AddServer {
                    sc_server::server_connection::address(&browser.server_address)
                        .map_err(str::to_owned)
                        .and_then(|address| directory.add(root, address))
                } else {
                    directory.remove(root)
                };
                browser.error = result.err().unwrap_or_default();
            }
        }
        Action::ServerProperties if game.page == Page::Multiplayer => {
            if let Some(directory) = directory.as_deref()
                && let Some(address) = directory.selected
                && !directory.is_lan(address)
                && let Some(world) = directory
                    .compatible_online(address)
                    .and_then(|status| status.world.clone())
            {
                let rules = &world.rules;
                browser.form = Settings {
                    name: rules.name.as_str().into(),
                    seed: world.seed.as_str().into(),
                    mode: rules.mode as u8,
                    original_version: rules.original_serialization_version.clone(),
                    respawn: rules.adventure_respawn,
                    mechanics: rules.survival_mechanics,
                    friendly_fire: rules.friendly_fire,
                    join_access: rules.join_access,
                    ..Default::default()
                };
                browser.server_player = directory
                    .player_name(address)
                    .or(world.character_name.as_deref())
                    .unwrap_or_default()
                    .into();
                browser.server_properties = Some((address, world));
                browser.server_password.clear();
                browser.join_password.clear();
                browser.error.clear();
                frontend::navigate_quietly(&mut game, Page::Properties);
            }
        }
        Action::EditPlayer if game.page == Page::Properties => {
            if let Some((address, world)) = browser.server_properties.as_ref() {
                if world.joined {
                    let name = directory
                        .as_deref()
                        .and_then(|d| d.player_name(*address))
                        .or(world.character_name.as_deref());
                    let form = PlayerForm::new(
                        PlayerTarget::EditServer(*address, world.id),
                        name,
                        world.character_female,
                        Some(world.character_skin.as_str()),
                    );
                    browser.open_player_setup(&mut game, form);
                }
            } else if let Some((name, female, skin)) =
                browser.properties.as_ref().and_then(|d| d.player.clone())
            {
                let form = PlayerForm::new(
                    PlayerTarget::EditLocal,
                    Some(name.as_str()),
                    female,
                    Some(skin.as_str()),
                );
                browser.open_player_setup(&mut game, form);
            }
        }
        Action::PlayerSex if game.page == Page::PlayerSetup => {
            if let Some(form) = browser.player_setup.as_mut() {
                form.toggle_sex();
                game.player_female = form.female;
                game.player_skin.clone_from(&form.skin);
            }
        }
        Action::PlayerSkinOpen if game.page == Page::PlayerSetup => {
            if let Some(form) = browser.player_setup.as_mut() {
                form.skin_open = true;
            }
        }
        Action::PlayerSkinChoose(index) if game.page == Page::PlayerSetup && skin_open => {
            if let Some(skin) = sc_core::player_profile::SKINS.get(index)
                && let Some(form) = browser.player_setup.as_mut()
            {
                form.skin = skin.id.into();
                form.skin_open = false;
                game.player_skin.clone_from(&form.skin);
            }
        }
        Action::PlayerPlay if game.page == Page::PlayerSetup => {
            if let Some(form) = browser.player_setup.clone() {
                let trimmed = form.name.trim();
                if !sc_server::server_connection::valid_name(trimmed) {
                    browser.error = "ui-server-invalid-player".into();
                } else {
                    browser.error.clear();
                    let name = trimmed.to_string();
                    match form.target {
                        PlayerTarget::EnterLocal(path) => {
                            browser.request =
                                Some(Request::Load(path, Some((name, form.female, form.skin))));
                        }
                        PlayerTarget::EnterServer(address) => {
                            browser.server_address = address.to_string();
                            browser.server_player = name.clone();
                            browser.request =
                                Some(Request::ConnectNew(address, name, form.female, form.skin));
                        }
                        #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
                        PlayerTarget::EnterWeb(server) => {
                            browser.player_setup = None;
                            browser.request = Some(Request::ConnectWeb(server, name));
                        }
                        PlayerTarget::EditLocal | PlayerTarget::EditServer(..) => {}
                    }
                }
            }
        }
        Action::PlayerApply if game.page == Page::PlayerSetup => {
            if let Some(form) = browser.player_setup.clone() {
                let trimmed = form.name.trim();
                if !sc_server::server_connection::valid_name(trimmed) {
                    browser.error = "ui-server-invalid-player".into();
                } else {
                    browser.error.clear();
                    let name = trimmed.to_string();
                    match form.target {
                        PlayerTarget::EditLocal => {
                            if let Some(draft) = browser.properties.take() {
                                browser.player_setup = None;
                                browser.request = Some(Request::ApplyPlayer(
                                    Box::new(draft),
                                    sc_sim::authority::edit::PlayerEdit::Update {
                                        name,
                                        female: form.female,
                                        skin: form.skin,
                                    },
                                ));
                            }
                        }
                        PlayerTarget::EditServer(address, world) => {
                            if let Some(directory) = directory.as_deref_mut() {
                                let token = directory
                                    .token(&browser.library.root, address)
                                    .ok_or_else(|| "Invalid resume credential".to_string());
                                browser.error = token
                                    .and_then(|token| {
                                        directory.manage(
                                            &browser.library.root,
                                            address,
                                            sc_server::server_management::Action::EditCharacter {
                                                world,
                                                token,
                                                name: name.clone(),
                                                female: form.female,
                                                skin: form.skin,
                                            },
                                            Some(name),
                                        )
                                    })
                                    .err()
                                    .unwrap_or_default();
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        Action::PlayerDelete if game.page == Page::PlayerSetup => {
            if let Some(form) = browser.player_setup.as_mut()
                && form.is_edit()
            {
                form.delete_open = true;
            }
        }
        Action::ConfirmDelete if player_delete_open => {
            if let Some(form) = browser.player_setup.as_mut() {
                form.delete_open = false;
            }
            if let Some(target) = browser.player_setup.as_ref().map(|f| f.target.clone()) {
                match target {
                    PlayerTarget::EditLocal => {
                        if let Some(draft) = browser.properties.take() {
                            browser.player_setup = None;
                            browser.request = Some(Request::ApplyPlayer(
                                Box::new(draft),
                                sc_sim::authority::edit::PlayerEdit::Delete,
                            ));
                        }
                    }
                    PlayerTarget::EditServer(address, world) => {
                        if let Some(directory) = directory.as_deref_mut() {
                            let token = directory
                                .token(&browser.library.root, address)
                                .ok_or_else(|| "Invalid resume credential".to_string());
                            browser.error = token
                                .and_then(|token| {
                                    directory.manage(
                                        &browser.library.root,
                                        address,
                                        sc_server::server_management::Action::DeleteCharacter {
                                            world,
                                            token,
                                        },
                                        None,
                                    )
                                })
                                .err()
                                .unwrap_or_default();
                        }
                    }
                    _ => {}
                }
            }
        }
        Action::CancelDelete if player_delete_open => {
            if let Some(form) = browser.player_setup.as_mut() {
                form.delete_open = false;
            }
        }
        Action::Apply | Action::ConfirmServerEdit if browser.server_properties.is_some() => {
            if let Some(directory) = directory.as_deref_mut() {
                manage_server(&mut browser, directory, &mut game, None);
            }
        }
        Action::Delete if browser.server_properties.is_some() => {
            browser.server_delete = Some(ServerDelete::World);
        }
        Action::ConfirmDelete if browser.server_delete.is_some() => {
            if let Some(directory) = directory.as_deref_mut() {
                let kind = browser.server_delete;
                manage_server(&mut browser, directory, &mut game, kind);
            }
        }
        Action::CancelDelete if browser.server_delete.is_some() => back(&mut browser, &mut game),
        Action::CloseDialog => {
            if browser.mode_open {
                browser.mode_open = false;
            } else if let Some(form) = browser.player_setup.as_mut()
                && form.skin_open
            {
                form.skin_open = false;
            } else {
                return;
            }
        }
        Action::Back => back(&mut browser, &mut game),
        Action::New
            if browser.directory_ready()
                && browser.entries.len() < sc_server::world_library::MAX_WORLDS =>
        {
            browser.selected = None;
            let mut form = Settings::default();
            form.enter_new(false, &mut browser.random);
            browser.form = form;
            browser.join_password.clear();
            browser.error.clear();
            frontend::navigate_quietly(&mut game, Page::NewWorld);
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
            {
                match browser.take_join_password_for_save() {
                    Ok(join_password) => {
                        if let Some(draft) = browser.properties.take() {
                            browser.error.clear();
                            browser.request =
                                Some(Request::Apply(Box::new(draft), rules, join_password));
                        }
                    }
                    Err(error) => browser.error = error,
                }
            }
        }
        Action::Discard => {
            browser.discard_open = false;
            browser.properties = None;
            frontend::navigate_quietly(&mut game, Page::Worlds);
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
                play_selected(&mut browser, &mut game);
            } else {
                browser.selected = Some(index);
                browser.error.clear();
            }
        }
        Action::Play => play_selected(&mut browser, &mut game),
        Action::Options if matches!(game.page, Page::NewWorld | Page::Properties) => {
            browser.options_parent = Some(game.page);
            browser.options_description = None;
            frontend::navigate_quietly(&mut game, Page::WorldOptions);
        }
        Action::PlayerOption(option) if game.page == Page::WorldOptions => {
            if option.toggle(&mut browser.form) {
                browser.options_description = Some(options::description_key(option));
            }
        }
        Action::CycleJoinAccess if game.page == Page::WorldOptions => {
            if !browser.is_web_local_world() {
                browser.form.join_access = browser.form.join_access.next();
                if browser.form.join_access
                    != sc_world::server_management::JoinAccess::PasswordRequired
                {
                    browser.join_password.clear();
                }
                browser.options_description = Some("ui-option-join-access-description");
            }
        }
        Action::Create if browser.form.name.valid_name() => {
            browser.error.clear();
            if let Some(address) = browser.server_create {
                if let Some(directory) = directory.as_deref_mut() {
                    let result = take_server_password(&mut browser)
                        .and_then(|password| {
                            browser
                                .take_join_password_for_save()
                                .map(|join_password| (password, join_password))
                        })
                        .and_then(|(password, join_password)| {
                            directory.manage(
                                &browser.library.root,
                                address,
                                sc_server::server_management::Action::Create {
                                    settings: Box::new(browser.form.clone()),
                                    password,
                                    join_password,
                                },
                                None,
                            )
                        });
                    browser.error = result.err().unwrap_or_default();
                }
            } else {
                browser.request = Some(if browser.setup.is_some() {
                    Request::CreateServer
                } else {
                    Request::Create
                });
            }
        }
        Action::Mode => {
            if game.page != Page::Properties || browser.can_edit_mode() {
                browser.mode_open = true;
            }
        }
        Action::Choose(mode) if browser.mode_open => {
            browser.form.mode = mode;
            browser.mode_open = false;
        }
        _ => return,
    }
    click(&mut commands);
    browser.dirty = true;
}

fn play_server(
    browser: &mut Browser,
    directory: &crate::server_directory::Directory,
    game: &mut Session,
) {
    let Some(address) = directory.selected.filter(|address| directory.is_listed(*address)) else {
        return;
    };
    if !directory.is_compatible(address) {
        browser.error = "ui-server-incompatible".into();
        return;
    }
    if let Some(access) = directory.join_access(address) {
        if access == sc_world::server_management::JoinAccess::NotAllowed {
            browser.error = "ui-server-join-not-allowed".into();
            return;
        }
        #[cfg(not(all(target_arch = "wasm32", feature = "web-preview")))]
        if access == sc_world::server_management::JoinAccess::PasswordRequired {
            let creds = directory.credentials_path(&browser.library.root, address);
            if sc_server::server_connection::read_join_password(&creds).is_none() {
                browser.server_address = address.to_string();
                browser.join_password.clear();
                browser.error.clear();
                browser.join_password_prompt = Some(address);
                return;
            }
        }
    }
    play_server_with_password(browser, directory, game, address);
}

fn play_server_with_password(
    browser: &mut Browser,
    directory: &crate::server_directory::Directory,
    game: &mut Session,
    address: SocketAddr,
) {
    if !directory.is_compatible(address) {
        browser.error = "ui-server-incompatible".into();
        return;
    }
    let is_lan = directory.is_lan(address);
    let world = (!is_lan)
        .then(|| {
            directory
                .compatible_online(address)
                .and_then(|status| status.world.as_ref())
        })
        .flatten();
    browser.server_address = address.to_string();
    if !is_lan && world.is_none() {
        browser.open_server_create(game, address);
        return;
    }
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    {
        let _ = world;
        browser.request = Some(Request::ResumeWeb(
            address,
            directory.player_name(address).map(str::to_owned),
        ));
    }
    #[cfg(not(all(target_arch = "wasm32", feature = "web-preview")))]
    {
        let has_token = directory.token(&browser.library.root, address).is_some();
        let can_resume = if is_lan {
            has_token
        } else {
            world.is_some_and(|w| w.joined) && has_token
        };
        if can_resume {
            let name = directory
                .player_name(address)
                .or_else(|| world.and_then(|w| w.character_name.as_deref()))
                .unwrap_or("Player")
                .to_string();
            browser.server_player = name.clone();
            browser.error.clear();
            browser.request = Some(Request::Connect(
                address,
                name,
                world.is_some_and(|w| w.character_female),
                world.map_or_else(String::new, |w| w.character_skin.clone()),
            ));
        } else {
            let saved_name = directory
                .player_name(address)
                .filter(|name| *name != "Player");
            let form =
                PlayerForm::new(PlayerTarget::EnterServer(address), saved_name, false, None);
            browser.open_player_setup(game, form);
        }
    }
}

fn manage_server(
    browser: &mut Browser,
    directory: &mut crate::server_directory::Directory,
    game: &mut Session,
    delete: Option<ServerDelete>,
) {
    browser.error = apply_server_changes(browser, directory, game, delete)
        .err()
        .unwrap_or_default();
}

fn apply_server_changes(
    browser: &mut Browser,
    directory: &mut crate::server_directory::Directory,
    game: &mut Session,
    delete: Option<ServerDelete>,
) -> Result<(), String> {
    use sc_server::server_management::Action as Remote;
    let Some((address, world)) = browser.server_properties.as_ref() else {
        return Ok(());
    };
    let address = *address;
    let id = world.id;
    let token = || {
        directory
            .token(&browser.library.root, address)
            .ok_or_else(|| "Invalid resume credential".to_string())
    };
    let (action, player_name) = match delete {
        Some(ServerDelete::World) => (
            Remote::DeleteWorld {
                world: id,
                password: take_server_password(browser)?,
            },
            None,
        ),
        Some(ServerDelete::Character) => (
            Remote::DeleteCharacter {
                world: id,
                token: token()?,
            },
            None,
        ),
        None => {
            let Some(rules) = server_changes(browser, world)? else {
                browser.end_server_properties();
                frontend::navigate_quietly(game, Page::Multiplayer);
                return Ok(());
            };
            if !browser.form.name.valid_name() {
                return Err("ui-world-invalid-name".into());
            }
            if !browser.server_password_open {
                browser.validate_join_password_for_save()?;
                browser.server_password_open = true;
                return Ok(());
            }
            let password = take_server_password(browser)?;
            let join_password = browser.take_join_password_for_save()?;
            (
                Remote::Edit {
                    world: id,
                    rules: Some(rules),
                    password: Some(password),
                    join_password,
                    character: None,
                },
                None,
            )
        }
    };
    directory.manage(&browser.library.root, address, action, player_name)
}

fn take_server_password(browser: &mut Browser) -> Result<String, String> {
    if !sc_world::server_management::valid_password(&browser.server_password) {
        return Err("ui-server-password-length".into());
    }
    Ok(std::mem::take(&mut browser.server_password))
}

fn server_changes(
    browser: &Browser,
    world: &sc_server::server_management::WorldInfo,
) -> Result<Option<sc_world::world_rules::Rules>, String> {
    let rules = browser.form.rules()?;
    Ok((rules != world.rules || browser.has_join_password_edit()).then_some(rules))
}
fn play_selected(browser: &mut Browser, game: &mut Session) {
    if let Some(entry) = browser.selected.and_then(|i| browser.entries.get(i)).cloned() {
        if let Some(error) = &entry.error {
            browser.error = error.clone();
        } else if entry.players == 0 {
            let form = PlayerForm::new(PlayerTarget::EnterLocal(entry.path), None, false, None);
            browser.open_player_setup(game, form);
        } else {
            browser.error.clear();
            browser.request = Some(Request::Load(entry.path, None));
        }
    }
}
fn changed(browser: &Browser) -> bool {
    browser.properties.as_ref().is_some_and(|draft| {
        browser.has_join_password_edit()
            || browser.form.rules().is_ok_and(|rules| rules != draft.rules)
    })
}
fn back(browser: &mut Browser, game: &mut Session) {
    if browser.join_password_prompt.is_some() {
        browser.join_password_prompt = None;
        browser.join_password.clear();
        browser.error.clear();
        browser.dirty = true;
        return;
    }
    if game.page == Page::PlayerSetup {
        if let Some(form) = browser.player_setup.as_mut() {
            if form.skin_open {
                form.skin_open = false;
                browser.dirty = true;
                return;
            }
            if form.delete_open {
                form.delete_open = false;
                browser.dirty = true;
                return;
            }
        }
        let target = browser.player_setup.as_ref().map(|form| form.target.clone());
        browser.cancel_connection();
        match target {
            Some(PlayerTarget::EditLocal | PlayerTarget::EditServer(..)) => {
                frontend::navigate_quietly(game, Page::Properties);
            }
            Some(PlayerTarget::EnterServer(_)) => {
                frontend::navigate_quietly(game, Page::Multiplayer);
            }
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            Some(PlayerTarget::EnterWeb(_)) => {
                frontend::navigate_quietly(game, Page::Multiplayer);
            }
            _ => {
                browser.request = Some(Request::Refresh);
                frontend::navigate_quietly(game, Page::Worlds);
            }
        }
        browser.dirty = true;
        return;
    } else if browser.server_password_open || browser.server_delete.is_some() {
        browser.server_password_open = false;
        browser.server_delete = None;
        browser.server_password.clear();
        browser.error.clear();
    } else if browser.delete_confirmation.take().is_some() {
        // Cancel only the confirmation; preserve edits on the properties page.
    } else if browser.mode_open {
        browser.mode_open = false;
    } else if browser.discard_open {
        browser.discard_open = false;
    } else if game.page == Page::WorldOptions {
        frontend::navigate_quietly(game, browser.options_parent.take().unwrap_or(Page::Worlds));
    } else if browser.setup.is_some() || browser.server_create.is_some() {
        browser.cancel_connection();
        frontend::navigate_quietly(game, Page::Multiplayer);
    } else if game.page == Page::Properties && browser.server_properties.is_some() {
        browser.end_server_properties();
        frontend::navigate_quietly(game, Page::Multiplayer);
    } else if game.page == Page::Properties && changed(browser) {
        browser.discard_open = true;
    } else {
        let to = match game.page {
            Page::NewWorld | Page::Properties => Page::Worlds,
            Page::ManageServers => Page::Multiplayer,
            _ => Page::Home,
        };
        frontend::navigate_quietly(game, to);
    }
    browser.dirty = true;
}

fn edited(
    event: On<bevy::text::TextEditChange>,
    mut inputs: Query<(&Field, &mut EditableText)>,
    mut browser: ResMut<Browser>,
    mut masks: Query<(&PasswordMask, &mut Text)>,
) {
    let Ok((field, mut editable)) = inputs.get_mut(event.event_target()) else {
        return;
    };
    let value = editable.value().to_string();
    if matches!(field, Field::Password | Field::JoinPassword) {
        let filtered: String = value
            .chars()
            .filter(|c| !c.is_control())
            .take(128)
            .collect();
        let mask_char = if *field == Field::JoinPassword {
            "*"
        } else {
            "•"
        };
        if *field == Field::JoinPassword {
            browser.join_password = filtered.clone();
            browser.options_description = Some("ui-option-join-password-description");
        } else {
            browser.server_password = filtered.clone();
        }
        for (which, mut mask) in &mut masks {
            if which.0 == *field {
                **mask = mask_char.repeat(filtered.chars().count());
            }
        }
        if editable.value() != filtered.as_str() {
            editable.editor_mut().set_text(&filtered);
        }
        return;
    }
    if matches!(field, Field::Address | Field::PlayerName) {
        let limit = if *field == Field::Address { 64 } else { 14 };
        let value: String = value
            .chars()
            .filter(|c| !c.is_control())
            .take(limit)
            .collect();
        if *field == Field::Address {
            browser.server_address = value.clone();
        } else if let Some(form) = browser.player_setup.as_mut() {
            form.name = value.clone();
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
    if units.len() > sc_world::world_browser::TEXT_LIMIT {
        editable
            .editor_mut()
            .set_text(&String::from_utf16_lossy(&target.0));
    }
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct PlayerSetupSync<'w, 's> {
    player_errors: Query<'w, 's, &'static mut Text, With<PlayerErrorLabel>>,
    portrait: Option<Res<'w, sc_render::clothing_view::Presentation>>,
    previews: Query<'w, 's, Entity, (With<PreviewImage>, Without<ImageNode>)>,
    skin_previews: Query<'w, 's, (Entity, &'static SkinPreviewImage), Without<ImageNode>>,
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
    mut labels: Query<&mut Text, (With<ErrorLabel>, Without<PlayerErrorLabel>)>,
    mut create: Query<&mut Node, With<CreateButton>>,
    mut hint: Query<&mut Visibility, With<SeedHint>>,
    mut scroll: Query<(&ComputedNode, &mut ScrollPosition), With<MenuScroll>>,
    wheel: Res<bevy::input::mouse::AccumulatedMouseScroll>,
    buttons: Query<(Entity, &Action, Has<InteractionDisabled>), With<frontend::ButtonStyle>>,
    directory: Option<Res<crate::server_directory::Directory>>,
    mut setup_sync: PlayerSetupSync,
) {
    if !matches!(
        game.page,
        Page::Worlds
            | Page::Multiplayer
            | Page::ManageServers
            | Page::NewWorld
            | Page::Properties
            | Page::WorldOptions
            | Page::PlayerSetup
            | Page::Loading
    ) {
        return;
    }
    if game.page == Page::PlayerSetup {
        if let Some(form) = browser.player_setup.as_ref() {
            if game.player_female != form.female {
                game.player_female = form.female;
            }
            if game.player_skin != form.skin {
                game.player_skin.clone_from(&form.skin);
            }
        }
        if let Some(portrait) = setup_sync.portrait.as_ref() {
            if let Some(target) = portrait.target.as_ref() {
                for entity in &setup_sync.previews {
                    commands.entity(entity).insert(ImageNode::new(target.clone()));
                }
            }
            for (entity, slot) in &setup_sync.skin_previews {
                if let Some(target) = portrait.skin_target(slot.0) {
                    commands.entity(entity).insert(ImageNode::new(target.clone()));
                }
            }
        }
        let status = connection_error(&browser.error, &locale);
        for mut label in &mut setup_sync.player_errors {
            if label.0 != status {
                label.0.clone_from(&status);
            }
        }
    }
    for (entity, action, disabled) in &buttons {
        let enabled = match action {
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            Action::Directory => !browser.busy(),
            Action::PlayerPlay | Action::PlayerApply | Action::PlayerDelete => {
                !browser.busy()
                    && directory.as_ref().is_none_or(|directory| !directory.busy())
            }
            Action::EditPlayer => {
                if let Some((_, world)) = browser.server_properties.as_ref() {
                    world.joined && directory.as_ref().is_none_or(|directory| !directory.busy())
                } else {
                    browser
                        .properties
                        .as_ref()
                        .is_some_and(|draft| draft.player.is_some())
                }
            }
            Action::PlayServer => directory.as_ref().is_some_and(|directory| {
                directory.selected.is_some_and(|address| {
                    directory.is_compatible(address)
                        && directory.join_access(address)
                            != Some(sc_world::server_management::JoinAccess::NotAllowed)
                })
            }),
            Action::ServerProperties => directory.as_ref().is_some_and(|directory| {
                directory
                    .selected
                    .filter(|address| !directory.is_lan(*address))
                    .and_then(|address| directory.compatible_online(address))
                    .is_some_and(|info| info.world.is_some())
            }),
            Action::CycleJoinAccess => !browser.is_web_local_world(),
            Action::RemoveServer => directory.as_ref().is_some_and(|directory| {
                directory
                    .selected
                    .is_some_and(|address| directory.addresses().contains(&address))
            }),
            Action::Play | Action::Properties => {
                !browser.busy()
                    && browser
                        .selected
                        .and_then(|index| browser.entries.get(index))
                        .is_some_and(|entry| entry.error.is_none())
            }
            Action::New => {
                !browser.busy()
                    && browser.directory_ready()
                    && browser.entries.len() < sc_server::world_library::MAX_WORLDS
            }
            Action::Create => !browser.busy() && browser.form.name.valid_name(),
            Action::Apply if browser.server_properties.is_some() => {
                directory.as_ref().is_some_and(|directory| {
                    !directory.busy()
                        && browser
                            .server_properties
                            .as_ref()
                            .is_some_and(|(_, world)| {
                                server_changes(&browser, world)
                                    .is_ok_and(|rules| rules.is_some())
                            })
                })
            }
            Action::ConfirmServerEdit => {
                directory.as_ref().is_none_or(|directory| !directory.busy())
            }
            Action::Apply => browser.form.name.valid_name() && changed(&browser),
            Action::Mode if game.page == Page::Properties => browser.can_edit_mode(),
            _ => continue,
        };
        if enabled && disabled {
            commands.entity(entity).remove::<InteractionDisabled>();
        }
        if !enabled && !disabled {
            commands.entity(entity).insert(InteractionDisabled);
        }
    }
    if keys.just_pressed(KeyCode::Escape) {
        if frontend::transitioning(&game) {
            keys.clear_just_pressed(KeyCode::Escape);
            return;
        }
        if game.page == Page::Loading {
            if !browser.cancel_entry() && cfg!(target_arch = "wasm32") {
                // The browser transport handles Escape during its own handshake.
                return;
            }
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
    for (computed, mut position) in &mut scroll {
        let mut y = (position.y - wheel.delta.y * 40.).max(0.);
        if computed.size().y > 0. {
            let max_y = ((computed.content_size().y - computed.size().y)
                * computed.inverse_scale_factor())
            .max(0.);
            y = y.min(max_y);
        }
        position
            .reborrow()
            .map_unchanged(|position| &mut position.y)
            .set_if_neq(y);
    }
    // Drop focus before hidden/despawned text fields can keep consuming input.
    if !matches!(
        game.page,
        Page::NewWorld
            | Page::Properties
            | Page::PlayerSetup
            | Page::Multiplayer
            | Page::ManageServers
    ) && focus.get().is_some_and(|entity| inputs.get(entity).is_ok())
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
    fn frontend_server_mode_apply_opens_password_prompt_before_any_request() {
        let dir = tempfile::tempdir().unwrap();
        let mut browser = Browser::new(dir.path().into(), None);
        browser.form.name = "Password Realm".into();
        let rules = browser.form.rules().unwrap();
        let chosen_mode = if rules.mode == sc_world::world_rules::Mode::Creative {
            sc_world::world_rules::Mode::Adventure as u8
        } else {
            sc_world::world_rules::Mode::Creative as u8
        };
        browser.server_properties = Some((
            "127.0.0.1:40101".parse().unwrap(),
            sc_server::server_management::WorldInfo {
                id: [1; 16],
                rules,
                seed: String::new(),
                players: 0,
                joined: false,
                character_name: None,
                character_female: false,
                character_skin: String::new(),
                managed: true,
            },
        ));
        let mut game = Session::from_welcome(&Welcome::menu());
        game.page = Page::Properties;
        game.sound = false;
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::asset::AssetPlugin::default(),
            crate::server_directory::ServerDirectory,
        ))
        .init_asset::<Image>()
        .insert_resource(browser)
        .insert_resource(game)
        .insert_resource(I18n::new(Some("en-US"), None).unwrap())
        .add_systems(Update, draw);
        action(&mut app, Action::Mode);
        assert!(app.world().resource::<Browser>().mode_open);
        action(&mut app, Action::Choose(chosen_mode));
        let draft = app.world().resource::<Browser>().form.clone();
        assert_eq!(draft.mode, chosen_mode);
        action(&mut app, Action::Apply);
        assert!(app.world().resource::<Browser>().server_password_open);
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&PasswordMask>().iter(world).count(), 1);
        assert!(
            !app.world()
                .resource::<crate::server_directory::Directory>()
                .busy()
        );
        action(&mut app, Action::ConfirmServerEdit);
        assert_eq!(
            app.world().resource::<Browser>().error,
            "ui-server-password-length"
        );
        action(&mut app, Action::Back);
        let browser = app.world().resource::<Browser>();
        assert!(!browser.server_password_open);
        assert_eq!(browser.form, draft);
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
            state: Some(sc_world::protocol::SetupState::Create),
            submitting: false,
        });
        browser.server_password = "capture password".into();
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
        assert_eq!(
            proposals.try_recv().unwrap(),
            (draft.clone(), "capture password".into(), None)
        );
        assert!(
            app.world()
                .resource::<Browser>()
                .setup
                .as_ref()
                .unwrap()
                .submitting
        );
        status_tx
            .send((sc_world::protocol::SetupState::Creating, String::new()))
            .unwrap();
        status_tx
            .send((
                sc_world::protocol::SetupState::Create,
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
        assert_eq!(app.world().resource::<Session>().page, Page::Multiplayer);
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
            mode: sc_world::world_rules::Mode::Survival,
            saved: std::time::UNIX_EPOCH,
            bytes: 100,
            players: 1,
            error: None,
        });
        let mut game = Session::from_welcome(&Welcome::menu());
        game.page = Page::Multiplayer;
        let mut app = App::new();
        app.insert_resource(browser).insert_resource(game);
        let address: SocketAddr = "127.0.0.1:40100".parse().unwrap();
        {
            let form = PlayerForm::new(PlayerTarget::EnterServer(address), Some(""), false, None);
            let mut b = app.world_mut().resource_mut::<Browser>();
            b.player_setup = Some(form);
            app.world_mut().resource_mut::<Session>().page = Page::PlayerSetup;
        }
        app.world_mut()
            .resource_mut::<Browser>()
            .player_setup
            .as_mut()
            .unwrap()
            .name = "   ".into();
        action(&mut app, Action::PlayerPlay);
        assert_eq!(
            app.world().resource::<Browser>().error,
            "ui-server-invalid-player"
        );
        assert!(app.world().resource::<Browser>().request.is_none());
        action(&mut app, Action::PlayerSex);
        {
            let b = app.world().resource::<Browser>();
            let form = b.player_setup.as_ref().unwrap();
            assert!(form.female);
            assert_eq!(form.name, "Laura");
            assert_eq!(form.skin, "HumanFemale1");
        }
        app.world_mut()
            .resource_mut::<Browser>()
            .player_setup
            .as_mut()
            .unwrap()
            .name = "  UI Player  ".into();
        action(&mut app, Action::PlayerPlay);
        assert!(matches!(
            app.world().resource::<Browser>().request,
            Some(Request::ConnectNew(_, ref name, true, ref skin))
                if name == "UI Player" && skin == "HumanFemale1"
        ));
        action(&mut app, Action::Back);
        let b = app.world().resource::<Browser>();
        assert!(b.player_setup.is_none());
        assert!(b.request.is_none());
        assert_eq!(b.selected, Some(0));
        assert_eq!(b.entries[0].name, "Local");
        assert!(!b.library.root.exists());
        assert_eq!(app.world().resource::<Session>().page, Page::Multiplayer);
    }
    #[test]
    fn frontend_missing_server_world_opens_new_world_before_player_setup() {
        let dir = tempfile::tempdir().unwrap();
        let address: SocketAddr = "127.0.0.1:40101".parse().unwrap();
        let browser = Browser::new(dir.path().join("client"), None);
        let mut game = Session::from_welcome(&Welcome::menu());
        game.page = Page::Multiplayer;
        let mut app = App::new();
        app.add_plugins(crate::server_directory::ServerDirectory)
            .insert_resource(browser)
            .insert_resource(game);
        {
            let mut directory = app
                .world_mut()
                .resource_mut::<crate::server_directory::Directory>();
            directory.selected = Some(address);
            directory.online.insert(
                address,
                sc_server::server_connection::Inspection::Compatible(Box::new(
                    sc_server::server_management::Status::new(None, None),
                )),
            );
        }
        action(&mut app, Action::PlayServer);
        assert_eq!(app.world().resource::<Session>().page, Page::NewWorld);
        assert!(app.world().resource::<Browser>().is_creating_server(address));
        assert!(app.world().resource::<Browser>().player_setup.is_none());

        app.world_mut().resource_scope(|world, mut browser: Mut<Browser>| {
            let mut game = world.resource_mut::<Session>();
            browser.finish_server_create(&mut game, address, Some("Alice"));
        });
        assert_eq!(app.world().resource::<Session>().page, Page::PlayerSetup);
        assert!(!app.world().resource::<Browser>().is_creating_server(address));

        action(&mut app, Action::PlayerPlay);
        assert!(matches!(
            app.world().resource::<Browser>().request,
            Some(Request::ConnectNew(addr, ref name, false, _)) if addr == address && name == "Alice"
        ));
    }
    #[test]
    fn frontend_player_setup_and_skin_dialog_draw_without_duplicate_components() {
        let mut browser = Browser::new(std::path::PathBuf::from("."), None);
        let mut form = PlayerForm::new(
            PlayerTarget::EnterLocal(std::path::PathBuf::from("world.server.json")),
            None,
            false,
            None,
        );
        form.skin_open = true;
        browser.player_setup = Some(form);
        let mut game = Session::from_welcome(&Welcome::menu());
        game.page = Page::PlayerSetup;
        game.sound = false;
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .insert_resource(browser)
            .insert_resource(game)
            .insert_resource(I18n::new(Some("en-US"), None).unwrap())
            .add_systems(Update, draw);
        app.update();
        {
            let mut b = app.world_mut().resource_mut::<Browser>();
            let form = b.player_setup.as_mut().unwrap();
            form.target = PlayerTarget::EditLocal;
            form.skin_open = false;
            form.delete_open = true;
            b.dirty = true;
        }
        app.update();
    }
    #[test]
    fn frontend_player_options_match_reference_visibility_clicks_and_labels() {
        let reference: serde_json::Value = serde_json::from_slice(
            sc_core::test_fixtures::include_json!("world-options-reference.json"),
        )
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
                mode: sc_world::world_rules::Mode::Survival,
                saved: std::time::UNIX_EPOCH,
                bytes: 1,
                players: 1,
                error: None,
            });
        }
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<AudioSource>()
            .init_asset_loader::<bevy::audio::AudioLoader>()
            .insert_resource(browser)
            .insert_resource(Session::from_welcome(&Welcome::menu()));
        let click_count = |world: &mut World| {
            world.flush();
            world
                .query::<&frontend::MenuSound>()
                .iter(world)
                .filter(|sound| **sound == frontend::MenuSound::Click)
                .count()
        };
        action(&mut app, Action::Select(999));
        assert!(app.world().resource::<Browser>().selected.is_none());
        assert_eq!(click_count(app.world_mut()), 0);
        for index in [0, 1] {
            action(&mut app, Action::Select(index));
            let browser = app.world().resource::<Browser>();
            assert_eq!(browser.selected, Some(index));
            assert!(browser.request.is_none());
        }
        action(&mut app, Action::Select(1));
        assert!(
            matches!(app.world_mut().resource_mut::<Browser>().request.take(), Some(Request::Load(p, None)) if p == std::path::Path::new("second"))
        );
        action(&mut app, Action::Properties);
        assert!(matches!(
            app.world_mut().resource_mut::<Browser>().request.take(),
            Some(Request::Properties(_))
        ));
        assert_eq!(click_count(app.world_mut()), 4);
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
                    sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap();
                let (core, lease) = browser
                    .library
                    .create(browser.form.clone(), None, catalog.clone(), 1)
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
                sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap(),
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
    fn world_entry_retains_readiness_if_render_feedback_is_invalidated() {
        let mut game = Session::from_welcome(&Welcome::menu());
        game.resume();
        let mut browser = Browser::new(PathBuf::new(), None);
        browser.begin_entry(&mut game);
        *browser.entering.as_mut().unwrap() -= std::time::Duration::from_secs(2);
        assert!(!browser.entry_ready(false));
        assert!(browser.entry_ready(true));
        game.page = Page::Home;
        assert!(browser.entry_ready(false));
        assert!(browser.cancel_entry());
        browser.begin_entry(&mut game);
        assert!(!browser.entry_ready(false));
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
    #[test]
    fn busy_dialog_tracks_active_operation_and_fades_out() {
        let mut app = App::new();
        let (_tx, rx) = mpsc::sync_channel::<JobResult>(1);
        let mut browser = Browser::new(PathBuf::new(), None);
        browser.worker = Some(Worker {
            cancel: None,
            receiver: Mutex::new(rx),
            thread: None,
        });
        browser.worker_label = Some(Request::Properties(PathBuf::new()).busy_key());
        let mut game = Session::from_welcome(&Welcome::menu());
        game.page = Page::Worlds;
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .insert_resource(browser)
            .insert_resource(game)
            .insert_resource(I18n::new(Some("en-US"), None).unwrap())
            .add_systems(Update, draw);
        app.update();
        let expected = app
            .world()
            .resource::<I18n>()
            .text("ui-busy-loading-properties");
        let dialog = app
            .world_mut()
            .query_filtered::<&sc_ui_hud::ui::panel_motion::Motion, With<BusyDialog>>()
            .single(app.world())
            .unwrap();
        assert!(dialog.open);
        let label = app
            .world_mut()
            .query_filtered::<&Text, With<BusyLabel>>()
            .single(app.world())
            .unwrap();
        assert_eq!(label.0, expected);
        app.world_mut().resource_mut::<Browser>().worker = None;
        app.world_mut().resource_mut::<Browser>().worker_label = None;
        app.update();
        let dialog = app
            .world_mut()
            .query_filtered::<&sc_ui_hud::ui::panel_motion::Motion, With<BusyDialog>>()
            .single(app.world())
            .unwrap();
        assert!(!dialog.open);
    }
}

#[derive(Component, Default)]
pub struct LoadingBar {
    shown: f32,
}
/// Progress follows actual connection, CPU mesh and GPU readiness, never a timer.
pub fn loading_progress(
    client: Res<Client>,
    ready: Res<sc_render::world_ready::Bridge>,
    mut bars: Query<(&mut sc_ui_hud::value_bar_ui::Bar, &mut LoadingBar)>,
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
