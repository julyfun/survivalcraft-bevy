//! Browser transports and world entry for the shared client.
use bevy::{platform::time::Instant, prelude::*};
use sc_client::{
    Page, Session,
    bridge::WorldSessionHooks,
    client::{self, Client},
};
use sc_render::world_ready::Bridge;
use crate::{server_directory::ServerTarget, world_menu::JoinProfile};
use sc_transport::transport::ClientIo;
pub use sc_transport::web_socket::{
    RECEIVE_BUDGET, Socket, canvas_focused, clear_token, protect, receive_pong,
    request_pointer_capture, stored_token,
};
use sc_transport::web_socket::save_token;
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
    server: Option<(SocketAddr, String, JoinProfile)>,
    expected_world: Option<[u8; 16]>,
    socket: Socket,
    started: Instant,
    last_reply: Instant,
    visibility_revision: u32,
    opened: bool,
    inspected: bool,
    join_password: String,
}

impl Join {
    fn remote(address: SocketAddr, route: String, profile: JoinProfile) -> Self {
        Self::new(Socket::open(&route), Some((address, route, profile)))
    }

    fn new(socket: Socket, server: Option<(SocketAddr, String, JoinProfile)>) -> Self {
        let now = Instant::now();
        Self {
            server,
            expected_world: None,
            socket,
            started: now,
            last_reply: now,
            visibility_revision: visibility_revision(),
            opened: false,
            inspected: false,
            join_password: String::new(),
        }
    }

    fn hello(&self, join_password: Option<Vec<u8>>) -> Result<(), String> {
        let (_, _, profile) = self.server.as_ref().ok_or("ui-server-world-missing")?;
        let (name, female, skin, token) = profile.clone().into_parts();
        self.socket.send(&ClientMessage::Hello {
            capabilities: sc_world::extensions::capabilities(),
            version: VERSION,
            name,
            token,
            update_name: false,
            female,
            skin,
            join_password,
        })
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
            if let Some((_, _, profile)) = &self.server {
                let has_token = matches!(profile, JoinProfile::Resume(_) | JoinProfile::ResumeManual(_));
                if self.join_password.is_empty() && self.expected_world.is_none() && !has_token {
                    self.inspected = true;
                    self.hello(None)?;
                } else {
                    self.socket
                        .send(&ClientMessage::InspectServer { version: VERSION })?;
                }
            }
        }
        let mut messages = self.socket.receive()?.into_iter();
        while let Some(message) = messages.next() {
            self.last_reply = Instant::now();
            match message {
                ServerMessage::ServerInfo(status) if !self.inspected => {
                    if status.version != VERSION {
                        return Err("Protocol version mismatch".into());
                    }
                    if let Some(expected) = self.expected_world
                        && status.world.as_ref().is_none_or(|w| w.id != expected)
                    {
                        return Err("Server returned a different world".into());
                    }
                    self.inspected = true;
                    let has_token = self.server.as_ref().is_some_and(|(_, _, p)| {
                        matches!(p, JoinProfile::Resume(_) | JoinProfile::ResumeManual(_))
                    });
                    if !self.join_password.is_empty() || has_token {
                        let challenge = status.challenge.ok_or("ui-server-management-unavailable")?;
                        let (_, route, _) = self.server.as_ref().ok_or("ui-server-world-missing")?;
                        sc_transport::web_socket::trust_key(route, &challenge)?;
                        let sealed = if !self.join_password.is_empty() {
                            Some(sc_world::server_management::seal_join_password(
                                challenge,
                                &self.join_password,
                            )?)
                        } else {
                            None
                        };
                        self.hello(sealed)?;
                    } else {
                        self.hello(None)?;
                    }
                }
                ServerMessage::Welcome { .. } => return Ok(Some((message, messages.collect()))),
                ServerMessage::Error(error) => return Err(error),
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
    resume: Option<(SocketAddr, String, String, String)>,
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
        profile: JoinProfile,
        expected_world: Option<[u8; 16]>,
        password: String,
        game: &mut Session,
    ) {
        let mut join = Join::remote(address, route, profile);
        join.expected_world = expected_world;
        join.join_password = password;
        self.start(join, game);
    }

    fn start(&mut self, join: Join, game: &mut Session) {
        self.local = join.server.is_none();
        self.resume = None;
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
        if !game.started && matches!(game.page, Page::Loading | Page::NewWorld) {
            self.start(Join::new(socket, None), game);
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

fn back(world: &mut World, online: &mut Online, page: Page, message: &str) {
    online.retry = None;
    online.resume = None;
    online.loading_world = None;
    clear_world_session(world);
    if let Some(mut browser) = world.get_resource_mut::<crate::world_menu::Browser>() {
        browser.player_setup = None;
        browser.join_password.clear();
    }
    world.insert_resource(Client::dormant());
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
                back(
                    world,
                    &mut online,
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
                && let Some((address, route, token, password)) = online.resume.clone()
            {
                let mut join = Join::remote(address, route, JoinProfile::Resume(token));
                let world_id = world.resource::<Client>().world_id;
                join.expected_world = (world_id != [0; 16]).then_some(world_id);
                join.join_password = password;
                online.join = Some(join);
            }
            return;
        }
        if let Some(join) = online.join.as_mut() {
            let page = world.resource::<Session>().page;
            if page != Page::Loading && !leaving && !escape {
                return;
            }
            let result = if escape || leaving {
                Err(String::new())
            } else {
                join.poll()
            };
            match result {
                Ok(None) => return,
                Err(error) => {
                    let expected_world = join.expected_world;
                    let server = join.server.take();
                    online.join = None;
                    if error == "Invalid resume credential"
                        && let Some((address, _, JoinProfile::Resume(token))) = server
                    {
                        if let Some(id) = expected_world {
                            clear_token(&sc_world::server_management::world_id_hex(id), &token);
                        }
                        back(world, &mut online, menu, "");
                        world.resource_scope(|world, mut browser: Mut<crate::world_menu::Browser>| {
                            browser.new_server_player(
                                &mut world.resource_mut::<Session>(),
                                ServerTarget::Direct(address),
                            );
                        });
                        return;
                    }
                    if !escape
                        && !leaving
                        && matches!(&server, Some((_, _, JoinProfile::ResumeManual(_))))
                    {
                        online.retry = None;
                        world.resource_scope(|world, mut browser: Mut<crate::world_menu::Browser>| {
                            browser.error = if error == "Invalid resume credential" {
                                "ui-server-credential-error"
                            } else if error == "Player is already connected" {
                                "ui-server-already-connected"
                            } else {
                                &error
                            }
                            .into();
                            browser.mark_dirty();
                            sc_ui_hud::ui::frontend::fade_to(
                                &mut world.resource_mut::<Session>(),
                                Page::PlayerSetup,
                            );
                        });
                        return;
                    }
                    if let Some((deadline, _)) = online.retry
                        && !escape
                        && !leaving
                        && now < deadline
                        && !matches!(
                            error.as_str(),
                            "Server returned a different world"
                                | "ui-server-key-changed"
                                | "ui-server-management-unavailable"
                                | "ui-server-join-password-invalid"
                                | "Protocol version mismatch"
                                | sc_world::extensions::INCOMPATIBLE
                                | "This server needs world creation; use Play > Join Server"
                        )
                    {
                        online.retry = Some((deadline, now + Duration::from_secs(1)));
                        return;
                    }
                    back(world, &mut online, if leaving { Page::Home } else { menu }, &error);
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
                            if let Some(expected) = join.expected_world
                                && welcome.world_id != expected
                            {
                                back(world, &mut online, menu, "Server returned a different world");
                                return;
                            }
                            if online.retry.take().is_some() {
                                clear_world_session(world);
                            }
                            if let Some(mut browser) =
                                world.get_resource_mut::<crate::world_menu::Browser>()
                            {
                                browser.player_setup = None;
                                browser.join_password.clear();
                            }
                            let world_id = welcome.world_id;
                            if let Some(hooks) = world.get_resource::<WorldSessionHooks>().copied()
                                && let Err(error) = (hooks.enter)(world, client, welcome)
                            {
                                back(world, &mut online, menu, &error);
                                return;
                            }
                            if let Some((address, route, _)) = join.server {
                                let world_key = sc_world::server_management::world_id_hex(world_id);
                                save_token(&world_key, &token);
                                online.resume = Some((address, route, token, join.join_password));
                            }
                            online.loading_world = Some(LoadingWorld {
                                started: Instant::now(),
                                logged_cpu: false,
                                scene_ready: false,
                            });
                            info!("Web world welcome: {elapsed} ms (local={})", online.local);
                        }
                        Err(error) => {
                            back(world, &mut online, menu, &error);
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
            && online.resume.is_some()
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
            back(world, &mut online, if leaving { Page::Home } else { menu }, &error);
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
