//! The multiplayer world list and its client-owned server configuration.
use sc_client::{
    Page,
    Session,
};
use sc_server::server_management::{Action, Status};
use crate::world_menu::Browser;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, net::SocketAddr, path::Path};

#[derive(Clone, Copy, Deserialize)]
pub struct Preset {
    pub label: &'static str,
    pub address: SocketAddr,
}

#[derive(Clone, Deserialize, Serialize)]
struct Book {
    addresses: Vec<SocketAddr>,
    #[serde(default)]
    player_names: BTreeMap<SocketAddr, String>,
}

struct Management {
    address: SocketAddr,
    task: transport::Task,
    deleted_token: Option<String>,
    created_world: bool,
    deleted_world: bool,
    player_name: Option<String>,
    label: &'static str,
}

#[derive(Resource)]
pub struct Directory {
    presets: Vec<Preset>,
    book: Option<Book>,
    pub online: BTreeMap<SocketAddr, Status>,
    pub selected: Option<SocketAddr>,
    pub managing: bool,
    refresh: bool,
    on_page: bool,
    scans: Vec<(SocketAddr, transport::Task)>,
    manage: Option<Management>,
}

pub struct ServerDirectory;

impl Plugin for ServerDirectory {
    fn build(&self, app: &mut App) {
        let presets =
            serde_json::from_str(include_str!("../../../assets/config/multiplayer-servers.json"))
                .unwrap_or_default();
        app.insert_resource(Directory {
            presets,
            book: None,
            online: BTreeMap::new(),
            selected: None,
            managing: false,
            refresh: true,
            on_page: false,
            scans: Vec::new(),
            manage: None,
        })
        .add_systems(Update, update.before(crate::world_menu::draw));
    }
}

impl Directory {
    pub fn addresses(&self) -> &[SocketAddr] {
        self.book.as_ref().map_or(&[], |book| &book.addresses)
    }

    pub fn label(&self, address: SocketAddr) -> Option<&'static str> {
        self.presets
            .iter()
            .find(|preset| preset.address == address)
            .map(|preset| preset.label)
    }

    pub fn refresh(&mut self) {
        self.refresh = true;
    }

    pub fn player_name(&self, address: SocketAddr) -> Option<&str> {
        self.book
            .as_ref()?
            .player_names
            .get(&address)
            .map(String::as_str)
    }

    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    pub fn player_name_by_label(&self, label: &str) -> Option<&str> {
        let address = self
            .presets
            .iter()
            .find(|preset| preset.label == label)?
            .address;
        self.player_name(address)
    }

    pub fn set_player_name(
        &mut self,
        root: &Path,
        address: SocketAddr,
        name: String,
    ) -> Result<(), String> {
        if !sc_server::server_connection::valid_name(&name) {
            return Err("ui-server-invalid-player".into());
        }
        let mut book = self.book.clone().ok_or("ui-server-list-unavailable")?;
        book.player_names.insert(address, name);
        transport::save_book(root, &book)?;
        self.book = Some(book);
        Ok(())
    }

    pub fn scanning(&self) -> bool {
        !self.scans.is_empty()
    }

    pub fn busy(&self) -> bool {
        self.manage.is_some()
    }

    pub fn busy_key(&self) -> Option<&'static str> {
        self.manage.as_ref().map(|m| m.label)
    }

    pub fn add(&mut self, root: &Path, address: SocketAddr) -> Result<(), String> {
        #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
        if self.label(address).is_none() {
            return Err("ui-server-not-registered".into());
        }
        let mut book = self.book.clone().ok_or("ui-server-list-unavailable")?;
        if book.addresses.contains(&address) {
            return Ok(());
        }
        if book.addresses.len() >= 32 {
            return Err("ui-server-list-full".into());
        }
        book.addresses.push(address);
        transport::save_book(root, &book)?;
        self.book = Some(book);
        self.refresh = true;
        Ok(())
    }

    pub fn remove(&mut self, root: &Path) -> Result<(), String> {
        let Some(address) = self.selected else {
            return Ok(());
        };
        let mut book = self.book.clone().ok_or("ui-server-list-unavailable")?;
        book.addresses.retain(|&entry| entry != address);
        book.player_names.remove(&address);
        transport::save_book(root, &book)?;
        self.book = Some(book);
        self.selected = None;
        self.online.remove(&address);
        self.scans.retain(|(entry, _)| *entry != address);
        Ok(())
    }

    pub fn manage(
        &mut self,
        root: &Path,
        address: SocketAddr,
        action: Action,
        player_name: Option<String>,
    ) -> Result<(), String> {
        if self.busy() {
            return Err("ui-server-management-retry".into());
        }
        let deleted_token = match &action {
            Action::DeleteCharacter { token, .. } => Some(token.clone()),
            Action::Create { .. } | Action::DeleteWorld { .. } => {
                transport::token(root, address, self.label(address))
            }
            _ => None,
        };
        let created_world = matches!(&action, Action::Create { .. });
        let deleted_world = matches!(&action, Action::DeleteWorld { .. });
        let label = match &action {
            Action::Create { .. } => "ui-server-setup-creating",
            Action::DeleteCharacter { .. } => "ui-busy-deleting-player",
            Action::EditCharacter { .. } => "ui-busy-saving-player",
            Action::Edit { .. } => "ui-busy-saving-world",
            Action::DeleteWorld { .. } => "ui-busy-deleting-world",
        };
        self.manage = Some(Management {
            address,
            task: transport::Task::start(root, address, self.label(address), Some(action))?,
            deleted_token,
            created_world,
            deleted_world,
            player_name,
            label,
        });
        Ok(())
    }
}

fn update(
    mut directory: ResMut<Directory>,
    mut browser: ResMut<Browser>,
    mut game: ResMut<Session>,
) {
    if let Some(mut result) = directory.manage.as_mut().and_then(|job| job.task.poll())
        && let Some(Management {
            address,
            deleted_token,
            created_world,
            deleted_world,
            player_name,
            ..
        }) = directory.manage.take()
    {
        if result.is_ok() {
            let label = directory.label(address);
            if let Some(token) = deleted_token {
                transport::clear_token(&browser.library.root, address, label, &token);
            }
            if let Some(name) = player_name {
                result = directory
                    .set_player_name(&browser.library.root, address, name)
                    .map(|()| None);
            }
            if deleted_world || created_world {
                directory.online.remove(&address);
            }
            directory.refresh = true;
            if created_world {
                if browser.is_creating_server(address) && game.page == Page::NewWorld {
                    let saved_name = directory
                        .player_name(address)
                        .filter(|name| *name != "Player")
                        .map(str::to_owned);
                    browser.finish_server_create(&mut game, address, label, saved_name.as_deref());
                }
            } else {
                browser.end_server_properties();
                sc_ui_hud::ui::frontend::navigate_quietly(&mut game, Page::Multiplayer);
            }
        } else if created_world {
            directory.online.remove(&address);
            directory.refresh = true;
        }
        browser.error = result.err().unwrap_or_default();
        browser.mark_dirty();
    }
    if game.page != Page::Multiplayer {
        if directory.on_page {
            directory.on_page = false;
        }
        return;
    }
    if !directory.on_page {
        directory.on_page = true;
        directory.refresh = true;
    }
    if directory.book.is_none() {
        directory.book = transport::load_book(&browser.library.root).or_else(|| {
            Some(Book {
                addresses: directory
                    .presets
                    .iter()
                    .map(|preset| preset.address)
                    .collect(),
                player_names: BTreeMap::new(),
            })
        });
    }
    if directory.refresh && !directory.managing {
        directory.refresh = false;
        let scans = directory
            .addresses()
            .iter()
            .filter_map(|&address| {
                transport::Task::start(
                    &browser.library.root,
                    address,
                    directory.label(address),
                    None,
                )
                .ok()
                .map(|task| (address, task))
            })
            .collect();
        directory.scans = scans;
        browser.mark_dirty();
    }
    let mut completed = Vec::new();
    if !directory.scans.is_empty() {
        directory.scans.retain_mut(|(address, task)| {
            if let Some(result) = task.poll() {
                completed.push((*address, result));
                false
            } else {
                true
            }
        });
    }
    for (address, result) in completed {
        match result {
            Ok(Some(status)) => {
                directory.online.insert(address, status);
            }
            _ => {
                directory.online.remove(&address);
            }
        }
        browser.mark_dirty();
    }
}

pub fn token(root: &Path, address: SocketAddr, label: Option<&str>) -> Option<String> {
    transport::token(root, address, label)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn player_names_are_local_to_a_server_address_and_old_lists_still_load() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let first = "127.0.0.1:40101".parse().unwrap();
    let second = "127.0.0.1:40102".parse().unwrap();
    let old_book: Book =
        serde_json::from_str(r#"{"addresses":["127.0.0.1:40101","127.0.0.1:40102"]}"#).unwrap();
    let mut app = App::new();
    app.add_plugins(ServerDirectory);
    let mut servers = app.world_mut().resource_mut::<Directory>();
    servers.book = Some(old_book);
    servers
        .set_player_name(root, first, "Local Profile".into())
        .unwrap();
    assert_eq!(servers.player_name(first), Some("Local Profile"));
    assert_eq!(servers.player_name(second), None);
    let saved = transport::load_book(root).unwrap();
    assert_eq!(saved.addresses, [first, second]);
    assert_eq!(saved.player_names[&first], "Local Profile");
}

type Reply = Result<Option<Status>, String>;

#[cfg(not(all(target_arch = "wasm32", feature = "web-preview")))]
mod transport {
    use super::*;
    use sc_server::server_connection;
    use bevy::tasks::{IoTaskPool, futures::check_ready};

    pub(super) struct Task(bevy::tasks::Task<Reply>);
    impl Task {
        pub(super) fn start(
            root: &Path,
            address: SocketAddr,
            _: Option<&str>,
            action: Option<Action>,
        ) -> Result<Self, String> {
            let path = server_connection::server_credentials(root, address);
            Ok(Self(IoTaskPool::get().spawn(async move {
                match action {
                    Some(action) => {
                        server_connection::manage(address, &path, action).map(|()| None)
                    }
                    None => {
                        server_connection::inspect(address, server_connection::read_token(&path)?)
                            .map(Some)
                    }
                }
            })))
        }

        pub(super) fn poll(&mut self) -> Option<Reply> {
            check_ready(&mut self.0)
        }
    }

    pub(super) fn load_book(root: &Path) -> Option<Book> {
        serde_json::from_slice(&std::fs::read(root.join("multiplayer-servers.json")).ok()?).ok()
    }

    pub(super) fn save_book(root: &Path, book: &Book) -> Result<(), String> {
        sc_core::save::write_atomic(&root.join("multiplayer-servers.json"), book)
    }

    pub(super) fn token(root: &Path, address: SocketAddr, _: Option<&str>) -> Option<String> {
        server_connection::read_token(&server_connection::server_credentials(root, address))
            .ok()
            .flatten()
    }

    pub(super) fn clear_token(root: &Path, address: SocketAddr, _: Option<&str>, rejected: &str) {
        let path = server_connection::server_credentials(root, address);
        if server_connection::read_token(&path)
            .ok()
            .flatten()
            .as_deref()
            == Some(rejected)
        {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
mod transport {
    use super::*;
    use sc_world::protocol::{ClientMessage, ServerMessage, VERSION};
    use crate::web_multiplayer::Socket;
    use bevy::platform::time::Instant;
    use std::time::Duration;
    use wasm_bindgen::prelude::wasm_bindgen;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = window)]
        fn loadGameServerBook() -> Option<String>;
        #[wasm_bindgen(js_namespace = window)]
        fn saveGameServerBook(book: &str) -> bool;
    }

    pub(super) struct Task {
        socket: Socket,
        label: String,
        started: Instant,
        sent: bool,
        token: Option<String>,
        action: Option<Action>,
    }

    impl Task {
        pub(super) fn start(
            root: &Path,
            address: SocketAddr,
            label: Option<&str>,
            action: Option<Action>,
        ) -> Result<Self, String> {
            let label = label.ok_or("ui-server-not-registered")?;
            Ok(Self {
                socket: Socket::open(label),
                label: label.into(),
                started: Instant::now(),
                sent: false,
                token: token(root, address, Some(label)),
                action,
            })
        }

        pub(super) fn poll(&mut self) -> Option<Reply> {
            if self.started.elapsed() >= Duration::from_secs(5) {
                return Some(Err("Server handshake timed out".into()));
            }
            self.advance().transpose()
        }

        fn advance(&mut self) -> Result<Option<Option<Status>>, String> {
            if self.socket.state() == 0 {
                return Ok(None);
            }
            if !self.sent {
                self.socket.send(&ClientMessage::InspectServer {
                    version: VERSION,
                    token: self.token.take(),
                })?;
                self.sent = true;
            }
            for reply in self.socket.receive()? {
                match reply {
                    ServerMessage::ServerInfo(status) => {
                        if let Some(action) = self.action.take() {
                            let challenge =
                                status.challenge.ok_or("ui-server-management-unavailable")?;
                            let ciphertext =
                                crate::web_multiplayer::protect(&self.label, challenge, action)?;
                            self.socket
                                .send(&ClientMessage::ManageServer { ciphertext })?;
                        } else {
                            return Ok(Some(Some(status)));
                        }
                    }
                    ServerMessage::ManagementResult { error } if error.is_empty() => {
                        return Ok(Some(None));
                    }
                    ServerMessage::ManagementResult { error } | ServerMessage::Error(error) => {
                        return Err(error);
                    }
                    _ => (),
                }
            }
            Ok(None)
        }
    }

    pub(super) fn load_book(_: &Path) -> Option<Book> {
        serde_json::from_str(&loadGameServerBook()?).ok()
    }

    pub(super) fn save_book(_: &Path, book: &Book) -> Result<(), String> {
        let data = serde_json::to_string(book).map_err(|error| error.to_string())?;
        saveGameServerBook(&data)
            .then_some(())
            .ok_or_else(|| "ui-server-list-unavailable".into())
    }

    pub(super) fn token(_: &Path, _: SocketAddr, label: Option<&str>) -> Option<String> {
        crate::web_multiplayer::stored_token(label?)
    }

    pub(super) fn clear_token(_: &Path, _: SocketAddr, label: Option<&str>, rejected: &str) {
        if let Some(label) = label {
            crate::web_multiplayer::clear_token(label, rejected);
        }
    }
}
