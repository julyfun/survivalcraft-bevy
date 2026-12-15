//! Browser transports and world entry for the shared client.
use bevy::{platform::time::Instant, prelude::*};
use sc_client::{
    Page, Session,
    bridge::WorldSessionHooks,
    client::{self, Client},
};
use sc_render::world_ready::Bridge;
use sc_server::server::ClientIo;
pub use sc_server::web_socket::{
    Credentials, RECEIVE_BUDGET, Socket, canvas_focused, clear_token, protect, receive_pong,
    request_pointer_capture, stored_token,
};
use sc_server::web_socket::{clearGameCredential, gameCredentials, saveGameCredentials};
use sc_ui_hud::web_error_ui as error_ui;
use sc_world::protocol::{ClientMessage, ServerMessage, VERSION};
use std::{net::SocketAddr, time::Duration};
use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = window)]
    fn prepareGameConnection();
    #[wasm_bindgen(js_namespace = window)]
    fn showOnlineGame(playing: bool);
    #[wasm_bindgen(js_namespace = window, js_name = takeGameEscape)]
    fn take_escape() -> bool;
    #[wasm_bindgen(js_namespace = window, js_name = gamePageHidden)]
    fn page_hidden() -> bool;
    #[wasm_bindgen(js_namespace = window, js_name = gameVisibilityRevision)]
    fn visibility_revision() -> u32;
}

const JOIN_TIMEOUT: Duration = Duration::from_secs(12);
const RESTORE_TIMEOUT: Duration = Duration::from_secs(60);
const RECONNECT_WINDOW: Duration = Duration::from_secs(45);

struct Join {
    server: Option<(SocketAddr, String)>,
    socket: Socket,
    credentials: Option<Credentials>,
    attempted_token: Option<String>,
    update_name: bool,
    started: Instant,
    last_reply: Instant,
    visibility_revision: u32,
    opened: bool,
    last_ping: Instant,
    configuring: bool,
    setup: Option<std::sync::Mutex<sc_server::server_connection::SetupChannel>>,
    proposal: Option<sc_server::server_management::Action>,
}

impl Join {
    fn remote(address: SocketAddr, route: String, credentials: Credentials) -> Self {
        let attempted_token = credentials.token.clone();
        let now = Instant::now();
        let socket = Socket::open(&route);
        Self {
            server: Some((address, route)),
            socket,
            credentials: Some(credentials),
            attempted_token,
            update_name: false,
            started: now,
            last_reply: now,
            visibility_revision: visibility_revision(),
            opened: false,
            last_ping: now,
            configuring: false,
            setup: None,
            proposal: None,
        }
    }

    fn poll(&mut self) -> Result<Option<(ServerMessage, Vec<ServerMessage>)>, String> {
        let revision = visibility_revision();
        if self.visibility_revision != revision {
            self.visibility_revision = revision;
            self.last_reply = Instant::now();
        }
        let state = self.socket.state();
        if state == 0 {
            let (timeout, message) = if self.socket.is_local() {
                (RESTORE_TIMEOUT, "读取存档超时")
            } else {
                (JOIN_TIMEOUT, "等待服务器响应超时")
            };
            if self.last_reply.elapsed() >= timeout {
                return Err(message.into());
            }
            return Ok(None);
        }
        if state == 1 && !self.opened {
            self.opened = true;
            self.last_reply = Instant::now();
        }
        if self.configuring {
            if self.last_ping.elapsed() >= Duration::from_secs(1) {
                self.socket.send(&ClientMessage::Ping { nonce: 0 })?;
                self.last_ping = Instant::now();
            }
            if let Some(setup) = self.setup.as_mut()
                && let Ok(setup) = setup.get_mut()
                && let Ok((settings, password, join_password)) = setup.requests.try_recv()
            {
                self.proposal = Some(sc_server::server_management::Action::Create {
                    settings: Box::new(settings),
                    password,
                    join_password,
                });
                self.socket.send(&ClientMessage::InspectServer {
                    version: VERSION,
                    token: None,
                })?;
            }
        }
        if state == 1
            && let Some(credentials) = self.credentials.take()
        {
            self.socket.send(&ClientMessage::Hello {
                capabilities: sc_world::extensions::capabilities(),
                version: VERSION,
                name: credentials.name,
                token: credentials.token,
                update_name: self.update_name,
                female: false,
                skin: String::new(),
                join_password: None,
            })?;
        }
        let mut messages = self.socket.receive()?.into_iter();
        while let Some(message) = messages.next() {
            self.last_reply = Instant::now();
            match message {
                ServerMessage::Welcome { .. } => return Ok(Some((message, messages.collect()))),
                ServerMessage::Error(error) => return Err(error),
                ServerMessage::WorldSetup {
                    version,
                    capabilities,
                    state,
                    error,
                } => {
                    if version != VERSION {
                        return Err("Protocol version mismatch".into());
                    }
                    let setup = self
                        .setup
                        .as_mut()
                        .and_then(|setup| setup.get_mut().ok())
                        .ok_or("ui-server-setup-disconnected")?;
                    setup
                        .status
                        .try_send((state, error, capabilities))
                        .map_err(|_| "ui-server-setup-disconnected")?;
                    self.configuring = true;
                }
                ServerMessage::ServerInfo(status) if self.proposal.is_some() => {
                    let challenge = status.challenge.ok_or("ui-server-management-unavailable")?;
                    let (_, route) = self
                        .server
                        .as_ref()
                        .ok_or("ui-server-management-unavailable")?;
                    if let Some(action) = self.proposal.take() {
                        self.socket.send(&ClientMessage::ManageServer {
                            ciphertext: protect(route, challenge, action)?,
                        })?;
                    }
                }
                _ => {}
            }
        }
        if self.last_reply.elapsed() >= JOIN_TIMEOUT {
            return Err("等待服务器响应超时".into());
        }
        Ok(None)
    }
}

#[derive(Default, Resource)]
pub struct Online {
    join: Option<Join>,
    loading_world: Option<LoadingWorld>,
    local: bool,
    leave: bool,
    server: Option<(SocketAddr, String)>,
    credentials: Option<Credentials>,
    retry: Option<(Instant, Instant)>,
    resume_playing: bool,
}

struct LoadingWorld {
    started: Instant,
    logged_cpu: bool,
    scene_ready: bool,
}

impl Online {
    pub fn join(
        &mut self,
        address: SocketAddr,
        route: String,
        name: Option<String>,
        browser: &mut crate::world_menu::Browser,
        game: &mut Session,
    ) {
        if let Ok(mut credentials) = serde_json::from_str::<Credentials>(&gameCredentials(&route))
            && credentials.token.is_some()
        {
            let update_name = name.is_some();
            if let Some(name) = name {
                credentials.name = name;
            }
            let mut join = Join::remote(address, route, credentials);
            join.update_name = update_name;
            join.setup = Some(std::sync::Mutex::new(browser.setup_bridge()));
            self.start(join, game);
        } else {
            browser.prompt_web_name(game, address, name.as_deref());
        }
    }

    pub fn join_new(
        &mut self,
        address: SocketAddr,
        route: String,
        name: String,
        setup: sc_server::server_connection::SetupChannel,
        game: &mut Session,
    ) {
        let mut join = Join::remote(address, route, Credentials { name, token: None });
        join.setup = Some(std::sync::Mutex::new(setup));
        self.start(join, game);
    }

    fn start(&mut self, join: Join, game: &mut Session) {
        self.local = join.server.is_none();
        self.server = join.server.clone();
        self.credentials = None;
        self.retry = None;
        self.resume_playing = true;
        self.join = Some(join);
        sc_ui_hud::ui::frontend::fade_to(game, Page::Loading);
        prepareGameConnection();
    }

    pub fn leave(&mut self) {
        self.leave = true;
    }

    pub fn start_local(&mut self, transport: u32, game: &mut Session) {
        let socket = Socket::from_local(transport);
        if !game.started && game.page == Page::Loading {
            let now = Instant::now();
            self.start(
                Join {
                    server: None,
                    socket,
                    credentials: None,
                    attempted_token: None,
                    update_name: false,
                    started: now,
                    last_reply: now,
                    visibility_revision: visibility_revision(),
                    opened: false,
                    last_ping: now,
                    configuring: false,
                    setup: None,
                    proposal: None,
                },
                game,
            );
        }
    }
}

pub struct Multiplayer;
impl Plugin for Multiplayer {
    fn build(&self, app: &mut App) {
        error_ui::install(app);
        app.init_resource::<Online>()
            .add_systems(PreUpdate, escape_key.after(bevy::input::InputSystems))
            .add_systems(PreUpdate, error_ui::update.after(escape_key))
            .add_systems(Update, lifecycle.before(client::receive));
    }
}

fn escape_key(mut keys: ResMut<ButtonInput<KeyCode>>) {
    if take_escape() {
        keys.press(KeyCode::Escape);
        keys.release(KeyCode::Escape);
    }
}

fn clear_world_session(world: &mut World) {
    if let Some(hooks) = world.get_resource::<WorldSessionHooks>().copied() {
        (hooks.clear)(world);
    }
}

fn back(world: &mut World, page: Page, message: &str) {
    clear_world_session(world);
    world.insert_resource(Client::dormant());
    world
        .resource_mut::<crate::world_menu::Browser>()
        .finish_web_setup();
    sc_ui_hud::ui::frontend::fade_to(&mut world.resource_mut::<Session>(), page);
    showOnlineGame(false);
    if !message.is_empty() {
        error_ui::enqueue(message);
    }
}

pub fn lifecycle(world: &mut World) {
    world.resource_scope(|world, mut online: Mut<Online>| {
        let menu = if online.local { Page::Worlds } else { Page::Multiplayer };
        let escape = world
            .resource::<ButtonInput<KeyCode>>()
            .just_pressed(KeyCode::Escape);
        let leaving = std::mem::take(&mut online.leave);
        if page_hidden() && !leaving {
            return;
        }
        let now = Instant::now();
        if let Some((deadline, next)) = online.retry
            && online.join.is_none()
        {
            if leaving || escape || now >= deadline {
                online.retry = None;
                online.loading_world = None;
                back(
                    world,
                    if leaving { Page::Home } else { menu },
                    if leaving || escape { "" } else { "重新连接超时" },
                );
                if escape {
                    world
                        .resource_mut::<ButtonInput<KeyCode>>()
                        .clear_just_pressed(KeyCode::Escape);
                }
                return;
            }
            if now >= next
                && let (Some((address, route)), Some(credentials)) =
                    (online.server.clone(), online.credentials.clone())
            {
                online.join = Some(Join::remote(address, route, credentials));
            }
            return;
        }
        if let Some(join) = online.join.as_mut() {
            let page = world.resource::<Session>().page;
            if page != Page::Loading && !join.configuring && !leaving && !escape {
                return;
            }
            let canceled_setup =
                join.configuring && !world.resource::<crate::world_menu::Browser>().has_remote_setup();
            let result = if (!join.configuring && escape) || leaving || canceled_setup {
                Err(String::new())
            } else {
                join.poll()
            };
            match result {
                Ok(None) => return,
                Err(error) => {
                    let rejected = if error == "Invalid resume credential" {
                        join.server.clone().zip(join.attempted_token.take())
                    } else {
                        None
                    };
                    online.join = None;
                    if let Some(((address, route), token)) = rejected {
                        clearGameCredential(&route, &token);
                        online.credentials = None;
                        online.retry = None;
                        back(world, menu, "");
                        let name = world
                            .resource::<crate::server_directory::Directory>()
                            .player_name(address)
                            .map(str::to_owned);
                        world.resource_scope(|world, mut browser: Mut<crate::world_menu::Browser>| {
                            browser.prompt_web_name(
                                &mut world.resource_mut::<Session>(),
                                address,
                                name.as_deref(),
                            );
                        });
                        return;
                    }
                    if let Some((deadline, _)) = online.retry
                        && !escape
                        && !leaving
                        && now < deadline
                    {
                        online.retry = Some((deadline, now + Duration::from_secs(1)));
                        return;
                    }
                    online.retry = None;
                    back(world, if leaving { Page::Home } else { menu }, &error);
                    if escape {
                        world
                            .resource_mut::<ButtonInput<KeyCode>>()
                            .clear_just_pressed(KeyCode::Escape);
                    }
                    return;
                }
                Ok(Some((message, incoming))) => {
                    let Some(join) = online.join.take() else {
                        return;
                    };
                    let elapsed = join.started.elapsed().as_millis();
                    match Client::accept(ClientIo::Web(join.socket), None, message, incoming) {
                        Ok((client, welcome, token)) => {
                            world
                                .resource_mut::<crate::world_menu::Browser>()
                                .finish_web_setup();
                            if online.retry.take().is_some() {
                                clear_world_session(world);
                            }
                            if let Some((_, route)) = join.server {
                                saveGameCredentials(&route, &welcome.you.name, &token);
                                online.credentials = Some(Credentials {
                                    name: welcome.you.name.clone(),
                                    token: Some(token),
                                });
                            }
                            if let Some(hooks) = world.get_resource::<WorldSessionHooks>().copied() {
                                (hooks.enter)(world, client, welcome);
                            }
                            online.loading_world = Some(LoadingWorld {
                                started: Instant::now(),
                                logged_cpu: false,
                                scene_ready: false,
                            });
                            info!("Web world welcome: {elapsed} ms (local={})", online.local);
                        }
                        Err(error) => {
                            online.retry = None;
                            back(world, menu, &error);
                        }
                    }
                }
            }
            return;
        }

        let game = world.resource::<Session>();
        let client = world.resource::<Client>();
        if game.started
            && !client.connected
            && !leaving
            && online.credentials.is_some()
            && online.loading_world.is_none()
        {
            online.retry = Some((now + RECONNECT_WINDOW, now));
            world.resource_mut::<Session>().page = Page::Loading;
            showOnlineGame(false);
            return;
        }
        if game.started && client.connected && online.loading_world.is_none() {
            online.resume_playing = game.playing || matches!(game.page, Page::Craft | Page::Stats);
        }
        let resume_playing = online.resume_playing;
        let warm_simulation = online.local && resume_playing;
        let error = if leaving {
            Some(String::new())
        } else if game.started && !client.connected {
            Some(game.notice.clone())
        } else if let Some(loading) = online.loading_world.as_mut() {
            let ready = world.resource::<Bridge>().loading_status();
            if ready.cpu_ready && !loading.logged_cpu {
                loading.logged_cpu = true;
                info!(
                    "Web terrain CPU ready: {} ms after welcome ({} lit chunks)",
                    loading.started.elapsed().as_millis(),
                    ready.light_chunks
                );
            }
            // The render bridge stops publishing loading status after the page
            // switches. Keep the completed readiness check through that frame.
            loading.scene_ready |= ready.ready;
            let simulation_ready = !warm_simulation
                || ((ready.cpu_ready || loading.scene_ready)
                    && world.resource_mut::<Client>().warm_local_entry());
            if escape {
                Some(String::new())
            } else if !(loading.scene_ready && simulation_ready)
                && loading.started.elapsed() >= Duration::from_secs(30)
            {
                warn!(
                    "Web terrain entry timed out: {}/{} lit, {}/{} GPU meshes, pending pipelines {:?}, errors {:?}",
                    ready.light_chunks,
                    ready.required_light_chunks,
                    ready.gpu_meshes,
                    ready.required_meshes,
                    ready.pending_labels,
                    ready.errors
                );
                Some("地图加载超时".to_owned())
            } else {
                if loading.scene_ready && simulation_ready {
                    let mut game = world.resource_mut::<Session>();
                    let destination = if resume_playing { Page::Home } else { Page::Pause };
                    if !sc_ui_hud::ui::frontend::fade_to(&mut game, destination) {
                        return;
                    }
                    info!(
                        "Web terrain GPU ready: {} ms after welcome",
                        loading.started.elapsed().as_millis()
                    );
                    online.loading_world = None;
                    game.resume();
                    if destination == Page::Pause {
                        game.playing = false;
                        game.page = Page::Pause;
                    }
                    world.resource_mut::<Client>().finish_local_entry();
                    showOnlineGame(true);
                }
                None
            }
        } else {
            None
        };
        if let Some(error) = error {
            online.loading_world = None;
            back(world, if leaving { Page::Home } else { menu }, &error);
            if online.local && !leaving {
                world.resource_mut::<crate::world_menu::Browser>().request =
                    Some(crate::world_menu::Request::Refresh);
            }
            if escape {
                world
                    .resource_mut::<ButtonInput<KeyCode>>()
                    .clear_just_pressed(KeyCode::Escape);
            }
        }
    });
}
