//! Shared presentation for the world library.
use crate::server_directory::ServerTarget;
use sc_client::{
    Page,
    Session,
    client::{Client, Welcome},
};
use sc_i18n::i18n::{I18n, Localized};
use sc_ui_hud::ui::{frontend, label as text};
use sc_world::{
    balance::{Balance, Preset},
    extensions::{self, Capabilities, WorldOption},
    horizon::LiveDistance,
    server_management::{
        JoinAccess, DEFAULT_MAX_ONLINE_PLAYERS, MAX_PASSWORD_LEN, MAX_PLAYER_NAME_LEN, SaveSummary,
        valid_max_players,
    },
    world_browser::{PlayerOption, Settings, format_size},
    world_rules::{MAX_WORLD_TEXT_LEN, Mode},
};
use sc_world::server_management::{Action as Remote, CharacterSummary, Status, WorldInfo};
use sc_sim::authority::edit::PlayerEdit;
use sc_world::protocol::PlayerId;
use sc_server::world_library::{Draft, Entry, EntryError, Library};
use bevy::{
    input_focus::InputFocus,
    platform::time::Instant,
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::{Activate, Button},
};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use bevy::{
    text::{EditableText, TextCursorStyle},
    ui_widgets::TextInput,
};
use std::{
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, Mutex, mpsc::Receiver},
};
#[cfg(not(all(target_arch = "wasm32", feature = "web-preview")))]
use std::sync::mpsc;
#[cfg(any(target_os = "android", target_os = "ios", all(target_arch = "wasm32", feature = "web-preview")))]
#[path = "text_dialog.rs"]
pub mod text_dialog;
#[path = "world_options_ui.rs"]
mod options;
pub use options::{Selector, WorldOptionsTab};
#[path = "balance_ui.rs"]
mod balance_ui;
#[path = "world_mods_ui.rs"]
mod world_mods_ui;
#[path = "character_management.rs"]
mod characters;
#[path = "player_setup_ui.rs"]
mod player_setup;
#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
#[path = "web_worlds.rs"]
pub mod web;

#[derive(Clone)]
pub enum PlayerTarget {
    EnterLocal(PathBuf),
    EnterServer(ServerTarget),
    EditLocal,
    EditServer(ServerTarget, [u8; 16]),
}
#[derive(Clone)]
pub struct PlayerForm {
    pub target: PlayerTarget,
    pub name: String,
    pub female: bool,
    pub skin: String,
    pub character_key: Option<String>,
    pub login_open: bool,
    pub login_key: String,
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
    fn new(target: PlayerTarget) -> Self {
        Self::with_profile(
            target,
            sc_world::player_profile::default_name(false).into(),
            false,
            sc_world::player_profile::default_skin(false).into(),
        )
    }
    fn from_character(target: PlayerTarget, actor: &CharacterSummary) -> Self {
        Self::with_profile(target, actor.name.clone(), actor.female, actor.skin.clone())
    }
    fn with_key(mut self, key: Option<String>) -> Self {
        self.character_key = key;
        self
    }
    fn with_profile(target: PlayerTarget, name: String, female: bool, skin: String) -> Self {
        Self {
            target,
            name,
            female,
            skin,
            character_key: None,
            login_open: false,
            login_key: String::new(),
            skin_open: false,
            delete_open: false,
        }
    }
    fn toggle_sex(&mut self) {
        let old_default = sc_world::player_profile::default_name(self.female);
        self.female = !self.female;
        if self.name.trim().is_empty() || self.name.trim() == old_default {
            self.name = sc_world::player_profile::default_name(self.female).into();
        }
        self.skin = sc_world::player_profile::default_skin(self.female).into();
    }
}

#[derive(Clone)]
pub enum JoinProfile {
    /// Direct-connect entry that reads `world-<world_id>.json` after inspecting the server.
    Auto(String),
    New(String, bool, String),
    Resume(String),
    ResumeManual(String),
}

impl JoinProfile {
    pub(crate) fn is_manual_resume(&self) -> bool {
        matches!(self, Self::ResumeManual(_))
    }

    pub(crate) fn is_auto(&self) -> bool {
        matches!(self, Self::Auto(_))
    }

    pub(crate) fn into_parts(self) -> (String, bool, String, Option<String>) {
        match self {
            Self::Auto(name) => (name, false, String::new(), None),
            Self::New(name, female, skin) => (name, female, skin, None),
            // Hello requires a valid name even when the token identifies the character.
            Self::Resume(token) | Self::ResumeManual(token) => (
                sc_world::player_profile::default_name(false).into(),
                false,
                String::new(),
                Some(token),
            ),
        }
    }
}

pub enum Request {
    Connect(ServerTarget, JoinProfile),
    Refresh,
    Create,
    Load(PathBuf, Option<(String, bool, String, Option<String>)>),
    Leave,
    QuitToHome,
    Properties(PathBuf),
    EditPlayer(PathBuf),
    Apply(
        Arc<Draft>,
        sc_world::world_rules::Rules,
        Option<String>,
    ),
    ApplyPlayer(
        Arc<Draft>,
        PlayerEdit,
    ),
    Delete(Entry),
}
impl Request {
    fn failure_mode(&self) -> FailureMode {
        match self {
            Self::Connect(..) | Self::Refresh | Self::Load(..) | Self::Properties(_) | Self::EditPlayer(_) => FailureMode::Open,
            Self::Leave => FailureMode::Leave,
            Self::QuitToHome => FailureMode::Quit,
            _ => FailureMode::Local,
        }
    }
    fn busy_key(&self) -> &'static str {
        match self {
            Self::Refresh => "ui-world-scanning",
            Self::Properties(_) | Self::EditPlayer(_) => "ui-busy-loading-properties",
            Self::Apply(_, _, _) | Self::Leave | Self::QuitToHome => "ui-busy-saving-world",
            Self::ApplyPlayer(_, edit) => match edit {
                PlayerEdit::Delete(_) => "ui-busy-deleting-player",
                PlayerEdit::Update { .. } => "ui-busy-saving-player",
            },
            Self::Delete(_) => "ui-busy-deleting-world",
            Self::Create => "ui-busy-creating-world",
            Self::Load(_, _) => "ui-busy-loading-world",
            Self::Connect(..) => "ui-server-connecting",
        }
    }
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum FailureMode {
    #[default]
    Local,
    Open,
    Leave,
    Quit,
}
enum Job {
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    WebWorld(u32),
    World(Box<(Client, Welcome)>),
    CreatedLocal(PathBuf),
    Listed(Result<(Vec<Entry>, String), String>),
    Properties(Draft),
    EditPlayer(Draft),
    PlayerSaved(Draft),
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
struct AdminPrompt {
    address: SocketAddr,
    world: Option<[u8; 16]>,
    password: String,
}

struct ServerProperties {
    address: SocketAddr,
    password: String,
    world: Option<WorldInfo>,
    read_only: bool,
}

#[derive(Resource)]
pub struct Browser {
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    storage: web::Storage,
    connecting: Option<ServerTarget>,
    connecting_profile: Option<JoinProfile>,
    connecting_join_password: Option<String>,
    mod_download_prompt: Option<(ServerTarget, JoinProfile, Option<String>, String)>,
    mod_download_confirmed: bool,
    admin_prompt: Option<AdminPrompt>,
    pub player_setup: Option<PlayerForm>,
    server_address: String,
    pub(crate) join_password: String,
    pub(crate) max_players: String,
    join_password_prompt: Option<ServerTarget>,
    server_properties: Option<Box<ServerProperties>>,
    server_delete: bool,
    remote_characters: Vec<CharacterSummary>,
    delete_character: Option<PlayerId>,
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    pending_copy: Option<(Page, u32)>,
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    next_copy_id: u32,
    pub request: Option<Request>,
    pub library: Library,
    pub entries: Vec<Entry>,
    pub selected: Option<usize>,
    pub form: Settings,
    capabilities: Capabilities,
    pub error: String,
    error_dialogs: std::collections::VecDeque<String>,
    error_generation: u64,
    worker_failure_mode: FailureMode,
    pub selector: Option<Selector>,
    balance_ui: balance_ui::WeaponList,
    pub(crate) new_world_mods: std::collections::BTreeSet<String>,
    pub(crate) local_mods: sc_world::mods::LocalModInventory,
    pub(crate) remote_mod_cached: std::collections::BTreeMap<String, bool>,
    pub properties: Option<Arc<Draft>>,
    pub discard_open: bool,
    pub delete_confirmation: Option<Entry>,
    options_parent: Option<Page>,
    pub(crate) options_tab: WorldOptionsTab,
    pub(crate) options_description: Option<&'static str>,
    worker: Option<Worker>,
    worker_label: Option<&'static str>,
    entering: Option<Instant>,
    destination: Option<Destination>,
    random: sc_core::noise::Random,
    bind: Option<SocketAddr>,
    started: Instant,
    drawn: Option<Page>,
    scrolls: Vec<(MenuScroll, ScrollPosition)>,
    dirty: bool,
}
impl Browser {
    pub fn new(root: PathBuf, bind: Option<SocketAddr>) -> Self {
        Self {
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            storage: web::Storage::default(),
            connecting: None,
            connecting_profile: None,
            connecting_join_password: None,
            mod_download_prompt: None,
            mod_download_confirmed: false,
            admin_prompt: None,
            player_setup: None,
            server_address: String::new(),
            join_password: String::new(),
            max_players: DEFAULT_MAX_ONLINE_PLAYERS.to_string(),
            join_password_prompt: None,
            server_properties: None,
            server_delete: false,
            remote_characters: Vec::new(),
            delete_character: None,
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            pending_copy: None,
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            next_copy_id: 0,
            request: None,
            library: Library { root },
            entries: Vec::new(),
            selected: None,
            form: Default::default(),
            capabilities: extensions::capabilities(),
            error: String::new(),
            error_dialogs: std::collections::VecDeque::new(),
            error_generation: 0,
            worker_failure_mode: FailureMode::Local,
            selector: None,
            balance_ui: Default::default(),
            new_world_mods: Default::default(),
            local_mods: Default::default(),
            remote_mod_cached: Default::default(),
            properties: None,
            discard_open: false,
            delete_confirmation: None,
            options_parent: None,
            options_tab: WorldOptionsTab::Terrain,
            options_description: None,
            worker: None,
            worker_label: None,
            entering: None,
            destination: None,
            random: sc_core::noise::Random::new(9217),
            bind,
            started: Instant::now(),
            drawn: None,
            scrolls: Vec::new(),
            dirty: true,
        }
    }
    pub fn open(&mut self, game: &mut Session) {
        self.error.clear();
        frontend::navigate(game, Page::Worlds);
        #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
        {
            self.worker_failure_mode = FailureMode::Open;
            self.storage.directory(false);
        }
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
    fn selected_entry(&self) -> Option<&Entry> {
        self.entries.get(self.selected?)
    }
    fn install_entries(&mut self, entries: Vec<Entry>) {
        self.selected = self
            .selected_entry()
            .and_then(|selected| entries.iter().position(|entry| entry.path == selected.path));
        self.entries = entries;
        self.dirty = true;
    }
    pub fn connect(&mut self, address: SocketAddr, name: String) -> Result<(), String> {
        self.request = Some(Request::Connect(
            ServerTarget::Direct(address),
            JoinProfile::Auto(name),
        ));
        Ok(())
    }
    pub(crate) fn new_server_player(&mut self, game: &mut Session, target: ServerTarget) {
        self.open_player_setup(game, PlayerForm::new(PlayerTarget::EnterServer(target)));
    }
    fn open_player_setup(&mut self, game: &mut Session, form: PlayerForm) {
        game.player_female = form.female;
        game.player_skin.clone_from(&form.skin);
        self.player_setup = Some(form);
        self.error.clear();
        self.dirty = true;
        frontend::navigate_quietly(game, Page::PlayerSetup);
    }
    pub(crate) fn refresh_remote_mod_cache(&mut self) {
        let mut cache_status = std::collections::BTreeMap::new();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(world) = self.server_world() {
            let cache_root = self.library.root.join("mod_cache");
            for summary in &world.mods {
                let cached = sc_world::mods::verify_cached_mod(&cache_root, summary).is_some();
                cache_status.insert(summary.content_hash.clone(), cached);
            }
        }
        self.remote_mod_cached = cache_status;
    }
    pub(crate) fn refresh_local_mods(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            match sc_world::mods::inspect_local_mods(&self.library.root.join("mods")) {
                Ok(inventory) => {
                    self.new_world_mods.retain(|id| {
                        inventory.installed.iter().any(|m| {
                            m.manifest.id == *id
                                && m.manifest.kind == sc_world::mods::ModKind::ServerClient
                        })
                    });
                    self.local_mods = inventory;
                }
                Err(error) => {
                    self.error = error;
                }
            }
        }
    }
    pub(crate) fn refresh_world_mods(&mut self) {
        if self.server_world().is_some() {
            self.refresh_remote_mod_cache();
        } else {
            self.refresh_local_mods();
        }
    }
    pub(crate) fn can_edit_world_mods(&self) -> bool {
        self.options_parent == Some(Page::NewWorld)
            && self.server_properties.is_none()
            && !self.is_web_local_world()
    }
    fn new_form(&mut self, capabilities: Capabilities) {
        self.capabilities = capabilities;
        self.form.enter_new(false, &mut self.random);
        self.form.extensions.retain(|id, v| self.capabilities.get(id) == Some(v));
        self.max_players = self.form.max_players.to_string();
        self.new_world_mods.clear();
        self.refresh_local_mods();
    }
    fn prompt_admin(&mut self, address: SocketAddr, world: Option<[u8; 16]>) {
        self.error.clear();
        self.admin_prompt = Some(AdminPrompt {
            address,
            world,
            password: String::new(),
        });
    }

    pub(crate) fn authenticated(&mut self, game: &mut Session, address: SocketAddr, status: Status) {
        let Some(prompt) = self.admin_prompt.take() else { return };
        if game.page != Page::Multiplayer || prompt.address != address
            || status.world.as_ref().map(|world| world.id) != prompt.world
        {
            self.show_error_dialog("ui-server-world-changed".into());
            return;
        }
        self.properties = None;
        self.join_password.clear();
        self.error.clear();
        let page = if let Some(world) = &status.world {
            self.form = Settings::from_rules(&world.rules, world.seed.clone());
            self.max_players = self.form.max_players.to_string();
            self.capabilities = status.capabilities;
            Page::Properties
        } else {
            self.new_form(status.capabilities);
            Page::NewWorld
        };
        self.server_properties = Some(Box::new(ServerProperties {
            address,
            password: prompt.password,
            world: status.world,
            read_only: false,
        }));
        frontend::navigate_quietly(game, page);
    }

    pub(crate) fn finish_server_create(&mut self, game: &mut Session, address: SocketAddr) {
        self.server_properties = None;
        self.join_password.clear();
        self.new_server_player(game, ServerTarget::Direct(address));
    }

    pub(crate) fn authentication_failed(&mut self, error: String) {
        if matches!(error.as_str(), "ui-server-password-invalid" | "ui-server-password-length") {
            self.error = error;
        } else {
            self.admin_prompt = None;
            self.error.clear();
            self.show_error_dialog(error);
        }
    }

    fn server_world(&self) -> Option<&WorldInfo> {
        self.server_properties.as_ref()?.world.as_ref()
    }

    pub(crate) fn is_read_only(&self) -> bool {
        self.server_properties.as_ref().is_some_and(|p| p.read_only)
    }

    fn open_read_only_server_properties(
        &mut self,
        address: SocketAddr,
        world: WorldInfo,
        game: &mut Session,
    ) {
        self.properties = None;
        self.admin_prompt = None;
        self.error.clear();
        self.join_password.clear();
        self.form = Settings::from_rules(&world.rules, world.seed.clone());
        self.max_players = self.form.max_players.to_string();
        self.server_properties = Some(Box::new(ServerProperties {
            address,
            password: String::new(),
            world: Some(world),
            read_only: true,
        }));
        frontend::navigate_quietly(game, Page::Properties);
    }

    fn balance_edit_valid(&self) -> bool {
        self.balance_ui
            .editing.as_ref()
            .is_some_and(|d| d.parse().is_ok())
    }

    pub(crate) fn is_web_local_world(&self) -> bool {
        cfg!(all(target_arch = "wasm32", feature = "web-preview"))
            && self.server_properties.is_none()
    }
    fn original_rules(&self) -> Option<&sc_world::world_rules::Rules> {
        self.server_world()
            .map(|world| &world.rules)
            .or_else(|| self.properties.as_ref().map(|draft| &draft.rules))
    }
    fn can_edit_terrain(&self) -> bool {
        self.options_parent == Some(Page::NewWorld) && !self.is_read_only()
    }
    fn can_edit_seasons(&self) -> bool {
        !self.is_read_only()
            && self.original_rules().is_none_or(|rules| {
                rules.mode == Mode::Creative && self.form.mode == Mode::Creative as u8
            })
    }
    fn has_world_form(&self, page: Page) -> bool {
        page == Page::NewWorld || (page == Page::Properties && self.original_rules().is_some())
    }
    fn has_join_password_edit(&self) -> bool {
        !self.join_password.is_empty() && self.form.join_access == JoinAccess::PasswordRequired
    }
    fn validate_max_players(&self) -> Result<u16, String> {
        self.max_players
            .parse::<u16>()
            .ok()
            .filter(|&value| self.max_players.bytes().all(|c| c.is_ascii_digit()) && valid_max_players(value))
            .ok_or_else(|| "ui-server-max-players-invalid".into())
    }
    fn join_password_for_save(&self) -> Result<Option<&str>, String> {
        use sc_world::server_management::valid_password;
        if self.form.join_access != JoinAccess::PasswordRequired {
            return Ok(None);
        }
        if self.join_password.is_empty() {
            if self.original_rules().is_some_and(|rules| {
                rules.join_access == JoinAccess::PasswordRequired
            }) {
                return Ok(None);
            }
            return Err("ui-server-join-password-required".into());
        }
        if !valid_password(&self.join_password) {
            return Err("ui-server-join-password-length".into());
        }
        Ok(Some(&self.join_password))
    }
    pub fn field_value(&self, field: Field) -> &str {
        match field {
            Field::Address => &self.server_address,
            Field::PlayerName => self.player_setup.as_ref().map_or("", |f| &f.name),
            Field::CharacterKey => self.player_setup.as_ref().map_or("", |f| &f.login_key),
            Field::Password => self.admin_prompt.as_ref().map_or("", |p| &p.password),
            Field::JoinPassword => &self.join_password,
            Field::MaxPlayers => &self.max_players,
            Field::Name => &self.form.name,
            Field::Seed => &self.form.seed,
            Field::BalanceMelee => self.balance_ui.editing.as_ref().map_or("", |d| &d.melee),
            Field::BalanceHack => self.balance_ui.editing.as_ref().map_or("", |d| &d.hack),
            Field::BalanceShovel => self.balance_ui.editing.as_ref().map_or("", |d| &d.shovel),
            Field::BalanceQuarry => self.balance_ui.editing.as_ref().map_or("", |d| &d.quarry),
            Field::BalanceBreakProb => self.balance_ui.editing.as_ref().map_or("", |d| &d.break_prob),
        }
    }

    fn cancel_connection(&mut self) {
        if self.worker.as_ref().is_some_and(|w| w.cancel.is_some()) {
            self.worker = None;
        }
        if matches!(self.request, Some(Request::Connect(..))) {
            self.request = None;
        }
        self.connecting = None;
        self.connecting_profile = None;
        self.connecting_join_password = None;
        self.mod_download_prompt = None;
        self.mod_download_confirmed = false;
        self.admin_prompt = None;
        self.join_password.clear();
        self.join_password_prompt = None;
        self.selector = None;
        self.options_parent = None;
        self.options_tab = WorldOptionsTab::Terrain;
        self.options_description = None;
        self.player_setup = None;
        self.error.clear();
        self.dirty = true;
    }
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    fn take_scroll(&mut self, page: Page) -> (MenuScroll, ScrollPosition) {
        let key = MenuScroll(page);
        let scroll = self
            .scrolls
            .iter()
            .position(|(saved, _)| *saved == key)
            .map(|i| self.scrolls.swap_remove(i))
            .unwrap_or((key, ScrollPosition::DEFAULT));
        // Returning to a list ends the edit session. Server management belongs to the list.
        match page {
            Page::Worlds => self.scrolls.clear(),
            Page::Multiplayer => self.scrolls.retain(|(key, _)| key.0 == Page::ManageServers),
            _ => {}
        }
        scroll
    }

    pub fn show_error_dialog(&mut self, error: String) {
        self.error_dialogs.push_back(error);
    }

    fn dismiss_error_dialog(&mut self) -> bool {
        if self.error_dialogs.pop_front().is_some() {
            self.error_generation = self.error_generation.wrapping_add(1);
            true
        } else {
            false
        }
    }

    fn can_edit_mode(&self) -> bool {
        self.original_rules()
            .is_some_and(|rules| rules.mode != Mode::Cruel && !rules.continent.flat())
    }

    fn characters(&self) -> &[CharacterSummary] {
        self.properties
            .as_ref()
            .map_or(&self.remote_characters, |draft| &draft.characters)
    }

    pub(crate) fn show_characters(
        &mut self,
        game: &mut Session,
        characters: Vec<CharacterSummary>,
    ) {
        self.remote_characters = characters;
        self.error.clear();
        self.dirty = true;
        if game.page != Page::CharacterManagement {
            frontend::navigate_quietly(game, Page::CharacterManagement);
        }
    }

    pub fn end_server_properties(&mut self) {
        self.remote_characters.clear();
        self.delete_character = None;
        self.server_properties = None;
        self.server_delete = false;
        self.player_setup = None;
        self.admin_prompt = None;
        self.join_password.clear();
        self.dirty = true;
    }

    pub fn busy(&self) -> bool {
        #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
        if self.storage.pending {
            return true;
        }
        self.worker.is_some() || self.entering.is_some()
    }
    pub fn busy_key(&self) -> Option<&'static str> {
        self.busy()
            .then_some(self.worker_label.unwrap_or("ui-world-loading"))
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
#[require(bevy::ui_widgets::ScrollArea)]
pub struct MenuScroll(Page);
#[derive(Component)]
pub struct BusyDialog;
#[derive(Component)]
pub struct BusyLabel;
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum MenuDialog {
    Error(u64),
    List(Selector),
    Skin(bool),
    BalanceWeaponEdit(u16),
    JoinPassword,
    ModDownload,
    ServerPassword,
    LoginCharacterKey,
    PlayerDelete,
    SavedCharacterDelete(PlayerId),
    ServerDelete,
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
    ManageCharacters,
    DeleteSavedCharacter(PlayerId),
    PlayerSex,
    PlayerSkinOpen,
    PlayerSkinChoose(usize),
    PlayerPlay,
    PlayerApply,
    PlayerDelete,
    PlayerLoginOpen,
    PlayerLoginConfirm,
    CopyOwnerKey,
    CopyCharacterKey(PlayerId),
    Authenticate,
    ViewServerProperties,
    Play,
    Create,
    OpenList(Selector),
    Choose(u8),
    Properties,
    Apply,
    Discard,
    KeepEditing,
    Delete,
    ConfirmDelete,
    CancelDelete,
    Options,
    Terrain(u8),
    Surface(i32),
    Ocean,
    Seasons,
    Supernatural,
    PlayerOption(PlayerOption),
    Extension(&'static WorldOption),
    ChooseJoinAccess(JoinAccess),
    ChooseBalance(Preset),
    ChooseLiveTerrain(LiveDistance),
    OpenBalanceWeapons,
    BalanceWeaponRow(u16),
    SaveBalanceWeapon,
    CloseBalanceEdit,
    WorldOptionsTab(WorldOptionsTab),
    ToggleWorldMod,
    RefreshWorldMods,
    OpenWorldModsFolder,
    ConfirmJoinPassword,
    ConfirmModDownload,
}
impl Action {
    fn option_enabled(self, page: Page, browser: &Browser) -> bool {
        if browser.is_read_only() && self.requires_write() {
            return false;
        }
        match self {
            Self::Ocean => Selector::Surface.enabled(page, browser),
            Self::Seasons => browser.can_edit_seasons(),
            Self::OpenList(selector) => selector.enabled(page, browser),
            _ => true,
        }
    }

    fn requires_write(self) -> bool {
        matches!(
            self,
            Self::Apply
                | Self::OpenList(_)
                | Self::Choose(_)
                | Self::Delete
                | Self::ManageCharacters
                | Self::Terrain(_)
                | Self::Surface(_)
                | Self::Ocean
                | Self::Seasons
                | Self::Supernatural
                | Self::PlayerOption(_)
                | Self::Extension(_)
                | Self::ChooseJoinAccess(_)
                | Self::ChooseBalance(_)
                | Self::ChooseLiveTerrain(_)
                | Self::SaveBalanceWeapon
        )
    }
}
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Address,
    PlayerName,
    CharacterKey,
    Password,
    JoinPassword,
    MaxPlayers,
    Name,
    Seed,
    BalanceMelee,
    BalanceHack,
    BalanceShovel,
    BalanceQuarry,
    BalanceBreakProb,
}
#[derive(Component)]
pub struct ErrorLabel;
#[derive(Component)]
pub struct DialogErrorLabel;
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
enum FieldDisplay {
    Value(Entity),
    JoinDescription,
}

impl Field {
    fn label_key(self) -> &'static str {
        match self {
            Self::Name => "ui-world-name",
            Self::Seed => "ui-world-seed",
            Self::Address => "ui-server-address",
            Self::PlayerName => "ui-player-name",
            Self::CharacterKey => "ui-character-key",
            Self::Password => "ui-server-password",
            Self::JoinPassword => "ui-server-join-password",
            Self::MaxPlayers => "ui-option-max-players",
            Self::BalanceMelee => "ui-balance-melee",
            Self::BalanceHack => "ui-balance-hack",
            Self::BalanceShovel => "ui-balance-shovel",
            Self::BalanceQuarry => "ui-balance-quarry",
            Self::BalanceBreakProb => "ui-balance-break-prob",
        }
    }

    fn limit(self) -> usize {
        match self {
            Self::Name | Self::Seed => MAX_WORLD_TEXT_LEN,
            Self::Address => 64,
            Self::PlayerName => MAX_PLAYER_NAME_LEN,
            Self::CharacterKey => 96,
            Self::Password | Self::JoinPassword => MAX_PASSWORD_LEN,
            Self::MaxPlayers => 32,
            Self::BalanceMelee
            | Self::BalanceHack
            | Self::BalanceShovel
            | Self::BalanceQuarry
            | Self::BalanceBreakProb => 16,
        }
    }

    fn is_password(self) -> bool {
        matches!(self, Self::Password | Self::JoinPassword)
    }

    fn display(self, value: &str) -> String {
        match self {
            Self::Password => "•".repeat(value.chars().count()),
            Self::JoinPassword => "*".repeat(value.chars().count()),
            _ => value.to_owned(),
        }
    }

    fn normalize(self, value: &mut String) {
        value.retain(sc_world::world_rules::valid_name_char);
        if self.is_password() {
            value.truncate(value.floor_char_boundary(self.limit()));
        } else if let Some((end, _)) = value.char_indices().nth(self.limit()) {
            value.truncate(end);
        }
    }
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
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    if let Some((page, id)) = world.resource::<Browser>().pending_copy {
        if world.resource::<Session>().page != page {
            world.resource_mut::<Browser>().pending_copy = None;
        } else if let Some(copied) = text_dialog::web_take_copy_result(id) {
            let mut browser = world.resource_mut::<Browser>();
            browser.pending_copy = None;
            browser.error = if copied {
                "ui-character-key-copied"
            } else {
                "ui-character-key-copy-failed"
            }
            .into();
        }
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
        let failure_mode = {
            let mut browser = world.resource_mut::<Browser>();
            browser.worker_label = None;
            std::mem::take(&mut browser.worker_failure_mode)
        };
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
                    warn!("World recovery failed: {warning}");
                    browser.error = "ui-world-recovery-warning".into();
                }
            }
            Ok(Job::Listed(Err(error))) => {
                let mut browser = world.resource_mut::<Browser>();
                browser.show_error_dialog(error);
                browser.dirty = true;
            }
            Ok(Job::World(connection)) => {
                {
                    let mut browser = world.resource_mut::<Browser>();
                    browser.player_setup = None;
                    browser.connecting = None;
                    browser.connecting_profile = None;
                    browser.connecting_join_password = None;
                    browser.mod_download_prompt = None;
                    browser.mod_download_confirmed = false;
                    browser.join_password.clear();
                }
                let (client, welcome) = *connection;
                if let Some(hooks) = world
                    .get_resource::<sc_client::bridge::WorldSessionHooks>()
                    .copied()
                    && let Err(error) = (hooks.enter)(world, client, welcome)
                {
                    world.resource_mut::<Browser>().show_error_dialog(error);
                    return;
                }
                world.resource_scope(|world, mut browser: Mut<Browser>| {
                    let mut game = world.resource_mut::<Session>();
                    game.resume();
                    browser.begin_entry(&mut game);
                });
            }
            Ok(Job::CreatedLocal(path)) => {
                world.resource_scope(|world, mut browser: Mut<Browser>| {
                    browser.join_password.clear();
                    let mut game = world.resource_mut::<Session>();
                    let form = PlayerForm::new(PlayerTarget::EnterLocal(path));
                    browser.open_player_setup(&mut game, form);
                });
            }
            Ok(Job::EditPlayer(draft)) => {
                let Some(owner) = draft.owner() else {
                    world.resource_mut::<Browser>().request = Some(Request::Refresh);
                    return;
                };
                let form = PlayerForm::from_character(PlayerTarget::EditLocal, owner)
                    .with_key(draft.token(owner.id).map(ToOwned::to_owned));
                world.resource_scope(|world, mut browser: Mut<Browser>| {
                    browser.properties = Some(Arc::new(draft));
                    browser.open_player_setup(&mut world.resource_mut::<Session>(), form);
                });
            }
            Ok(Job::PlayerSaved(draft))
                if world.resource::<Session>().page == Page::CharacterManagement =>
            {
                let mut browser = world.resource_mut::<Browser>();
                if let Some(index) = browser.selected
                    && let Some(entry) = browser.entries.get_mut(index)
                {
                    entry.has_owner = draft.owner().is_some();
                }
                browser.properties = Some(Arc::new(draft));
                browser.dirty = true;
                browser.error.clear();
            }
            Ok(Job::Properties(draft)) => {
                let mut browser = world.resource_mut::<Browser>();
                browser.capabilities = extensions::capabilities();
                browser.form = Settings::from_rules(&draft.rules, draft.seed.clone());
                browser.max_players = browser.form.max_players.to_string();
                browser.properties = Some(Arc::new(draft));
                browser.dirty = true;
                frontend::navigate_quietly(&mut world.resource_mut::<Session>(), Page::Properties);
            }
            Ok(Job::Closed | Job::PlayerSaved(_)) => {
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
            Err(error) if failure_mode != FailureMode::Open => {
                report_local_failure(world, failure_mode, error);
            }
            Err(error) => {
                let (target, profile, pending_password) = {
                    let mut browser = world.resource_mut::<Browser>();
                    (
                        browser.connecting.take(),
                        browser.connecting_profile.take(),
                        browser.connecting_join_password.take(),
                    )
                };
                if let Some(list) = error.strip_prefix("ui-server-mod-download-required:")
                    && let (Some(target), Some(profile)) = (target, profile)
                {
                    if world.resource::<Session>().page == Page::Loading {
                        frontend::fade_to(&mut world.resource_mut::<Session>(), Page::Multiplayer);
                    }
                    let mut browser = world.resource_mut::<Browser>();
                    browser.mod_download_prompt =
                        Some((target, profile, pending_password, list.to_owned()));
                    browser.dirty = true;
                    return;
                }
                let manual_login = world
                    .resource::<Browser>()
                    .player_setup
                    .as_ref()
                    .is_some_and(|form| form.login_open);
                if manual_login {
                    let mut browser = world.resource_mut::<Browser>();
                    browser.error = error;
                    browser.dirty = true;
                    frontend::fade_to(&mut world.resource_mut::<Session>(), Page::PlayerSetup);
                    return;
                }
                if let Some(target) = target
                    && error == "Invalid resume credential"
                {
                    if let Some(mut directory) =
                        world.get_resource_mut::<crate::server_directory::Directory>()
                    {
                        directory.online.remove(&target.address());
                        directory.refresh();
                    } else {
                        world.resource_scope(|world, mut browser: Mut<Browser>| {
                            browser.new_server_player(&mut world.resource_mut::<Session>(), target);
                            browser.error = error;
                        });
                        return;
                    }
                }
                if target.is_some() || world.resource::<Session>().page == Page::Loading {
                    frontend::fade_to(
                        &mut world.resource_mut::<Session>(),
                        if target.is_some() { Page::Multiplayer } else { Page::Worlds },
                    );
                }
                let mut browser = world.resource_mut::<Browser>();
                browser.player_setup = None;
                browser.join_password.clear();
                if error == "ui-server-world-missing"
                    && let Some(ServerTarget::Direct(address)) = target
                {
                    browser.prompt_admin(address, None);
                    return;
                }
                if matches!(
                    error.as_str(),
                    "ui-server-join-password-required" | "ui-server-join-password-invalid"
                ) {
                    browser.join_password_prompt = target;
                    browser.error = error;
                } else {
                    warn!("World operation failed: {error}");
                    browser.show_error_dialog(error);
                }
                browser.dirty = true;
            }
        }
    }
    if world.resource::<Browser>().entering.is_some() {
        let client = world.resource::<Client>();
        if !client.connected && !client.reconnecting() {
            let error = world.resource::<Session>().notice.clone();
            let mut browser = world.resource_mut::<Browser>();
            browser.entering = None;
            browser.destination = None;
            browser.request = Some(Request::Leave);
            browser.show_error_dialog(error);
        } else if client.connected {
            let ready = world
                .resource::<sc_render::world_ready::Bridge>()
                .status()
                .ready;
            if world.resource_mut::<Browser>().entry_ready(ready) {
                let mut browser = world.resource_mut::<Browser>();
                let Some(destination) = browser.destination.take() else {
                    browser.entering = None;
                    browser.show_error_dialog("World entry destination is missing".into());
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
    if let Request::Connect(target, profile) = request {
        let address = target.address();
        let (route, expected_world) = {
            let dir = world.resource::<crate::server_directory::Directory>();
            let Some(route) = dir.web_route(address) else {
                let mut browser = world.resource_mut::<Browser>();
                browser.show_error_dialog("ui-server-not-registered".into());
                browser.mark_dirty();
                return;
            };
            let expected_world = dir
                .compatible_online(address)
                .and_then(|s| s.world.as_ref())
                .map(|w| w.id);
            (route, expected_world)
        };
        let mut browser = world.resource_mut::<Browser>();
        if !profile.is_manual_resume() {
            browser.player_setup = None;
        }
        let password = if profile.is_manual_resume() {
            browser.join_password.clone()
        } else {
            std::mem::take(&mut browser.join_password)
        };
        world.resource_scope(|world, mut online: Mut<crate::web_multiplayer::Online>| {
            online.join(
                address,
                route,
                profile,
                expected_world,
                password,
                &mut world.resource_mut::<Session>(),
            );
        });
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
    let failure_mode = request.failure_mode();
    if let Request::Connect(target, profile) = request {
        let credential = target.credentials(&world.resource::<Browser>().library.root);
        let (join_password, allow_mod_download) = {
            let mut browser = world.resource_mut::<Browser>();
            let allow = std::mem::take(&mut browser.mod_download_confirmed);
            let value = if profile.is_manual_resume() {
                browser.join_password.clone()
            } else {
                std::mem::take(&mut browser.join_password)
            };
            ((!value.is_empty()).then_some(value), allow)
        };
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        {
            let mut browser = world.resource_mut::<Browser>();
            browser.connecting = Some(target);
            browser.connecting_profile = Some(profile.clone());
            browser.connecting_join_password.clone_from(&join_password);
        }
        let expected_world = world
            .get_resource::<crate::server_directory::Directory>()
            .and_then(|dir| match target {
                ServerTarget::Direct(addr) => {
                    dir.compatible_online(addr)?.world.as_ref().map(|w| w.id)
                }
                #[cfg(not(target_arch = "wasm32"))]
                ServerTarget::Lan(_, id) => Some(id),
            });
        let disabled_client_mods = world
            .get_resource::<sc_client::options::Options>()
            .map(|o| o.disabled_client_mods.clone())
            .unwrap_or_default();
        let thread = std::thread::Builder::new()
            .name("Join server".into())
            .spawn(move || {
                let manual = profile.is_manual_resume();
                let auto_resume = profile.is_auto();
                let (name, female, skin, token) = profile.into_parts();
                let result = Client::remote_with_client_mods(
                    target.address(),
                    (name, female, skin),
                    &credential,
                    token,
                    auto_resume,
                    manual,
                    expected_world,
                    join_password,
                    allow_mod_download,
                    &disabled_client_mods,
                    Some(&worker_cancel),
                )
                .map(|c| Job::World(Box::new(c)));
                let _ = tx.send(result);
            });
        let label = "ui-server-connecting";
        let mut browser = world.resource_mut::<Browser>();
        match thread {
            Ok(thread) => {
                browser.worker_label = Some(label);
                browser.worker_failure_mode = failure_mode;
                browser.worker = Some(Worker {
                    cancel: Some(cancel),
                    receiver: Mutex::new(rx),
                    thread: Some(thread),
                })
            }
            Err(e) => {
                browser.connecting = None;
                browser.worker_label = None;
                browser.show_error_dialog(e.to_string());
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
        let mut browser = world.resource_mut::<Browser>();
        match browser.validate_max_players().and_then(|max_players| {
            browser.form.max_players = max_players;
            browser.join_password_for_save().map(|password| password.map(str::to_owned))
        }) {
            Ok(password) => password,
            Err(error) => {
                browser.error = error;
                browser.dirty = true;
                return;
            }
        }
    } else {
        None
    };
    let (library, settings, selected_mods, elapsed, bind) = {
        let b = world.resource::<Browser>();
        (
            b.library.clone(),
            b.form.clone(),
            b.new_world_mods.clone(),
            b.started.elapsed().as_millis() as u64,
            b.bind,
        )
    };
    let disabled_client_mods = world
        .get_resource::<sc_client::options::Options>()
        .map(|o| o.disabled_client_mods.clone())
        .unwrap_or_default();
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
                        #[cfg(not(target_arch = "wasm32"))]
                        sc_client::visits::delete_local(entry.world_id);
                        return Ok(Job::Closed);
                    }
                    Request::EditPlayer(path) => {
                        return library.properties(&path, &catalog).map(Job::EditPlayer);
                    }
                    Request::Properties(path) => {
                        return library.properties(&path, &catalog).map(Job::Properties);
                    }
                    Request::Apply(draft, rules, join_password) => {
                        library.apply_properties(&draft, rules, join_password.as_deref(), &catalog)?;
                        return Ok(Job::Closed);
                    }
                    Request::ApplyPlayer(draft, edit) => {
                        return library
                            .apply_player(&draft, edit, &catalog)
                            .map(Job::PlayerSaved);
                    }
                    Request::Create => {
                        let (core, _lease) = library.create(
                            settings,
                            create_join_password.as_deref(),
                            &selected_mods,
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
                    (core.join_policy().access() != JoinAccess::NotAllowed)
                        .then(|| std::net::SocketAddr::from(([0, 0, 0, 0], 0)))
                });
                let (profile, resume_override) = match profile {
                    Some((name, female, skin, resume)) => (Some((name, female, skin)), resume),
                    None => (None, None),
                };
                let (host, io, resume, local_mods) = sc_server::server::start_local_with_lock(
                    core,
                    bind,
                    lease,
                    &disabled_client_mods,
                )?;
                Client::connect_local(host, io, profile, resume_override.or(resume), local_mods)
                    .map(|connection| Job::World(Box::new(connection)))
            })();
            let _ = tx.send(result);
        });
    match job {
        Ok(thread) => {
            let mut browser = world.resource_mut::<Browser>();
            browser.dirty = true;
            browser.worker_label = Some(label);
            browser.worker_failure_mode = failure_mode;
            browser.worker = Some(Worker {
                cancel: None,
                receiver: Mutex::new(rx),
                thread: Some(thread),
            })
        }
        Err(error) => {
            let loading = world.resource::<Session>().page == Page::Loading;
            world.resource_mut::<Browser>().worker_label = None;
            if failure_mode == FailureMode::Open {
                world.resource_mut::<Browser>().show_error_dialog(error.to_string());
                if loading {
                    world.resource_mut::<Session>().page = Page::Worlds;
                }
            } else {
                report_local_failure(world, failure_mode, error.to_string());
            }
        }
    }
}
fn report_local_failure(world: &mut World, mode: FailureMode, error: String) {
    match mode {
        FailureMode::Leave => {
            warn!("World shutdown failed: {error}");
            frontend::fade_to(&mut world.resource_mut::<Session>(), Page::Worlds);
            let mut browser = world.resource_mut::<Browser>();
            browser.error = "ui-world-save-failed".into();
            browser.request = Some(Request::Refresh);
        }
        FailureMode::Quit => {
            warn!("World shutdown failed: {error}");
            let message = world.resource::<I18n>().text("ui-world-save-failed");
            let mut game = world.resource_mut::<Session>();
            game.notice = message;
            frontend::fade_to(&mut game, Page::Home);
        }
        FailureMode::Local | FailureMode::Open => {
            warn!("World operation failed: {error}");
            world.resource_mut::<Browser>().error = error;
        }
    }
}
fn localized(key: &'static str, size: f32) -> impl Bundle {
    (text("", size), Localized(key))
}

fn mode_description(locale: &I18n, mode: u8) -> impl Bundle {
    let description = locale.mode_description(Mode::ALL[mode as usize]);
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
fn form_row(
    p: &mut ChildSpawnerCommands,
    label: &'static str,
    control: impl FnOnce(&mut ChildSpawnerCommands),
) {
    p.spawn(Node {
        align_items: AlignItems::Center,
        column_gap: px(20.),
        ..default()
    })
    .with_children(|p| {
        p.spawn((
            localized(label, 24.),
            Node { width: px(280.), ..default() },
        ));
        control(p);
    });
}

fn field(p: &mut ChildSpawnerCommands, field: Field, value: &str) {
    field_enabled(p, field, value, true);
}

fn field_enabled(p: &mut ChildSpawnerCommands, field: Field, value: &str, enabled: bool) {
    form_row(p, field.label_key(), |p| {
        text_field(p, field, value, px(400.), enabled);
    });
}

fn text_field(p: &mut ChildSpawnerCommands, field: Field, value: &str, width: Val, enabled: bool) {
    let player = field == Field::PlayerName;
    let size = if player { 26. } else { 30. };
    let height = if player { 48. } else { 50. };
    p.spawn(Node {
        width,
        height: px(if player || !enabled { height } else { 60. }),
        align_items: AlignItems::Center,
        overflow: Overflow::clip(),
        ..default()
    })
    .with_children(|p| {
        let mut input = p.spawn((
            Node {
                width: percent(100.),
                height: px(height),
                padding: UiRect::horizontal(px(10.)),
                border: UiRect::all(px(2.)),
                ..default()
            },
            BackgroundColor(if enabled {
                Color::srgb_u8(28, 29, 28)
            } else {
                Color::srgb_u8(20, 21, 20)
            }),
            BorderColor::all(if enabled {
                Color::srgb_u8(100, 104, 100)
            } else {
                Color::srgb_u8(62, 64, 62)
            }),
        ));
        if !enabled {
            if !field.is_password() {
                input.with_child((
                    text(value, size),
                    TextColor(Color::srgb_u8(128, 128, 128)),
                    TextLayout::no_wrap(),
                ));
            }
            return;
        }
        input.insert(field);
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        input
            .insert((
                TextInput,
                bevy::input_focus::tab_navigation::TabIndex(i32::from(
                    field == Field::Seed || field.is_password(),
                )),
                EditableText::new(value),
                TextCursorStyle::default(),
                TextFont::from_font_size(size),
                TextColor(if field.is_password() { Color::NONE } else { Color::WHITE }),
            ))
            .observe(edited);
        #[cfg(any(target_os = "android", target_os = "ios", all(target_arch = "wasm32", feature = "web-preview")))]
        input.observe(text_dialog::open);
        let target = input.id();
        if cfg!(any(target_os = "android", target_os = "ios")) || field.is_password() {
            let size = if field.is_password() { 24. } else { size };
            p.spawn((
                FieldDisplay::Value(target),
                sc_ui_hud::ui::text(field.display(value), size),
                Pickable::IGNORE,
                TextLayout::no_wrap(),
                Node {
                    position_type: PositionType::Absolute,
                    left: px(12.),
                    right: px(12.),
                    overflow: Overflow::clip(),
                    ..default()
                },
            ));
        }
        if field == Field::Seed {
            p.spawn((
                SeedHint,
                sc_ui_hud::ui::text("", 18.),
                Localized("ui-world-seed-hint"),
                Pickable::IGNORE,
                TextColor(Color::srgb_u8(96, 96, 96)),
                Node {
                    position_type: PositionType::Absolute,
                    left: px(10.),
                    top: px(13.),
                    ..default()
                },
            ));
        }
    });
}

fn sidebar_title(page: Page, browser: &Browser, locale: &I18n) -> String {
    match page {
        Page::Worlds if browser.entries.is_empty() => locale.text("ui-world-none"),
        Page::Worlds => {
            let mut args = fluent_bundle::FluentArgs::new();
            args.set("count", browser.entries.len());
            args.set("size", format_size(browser.entries.iter().map(|entry| entry.bytes).sum(), 2));
            locale.format("ui-world-summary", Some(&args))
        }
        Page::NewWorld if browser.server_properties.is_some() => locale.text("ui-server-setup-title"),
        Page::NewWorld => locale.text("ui-world-new-title"),
        Page::Properties => locale.text("ui-world-properties-title"),
        Page::WorldOptions => locale.text("ui-world-options-title"),
        Page::BalanceWeapons => locale.text("ui-balance-weapons-title"),
        Page::CharacterManagement => locale.text("ui-character-management"),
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

fn version_text(locale: &I18n, key: &str, version: u32) -> String {
    let mut args = fluent_bundle::FluentArgs::new();
    args.set("version", version);
    locale.format(key, Some(&args))
}

fn entry_error_text(error: &EntryError, locale: &I18n) -> String {
    match error {
        EntryError::UnsupportedVersion(version) => {
            version_text(locale, "ui-world-unsupported-version", *version)
        }
        EntryError::Unreadable(_) => locale.text("ui-world-damaged"),
    }
}

#[derive(Debug, PartialEq)]
struct PlayerCount {
    text: String,
    locked: bool,
}

fn world_details(
    locale: &I18n,
    save: Option<SaveSummary>,
    mode: Mode,
    access: JoinAccess,
    players: Option<(usize, u16)>,
) -> (String, Option<PlayerCount>) {
    let mut fields = Vec::with_capacity(3);
    if let Some(save) = save {
        fields.push(format_size(save.bytes, 3));
        if let Some(saved) = chrono::DateTime::from_timestamp(save.saved_unix_seconds, 0) {
            let format = match locale.code() {
                "zh-CN" => "%Y-%m-%d %H:%M",
                _ => "%d %b %Y %H:%M",
            };
            fields.push(saved.with_timezone(&chrono::Local).format(format).to_string());
        }
    }
    fields.push(locale.mode_name(mode));
    let count = players
        .filter(|_| access != JoinAccess::NotAllowed)
        .map(|(online, max)| PlayerCount {
            text: format!("{online}/{max}"),
            locked: access == JoinAccess::PasswordRequired,
        });
    (fields.join(" | "), count)
}

fn server_details(
    locale: &I18n,
    name: &str,
    group: Option<&str>,
    address: SocketAddr,
    version: Option<u32>,
) -> (String, String) {
    let mut endpoint = Vec::with_capacity(3);
    if let Some(group) = group {
        endpoint.push(locale.text(group));
    }
    endpoint.push(address.to_string());
    // Unnamed worlds and offline servers use the group or address as their title.
    let title = if name.is_empty() { endpoint.remove(0) } else { name.to_owned() };
    if let Some(version) = version {
        endpoint.push(version_text(locale, "ui-server-version", version));
    }
    (title, endpoint.join(", "))
}

fn lock_icon(p: &mut ChildSpawnerCommands, color: Color) {
    p.spawn((Node {
        width: px(12.), height: px(15.), flex_shrink: 0.,
        margin: UiRect::right(px(4.)),
        flex_direction: FlexDirection::Column, align_items: AlignItems::Center,
        ..default()
    }, Pickable::IGNORE)).with_children(|p| {
        p.spawn((Node {
            width: px(10.), height: px(7.),
            border: UiRect::new(px(2.), px(2.), px(2.), px(0.)),
            border_radius: BorderRadius::top(px(5.)),
            ..default()
        }, BorderColor::all(color), Pickable::IGNORE));
        p.spawn((Node {
            width: px(12.), height: px(8.),
            border_radius: BorderRadius::all(px(2.)),
            ..default()
        }, BackgroundColor(color), Pickable::IGNORE));
    });
}

pub(super) fn list_hint(p: &mut ChildSpawnerCommands, key: &'static str) {
    p.spawn(Node {
        flex_grow: 1.,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        padding: UiRect::axes(px(20.), px(10.)),
        ..default()
    })
    .with_child((
        localized(key, 18.),
        TextColor(Color::srgb_u8(128, 128, 128)),
        TextLayout::justify(Justify::Center),
    ));
}

fn world_row(
    p: &mut ChildSpawnerCommands,
    assets: &AssetServer,
    action: Action,
    selected: bool,
    name: &str,
    (summary, players, endpoint): (&str, Option<PlayerCount>, &str),
    detail_color: Color,
) {
    p.spawn((
        Button,
        action,
        Node {
            width: percent(100.),
            min_height: px(56.),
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
            p.spawn(Node {
                min_width: px(0.),
                overflow: Overflow::clip(),
                ..default()
            })
            .with_child((text(name, 24.), TextLayout::no_wrap()));
            p.spawn(Node {
                align_items: AlignItems::Center,
                flex_wrap: FlexWrap::Wrap,
                ..default()
            })
            .with_children(|p| {
                let detail = |p: &mut ChildSpawnerCommands, s: &str| {
                    p.spawn((text(s, 18.), TextColor(detail_color)));
                };
                if !summary.is_empty() {
                    detail(p, summary);
                }
                if let Some(count) = players {
                    p.spawn(Node { align_items: AlignItems::Center, flex_shrink: 0., ..default() })
                        .with_children(|p| {
                            detail(p, " | ");
                            if count.locked {
                                lock_icon(p, detail_color);
                            }
                            detail(p, &count.text);
                        });
                }
                if summary.is_empty() {
                    detail(p, endpoint);
                } else if !endpoint.is_empty() {
                    detail(p, &format!(" | {endpoint}"));
                }
            });
        });
    })
    .observe(activate);
}

fn error_label(p: &mut ChildSpawnerCommands) {
    p.spawn((
        ErrorLabel,
        text("", 20.),
        TextColor(Color::srgb(1., 0.3, 0.3)),
    ));
}

fn list_footer(p: &mut ChildSpawnerCommands, page: Page) {
    error_label(p);
    p.spawn(Node {
        width: percent(100.),
        column_gap: px(8.),
        align_items: AlignItems::FlexStart,
        ..default()
    })
    .with_children(|p| {
        if page == Page::ManageServers {
            button(p, "ui-server-add", 160., Action::AddServer);
            button(p, "ui-server-remove", 160., Action::RemoveServer);
            return;
        }
        p.spawn(Node {
            flex_grow: 1.,
            flex_basis: px(0.),
            min_width: px(0.),
            column_gap: px(8.),
            row_gap: px(8.),
            flex_wrap: FlexWrap::Wrap,
            ..default()
        })
        .with_children(|p| {
            if page == Page::Worlds {
                button(p, "ui-world-play", 132., Action::Play);
                button(p, "ui-world-new", 148., Action::New);
                #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
                button(p, "ui-world-directory", 244., Action::Directory);
            } else {
                button(p, "ui-world-play", 132., Action::PlayServer);
                button(p, "ui-server-manage", 190., Action::ManageServers);
                button(p, "ui-server-list-refresh", 132., Action::RefreshServers);
            }
        });
        p.spawn(Node {
            column_gap: px(8.),
            flex_shrink: 0.,
            ..default()
        })
        .with_children(|p| {
            let properties = if page == Page::Worlds {
                Action::Properties
            } else {
                Action::ServerProperties
            };
            button(p, "ui-player", 132., Action::EditPlayer);
            button(p, "ui-world-properties", 52., properties);
        });
    });
}

fn server_list(
    p: &mut ChildSpawnerCommands,
    directory: &crate::server_directory::Directory,
    browser: &Browser,
    locale: &I18n,
    assets: &AssetServer,
    scroll: (MenuScroll, ScrollPosition),
) {
    let MenuScroll(page) = scroll.0;
    let managing = page == Page::ManageServers;
    if managing {
        field(p, Field::Address, &browser.server_address);
    }
    p.spawn(frontend::list_panel())
        .insert(scroll)
        .with_children(|p| {
        if !managing && !directory.has_any_world() {
            let key = if directory.scanning() {
                "ui-server-discovering"
            } else {
                "ui-server-list-empty"
            };
            list_hint(p, key);
        }
        use sc_transport::server_connection::Inspection;
        let green = Color::srgb_u8(124, 197, 114);
        let red = Color::srgb_u8(224, 108, 108);
        let incompatible = locale.text("ui-server-version-incompatible");
        let mut row = |address, group, version, name: &str, (summary, players): (String, _), color| {
            let (title, endpoint) = server_details(locale, name, group, address, version);
            world_row(
                p, assets, Action::SelectServer(address), directory.selected == Some(address),
                &title, (&summary, players, &endpoint), color,
            );
        };
        #[cfg(not(target_arch = "wasm32"))]
        if !managing {
            for (&address, beacon) in &directory.lan {
                let (details, color) = if beacon.version == sc_world::protocol::VERSION {
                    let players = Some((beacon.players, beacon.max_players));
                    (world_details(locale, beacon.save, beacon.mode, beacon.join_access, players), green)
                } else {
                    ((incompatible.clone(), None), red)
                };
                row(
                    address, Some("ui-server-lan"), Some(beacon.version),
                    &beacon.name, details, color,
                );
            }
        }
        let mut server = |address| {
            let group = directory.label(address);
            let (version, details, color) = match directory.online.get(&address) {
                Some(Inspection::Compatible(status)) => {
                    let version = Some(status.version);
                    if let Some(world) = &status.world {
                        let details = world_details(
                            locale, world.save, world.rules.mode, world.rules.join_access,
                            Some((world.players, world.rules.max_players)),
                        );
                        return row(
                            address, group, version, &world.rules.name, details,
                            if world.character.is_some() { green } else { Color::srgb_u8(217, 181, 108) },
                        );
                    }
                    (version, locale.text("ui-server-world-uncreated"), Color::srgb_u8(153, 180, 221))
                }
                Some(Inspection::Incompatible(v)) => (Some(*v), incompatible.clone(), red),
                Some(Inspection::LegacyIncompatible) => (None, incompatible.clone(), red),
                None => (None, String::new(), Color::srgb_u8(160, 160, 160)),
            };
            row(address, group, version, "", (details, None), color);
        };
        if managing {
            for &address in directory.addresses() {
                server(address);
            }
        } else {
            for &address in directory.online.keys().filter(|&&a| !directory.is_lan(a)) {
                server(address);
            }
        }
    });
    list_footer(p, page);
}

fn active_busy_key(
    game: &Session,
    browser: &Browser,
    directory: Option<&crate::server_directory::Directory>,
) -> Option<&'static str> {
    if frontend::fading_out(game) || game.page == Page::Loading || !browser.error_dialogs.is_empty() {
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
    if frontend::fading_out(game) {
        None
    } else if !browser.error_dialogs.is_empty() {
        Some(MenuDialog::Error(browser.error_generation))
    } else if game.page == Page::BalanceWeapons
        && let Some(draft) = &browser.balance_ui.editing
    {
        Some(MenuDialog::BalanceWeaponEdit(draft.id))
    } else if let Some(selector) = browser.selector {
        Some(MenuDialog::List(selector))
    } else if game.page == Page::PlayerSetup
        && let Some(form) = &browser.player_setup
        && form.skin_open
    {
        Some(MenuDialog::Skin(form.female))
    } else if browser.join_password_prompt.is_some() {
        Some(MenuDialog::JoinPassword)
    } else if browser.mod_download_prompt.is_some() {
        Some(MenuDialog::ModDownload)
    } else if browser.admin_prompt.is_some() {
        Some(MenuDialog::ServerPassword)
    } else if browser
        .player_setup
        .as_ref()
        .is_some_and(|form| form.login_open)
    {
        Some(MenuDialog::LoginCharacterKey)
    } else if browser
        .player_setup
        .as_ref()
        .is_some_and(|form| form.delete_open)
    {
        Some(MenuDialog::PlayerDelete)
    } else if let Some(id) = browser.delete_character {
        Some(MenuDialog::SavedCharacterDelete(id))
    } else if browser.server_delete {
        Some(MenuDialog::ServerDelete)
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
        MenuDialog::List(selector) => {
            options::selection_dialog(commands, selector, game.page, browser, locale)
        }
        MenuDialog::Skin(_) => {
            let Some(form) = browser.player_setup.as_ref() else {
                return;
            };
            player_setup::spawn_skin_dialog(commands, form, portrait)
        }
        MenuDialog::BalanceWeaponEdit(_) => {
            let Some(draft) = &browser.balance_ui.editing else {
                return;
            };
            balance_ui::spawn_edit_dialog(commands, browser, locale, draft)
        }
        _ => message_dialog(commands, kind, browser, locale),
    };
    if matches!(kind, MenuDialog::List(_) | MenuDialog::Skin(_)) {
        commands
            .entity(dialog.backdrop)
            .insert((Button, Action::CloseDialog))
            .observe(activate);
    }
    commands.entity(dialog.panel).insert(kind);
}

fn message_dialog(
    commands: &mut Commands,
    kind: MenuDialog,
    browser: &Browser,
    locale: &I18n,
) -> frontend::ModalDialog {
    let delete_actions = [
        ("ui-world-delete-yes", Action::ConfirmDelete),
        ("ui-world-delete-no", Action::CancelDelete),
    ];
    let (title, message, actions): (_, _, &[_]) = match kind {
        MenuDialog::Error(_) => (
            "ui-web-error-title",
            error_message(browser.error_dialogs.front().map_or("", String::as_str), locale),
            &[("ui-help-ok", Action::CloseDialog)],
        ),
        MenuDialog::JoinPassword => (
            "ui-server-join-password",
            locale.text("ui-server-join-password-prompt"),
            &[
                ("ui-world-play", Action::ConfirmJoinPassword),
                ("ui-server-cancel", Action::Back),
            ],
        ),
        MenuDialog::ModDownload => {
            let mods = browser
                .mod_download_prompt
                .as_ref()
                .map_or("", |(_, _, _, list)| list.as_str());
            let mut args = fluent_bundle::FluentArgs::new();
            args.set("mods", mods);
            (
                "ui-server-mod-download-title",
                locale.format("ui-server-mod-download-prompt", Some(&args)),
                &[
                    ("ui-world-play", Action::ConfirmModDownload),
                    ("ui-server-cancel", Action::Back),
                ],
            )
        }
        MenuDialog::ServerPassword => (
            "ui-server-password",
            locale.text("ui-server-password-prompt"),
            &[
                ("ui-server-authenticate", Action::Authenticate),
                ("ui-server-view-only", Action::ViewServerProperties),
                ("ui-server-cancel", Action::Back),
            ],
        ),
        MenuDialog::LoginCharacterKey => (
            "ui-player-login",
            locale.text("ui-player-login-prompt"),
            &[
                ("ui-player-login-confirm", Action::PlayerLoginConfirm),
                ("ui-server-cancel", Action::Back),
            ],
        ),
        MenuDialog::PlayerDelete => (
            "ui-player-delete",
            locale.text("ui-player-delete-confirm"),
            &delete_actions,
        ),
        MenuDialog::SavedCharacterDelete(id) => {
            let mut args = fluent_bundle::FluentArgs::new();
            let Some(actor) = browser.characters().iter().find(|a| a.id == id) else {
                unreachable!("confirmation belongs to the displayed character list");
            };
            args.set("name", actor.name.as_str());
            (
                "ui-player-delete",
                locale.format("ui-character-delete-confirm", Some(&args)),
                &delete_actions,
            )
        }
        MenuDialog::ServerDelete => (
            "ui-world-delete-title",
            locale.text("ui-server-delete-world-confirm"),
            &delete_actions,
        ),
        MenuDialog::WorldDelete => {
            let Some(entry) = &browser.delete_confirmation else {
                unreachable!("the delete dialog comes from a pending world confirmation");
            };
            let mut args = fluent_bundle::FluentArgs::new();
            args.set("name", entry.name.as_str());
            (
                "ui-world-delete-title",
                locale.format("ui-world-delete-message", Some(&args)),
                &delete_actions,
            )
        }
        MenuDialog::Discard => (
            "ui-world-discard-title",
            locale.text("ui-world-discard-message"),
            &[
                ("ui-world-discard", Action::Discard),
                ("ui-world-keep", Action::KeepEditing),
            ],
        ),
        MenuDialog::List(_) | MenuDialog::Skin(_) | MenuDialog::BalanceWeaponEdit(_) => unreachable!(),
    };
    frontend::modal_dialog(
        commands,
        frontend::dialog_frame(Node {
            width: Val::Px(620.),
            max_width: Val::Percent(94.),
            padding: UiRect::all(Val::Px(20.)),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(8.),
            ..default()
        }),
        |p| {
            p.spawn((
                localized(title, 28.),
                TextLayout::justify(Justify::Center),
                frontend::shadow(),
            ));
            let description = (
                TextLayout::justify(Justify::Center),
                TextColor(Color::srgb_u8(170, 170, 170)),
            );
            if matches!(kind, MenuDialog::Error(_)) {
                p.spawn((
                    bevy::ui_widgets::ScrollArea,
                    Node {
                        width: Val::Percent(100.),
                        max_height: Val::Vh(40.),
                        overflow: Overflow::scroll_y(),
                        ..default()
                    },
                )).with_child((text(&message, 21.), description));
            } else {
                p.spawn((text(&message, 21.), description));
            }
            match kind {
                MenuDialog::JoinPassword => {
                    text_field(p, Field::JoinPassword, &browser.join_password, px(320.), true);
                }
                MenuDialog::ServerPassword => {
                    if let Some(prompt) = &browser.admin_prompt {
                        text_field(p, Field::Password, &prompt.password, px(320.), true);
                    }
                }
                MenuDialog::LoginCharacterKey => {
                    if let Some(form) = &browser.player_setup {
                        text_field(p, Field::CharacterKey, &form.login_key, px(460.), true);
                    }
                }
                _ => {}
            }
            if matches!(
                kind,
                MenuDialog::JoinPassword | MenuDialog::ServerPassword | MenuDialog::LoginCharacterKey
            ) {
                p.spawn((
                    ErrorLabel,
                    DialogErrorLabel,
                    text("", 19.),
                    TextLayout::justify(Justify::Center),
                    TextColor(Color::srgb(1., 0.45, 0.4)),
                ));
            }
            p.spawn(Node {
                margin: UiRect::top(Val::Px(12.)),
                column_gap: Val::Px(34.),
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|p| {
                for &(label, action) in actions {
                    button(p, label, 174., action);
                }
            });
        },
    )
}

fn is_world_menu(page: Page) -> bool {
    matches!(
        page,
        Page::Worlds
            | Page::Multiplayer
            | Page::ManageServers
            | Page::NewWorld
            | Page::Properties
            | Page::WorldOptions
            | Page::BalanceWeapons
            | Page::CharacterManagement
            | Page::PlayerSetup
            | Page::Loading
    )
}

#[expect(clippy::too_many_arguments, reason = "Bevy UI draw resources")]
pub fn draw(
    mut commands: Commands,
    mut browser: ResMut<Browser>,
    game: Res<Session>,
    client: Option<Res<Client>>,
    titles: Query<(), With<LoadingSeason>>,
    locale: Res<I18n>,
    roots: Query<Entity, With<Root>>,
    assets: Res<AssetServer>,
    catalog: Res<sc_world::catalog::Catalog>,
    directory: Option<Res<crate::server_directory::Directory>>,
    portrait: Option<Res<sc_render::clothing_view::Presentation>>,
    shaders: Option<Res<crate::client_options::ShaderLoading>>,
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
        active_busy_key(&game, &browser, directory.as_deref())
            .or_else(|| shaders.is_some().then_some("ui-busy-loading-shaders"))
            .map(|key| locale.text(key)),
        busy_dialog,
        &mut busy_labels,
    );
    if browser.drawn.is_some_and(|prev| prev != game.page) {
        browser.selector = None;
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
    let show_season = game.page == Page::Loading
        && game.started
        && client.is_some_and(|c| c.connected)
        && game.environment.season < 4
        && (0.0..=1.0).contains(&game.environment.year)
        && (0.0..=1.0).contains(&game.environment.time_of_season);
    let season_visible = !titles.is_empty();
    if locale.is_changed() || show_season != season_visible {
        browser.dirty = true;
    }
    if frontend::fading_out(&game) || (browser.drawn == Some(game.page) && !browser.dirty) {
        return;
    }
    browser
        .scrolls
        .extend(scrolls.iter().map(|(&key, pos)| (key, pos.clone())));
    browser.drawn = Some(game.page);
    browser.dirty = false;
    for root in &roots {
        commands.entity(root).despawn();
    }
    if !is_world_menu(game.page) {
        browser.scrolls.clear();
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
                if show_season {
                    let season = sc_ui_hud::ui::pause::season_name(
                        &locale,
                        game.environment.year,
                        game.rules.changing_seasons,
                    );
                    p.spawn((
                        LoadingSeason(assets.load(options::SEASON_GRADIENT)),
                        text(&season, 32.),
                    ));
                    let mut args = fluent_bundle::FluentArgs::new();
                    args.set("name", game.player_name.as_str());
                    args.set("level", game.personal_crafting.level.floor() as u32);
                    p.spawn((
                        text(&locale.format("ui-world-spawning", Some(&args)), 18.),
                        TextLayout::justify(Justify::Center),
                    ));
                    p.spawn((
                        text(&locale.text("ui-world-preparing-terrain"), 18.),
                        TextColor(Color::srgb_u8(128, 128, 128)),
                        TextLayout::justify(Justify::Center),
                        Node {
                            position_type: PositionType::Absolute,
                            bottom: px(20.),
                            ..default()
                        },
                    ));
                } else {
                    p.spawn(text(&locale.text("ui-world-loading"), 24.));
                }
                sc_ui_hud::value_bar_ui::spawn(p, LoadingBar, false);
            });
        return;
    }
    let scroll = browser.take_scroll(game.page);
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
                    options::draw(p, &browser, &locale, &assets, &catalog.creatures, scroll);
                } else if game.page == Page::BalanceWeapons {
                    balance_ui::draw(p, &browser, &locale, &catalog.creatures, scroll);
                } else if game.page == Page::CharacterManagement {
                    let local_tokens = browser.properties.as_ref().map(|d| &d.character_tokens);
                    characters::draw(p, browser.characters(), local_tokens, &locale, &assets, scroll);
                } else if game.page == Page::PlayerSetup {
                    player_setup::draw(
                        p,
                        &browser,
                        &locale,
                        &assets,
                        portrait.as_ref().and_then(|p| p.target.as_ref()),
                    );
                } else if matches!(game.page, Page::Multiplayer | Page::ManageServers) {
                    if let Some(directory) = directory.as_deref() {
                        server_list(p, directory, &browser, &locale, &assets, scroll);
                    }
                } else if game.page == Page::Worlds {
                    p.spawn(frontend::list_panel())
                        .insert(scroll)
                        .with_children(|p| {
                        if !browser.directory_ready() {
                            list_hint(p, "ui-world-directory-hint");
                        } else if browser.entries.is_empty() && !browser.busy() {
                            list_hint(p, "ui-world-empty");
                        }
                        for (index, entry) in browser.entries.iter().enumerate() {
                            let (summary, players) = match &entry.error {
                                Some(error) => (entry_error_text(error, &locale), None),
                                None => world_details(
                                    &locale, Some(entry.summary()), entry.mode, entry.join_access,
                                    (!browser.is_web_local_world()).then_some((0, entry.max_players)),
                                ),
                            };
                            world_row(
                                p,
                                &assets,
                                Action::Select(index),
                                browser.selected == Some(index),
                                &entry.name,
                                (&summary, players, ""),
                                Color::srgb_u8(160, 160, 160),
                            );
                        }
                    });
                    list_footer(p, game.page);
                } else if matches!(game.page, Page::NewWorld | Page::Properties) {
                    let editable = browser.has_world_form(game.page);
                    p.spawn(Node {
                        flex_grow: 1.,
                        justify_content: JustifyContent::Center,
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(12.),
                        ..default()
                    })
                    .with_children(|p| {
                        if !editable {
                            error_label(p);
                            return;
                        }
                        field_enabled(p, Field::Name, &browser.form.name, !browser.is_read_only());
                        if game.page == Page::NewWorld {
                            field(p, Field::Seed, &browser.form.seed);
                        } else {
                            form_row(p, Field::Seed.label_key(), |p| {
                                p.spawn((
                                    ReadOnlySeed,
                                    text(&browser.form.seed, 24.),
                                    Node { width: px(400.), ..default() },
                                    TextColor(Color::srgb_u8(160, 160, 160)),
                                ));
                            });
                        }
                        form_row(p, "ui-world-mode", |p| {
                            button(p, mode_key(browser.form.mode), 310., Action::OpenList(Selector::Mode));
                        });
                        form_row(p, "ui-world-options", |p| {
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
                        if game.page == Page::NewWorld {
                            error_label(p);
                        }
                    });
                    if game.page == Page::Properties && editable {
                        p.spawn((
                            ErrorLabel,
                            text("", 20.),
                            TextColor(Color::srgb(1., 0.2, 0.2)),
                            Node { min_height: Val::Px(24.), ..default() },
                        ));
                    }
                    if game.page == Page::NewWorld {
                        button(p, "ui-world-create", 310., Action::Create);
                    } else {
                        p.spawn(Node {
                            column_gap: Val::Px(20.),
                            ..default()
                        })
                        .with_children(|p| {
                            if editable {
                                button(p, "ui-world-apply", 190., Action::Apply);
                            }
                            if browser.server_world().is_some() || browser.selected_entry().is_some()
                            {
                                button(p, "ui-world-delete", 180., Action::Delete);
                            }
                        });
                    }
                }
            });
        });
}
fn is_mod_or_terrain_diagnostic(error: &str) -> bool {
    error.starts_with("Mod '")
        || error.starts_with("Mods '")
        || error.starts_with("Required mod '")
        || error.starts_with("Selected mod '")
        || error.starts_with("Unknown mod '")
        || error.starts_with("Invalid mod id '")
        || error.starts_with("Duplicate mod id '")
        || error.starts_with("Duplicate saved mod entry '")
        || error.starts_with("Cyclic dependency involving mod '")
        || error.starts_with("Too many server mods")
        || error.starts_with("Too many saved mods")
        || matches!(
            error,
            "No safe land spawn found for custom terrain"
                | "Mounted terrain does not match the server's landform"
        )
}

fn error_message(error: &str, locale: &I18n) -> String {
    if is_mod_or_terrain_diagnostic(error) {
        return error.to_owned();
    }
    let key = match error {
        e if e.starts_with("ui-server-") || matches!(e, "ui-world-damaged" | "ui-world-version-unsupported" | "ui-world-invalid-name" | "ui-world-save-failed" | "ui-world-recovery-warning") => e,
        "Protocol version mismatch" => "ui-server-incompatible",
        "Invalid resume credential" => "ui-server-credential-error",
        "Player is already connected" => "ui-server-already-connected",
        "Server is full" => "ui-server-full",
        "Server handshake timed out" => "ui-server-timeout",
        _ => "ui-operation-failed",
    };
    locale.try_format(key, None).unwrap_or_else(|| locale.text("ui-operation-failed"))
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
    actions: Query<(&Action, Option<&crate::ModId>, Has<InteractionDisabled>)>,
    mut rows: Query<(&Action, &mut BackgroundColor)>,
    active_panels: sc_ui_hud::ui::panel_motion::ActivePanel,
    mut commands: Commands,
    assets: Option<Res<AssetServer>>,
    catalog: Res<sc_world::catalog::Catalog>,
    mut browser: ResMut<Browser>,
    mut game: ResMut<Session>,
    mut focus: Option<ResMut<InputFocus>>,
    mut scrolls: Query<(&MenuScroll, &mut ScrollPosition)>,
    mut directory: Option<ResMut<crate::server_directory::Directory>>,
    #[cfg(not(any(target_os = "android", target_os = "ios", target_arch = "wasm32")))]
    mut clipboard: Option<ResMut<bevy::clipboard::Clipboard>>,
) {
    if frontend::transitioning(&game) || !active_panels.contains(event.entity) {
        return;
    }
    let Ok((action, mod_id, false)) = actions.get(event.entity) else {
        return;
    };
    let sound = game.sound;
    let click = |commands: &mut Commands| {
        if sound && let Some(assets) = assets.as_deref() {
            frontend::click(commands, assets);
        }
    };
    if browser.busy() && browser.error_dialogs.is_empty() {
        if *action == Action::Back {
            if browser.cancel_entry() {
                click(&mut commands);
            } else if game.page == Page::Worlds || browser.connecting.is_some() {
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
    let player_login_open = browser
        .player_setup
        .as_ref()
        .is_some_and(|form| form.login_open);
    if if !browser.error_dialogs.is_empty() {
        !matches!(action, Action::CloseDialog | Action::Back)
    } else {
        browser.selector.is_some_and(|selector| !matches!(
            (selector, action),
            (_, Action::CloseDialog | Action::Back)
                | (Selector::Terrain, Action::Terrain(_))
                | (Selector::Surface, Action::Surface(_))
                | (Selector::Mode, Action::Choose(_))
                | (Selector::Balance, Action::ChooseBalance(_))
                | (Selector::LiveTerrain, Action::ChooseLiveTerrain(_))
                | (Selector::JoinAccess, Action::ChooseJoinAccess(_))
        ))
        || (skin_open && !matches!(action, Action::PlayerSkinChoose(_) | Action::CloseDialog | Action::Back))
        || (player_login_open && !matches!(action, Action::PlayerLoginConfirm | Action::Back))
        || (browser.discard_open && !matches!(action, Action::Discard | Action::KeepEditing))
        || (browser.admin_prompt.is_some()
            && !matches!(
                action,
                Action::Authenticate | Action::ViewServerProperties | Action::Back
            ))
        || (browser.join_password_prompt.is_some()
            && !matches!(action, Action::ConfirmJoinPassword | Action::Back))
        || (browser.mod_download_prompt.is_some()
            && !matches!(action, Action::ConfirmModDownload | Action::Back))
        || directory.as_ref().is_some_and(|directory| directory.busy())
        || ((browser.delete_confirmation.is_some()
            || browser.server_delete
            || browser.delete_character.is_some()
            || player_delete_open)
            && !matches!(
                action,
                Action::ConfirmDelete | Action::CancelDelete | Action::Back
            ))
    }
    {
        return;
    }
    if browser.is_read_only() && action.requires_write() {
        return;
    }
    match *action {
        #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
        Action::Directory if game.page == Page::Worlds => {
            browser.error.clear();
            browser.selected = None;
            browser.dirty = true;
            browser.worker_failure_mode = FailureMode::Open;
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
                    browser.dirty = true;
                }
            }
        }
        Action::PlayServer if game.page == Page::Multiplayer => {
            if let Some(directory) = directory.as_deref() {
                play_server(&mut browser, directory, &mut game);
            }
        }
        Action::ConfirmModDownload => {
            if let Some((target, profile, password, _)) = browser.mod_download_prompt.take() {
                if let Some(password) = password {
                    browser.join_password = password;
                }
                browser.mod_download_confirmed = true;
                browser.request = Some(Request::Connect(target, profile));
                browser.dirty = true;
            }
        }
        Action::ConfirmJoinPassword if game.page == Page::Multiplayer => {
            if let Some(target) = browser.join_password_prompt {
                if !sc_world::server_management::valid_password(&browser.join_password) {
                    browser.error = "ui-server-join-password-length".into();
                } else if let Some(directory) = directory.as_deref() {
                    browser.join_password_prompt = None;
                    browser.error.clear();
                    play_server_with_password(&mut browser, directory, &mut game, target);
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
                    sc_transport::server_connection::address(&browser.server_address)
                        .map_err(str::to_owned)
                        .and_then(|address| directory.add(root, address))
                } else {
                    directory.remove(root)
                };
                browser.dirty |= result.is_ok();
                browser.error = result.err().unwrap_or_default();
            }
        }
        Action::ServerProperties if game.page == Page::Multiplayer => {
            if let Some((address, id)) = directory
                .as_deref()
                .and_then(crate::server_directory::Directory::managed_world)
            {
                browser.prompt_admin(address, Some(id));
            } else if let Some((address, world)) = directory
                .as_deref()
                .and_then(crate::server_directory::Directory::selected_world_info)
            {
                let world = world.clone();
                browser.open_read_only_server_properties(address, world, &mut game);
            }
        }
        Action::ViewServerProperties if game.page == Page::Multiplayer => {
            if let Some((address, world)) = directory
                .as_deref()
                .and_then(crate::server_directory::Directory::selected_world_info)
            {
                let world = world.clone();
                browser.open_read_only_server_properties(address, world, &mut game);
            }
        }
        Action::Authenticate if game.page == Page::Multiplayer => {
            if let Some(prompt) = &browser.admin_prompt
                && let Some(directory) = directory.as_deref_mut()
            {
                if sc_world::server_management::valid_password(&prompt.password) {
                    let root = &browser.library.root;
                    let action = Remote::Authenticate {
                        world: prompt.world,
                        password: prompt.password.clone(),
                    };
                    let result = directory.manage(root, ServerTarget::Direct(prompt.address), action);
                    if let Err(error) = result {
                        browser.authentication_failed(error);
                    } else {
                        browser.error.clear();
                    }
                } else {
                    browser.error = "ui-server-password-length".into();
                }
            }
        }
        Action::EditPlayer if game.page == Page::Worlds => {
            if let Some(entry) = browser.selected_entry().filter(|e| e.has_owner) {
                browser.request = Some(Request::EditPlayer(entry.path.clone()));
            }
        }
        Action::EditPlayer if game.page == Page::Multiplayer => {
            if let Some((target, world, actor)) =
                directory.as_ref().and_then(|dir| dir.selected_character())
            {
                let key = directory
                    .as_ref()
                    .and_then(|dir| dir.token(&browser.library.root, target).ok().flatten());
                let form = PlayerForm::from_character(PlayerTarget::EditServer(target, world), actor)
                    .with_key(key);
                browser.open_player_setup(&mut game, form);
            }
        }
        Action::ManageCharacters
            if game.page == Page::WorldOptions
                && browser.options_parent == Some(Page::Properties) =>
        {
            browser.error.clear();
            if browser.properties.is_some() {
                frontend::navigate_quietly(&mut game, Page::CharacterManagement);
            } else if let Some(directory) = directory.as_deref_mut()
                && let Err(error) = characters::request(&browser, directory, None)
            {
                browser.show_error_dialog(error);
            }
        }
        Action::DeleteSavedCharacter(id) if game.page == Page::CharacterManagement => {
            if browser
                .characters()
                .iter()
                .any(|actor| actor.id == id && !actor.online)
            {
                browser.delete_character = Some(id);
            }
        }
        Action::ConfirmDelete if browser.delete_character.is_some() => {
            if let Some(id) = browser.delete_character.take() {
                if let Some(draft) = browser.properties.clone() {
                    browser.request = Some(Request::ApplyPlayer(draft, PlayerEdit::Delete(id)));
                } else if let Some(directory) = directory.as_deref_mut() {
                    browser.error = characters::request(&browser, directory, Some(id))
                        .err()
                        .unwrap_or_default();
                }
            }
        }
        Action::CancelDelete if browser.delete_character.is_some() => browser.delete_character = None,
        Action::PlayerSex if game.page == Page::PlayerSetup => {
            if let Some(form) = browser.player_setup.as_mut() {
                form.toggle_sex();
                game.player_female = form.female;
                game.player_skin.clone_from(&form.skin);
                browser.dirty = true;
            }
        }
        Action::PlayerSkinOpen if game.page == Page::PlayerSetup => {
            if let Some(form) = browser.player_setup.as_mut() {
                form.skin_open = true;
            }
        }
        Action::PlayerSkinChoose(index) if game.page == Page::PlayerSetup && skin_open => {
            if let Some(skin) = sc_world::player_profile::SKINS.get(index)
                && let Some(form) = browser.player_setup.as_mut()
            {
                form.skin = skin.id.into();
                form.skin_open = false;
                game.player_skin.clone_from(&form.skin);
                browser.dirty = true;
            }
        }
        Action::PlayerPlay if game.page == Page::PlayerSetup => {
            if let Some(form) = browser.player_setup.clone() {
                let trimmed = form.name.trim();
                if !sc_transport::server_connection::valid_name(trimmed) {
                    browser.error = "ui-server-invalid-player".into();
                } else {
                    browser.error.clear();
                    let name = trimmed.to_string();
                    match form.target {
                        PlayerTarget::EnterLocal(path) => {
                            browser.request = Some(Request::Load(
                                path,
                                Some((name, form.female, form.skin, None)),
                            ));
                        }
                        PlayerTarget::EnterServer(target) => {
                            browser.request = Some(Request::Connect(
                                target,
                                JoinProfile::New(name, form.female, form.skin),
                            ));
                        }
                        PlayerTarget::EditLocal | PlayerTarget::EditServer(..) => {}
                    }
                }
            }
        }
        Action::PlayerLoginOpen if game.page == Page::PlayerSetup => {
            if let Some(form) = browser.player_setup.as_mut()
                && !form.is_edit()
            {
                form.login_open = true;
                browser.error.clear();
            }
        }
        Action::PlayerLoginConfirm if game.page == Page::PlayerSetup => {
            if let Some(form) = browser.player_setup.clone()
                && form.login_open
            {
                let Some(key) = sc_world::server_management::normalize_token(&form.login_key) else {
                    browser.error = "ui-character-key-invalid".into();
                    return;
                };
                browser.error.clear();
                match form.target {
                    PlayerTarget::EnterLocal(path) => {
                        browser.request = Some(Request::Load(
                            path,
                            Some((
                                sc_world::player_profile::default_name(false).into(),
                                false,
                                String::new(),
                                Some(key),
                            )),
                        ));
                    }
                    PlayerTarget::EnterServer(target) => {
                        browser.request =
                            Some(Request::Connect(target, JoinProfile::ResumeManual(key)));
                    }
                    PlayerTarget::EditLocal | PlayerTarget::EditServer(..) => {}
                }
            }
        }
        Action::CopyOwnerKey if game.page == Page::PlayerSetup => {
            if let Some(key) = browser
                .player_setup
                .as_ref()
                .and_then(|f| f.character_key.clone())
            {
                copy_key(
                    &mut browser,
                    game.page,
                    #[cfg(not(any(target_os = "android", target_os = "ios", target_arch = "wasm32")))]
                    clipboard.as_deref_mut(),
                    &key,
                );
            }
        }
        Action::CopyCharacterKey(id) if game.page == Page::CharacterManagement => {
            if let Some(key) = browser
                .properties
                .as_ref()
                .and_then(|d| d.token(id))
                .map(ToOwned::to_owned)
            {
                copy_key(
                    &mut browser,
                    game.page,
                    #[cfg(not(any(target_os = "android", target_os = "ios", target_arch = "wasm32")))]
                    clipboard.as_deref_mut(),
                    &key,
                );
            }
        }
        Action::PlayerApply if game.page == Page::PlayerSetup => {
            browser.error = edit_player(&mut browser, directory.as_deref_mut(), false)
                .err()
                .unwrap_or_default();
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
            browser.error = edit_player(&mut browser, directory.as_deref_mut(), true)
                .err()
                .unwrap_or_default();
        }
        Action::CancelDelete if player_delete_open => {
            if let Some(form) = browser.player_setup.as_mut() {
                form.delete_open = false;
            }
        }
        Action::Delete if browser.server_properties.is_some() => browser.server_delete = true,
        Action::Create | Action::Apply | Action::ConfirmDelete
            if browser.server_properties.is_some() =>
        {
            if let Some(directory) = directory.as_deref_mut() {
                browser.error = apply_server_changes(&browser, directory)
                    .err()
                    .unwrap_or_default();
            }
        }
        Action::CancelDelete if browser.server_delete => back(&mut browser, &mut game),
        Action::CloseDialog => {
            if !browser.dismiss_error_dialog() {
                if browser.selector.is_some() {
                    browser.selector = None;
                } else if let Some(form) = browser.player_setup.as_mut()
                    && form.skin_open
                {
                    form.skin_open = false;
                } else {
                    return;
                }
            }
        }
        Action::Back => back(&mut browser, &mut game),
        Action::New
            if browser.directory_ready()
                && browser.entries.len() < sc_server::world_library::MAX_WORLDS =>
        {
            browser.selected = None;
            browser.properties = None;
            browser.new_form(extensions::capabilities());
            browser.join_password.clear();
            browser.error.clear();
            frontend::navigate_quietly(&mut game, Page::NewWorld);
        }
        Action::Properties => {
            let Some(entry) = browser.selected_entry() else { return };
            if entry.error.is_some() {
                frontend::navigate_quietly(&mut game, Page::Properties);
            } else {
                browser.request = Some(Request::Properties(entry.path.clone()));
            }
            browser.properties = None;
            browser.error.clear();
            browser.join_password.clear();
            browser.selector = None;
            browser.discard_open = false;
            browser.delete_confirmation = None;
        }
        Action::Apply => {
            if let Err(error) = browser.validate_max_players() {
                browser.error = error;
                browser.dirty = true;
                return;
            }
            if browser.form.valid_text()
                && let Some(draft) = &browser.properties
                && let Ok(Some(rules)) = changes(&browser, &draft.rules)
            {
                match browser.join_password_for_save().map(|password| password.map(str::to_owned)) {
                    Ok(join_password) => {
                        if let Some(draft) = browser.properties.clone() {
                            browser.error.clear();
                            browser.request = Some(Request::Apply(draft, rules, join_password));
                        }
                    }
                    Err(error) => browser.error = error,
                }
            }
        }
        Action::Discard => {
            browser.discard_open = false;
            browser.properties = None;
            browser.request = Some(Request::Refresh);
            frontend::navigate_quietly(&mut game, Page::Worlds);
        }
        Action::KeepEditing => browser.discard_open = false,
        Action::Delete if game.page == Page::Properties => {
            browser.delete_confirmation = browser.selected_entry().cloned();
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
                browser.dirty = true;
            }
        }
        Action::Play => play_selected(&mut browser, &mut game),
        Action::Options if browser.has_world_form(game.page) => {
            browser.options_parent = Some(game.page);
            browser.options_tab = WorldOptionsTab::Terrain;
            browser.options_description = None;
            browser.scrolls.retain(|(k, _)| k.0 != Page::WorldOptions);
            frontend::navigate_quietly(&mut game, Page::WorldOptions);
        }
        Action::Terrain(mode)
            if browser.selector == Some(Selector::Terrain)
                && browser.can_edit_terrain()
                && browser.form.allows_terrain(mode) =>
        {
            browser.form.terrain = mode;
            browser.selector = None;
            browser.dirty = true;
        }
        Action::Surface(id)
            if browser.selector == Some(Selector::Surface)
                && Selector::Surface.enabled(game.page, &browser)
                && sc_world::geography::SURFACE_BLOCKS.contains(&id) =>
        {
            browser.form.terrain_block = id;
            browser.selector = None;
            browser.dirty = true;
        }
        Action::Ocean if Selector::Surface.enabled(game.page, &browser) => {
            browser.form.ocean_block = if browser.form.ocean_block == 18 {
                92
            } else {
                18
            };
            browser.dirty = true;
        }
        Action::Seasons if game.page == Page::WorldOptions && browser.can_edit_seasons() => {
            browser.form.seasons = !browser.form.seasons;
            browser.dirty = true;
        }
        Action::Supernatural if game.page == Page::WorldOptions => {
            browser.form.supernatural = !browser.form.supernatural;
            browser.options_description = Some("ui-option-supernatural-description");
            browser.dirty = true;
        }
        Action::PlayerOption(option) if game.page == Page::WorldOptions => {
            if option.toggle(&mut browser.form) {
                browser.options_description = Some(options::description_key(option));
                browser.dirty = true;
            }
        }
        Action::Extension(option) if game.page == Page::WorldOptions => {
            option.toggle(&mut browser.form.extensions);
            browser.options_description = Some(option.description);
            browser.dirty = true;
        }
        Action::ChooseLiveTerrain(settings)
            if matches!(browser.selector, Some(Selector::LiveTerrain)) =>
        {
            browser.selector = None;
            browser.form.live_terrain = settings;
            browser.options_description = Some("ui-option-live-terrain-description");
            browser.dirty = true;
        }
        Action::ChooseBalance(preset) if browser.selector == Some(Selector::Balance) => {
            browser.selector = None;
            browser.form.balance = Balance::Preset(preset);
            browser.options_description = Some("ui-option-balance-description");
            browser.dirty = true;
        }
        Action::OpenBalanceWeapons if game.page == Page::WorldOptions => {
            browser.balance_ui = default();
            frontend::navigate_quietly(&mut game, Page::BalanceWeapons);
        }
        Action::WorldOptionsTab(tab) if game.page == Page::WorldOptions => {
            if browser.options_tab != tab {
                browser.options_tab = tab;
                browser.options_description = None;
                browser.error.clear();
                browser.scrolls.retain(|(k, _)| k.0 != Page::WorldOptions);
                for (key, mut pos) in &mut scrolls {
                    if key.0 == Page::WorldOptions {
                        *pos = ScrollPosition::DEFAULT;
                    }
                }
                if let Some(focus) = focus.as_deref_mut() {
                    focus.clear();
                }
                if tab == WorldOptionsTab::Mods {
                    browser.refresh_world_mods();
                }
                browser.dirty = true;
            }
        }
        Action::RefreshWorldMods
            if game.page == Page::WorldOptions && browser.options_tab == WorldOptionsTab::Mods =>
        {
            browser.error.clear();
            browser.refresh_world_mods();
            browser.dirty = true;
        }
        Action::OpenWorldModsFolder
            if game.page == Page::WorldOptions && browser.options_tab == WorldOptionsTab::Mods =>
        {
            browser.error = crate::open_mods_folder(&browser.library.root)
                .err()
                .unwrap_or_default();
            browser.dirty = true;
        }
        Action::ToggleWorldMod
            if game.page == Page::WorldOptions
                && browser.options_tab == WorldOptionsTab::Mods
                && browser.can_edit_world_mods() =>
        {
            if let Some(mod_id) = mod_id
                && browser.local_mods.installed.iter().any(|m| {
                    m.manifest.id == mod_id.0
                        && m.manifest.kind == sc_world::mods::ModKind::ServerClient
                })
            {
                let available = crate::available_server_mods(&browser.local_mods);
                match sc_world::mods::toggle_mod_with_deps(
                    &mut browser.new_world_mods,
                    &mod_id.0,
                    &available,
                ) {
                    Ok(()) => browser.error.clear(),
                    Err(error) => browser.error = error,
                }
                browser.dirty = true;
            }
        }
        Action::BalanceWeaponRow(id)
            if game.page == Page::BalanceWeapons && browser.balance_ui.editing.is_none() =>
        {
            if browser.balance_ui.select(id, Instant::now()) {
                match browser.form.balance.resolve(&catalog.creatures) {
                    Ok(resolved) => {
                        browser.balance_ui.editing =
                            Some(balance_ui::BalanceWeaponDraft::from_resolved(id, &resolved));
                    }
                    Err(error) => browser.show_error_dialog(error),
                }
            } else {
                for (action, mut color) in &mut rows {
                    if let Action::BalanceWeaponRow(row) = *action {
                        color.set_if_neq(browser.balance_ui.background(row));
                    }
                }
            }
        }
        Action::SaveBalanceWeapon if game.page == Page::BalanceWeapons => {
            let browser = &mut *browser;
            if let Some(draft) = &browser.balance_ui.editing
                && balance_ui::apply_edit(&mut browser.form.balance, draft, &catalog.creatures).is_ok()
            {
                browser.balance_ui.editing = None;
                browser.dirty = true;
            }
        }
        Action::CloseBalanceEdit if game.page == Page::BalanceWeapons => {
            browser.balance_ui.editing = None;
        }
        Action::ChooseJoinAccess(access) if browser.selector == Some(Selector::JoinAccess) => {
            browser.selector = None;
            if browser.form.join_access != access {
                browser.form.join_access = access;
                if access != JoinAccess::PasswordRequired {
                    browser.join_password.clear();
                }
                browser.options_description = Some("ui-option-join-access-description");
                browser.dirty = true;
            }
        }
        Action::Create if browser.form.valid_text() => {
            browser.error.clear();
            browser.request = Some(Request::Create);
        }
        Action::OpenList(selector) if selector.enabled(game.page, &browser) => {
            browser.selector = Some(selector);
        }
        Action::Choose(mode) if browser.selector == Some(Selector::Mode) => {
            browser.dirty |= browser.form.mode != mode;
            browser.form.mode = mode;
            if game.page == Page::NewWorld {
                browser.form.setup_players();
            }
            if mode != Mode::Creative as u8 && let Some(rules) = browser.original_rules() {
                let seasons = (rules.changing_seasons, rules.year_days, rules.year);
                let form = &mut browser.form;
                (form.seasons, form.year_days, form.year) = seasons;
            }
            browser.selector = None;
        }
        _ => return,
    }
    if *action != Action::CloseDialog {
        click(&mut commands);
    }
}

fn edit_player(
    browser: &mut Browser,
    directory: Option<&mut crate::server_directory::Directory>,
    delete: bool,
) -> Result<(), String> {
    let form = browser.player_setup.as_ref().ok_or("Unknown player")?;
    let name = form.name.trim();
    if !delete && !sc_transport::server_connection::valid_name(name) {
        return Err("ui-server-invalid-player".into());
    }
    match form.target {
        PlayerTarget::EditLocal => {
            let draft = browser.properties.as_ref().ok_or("Missing world")?;
            let id = draft.owner().ok_or("Unknown player")?.id;
            let edit = if delete {
                PlayerEdit::Delete(id)
            } else {
                PlayerEdit::Update {
                    id,
                    name: name.into(),
                    female: form.female,
                    skin: form.skin.clone(),
                }
            };
            browser.request = Some(Request::ApplyPlayer(draft.clone(), edit));
            Ok(())
        }
        PlayerTarget::EditServer(target, world) => {
            directory.ok_or("ui-server-management-unavailable")?.manage_character(
                &browser.library.root, target, |token| if delete {
                    Remote::DeleteCharacter { world, token }
                } else {
                    Remote::EditCharacter { world, token, name: name.into(), female: form.female, skin: form.skin.clone() }
                })
        }
        _ => Err("Unknown player".into()),
    }
}

fn play_server(
    browser: &mut Browser,
    directory: &crate::server_directory::Directory,
    game: &mut Session,
) {
    let Some(address) = directory.selected.filter(|address| directory.is_listed(*address)) else {
        return;
    };
    let target = directory.target(address);
    match directory.join_access(address) {
        Some(JoinAccess::NotAllowed) => {
            browser.show_error_dialog("ui-server-join-not-allowed".into());
            return;
        }
        Some(JoinAccess::PasswordRequired) => {
            #[cfg(not(target_arch = "wasm32"))]
            if sc_transport::server_connection::read_join_password(
                &target.credentials(&browser.library.root),
            )
            .is_some()
            {
                return play_server_with_password(browser, directory, game, target);
            }
            browser.join_password.clear();
            browser.error.clear();
            browser.join_password_prompt = Some(target);
            return;
        }
        _ => {}
    }
    play_server_with_password(browser, directory, game, target);
}

fn play_server_with_password(
    browser: &mut Browser,
    directory: &crate::server_directory::Directory,
    game: &mut Session,
    target: ServerTarget,
) {
    let address = target.address();
    if !directory.is_compatible(address) || directory.target(address) != target {
        browser.show_error_dialog("ui-server-incompatible".into());
        return;
    }
    if matches!(target, ServerTarget::Direct(_))
        && let Some(status) = directory.compatible_online(address)
    {
        let Some(world) = &status.world else {
            browser.prompt_admin(address, None);
            return;
        };
        if world.character.is_none() {
            browser.new_server_player(game, target);
            return;
        }
    }
    match directory.token(&browser.library.root, target) {
        Ok(Some(token)) => {
            browser.error.clear();
            browser.request = Some(Request::Connect(target, JoinProfile::Resume(token)));
        }
        Ok(None) => browser.new_server_player(game, target),
        Err(error) => browser.show_error_dialog(error),
    }
}

fn apply_server_changes(
    browser: &Browser,
    directory: &mut crate::server_directory::Directory,
) -> Result<(), String> {
    let server = browser
        .server_properties
        .as_ref()
        .ok_or("ui-server-management-unavailable")?;
    let action = server.action(browser)?;
    directory.manage(
        &browser.library.root,
        ServerTarget::Direct(server.address),
        action,
    )
}

impl ServerProperties {
    fn action(&self, browser: &Browser) -> Result<Remote, String> {
        if browser.server_delete
            && let Some(world) = &self.world
        {
            return Ok(Remote::DeleteWorld {
                world: world.id,
                password: self.password.clone(),
            });
        }
        if !browser.form.valid_text() {
            return Err("ui-world-invalid-name".into());
        }
        let mut form = browser.form.clone();
        form.max_players = browser.validate_max_players()?;
        let join_password = browser.join_password_for_save()?.map(str::to_owned);
        let password = self.password.clone();
        Ok(match &self.world {
            Some(world) => Remote::Edit {
                world: world.id,
                rules: form.edited_rules(&world.rules)?,
                set_year: form.year != world.rules.year,
                password,
                join_password,
            },
            None => Remote::Create {
                settings: Box::new(form),
                password,
                join_password,
            },
        })
    }
}

fn changes(
    browser: &Browser,
    original: &sc_world::world_rules::Rules,
) -> Result<Option<sc_world::world_rules::Rules>, String> {
    let mut rules = browser.form.edited_rules(original)?;
    rules.max_players = browser.validate_max_players()?;
    Ok((&rules != original || browser.has_join_password_edit()).then_some(rules))
}
fn play_selected(browser: &mut Browser, game: &mut Session) {
    if let Some(entry) = browser.selected_entry().cloned() {
        if let Some(error) = entry.error {
            match error {
                EntryError::Unreadable(_) => browser.show_error_dialog("ui-world-damaged".into()),
                EntryError::UnsupportedVersion(_) => browser.show_error_dialog("ui-world-version-unsupported".into()),
            }
        } else if !entry.has_owner {
            let form = PlayerForm::new(PlayerTarget::EnterLocal(entry.path));
            browser.open_player_setup(game, form);
        } else {
            browser.error.clear();
            browser.request = Some(Request::Load(entry.path, None));
        }
    }
}
fn changed(browser: &Browser) -> bool {
    browser.properties.as_ref().is_some_and(|draft| {
        !matches!(changes(browser, &draft.rules), Ok(None))
    })
}
fn back(browser: &mut Browser, game: &mut Session) {
    if browser.dismiss_error_dialog() {
        return;
    }
    if game.page == Page::BalanceWeapons {
        if browser.balance_ui.editing.take().is_none() {
            frontend::navigate_quietly(game, Page::WorldOptions);
        }
        return;
    }
    if browser.join_password_prompt.take().is_some() {
        browser.join_password.clear();
        browser.error.clear();
    } else if browser.mod_download_prompt.take().is_some() {
        browser.connecting_join_password = None;
        browser.join_password.clear();
        browser.mod_download_confirmed = false;
        browser.error.clear();
    } else if game.page == Page::PlayerSetup {
        if let Some(form) = browser.player_setup.as_mut()
            && (form.skin_open || form.delete_open || form.login_open)
        {
            form.skin_open = false;
            form.delete_open = false;
            form.login_open = false;
            browser.error.clear();
            return;
        }
        let target = browser.player_setup.as_ref().map(|form| form.target.clone());
        browser.cancel_connection();
        match target {
            Some(PlayerTarget::EditLocal) => {
                browser.properties = None;
                frontend::navigate_quietly(game, Page::Worlds);
            }
            Some(PlayerTarget::EditServer(..) | PlayerTarget::EnterServer(_)) => {
                frontend::navigate_quietly(game, Page::Multiplayer);
            }
            _ => {
                browser.request = Some(Request::Refresh);
                frontend::navigate_quietly(game, Page::Worlds);
            }
        }
    } else if game.page == Page::CharacterManagement {
        if browser.delete_character.take().is_none() {
            browser.remote_characters.clear();
            browser.error.clear();
            frontend::navigate_quietly(game, Page::WorldOptions);
        }
    } else if browser.admin_prompt.take().is_some() || browser.server_delete {
        browser.server_delete = false;
        browser.error.clear();
    } else if browser.delete_confirmation.take().is_some() {
        // Cancel only the confirmation; preserve edits on the properties page.
    } else if browser.selector.is_some() {
        browser.selector = None;
    } else if browser.discard_open {
        browser.discard_open = false;
    } else if game.page == Page::WorldOptions {
        if browser.options_tab == WorldOptionsTab::Mods {
            browser.error.clear();
        }
        frontend::navigate_quietly(game, browser.options_parent.take().unwrap_or(Page::Worlds));
    } else if browser.server_properties.is_some() {
        browser.end_server_properties();
        frontend::navigate_quietly(game, Page::Multiplayer);
    } else if game.page == Page::Properties && changed(browser) {
        browser.discard_open = true;
    } else {
        let to = match game.page {
            Page::Properties => {
                browser.properties = None;
                browser.request = Some(Request::Refresh);
                Page::Worlds
            }
            Page::NewWorld => Page::Worlds,
            Page::ManageServers => Page::Multiplayer,
            _ => Page::Home,
        };
        frontend::navigate_quietly(game, to);
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct FieldEditor<'w, 's> {
    browser: ResMut<'w, Browser>,
    directory: Option<Res<'w, crate::server_directory::Directory>>,
    locale: Res<'w, I18n>,
    displays: Query<'w, 's, (&'static FieldDisplay, &'static mut Text)>,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    inputs: Query<'w, 's, &'static mut EditableText>,
}

impl FieldEditor<'_, '_> {
    fn commit(&mut self, target: Entity, field: Field, mut value: String) {
        const JOIN_DESCRIPTION: &str = "ui-option-join-password-description";
        field.normalize(&mut value);
        let browser = &mut *self.browser;
        let dest = match field {
            Field::Name => &mut browser.form.name,
            Field::Seed => &mut browser.form.seed,
            Field::BalanceMelee => {
                let Some(d) = &mut browser.balance_ui.editing else { return; };
                &mut d.melee
            }
            Field::BalanceHack => {
                let Some(d) = &mut browser.balance_ui.editing else { return; };
                &mut d.hack
            }
            Field::BalanceShovel => {
                let Some(d) = &mut browser.balance_ui.editing else { return; };
                &mut d.shovel
            }
            Field::BalanceQuarry => {
                let Some(d) = &mut browser.balance_ui.editing else { return; };
                &mut d.quarry
            }
            Field::BalanceBreakProb => {
                let Some(d) = &mut browser.balance_ui.editing else { return; };
                &mut d.break_prob
            }
            Field::Address => &mut browser.server_address,
            Field::PlayerName => {
                let Some(form) = &mut browser.player_setup else {
                    return;
                };
                &mut form.name
            }
            Field::CharacterKey => {
                let Some(form) = &mut browser.player_setup else {
                    return;
                };
                &mut form.login_key
            }
            Field::JoinPassword => {
                browser.options_description = Some(JOIN_DESCRIPTION);
                &mut browser.join_password
            }
            Field::MaxPlayers => {
                const MAX_PLAYERS_DESCRIPTION: &str = "ui-option-max-players-description";
                browser.options_description = Some(MAX_PLAYERS_DESCRIPTION);
                &mut browser.max_players
            }
            Field::Password => {
                let Some(prompt) = &mut browser.admin_prompt else {
                    return;
                };
                if self.directory.as_ref().is_some_and(|d| d.busy()) {
                    value.clone_from(&prompt.password);
                }
                &mut prompt.password
            }
        };
        let changed = *dest != value;
        if changed {
            *dest = value;
            for (display, mut text) in &mut self.displays {
                match display {
                    FieldDisplay::Value(owner) if *owner == target => text.0 = field.display(dest),
                    FieldDisplay::JoinDescription if field == Field::JoinPassword => {
                        text.0 = self.locale.text(JOIN_DESCRIPTION);
                    }
                    FieldDisplay::JoinDescription if field == Field::MaxPlayers => {
                        text.0 = self.locale.text("ui-option-max-players-description");
                    }
                    _ => {}
                }
            }
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if let Ok(mut input) = self.inputs.get_mut(target)
            && input.value() != dest.as_str()
        {
            input.editor_mut().set_text(dest);
        }
        if changed && matches!(
            (field, browser.error.as_str()),
            (Field::Password, "ui-server-password-length" | "ui-server-password-invalid")
                | (Field::JoinPassword, "ui-server-join-password-length" | "ui-server-join-password-required" | "ui-server-join-password-invalid")
                | (Field::CharacterKey, "ui-character-key-invalid" | "ui-server-credential-error" | "ui-server-already-connected")
                | (Field::MaxPlayers, "ui-server-max-players-invalid")
                | (Field::PlayerName, "ui-server-invalid-player" | "ui-server-name-taken")
                | (Field::Address, "ui-server-invalid-address")
        ) {
            browser.error.clear();
        }
    }
}

fn copy_key(
    browser: &mut Browser,
    page: Page,
    #[cfg(not(any(target_os = "android", target_os = "ios", target_arch = "wasm32")))]
    clipboard: Option<&mut bevy::clipboard::Clipboard>,
    key: &str,
) {
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    {
        browser.next_copy_id = browser.next_copy_id.wrapping_add(1);
        let id = browser.next_copy_id;
        browser.pending_copy = Some((page, id));
        text_dialog::web_copy_text(id, key);
        browser.error.clear();
        return;
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = page;
        browser.error = if text_dialog::copy_text(key) {
            "ui-character-key-copied"
        } else {
            "ui-character-key-copy-failed"
        }
        .into();
        return;
    }
    #[cfg(all(target_arch = "wasm32", not(feature = "web-preview")))]
    {
        let _ = (page, key);
        browser.error = "ui-character-key-copy-failed".into();
        return;
    }
    #[cfg(not(any(target_os = "android", target_os = "ios", target_arch = "wasm32")))]
    {
        let _ = page;
        browser.error = match clipboard.map(|c| c.set_text(key)) {
            Some(Ok(())) => "ui-character-key-copied",
            _ => "ui-character-key-copy-failed",
        }
        .into();
    }
}

/// Prevent masked password fields from leaking their text to the system clipboard.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn block_password_copy(mut inputs: Query<(&Field, &mut EditableText)>) {
    for (field, mut text) in &mut inputs {
        if field.is_password() {
            text.pending_edits
                .retain(|edit| !matches!(edit, bevy::text::TextEdit::Copy | bevy::text::TextEdit::Cut));
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn edited(
    event: On<bevy::text::TextEditChange>,
    game: Res<Session>,
    fields: Query<&Field>,
    mut editor: FieldEditor,
) {
    let target = event.event_target();
    if !frontend::transitioning(&game)
        && let Ok(&field) = fields.get(target)
        && let Ok(input) = editor.inputs.get(target)
        && !input.is_composing()
        && input.value() != editor.browser.field_value(field)
    {
        editor.commit(target, field, input.value().to_string());
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct PlayerSetupSync<'w, 's> {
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
    mut focus: ResMut<InputFocus>,
    inputs: Query<(Entity, &Field)>,
    locale: Res<I18n>,
    mut labels: Query<(&mut Text, Has<DialogErrorLabel>), With<ErrorLabel>>,
    mut create: Query<&mut Node, With<CreateButton>>,
    mut hint: Query<&mut Visibility, With<SeedHint>>,
    buttons: Query<(Entity, &Action, Has<InteractionDisabled>), With<frontend::ButtonStyle>>,
    directory: Option<Res<crate::server_directory::Directory>>,
    setup_sync: PlayerSetupSync,
) {
    if !is_world_menu(game.page) {
        return;
    }
    if frontend::transitioning(&game) {
        keys.clear_just_pressed(KeyCode::Escape);
    } else if !browser.error_dialogs.is_empty()
        && keys.any_just_pressed([KeyCode::Escape, KeyCode::Enter, KeyCode::NumpadEnter])
    {
        browser.dismiss_error_dialog();
        keys.clear_just_pressed(KeyCode::Escape);
        keys.clear_just_pressed(KeyCode::Enter);
        keys.clear_just_pressed(KeyCode::NumpadEnter);
        return;
    } else if keys.just_pressed(KeyCode::Escape) {
        if directory.as_ref().is_some_and(|d| d.busy())
            || (browser.busy()
                && matches!(game.page, Page::CharacterManagement | Page::PlayerSetup)
                && browser.connecting.is_none())
        {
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
        }
        // Don't let the destination page handle the same Escape.
        keys.clear_just_pressed(KeyCode::Escape);
    }
    // Back can start a switch in this frame. Keep the outgoing page as drawn.
    if frontend::transitioning(&game) && focus.get().is_some_and(|entity| inputs.contains(entity)) {
        focus.clear();
    }
    if frontend::fading_out(&game) {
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
    }
    let ro = browser.is_read_only();
    for (entity, action, disabled) in &buttons {
        let enabled = match action {
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            Action::Directory => !browser.busy(),
            Action::PlayerPlay
            | Action::PlayerApply
            | Action::PlayerDelete
            | Action::PlayerLoginOpen
            | Action::PlayerLoginConfirm => {
                !browser.busy()
                    && directory.as_ref().is_none_or(|directory| !directory.busy())
            }
            Action::EditPlayer => !browser.busy() && match game.page {
                Page::Multiplayer => directory.as_ref().is_some_and(|dir| !dir.busy() && dir.selected_character().is_some()),
                Page::Worlds => browser.selected_entry().is_some_and(|e| e.has_owner),
                _ => false,
            },
            Action::PlayServer => directory.as_ref().is_some_and(|directory| {
                directory.selected.is_some_and(|address| {
                    directory.is_compatible(address)
                        && directory.join_access(address)
                            != Some(JoinAccess::NotAllowed)
                })
            }),
            Action::ServerProperties => directory.as_ref().is_some_and(|directory| {
                directory.selected_world_info().is_some()
            }),
            Action::Ocean | Action::Seasons | Action::OpenList(_) => {
                action.option_enabled(game.page, &browser)
            }
            Action::SaveBalanceWeapon => !ro && browser.balance_edit_valid(),
            _ if ro && action.requires_write() => false,
            Action::RemoveServer => directory.as_ref().is_some_and(|directory| {
                directory
                    .selected
                    .is_some_and(|address| directory.addresses().contains(&address))
            }),
            Action::Play | Action::Properties => {
                !browser.busy() && browser.selected_entry().is_some()
            }
            Action::New => {
                !browser.busy()
                    && browser.directory_ready()
                    && browser.entries.len() < sc_server::world_library::MAX_WORLDS
            }
            Action::Create => !browser.busy() && browser.form.valid_text(),
            Action::Apply if browser.server_properties.is_some() => {
                !ro && directory.as_ref().is_some_and(|directory| {
                    !directory.busy()
                        && browser.server_world().is_some_and(|world| {
                            !matches!(changes(&browser, &world.rules), Ok(None))
                        })
                })
            }
            Action::Authenticate => {
                directory.as_ref().is_none_or(|directory| !directory.busy())
            }
            Action::Apply => !ro && browser.form.valid_text() && changed(&browser),
            _ => continue,
        };
        if enabled && disabled {
            commands.entity(entity).remove::<InteractionDisabled>();
        }
        if !enabled && !disabled {
            commands.entity(entity).insert(InteractionDisabled);
        }
    }
    let world_form = browser.has_world_form(game.page);
    if !labels.is_empty() {
        let status = if !browser.error.is_empty() {
            error_message(&browser.error, &locale)
        } else if game.page == Page::Properties && !world_form
            && let Some(error) = browser.selected_entry().and_then(|entry| entry.error.as_ref())
        {
            entry_error_text(error, &locale)
        } else if world_form && !browser.form.valid_text() {
            locale.text("ui-world-invalid-name")
        } else if game.page == Page::Multiplayer
            && browser.join_password_prompt.is_none() && browser.admin_prompt.is_none()
            && directory.as_ref().is_some_and(|directory| directory.discovery_partial)
        {
            locale.text("ui-server-discovery-partial")
        } else {
            String::new()
        };
        let dialog_open = browser.join_password_prompt.is_some() || browser.admin_prompt.is_some();
        for (mut label, in_dialog) in &mut labels {
            let value = if !browser.error_dialogs.is_empty() || in_dialog != dialog_open { "" } else { &status };
            if label.0 != value {
                label.0 = value.to_owned();
            }
        }
    }
    if world_form {
        for mut node in &mut create {
            node.display = if browser.form.valid_text() {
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
}

#[cfg(test)]
mod loading_tests {
    use super::*;

    #[test]
    fn max_players_rejects_invalid_input_without_reinterpreting_it() {
        let mut browser = Browser::new(PathBuf::new(), None);
        for input in ["", "0", "-1", "1.5", "2049", "20480", "65536"] {
            browser.max_players = input.into();
            Field::MaxPlayers.normalize(&mut browser.max_players);
            assert!(browser.validate_max_players().is_err(), "{input}");
        }
        for limit in [1, 16, 2048] {
            browser.max_players = limit.to_string();
            assert_eq!(browser.validate_max_players().unwrap(), limit);
        }
    }

    #[test]
    fn world_details_omit_unavailable_fields_and_do_not_repeat_addresses() {
        let locale = I18n::new(Some("en-US"), None).unwrap();
        let save = SaveSummary { bytes: 1536, saved_unix_seconds: i64::MAX };
        let details = |access, players| {
            world_details(&locale, Some(save), Mode::Survival, access, players)
        };
        assert_eq!(details(JoinAccess::NotAllowed, Some((0, 16))), ("2KB | Survival".into(), None));
        assert_eq!(details(JoinAccess::Allowed, None), ("2KB | Survival".into(), None));
        assert_eq!(
            details(JoinAccess::Allowed, Some((0, 16))),
            ("2KB | Survival".into(), Some(PlayerCount { text: "0/16".into(), locked: false }))
        );
        let address = "127.0.0.1:40100".parse().unwrap();
        let (summary, players) = world_details(&locale, None, Mode::Survival, JoinAccess::PasswordRequired, Some((3, 32)));
        assert_eq!(summary, "Survival");
        assert_eq!(players, Some(PlayerCount { text: "3/32".into(), locked: true }));
        for (group, label) in [(None, ""), (Some("ui-server-lan"), "LAN, ")] {
            let (_, text) = server_details(&locale, "World", group, address, Some(68));
            assert_eq!(
                sc_i18n::i18n::without_isolation(&text),
                format!("{label}{address}, Protocol v68")
            );
        }
        let (title, text) = server_details(&locale, "", None, address, None);
        assert_eq!(title, address.to_string());
        assert!(text.is_empty());
    }

    #[test]
    fn world_errors_translate_keys_and_hide_unknown_diagnostics() {
        for language in ["en-US", "zh-CN"] {
            let locale = I18n::new(Some(language), None).unwrap();
            assert!(entry_error_text(&EntryError::UnsupportedVersion(17), &locale).contains("17"));
            let error = EntryError::Unreadable("Read failed".into());
            assert_eq!(entry_error_text(&error, &locale), locale.text("ui-world-damaged"));
            let key = extensions::INCOMPATIBLE;
            let message = locale.try_format(key, None).unwrap();
            assert_eq!(error_message(key, &locale), message);
            let reason = "Read failed";
            assert_eq!(error_message(reason, &locale), locale.text("ui-operation-failed"));
            let mod_err = "Mod 'fox': sc_init failed";
            assert_eq!(error_message(mod_err, &locale), mod_err);
            let missing_err = "Selected mod 'fox' is missing";
            assert_eq!(error_message(missing_err, &locale), missing_err);
            let multi_terrain_err = "Mods 'a' and 'b' both provide terrain.json";
            assert_eq!(error_message(multi_terrain_err, &locale), multi_terrain_err);
            let flat_terrain_err = "Mod 'a': terrain.json cannot be used with flat or imported worlds";
            assert_eq!(error_message(flat_terrain_err, &locale), flat_terrain_err);
            let spawn_err = "No safe land spawn found for custom terrain";
            assert_eq!(error_message(spawn_err, &locale), spawn_err);
        }
    }

    fn action(app: &mut App, action: Action) {
        if !app
            .world()
            .contains_resource::<sc_world::catalog::Catalog>()
        {
            app.insert_resource(
                sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap(),
            );
        }
        let entity = app
            .world_mut()
            .spawn((Button, action))
            .observe(activate)
            .id();
        app.world_mut().trigger(Activate { entity });
    }
    #[test]
    fn authentication_errors_keep_only_password_failures_in_the_prompt() {
        let address = "127.0.0.1:40101".parse().unwrap();
        let mut browser = Browser::new(PathBuf::new(), None);
        browser.prompt_admin(address, None);
        browser.admin_prompt.as_mut().unwrap().password = "secret".into();
        browser.authentication_failed("ui-server-password-invalid".into());
        assert_eq!(browser.error, "ui-server-password-invalid");
        assert_eq!(browser.field_value(Field::Password), "secret");
        assert!(browser.error_dialogs.is_empty());

        browser.authentication_failed("ui-server-world-changed".into());
        assert!(browser.admin_prompt.is_none());
        assert!(browser.error.is_empty());
        assert_eq!(browser.error_dialogs.front().unwrap(), "ui-server-world-changed");
    }

    fn entry(name: &str) -> Entry {
        Entry {
            world_id: [0; 16],
            path: name.into(),
            name: name.into(),
            mode: Mode::Survival,
            join_access: JoinAccess::Allowed,
            max_players: DEFAULT_MAX_ONLINE_PLAYERS,
            saved: std::time::UNIX_EPOCH,
            bytes: 100,
            has_owner: true,
            error: None,
        }
    }

    #[test]
    fn frontend_join_server_validates_then_cancel_preserves_the_local_selection() {
        let dir = tempfile::tempdir().unwrap();
        let mut browser = Browser::new(dir.path().join("untouched"), None);
        browser.selected = Some(0);
        browser.entries.push(entry("Local"));
        let mut game = Session::from_welcome(&Welcome::menu());
        game.page = Page::Multiplayer;
        let mut app = App::new();
        app.insert_resource(browser).insert_resource(game);
        let address: SocketAddr = "127.0.0.1:40100".parse().unwrap();
        {
            let form = PlayerForm::new(PlayerTarget::EnterServer(ServerTarget::Direct(address)));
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
            assert_eq!(form.name, "Doris");
            assert_eq!(form.skin, "HumanFemale1");
        }
        app.world_mut()
            .resource_mut::<Browser>()
            .player_setup
            .as_mut()
            .unwrap()
            .name = "  UI Player  ".into();
        action(&mut app, Action::PlayerPlay);
        // Local worlds enter with optional resume token; keep legacy assertions aligned.
        assert!(matches!(
            app.world().resource::<Browser>().request,
            Some(Request::Connect(_, JoinProfile::New(ref name, true, ref skin)))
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
    fn server_properties_require_authentication_and_reuse_the_verified_password() {
        let address = "127.0.0.1:40101".parse().unwrap();
        let mut browser = Browser::new(PathBuf::new(), None);
        browser.form.name = "Realm".into();
        let mut info = WorldInfo {
            id: [7; 16],
            rules: browser.form.rules().unwrap(),
            seed: "42".into(),
            save: None,
            players: 0,
            character: None,
            managed: false,
            mods: Vec::new(),
        };
        let mut game = Session::from_welcome(&Welcome::menu());
        game.page = Page::Multiplayer;
        let mut app = App::new();
        app.add_plugins(crate::server_directory::ServerDirectory)
            .insert_resource(browser)
            .insert_resource(game);
        let select = |app: &mut App, world: WorldInfo| {
            let mut directory = app
                .world_mut()
                .resource_mut::<crate::server_directory::Directory>();
            directory.selected = Some(address);
            directory.online.insert(
                address,
                sc_transport::server_connection::Inspection::from_status(Status::new(
                    Some(world),
                    None,
                )),
            );
        };
        select(&mut app, info.clone());
        action(&mut app, Action::ServerProperties);
        assert!(app.world().resource::<Browser>().admin_prompt.is_none());
        assert_eq!(app.world().resource::<Session>().page, Page::Properties);
        assert!(app.world().resource::<Browser>().is_read_only());
        action(&mut app, Action::Back);
        assert_eq!(app.world().resource::<Session>().page, Page::Multiplayer);
        info.managed = true;
        select(&mut app, info.clone());
        action(&mut app, Action::ServerProperties);
        assert_eq!(app.world().resource::<Session>().page, Page::Multiplayer);
        app.world_mut().resource_scope(|world, mut browser: Mut<Browser>| {
            assert!(browser.server_properties.is_none());
            browser.admin_prompt.as_mut().unwrap().password = "secret".into();
            let mut game = world.resource_mut::<Session>();
            info.rules.name = "Current".into();
            browser.authenticated(&mut game, address, Status::new(Some(info), None));
            assert_eq!(game.page, Page::Properties);
            assert_eq!(browser.field_value(Field::Name), "Current");
            assert!(browser.admin_prompt.is_none());
            browser.form.name = "Changed".into();
            assert!(matches!(browser.server_properties.as_ref().unwrap().action(&browser),
                Ok(Remote::Edit { password, rules, .. }) if password == "secret" && rules.name == "Changed"));
            browser.server_delete = true;
            assert!(matches!(browser.server_properties.as_ref().unwrap().action(&browser),
                Ok(Remote::DeleteWorld { password, .. }) if password == "secret"));
            back(&mut browser, &mut game);
            back(&mut browser, &mut game);
            assert!(browser.server_properties.is_none());
        });
    }

    #[test]
    fn empty_server_requires_authentication_before_creation_and_player_setup() {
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
                sc_transport::server_connection::Inspection::Compatible(Box::new(
                    sc_world::server_management::Status::new(None, None),
                )),
            );
        }
        action(&mut app, Action::PlayServer);
        assert_eq!(app.world().resource::<Session>().page, Page::Multiplayer);
        app.world_mut().resource_scope(|world, mut browser: Mut<Browser>| {
            assert!(browser.server_properties.is_none());
            browser.admin_prompt.as_mut().unwrap().password = "secret".into();
            let mut game = world.resource_mut::<Session>();
            browser.authenticated(&mut game, address, Status::new(None, None));
            assert_eq!(game.page, Page::NewWorld);
            assert!(browser.admin_prompt.is_none());
            browser.form.name = "Realm".into();
            let server = browser.server_properties.as_ref().unwrap();
            assert!(matches!(server.action(&browser), Ok(Remote::Create { password, .. }) if password == "secret"));
            browser.finish_server_create(&mut game, address);
        });
        assert_eq!(app.world().resource::<Session>().page, Page::PlayerSetup);
        assert!(
            app.world()
                .resource::<Browser>()
                .server_properties
                .is_none()
        );

        action(&mut app, Action::PlayerPlay);
        assert!(matches!(
            app.world().resource::<Browser>().request,
            Some(Request::Connect(ServerTarget::Direct(addr), JoinProfile::New(..))) if addr == address
        ));
    }
    #[test]
    fn frontend_player_setup_and_skin_dialog_draw_without_duplicate_components() {
        let mut browser = Browser::new(std::path::PathBuf::from("."), None);
        let mut form = PlayerForm::new(PlayerTarget::EnterLocal("world.server.json".into()));
        form.skin_open = true;
        browser.player_setup = Some(form);
        let mut game = Session::from_welcome(&Welcome::menu());
        game.page = Page::PlayerSetup;
        game.sound = false;
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .insert_resource(sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap())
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
    fn options_page(read_only: bool) -> App {
        let mut browser = Browser::new(PathBuf::new(), None);
        let mut game = Session::from_welcome(&Welcome::menu());
        game.page = Page::NewWorld;
        game.sound = false;
        if read_only {
            let world = WorldInfo {
                id: [7; 16],
                rules: browser.form.rules().unwrap(),
                seed: "42".into(),
                save: None,
                players: 0,
                character: None,
                managed: false,
                mods: Vec::new(),
            };
            browser.open_read_only_server_properties("127.0.0.1:40101".parse().unwrap(), world, &mut game);
        }
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .init_resource::<InputFocus>()
            .init_resource::<ButtonInput<KeyCode>>()
            .insert_resource(sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap())
            .insert_resource(browser)
            .insert_resource(game)
            .insert_resource(I18n::new(Some("zh-CN"), None).unwrap())
            .add_systems(Startup, sc_render::item_icons::setup)
            .add_systems(Update, (draw, refresh, sc_ui_hud::inventory_ui::menu_icons).chain());
        action(&mut app, Action::Options);
        app.update();
        app
    }

    #[test]
    fn option_lists_apply_only_choices_from_the_open_list() {
        let mut app = options_page(false);
        action(&mut app, Action::OpenList(Selector::Balance));
        app.update();
        let access = app.world().resource::<Browser>().form.join_access;
        action(&mut app, Action::ChooseJoinAccess(JoinAccess::NotAllowed));
        assert_eq!(app.world().resource::<Browser>().form.join_access, access);
        action(&mut app, Action::ChooseBalance(Preset::Sc24));
        assert_eq!(app.world().resource::<Browser>().form.balance, Balance::Preset(Preset::Sc24));

        action(&mut app, Action::OpenList(Selector::JoinAccess));
        app.update();
        action(&mut app, Action::Back);
        assert_eq!(app.world().resource::<Session>().page, Page::WorldOptions);
        action(&mut app, Action::OpenList(Selector::JoinAccess));
        action(&mut app, Action::ChooseJoinAccess(JoinAccess::PasswordRequired));
        app.world_mut().resource_mut::<Browser>().join_password = "secret".into();
        action(&mut app, Action::OpenList(Selector::JoinAccess));
        action(&mut app, Action::ChooseJoinAccess(JoinAccess::NotAllowed));
        let browser = app.world().resource::<Browser>();
        assert!(browser.join_password.is_empty());
        assert_eq!(browser.form.join_access, JoinAccess::NotAllowed);
    }

    #[test]
    fn read_only_option_lists_are_disabled_and_cannot_open() {
        let mut app = options_page(true);
        for (tab, selector) in [
            (WorldOptionsTab::Rules, Selector::Balance),
            (WorldOptionsTab::Multiplayer, Selector::JoinAccess),
        ] {
            action(&mut app, Action::WorldOptionsTab(tab));
            app.update();
            let world = app.world_mut();
            let open = Action::OpenList(selector);
            assert!(world.query_filtered::<&Action, With<InteractionDisabled>>()
                .iter(world).any(|a| *a == open));
            action(&mut app, open);
            assert!(app.world().resource::<Browser>().selector.is_none());
        }
    }

    fn weapon_page(read_only: bool) -> App {
        let mut app = options_page(read_only);
        action(&mut app, Action::OpenBalanceWeapons);
        app.update();
        app
    }

    #[test]
    fn weapon_page_selects_edits_and_returns_through_options() {
        use sc_world::balance::ItemStat;
        let mut app = weapon_page(false);
        let world = app.world_mut();
        assert_eq!(world.resource::<Session>().page, Page::BalanceWeapons);
        assert!(world.query::<&MenuDialog>().iter(world).next().is_none());
        let mut icons = world.query::<(&sc_ui_hud::inventory_ui::ItemIcon, &ImageNode)>();
        let atlas = world.resource::<sc_render::item_models::Icons>();
        let axe = atlas.image(114).unwrap();
        assert!(icons.iter(world).any(|(item, node)| {
            item.0 == 114 && node.image == axe.image && node.rect == Some(axe.rect)
        }));
        assert!(world.query::<&Text>().iter(world).any(|t| t.0 == "木棍"));
        assert!(world.query::<&Text>().iter(world).any(|t| t.0.contains("断裂概率: 0.2")));
        action(&mut app, Action::BalanceWeaponRow(23));
        assert!(app.world().resource::<Browser>().balance_ui.editing.is_none());
        assert_eq!(app.world().resource::<Browser>().balance_ui.selected, Some(23));
        action(&mut app, Action::BalanceWeaponRow(23));
        app.update();
        let world = app.world_mut();
        assert!(world.query::<&MenuDialog>().iter(world).any(|d| *d == MenuDialog::BalanceWeaponEdit(23)));
        let set_probability = |app: &mut App, value: &str| {
            app.world_mut().resource_mut::<Browser>().balance_ui.editing.as_mut().unwrap().break_prob = value.into();
        };
        set_probability(&mut app, "1.1");
        action(&mut app, Action::SaveBalanceWeapon);
        assert!(!app.world().resource::<Browser>().balance_edit_valid());
        set_probability(&mut app, "0.5");
        action(&mut app, Action::SaveBalanceWeapon);
        let browser = app.world().resource::<Browser>();
        assert_eq!(browser.form.balance.overrides().unwrap().items[&23][&ItemStat::BreakProbability].get(), 0.5);
        assert!(browser.balance_ui.editing.is_none());
        action(&mut app, Action::Back);
        assert_eq!(app.world().resource::<Session>().page, Page::WorldOptions);
        action(&mut app, Action::Back);
        assert_eq!(app.world().resource::<Session>().page, Page::NewWorld);
    }

    #[test]
    fn read_only_weapons_disable_save_and_escape_closes_one_level() {
        let mut app = weapon_page(true);
        action(&mut app, Action::BalanceWeaponRow(23));
        action(&mut app, Action::BalanceWeaponRow(23));
        app.update();
        let world = app.world_mut();
        assert!(world.query_filtered::<&Action, With<InteractionDisabled>>()
            .iter(world).any(|a| *a == Action::SaveBalanceWeapon));
        assert!(world.query::<&Field>().iter(world).next().is_none());
        action(&mut app, Action::SaveBalanceWeapon);
        assert!(app.world().resource::<Browser>().balance_ui.editing.is_some());
        for expected in [Page::BalanceWeapons, Page::WorldOptions, Page::Properties] {
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Escape);
            app.update();
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::Escape);
            assert_eq!(app.world().resource::<Session>().page, expected);
            assert!(app.world().resource::<Browser>().balance_ui.editing.is_none());
        }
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
            for (i, option) in [PlayerOption::Respawn, PlayerOption::Mechanics, PlayerOption::FriendlyFire].into_iter().enumerate() {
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
        browser.entries = vec![entry("first"), entry("second")];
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
        app.world_mut().resource_mut::<Browser>().entries[1].error =
            Some(EntryError::Unreadable("Damaged fixture".into()));
        action(&mut app, Action::Select(1));
        let browser = app.world().resource::<Browser>();
        assert!(browser.request.is_none());
        assert_eq!(browser.error_dialogs.front().map(String::as_str), Some("ui-world-damaged"));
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
                    .create(
                        browser.form.clone(),
                        None,
                        &std::collections::BTreeSet::new(),
                        catalog.clone(),
                        1,
                    )
                    .unwrap();
                let path = core.storage.save.clone();
                drop(core);
                drop(lease);
                original = Some((path.clone(), std::fs::read(&path).unwrap()));
                browser.properties = Some(Arc::new(
                    browser.library.properties(&path, &catalog).unwrap(),
                ));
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
        let mut game = Session::from_welcome(&Welcome::menu());
        game.page = Page::Worlds;
        app.insert_resource(browser).insert_resource(game);
        action(&mut app, Action::Properties);
        action(&mut app, Action::Delete);
        assert!(
            app.world()
                .resource::<Browser>()
                .delete_confirmation
                .is_some()
        );
        // Ordinary underlying controls cannot activate through a confirmation.
        action(&mut app, Action::Play);
        assert!(app.world().resource::<Browser>().request.is_none());
        for step in [Action::CancelDelete, Action::Delete, Action::ConfirmDelete] {
            action(&mut app, step);
            assert!(path.is_file()); // The presentation never deletes files.
            if step == Action::CancelDelete {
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
            assert_eq!(!browser.error_dialogs.is_empty(), invalid);
            assert!(!root.is_dir());
            assert!(!world.resource::<Client>().connected);
        }
    }

    #[test]
    fn failed_world_creation_keeps_join_password_for_retry() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("library");
        std::fs::write(&root, b"not a directory").unwrap();
        let mut world = World::new();
        world.insert_resource(Session::from_welcome(&Welcome::menu()));
        world.resource_mut::<Session>().page = Page::NewWorld;
        world.insert_resource(Client::dormant());
        world.insert_resource(sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap());
        let mut browser = Browser::new(root, None);
        browser.form.name = "Test World".into();
        browser.form.join_access = JoinAccess::PasswordRequired;
        browser.join_password = "secret".into();
        browser.request = Some(Request::Create);
        world.insert_resource(browser);
        lifecycle(&mut world);
        for _ in 0..1000 {
            lifecycle(&mut world);
            if !world.resource::<Browser>().busy() { break; }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let browser = world.resource::<Browser>();
        assert!(!browser.busy());
        assert!(!browser.error.is_empty());
        assert_eq!(browser.join_password, "secret");
    }

    #[test]
    fn failed_shutdown_returns_to_the_requested_menu_with_a_notice() {
        for mode in [FailureMode::Leave, FailureMode::Quit] {
            let mut world = World::new();
            world.insert_resource(I18n::new(Some("en-US"), None).unwrap());
            world.insert_resource(Session::from_welcome(&Welcome::menu()));
            world.resource_mut::<Session>().page = Page::Pause;
            world.insert_resource(Browser::new(PathBuf::new(), None));
            report_local_failure(&mut world, mode, "write failure".into());
            let game = world.resource::<Session>();
            let browser = world.resource::<Browser>();
            if mode == FailureMode::Leave {
                assert_eq!(game.page, Page::Worlds);
                assert_eq!(browser.error, "ui-world-save-failed");
                assert!(matches!(browser.request, Some(Request::Refresh)));
            } else {
                assert_eq!(game.page, Page::Home);
                assert_eq!(game.notice, world.resource::<I18n>().text("ui-world-save-failed"));
            }
        }
    }

    #[test]
    fn applying_properties_keeps_the_draft_and_password_for_retry() {
        let dir = tempfile::tempdir().unwrap();
        let mut browser = Browser::new(dir.path().join("library"), None);
        browser.form.name = "Original world".into();
        browser.form.seed = "42".into();
        let catalog = sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap();
        let (core, lease) = browser
            .library
            .create(
                browser.form.clone(),
                None,
                &std::collections::BTreeSet::new(),
                catalog.clone(),
                1,
            )
            .unwrap();
        let path = core.storage.save.clone();
        drop(core);
        drop(lease);
        let draft = browser.library.properties(&path, &catalog).unwrap();
        browser.form = Settings::from_rules(&draft.rules, draft.seed.clone());
        browser.max_players = "2048".into();
        browser.form.supernatural = false;
        browser.form.name = "Edited world".into();
        browser.form.join_access = JoinAccess::PasswordRequired;
        browser.join_password = "password".into();
        browser.properties = Some(Arc::new(draft));
        let mut game = Session::from_welcome(&Welcome::menu());
        game.page = Page::Properties;
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<AudioSource>()
            .init_asset_loader::<bevy::audio::AudioLoader>()
            .insert_resource(browser)
            .insert_resource(game);
        for _ in 0..2 {
            action(&mut app, Action::Apply);
            let mut browser = app.world_mut().resource_mut::<Browser>();
            let Some(Request::Apply(_, rules, _)) = browser.request.take() else {
                panic!("expected a world edit");
            };
            assert_eq!(rules.max_players, 2048);
            assert!(!rules.supernatural);
            assert!(browser.properties.is_some());
            assert_eq!(browser.join_password, "password");
            browser.error = "write failure".into();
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
            .insert_resource(sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap())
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
        app.insert_resource(crate::client_options::ShaderLoading::START);
        app.update();
        let label = app
            .world_mut()
            .query_filtered::<&Text, With<BusyLabel>>()
            .single(app.world())
            .unwrap();
        assert_eq!(label.0, app.world().resource::<I18n>().text("ui-busy-loading-shaders"));
        app.world_mut().remove_resource::<crate::client_options::ShaderLoading>();
        app.update();
        let dialog = app
            .world_mut()
            .query_filtered::<&sc_ui_hud::ui::panel_motion::Motion, With<BusyDialog>>()
            .single(app.world())
            .unwrap();
        assert!(!dialog.open);
    }
}

#[derive(Component)]
pub struct LoadingBar;
#[derive(Component)]
pub struct LoadingSeason(Handle<Image>);

/// Progress follows actual connection, CPU mesh and GPU readiness, never a timer.
pub fn loading_progress(
    client: Res<Client>,
    game: Res<Session>,
    images: Res<Assets<Image>>,
    ready: Res<sc_render::world_ready::Bridge>,
    mut bars: Query<&mut sc_ui_hud::value_bar_ui::Bar, With<LoadingBar>>,
    mut titles: Query<(&LoadingSeason, &mut TextColor)>,
) {
    let Ok(mut bar) = bars.single_mut() else {
        return;
    };
    if let Ok((gradient, mut color)) = titles.single_mut()
        && let Some(image) = images.get(&gradient.0)
    {
        let x = (game.environment.year * (image.width() - 1) as f32).round() as u32;
        if let Ok(tint) = image.get_color_at(x, 0) {
            color.set_if_neq(TextColor(tint));
            bar.lit = tint.to_srgba();
        }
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
    bar.value = bar.value.max(value);
}
