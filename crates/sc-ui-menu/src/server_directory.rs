//! The multiplayer world list and its client-owned server configuration.
use crate::world_menu::Browser;
use bevy::prelude::*;
use sc_client::{Page, Session};
use sc_transport::server_connection::Inspection;
use sc_world::server_management::{Action, CharacterSummary, ManagementReply};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    net::SocketAddr,
    path::Path,
};

const MAX_CONCURRENT_SCANS: usize = 8;
const MAX_PORT_SPAN: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Preset {
    Directory {
        label: &'static str,
        directory: SocketAddr,
        ports: [u16; 2],
    },
    Direct {
        label: &'static str,
        address: SocketAddr,
    },
}

impl Preset {
    pub fn label(self) -> &'static str {
        match self {
            Self::Directory { label, .. } | Self::Direct { label, .. } => label,
        }
    }

    pub fn matches(self, address: SocketAddr) -> bool {
        match self {
            Self::Directory {
                directory, ports, ..
            } => {
                address.ip() == directory.ip()
                    && address.port() >= ports[0]
                    && address.port() <= ports[1]
            }
            Self::Direct {
                address: target, ..
            } => target == address,
        }
    }

    pub fn web_route(self, address: SocketAddr) -> Option<String> {
        if !self.matches(address) {
            return None;
        }
        Some(match self {
            Self::Directory { label, .. } => format!("{label}:{}", address.port()),
            Self::Direct { label, .. } => label.to_owned(),
        })
    }
}

fn parse_presets(raw: &'static str) -> Result<Vec<Preset>, String> {
    let presets: Vec<Preset> = serde_json::from_str(raw).map_err(|error| error.to_string())?;
    if presets.is_empty() {
        return Err("Embedded multiplayer-servers.json must not be empty".into());
    }
    let mut labels = BTreeSet::new();
    for (index, &preset) in presets.iter().enumerate() {
        if preset.label().trim().is_empty()
            || preset.label().contains(':')
            || !labels.insert(preset.label())
        {
            return Err(format!(
                "Invalid or duplicate preset label '{}'",
                preset.label()
            ));
        }
        match preset {
            Preset::Directory {
                directory, ports, ..
            } => {
                if directory.ip().is_unspecified() || directory.port() == 0 {
                    return Err(format!("Invalid directory endpoint {directory}"));
                }
                if ports[0] == 0 || ports[0] > ports[1] {
                    return Err(format!("Invalid port range {}-{}", ports[0], ports[1]));
                }
                if usize::from(ports[1] - ports[0]) + 1 > MAX_PORT_SPAN {
                    return Err(format!(
                        "Port range {}-{} exceeds maximum span of {MAX_PORT_SPAN}",
                        ports[0], ports[1]
                    ));
                }
            }
            Preset::Direct { address, .. } => {
                if address.ip().is_unspecified() || address.port() == 0 {
                    return Err(format!("Invalid server address {address}"));
                }
            }
        }
        for &other in &presets[..index] {
            if presets_overlap(preset, other) {
                return Err(format!(
                    "Overlapping presets '{}' and '{}'",
                    other.label(),
                    preset.label()
                ));
            }
        }
    }
    Ok(presets)
}

fn presets_overlap(a: Preset, b: Preset) -> bool {
    match (a, b) {
        (Preset::Direct { address: x, .. }, Preset::Direct { address: y, .. }) => x == y,
        (Preset::Direct { address, .. }, dir @ Preset::Directory { .. })
        | (dir @ Preset::Directory { .. }, Preset::Direct { address, .. }) => dir.matches(address),
        (
            Preset::Directory {
                directory: d1,
                ports: p1,
                ..
            },
            Preset::Directory {
                directory: d2,
                ports: p2,
                ..
            },
        ) => d1.ip() == d2.ip() && p1[0] <= p2[1] && p2[0] <= p1[1],
    }
}

#[derive(Clone, Deserialize, Serialize)]
struct Book {
    addresses: Vec<SocketAddr>,
}

struct Management {
    target: ServerTarget,
    task: transport::Task,
    deleted_token: Option<String>,
    label: &'static str,
    kind: ManagementKind,
}

#[derive(Clone, Copy)]
enum ManagementKind {
    Authenticate,
    OpenCharacters,
    Other,
}

impl ManagementKind {
    fn report_error(self, browser: &mut Browser, error: String) {
        match self {
            Self::Authenticate => browser.authentication_failed(error),
            Self::OpenCharacters => browser.show_error_dialog(error),
            Self::Other => browser.error = error,
        }
    }
}

struct ScanRound {
    targets: BTreeSet<SocketAddr>,
    discoveries: Vec<transport::DiscoveryTask>,
    discovery_succeeded: bool,
    failed_directories: BTreeSet<String>,
    inspected_server: bool,
    pending: VecDeque<SocketAddr>,
    active: Vec<(SocketAddr, transport::Task)>,
    pruned_after_discovery: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum ScanFailure {
    Partial,
    All,
}

impl ScanRound {
    fn new(saved: &[SocketAddr], presets: &[Preset]) -> Self {
        let mut round = Self {
            targets: BTreeSet::new(),
            discoveries: transport::start_discoveries(presets),
            discovery_succeeded: false,
            failed_directories: BTreeSet::new(),
            inspected_server: false,
            pending: VecDeque::new(),
            active: Vec::new(),
            pruned_after_discovery: false,
        };
        for &address in saved {
            round.enqueue(address);
        }
        round
    }

    fn enqueue(&mut self, address: SocketAddr) {
        if self.targets.insert(address) {
            self.pending.push_back(address);
        }
    }

    fn is_done(&self) -> bool {
        self.discoveries.is_empty() && self.pending.is_empty() && self.active.is_empty()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ServerTarget {
    Direct(SocketAddr),
    #[cfg(not(target_arch = "wasm32"))]
    Lan(SocketAddr, [u8; 16]),
}

impl ServerTarget {
    pub fn address(self) -> SocketAddr {
        match self {
            Self::Direct(address) => address,
            #[cfg(not(target_arch = "wasm32"))]
            Self::Lan(address, _) => address,
        }
    }

    pub fn credentials(self, root: &Path) -> std::path::PathBuf {
        use sc_transport::server_connection;
        match self {
            Self::Direct(address) => server_connection::server_credentials(root, address),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Lan(_, world) => server_connection::world_credentials(root, world),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
enum LanCharacter {
    Pending(transport::Task),
    Ready(Option<CharacterSummary>),
}

#[derive(Resource)]
pub struct Directory {
    presets: Vec<Preset>,
    book: Option<Book>,
    pub online: BTreeMap<SocketAddr, Inspection>,
    #[cfg(not(target_arch = "wasm32"))]
    pub lan: BTreeMap<SocketAddr, sc_server::lan::Beacon>,
    #[cfg(not(target_arch = "wasm32"))]
    lan_scanner: Option<sc_server::lan::Scanner>,
    #[cfg(not(target_arch = "wasm32"))]
    lan_character: Option<(ServerTarget, LanCharacter)>,
    pub selected: Option<SocketAddr>,
    refresh: bool,
    on_page: bool,
    scan: Option<ScanRound>,
    manage: Option<Management>,
    pub(crate) discovery_partial: bool,
}

pub struct ServerDirectory;

impl Plugin for ServerDirectory {
    fn build(&self, app: &mut App) {
        let presets =
            match parse_presets(include_str!("../../../assets/config/multiplayer-servers.json")) {
                Ok(presets) => presets,
                Err(error) => panic!("Invalid embedded multiplayer-servers.json: {error}"),
            };
        app.insert_resource(Directory {
            presets,
            book: None,
            online: BTreeMap::new(),
            #[cfg(not(target_arch = "wasm32"))]
            lan: BTreeMap::new(),
            #[cfg(not(target_arch = "wasm32"))]
            lan_scanner: None,
            #[cfg(not(target_arch = "wasm32"))]
            lan_character: None,
            selected: None,
            refresh: true,
            on_page: false,
            scan: None,
            manage: None,
            discovery_partial: false,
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
            .copied()
            .find(|preset| preset.matches(address))
            .map(Preset::label)
    }

    pub fn web_route(&self, address: SocketAddr) -> Option<String> {
        self.presets
            .iter()
            .copied()
            .find_map(|preset| preset.web_route(address))
    }

    pub(crate) fn token(
        &self,
        root: &Path,
        target: ServerTarget,
    ) -> Result<Option<String>, String> {
        let route = transport::route_for(self, target.address());
        let world = match target {
            ServerTarget::Direct(address) => self
                .compatible_online(address)
                .and_then(|info| info.world.as_ref())
                .map(|world| world.id),
            #[cfg(not(target_arch = "wasm32"))]
            ServerTarget::Lan(_, world) => Some(world),
        };
        transport::token(root, target, world, route.as_deref())
    }

    pub(crate) fn selected_character(&self) -> Option<(ServerTarget, [u8; 16], &CharacterSummary)> {
        let address = self.selected?;
        let target = self.target(address);
        match target {
            ServerTarget::Direct(_) => {
                let world = self.compatible_online(address)?.world.as_ref()?;
                Some((target, world.id, world.character.as_ref()?))
            }
            #[cfg(not(target_arch = "wasm32"))]
            ServerTarget::Lan(_, world) => match &self.lan_character {
                Some((checked, LanCharacter::Ready(Some(actor)))) if *checked == target => {
                    Some((target, world, actor))
                }
                _ => None,
            },
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn poll_lan_character(&mut self, root: &Path) {
        let selected = self
            .selected
            .filter(|&a| self.is_lan(a) && self.is_compatible(a))
            .map(|a| self.target(a));
        if self.refresh || self.lan_character.as_ref().map(|(t, _)| *t) != selected {
            self.lan_character = selected.and_then(|target| {
                let task = transport::Task::start(root, target, None, None).ok()?;
                Some((target, LanCharacter::Pending(task)))
            });
        }
        if let Some((_, state)) = &mut self.lan_character
            && let LanCharacter::Pending(task) = state
            && let Some(result) = task.poll()
        {
            *state = LanCharacter::Ready(match result {
                Ok(Response::Managed(ManagementReply::Character(actor))) => actor,
                _ => None,
            });
        }
    }

    pub fn target(&self, address: SocketAddr) -> ServerTarget {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(beacon) = self.lan.get(&address) {
            return ServerTarget::Lan(address, beacon.world_id);
        }
        ServerTarget::Direct(address)
    }

    pub fn is_lan(&self, address: SocketAddr) -> bool {
        !matches!(self.target(address), ServerTarget::Direct(_))
    }

    pub fn is_listed(&self, address: SocketAddr) -> bool {
        self.is_lan(address) || self.online.contains_key(&address)
    }

    pub fn is_compatible(&self, address: SocketAddr) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(beacon) = self.lan.get(&address) {
            return beacon.version == sc_world::protocol::VERSION;
        }
        self.compatible_online(address).is_some()
    }

    pub fn compatible_online(&self, address: SocketAddr) -> Option<&sc_world::server_management::Status> {
        self.online.get(&address).and_then(Inspection::compatible)
    }

    pub(crate) fn selected_world_info(
        &self,
    ) -> Option<(SocketAddr, &sc_world::server_management::WorldInfo)> {
        let address = self.selected?;
        let world = self.compatible_online(address)?.world.as_ref()?;
        Some((address, world))
    }

    pub(crate) fn managed_world(&self) -> Option<(SocketAddr, [u8; 16])> {
        let address = self.selected.filter(|address| !self.is_lan(*address))?;
        let world = self.compatible_online(address)?.world.as_ref()?;
        world.managed.then_some((address, world.id))
    }

    pub fn has_any_world(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if !self.lan.is_empty() {
            return true;
        }
        !self.online.is_empty()
    }

    pub fn join_access(&self, address: SocketAddr) -> Option<sc_world::server_management::JoinAccess> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(beacon) = self.lan.get(&address) {
            return (beacon.version == sc_world::protocol::VERSION).then_some(beacon.join_access);
        }
        self.compatible_online(address)
            .and_then(|status| status.world.as_ref())
            .map(|world| world.rules.join_access)
    }

    pub fn refresh(&mut self) {
        self.refresh = true;
    }

    pub fn enter_managing(&mut self) {
        self.scan = None;
        if self
            .selected
            .is_some_and(|address| !self.addresses().contains(&address))
        {
            self.selected = None;
        }
    }

    pub fn scanning(&self) -> bool {
        self.scan.is_some()
    }

    pub fn busy(&self) -> bool {
        self.manage.is_some()
    }

    pub fn busy_key(&self) -> Option<&'static str> {
        self.manage.as_ref().map(|m| m.label)
    }

    pub fn add(&mut self, root: &Path, address: SocketAddr) -> Result<(), String> {
        #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
        if self.web_route(address).is_none() {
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
        if !book.addresses.contains(&address) {
            self.selected = None;
            return Ok(());
        }
        book.addresses.retain(|&entry| entry != address);
        transport::save_book(root, &book)?;
        self.book = Some(book);
        self.selected = None;
        self.online.remove(&address);
        self.scan = None;
        self.refresh = true;
        Ok(())
    }

    pub(crate) fn manage_character(
        &mut self,
        root: &Path,
        target: ServerTarget,
        action: impl FnOnce(String) -> Action,
    ) -> Result<(), String> {
        let token = self
            .token(root, target)?
            .ok_or("Invalid resume credential")?;
        self.manage(root, target, action(token))
    }

    pub fn manage(
        &mut self,
        root: &Path,
        target: ServerTarget,
        action: Action,
    ) -> Result<(), String> {
        if self.busy() {
            return Err("ui-server-management-retry".into());
        }
        let route = transport::route_for(self, target.address());
        let deleted_token = match &action {
            Action::DeleteCharacter { token, .. } => Some(token.clone()),
            Action::Create { .. } | Action::DeleteWorld { .. } => {
                self.token(root, target).ok().flatten()
            }
            _ => None,
        };
        let label = match &action {
            Action::Authenticate { .. } => "ui-server-authenticating",
            Action::Create { .. } => "ui-server-setup-creating",
            Action::DeleteCharacter { .. } | Action::DeleteSavedCharacter { .. } => "ui-busy-deleting-player",
            Action::ListCharacters { .. } | Action::InspectCharacter { .. } => "ui-busy-loading-characters",
            Action::EditCharacter { .. } => "ui-busy-saving-player",
            Action::Edit { .. } => "ui-busy-saving-world",
            Action::DeleteWorld { .. } => "ui-busy-deleting-world",
        };
        self.manage = Some(Management {
            target,
            kind: match action {
                Action::Authenticate { .. } => ManagementKind::Authenticate,
                Action::ListCharacters { .. } => ManagementKind::OpenCharacters,
                _ => ManagementKind::Other,
            },
            task: transport::Task::start(root, target, route.as_deref(), Some(action))?,
            deleted_token,
            label,
        });
        Ok(())
    }

    fn prune_outside(&mut self, targets: &BTreeSet<SocketAddr>) -> bool {
        let before = self.online.len();
        self.online.retain(|address, _| targets.contains(address));
        let mut changed = self.online.len() != before;
        if self
            .selected
            .is_some_and(|address| !self.is_listed(address))
        {
            self.selected = None;
            changed = true;
        }
        changed
    }

    fn poll_scan(&mut self, root: &Path) -> (bool, Option<ScanFailure>) {
        let Some(mut round) = self.scan.take() else {
            return (false, None);
        };
        let mut dirty = false;

        let mut discovered = Vec::new();
        round.discoveries.retain_mut(|task| {
            if let Some(result) = task.poll() {
                discovered.push(result);
                false
            } else {
                true
            }
        });
        for result in discovered {
            match result {
                Ok(discovery) => {
                    round.discovery_succeeded |= discovery.succeeded;
                    round.failed_directories.extend(discovery.failed_sources);
                    for address in discovery.addresses {
                        if self.presets.iter().any(|preset| {
                            matches!(preset, Preset::Directory { .. }) && preset.matches(address)
                        }) {
                            round.enqueue(address);
                        }
                    }
                }
                Err(_) => round.failed_directories.extend(self.presets.iter().filter_map(|preset| {
                    match preset {
                        Preset::Directory { label, .. } => Some((*label).to_owned()),
                        Preset::Direct { .. } => None,
                    }
                })),
            }
            dirty = true;
        }

        // Prune vanished servers as soon as all directory queries have reported.
        if round.discoveries.is_empty() && !round.pruned_after_discovery {
            round.pruned_after_discovery = true;
            round.targets.extend(self.online.keys().copied().filter(|&address| {
                self.presets.iter().any(|preset| {
                    matches!(preset, Preset::Directory { label, .. } if round.failed_directories.contains(*label))
                        && preset.matches(address)
                })
            }));
            if self.prune_outside(&round.targets) {
                dirty = true;
            }
        }

        let mut completed = Vec::new();
        round.active.retain_mut(|(address, task)| {
            if let Some(result) = task.poll() {
                completed.push((*address, result));
                false
            } else {
                true
            }
        });
        for (address, result) in completed {
            match result {
                Ok(Response::Inspected(status)) => {
                    round.inspected_server = true;
                    self.online.insert(address, status);
                }
                _ => {
                    self.online.remove(&address);
                    if self.selected == Some(address) && !self.is_lan(address) {
                        self.selected = None;
                    }
                }
            }
            dirty = true;
        }

        while round.active.len() < MAX_CONCURRENT_SCANS {
            let Some(address) = round.pending.pop_front() else {
                break;
            };
            let route = transport::route_for(self, address);
            match transport::Task::start(
                root,
                ServerTarget::Direct(address),
                route.as_deref(),
                None,
            ) {
                Ok(task) => round.active.push((address, task)),
                Err(_) => {
                    if self.online.remove(&address).is_some() {
                        dirty = true;
                    }
                }
            }
        }

        let failed = if round.is_done() {
            dirty = true;
            #[cfg(not(target_arch = "wasm32"))]
            let has_lan = !self.lan.is_empty();
            #[cfg(target_arch = "wasm32")]
            let has_lan = false;
            (!round.failed_directories.is_empty()).then_some({
                if round.discovery_succeeded || round.inspected_server || has_lan {
                    ScanFailure::Partial
                } else {
                    ScanFailure::All
                }
            })
        } else {
            self.scan = Some(round);
            None
        };
        (dirty, failed)
    }
}

fn update(
    mut directory: ResMut<Directory>,
    mut browser: ResMut<Browser>,
    mut game: ResMut<Session>,
) {
    if let Some(result) = directory.manage.as_mut().and_then(|job| job.task.poll())
        && let Some(Management {
            target,
            deleted_token,
            kind,
            ..
        }) = directory.manage.take()
    {
        let address = target.address();
        match result {
            Ok(Response::Managed(ManagementReply::Characters(characters))) => {
                browser.show_characters(&mut game, characters);
            }
            Ok(Response::Managed(ManagementReply::Authenticated(status))) => {
                browser.authenticated(&mut game, address, *status);
            }
            Ok(Response::Managed(
                reply @ (ManagementReply::Created
                | ManagementReply::Updated
                | ManagementReply::Deleted
                | ManagementReply::CharacterUpdated),
            )) => {
                if let Some(token) = deleted_token {
                    let route = transport::route_for(&directory, address);
                    let world_id = match target {
                        ServerTarget::Direct(addr) => directory
                            .compatible_online(addr)
                            .and_then(|info| info.world.as_ref())
                            .map(|w| w.id),
                        #[cfg(not(target_arch = "wasm32"))]
                        ServerTarget::Lan(_, id) => Some(id),
                    };
                    transport::clear_token(
                        &browser.library.root,
                        target,
                        world_id,
                        route.as_deref(),
                        &token,
                    );
                }
                if !matches!(reply, ManagementReply::CharacterUpdated) {
                    directory.online.remove(&address);
                }
                directory.refresh = true;
                browser.error.clear();
                if matches!(reply, ManagementReply::Created) {
                    browser.finish_server_create(&mut game, address);
                } else {
                    browser.end_server_properties();
                    sc_ui_hud::ui::frontend::navigate_quietly(&mut game, Page::Multiplayer);
                }
            }
            Err(error) => {
                if matches!(
                    error.as_str(),
                    "ui-server-world-changed" | "ui-server-world-missing"
                ) {
                    directory.online.remove(&address);
                    directory.refresh = true;
                    browser.end_server_properties();
                    sc_ui_hud::ui::frontend::navigate_quietly(&mut game, Page::Multiplayer);
                }
                kind.report_error(&mut browser, error);
            }
            Ok(Response::Inspected(_) | Response::Managed(ManagementReply::Character(_))) => {
                kind.report_error(&mut browser, "ui-server-management-unavailable".into());
            }
        }
    }
    if matches!(game.page, Page::Multiplayer | Page::ManageServers) && directory.book.is_none() {
        directory.book = transport::load_book(&browser.library.root).or_else(|| {
            Some(Book {
                addresses: directory
                    .presets
                    .iter()
                    .filter_map(|preset| match *preset {
                        Preset::Direct { address, .. } => Some(address),
                        Preset::Directory { .. } => None,
                    })
                    .collect(),
            })
        });
    }
    if game.page != Page::Multiplayer {
        if directory.on_page {
            directory.on_page = false;
            directory.scan = None;
            #[cfg(not(target_arch = "wasm32"))]
            {
                directory.lan_character = None;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if game.page != Page::PlayerSetup && directory.lan_scanner.is_some() {
            directory.lan_scanner = None;
            directory.lan.clear();
        }
        return;
    }
    if !directory.on_page {
        directory.on_page = true;
        directory.refresh = true;
    }
    let mut dirty = false;
    #[cfg(not(target_arch = "wasm32"))]
    {
        if directory.lan_scanner.is_none() {
            directory.lan_scanner = sc_server::lan::Scanner::open();
        }
        if let Some(scanner) = &mut directory.lan_scanner
            && scanner.poll()
        {
            directory.lan = scanner
                .entries()
                .map(|(address, beacon)| (address, beacon.clone()))
                .collect();
            if directory
                .selected
                .is_some_and(|address| !directory.is_listed(address))
            {
                directory.selected = None;
            }
            dirty = true;
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    directory.poll_lan_character(&browser.library.root);
    if directory.refresh {
        directory.refresh = false;
        directory.discovery_partial = false;
        let round = ScanRound::new(directory.addresses(), &directory.presets);
        directory.scan = Some(round);
        dirty = true;
    }
    let (scan_dirty, scan_failed) = directory.poll_scan(&browser.library.root);
    if scan_dirty {
        dirty = true;
    }
    match scan_failed {
        Some(ScanFailure::All) => browser.show_error_dialog("ui-server-discovery-error".into()),
        Some(ScanFailure::Partial) => directory.discovery_partial = true,
        _ => {}
    }
    if dirty {
        browser.mark_dirty();
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use sc_world::protocol::VERSION;

    fn dummy_status() -> Inspection {
        Inspection::Compatible(Box::new(sc_world::server_management::Status {
            capabilities: Default::default(),
            version: VERSION,
            challenge: None,
            world: None,
        }))
    }

    #[test]
    fn server_book_retains_only_addresses() {
        let book: Book = serde_json::from_str(
            r#"{"addresses":["127.0.0.1:40101"],"player_names":{"127.0.0.1:40101":"Alice"}}"#,
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(book).unwrap(),
            serde_json::json!({"addresses": ["127.0.0.1:40101"]})
        );
    }

    #[test]
    fn lan_target_keeps_world_credentials_after_discovery_ends() {
        let mut app = App::new();
        app.add_plugins(ServerDirectory);
        let mut directory = app.world_mut().resource_mut::<Directory>();
        let address: SocketAddr = "127.0.0.1:40101".parse().unwrap();
        let world_id = [7; 16];
        directory.lan.insert(address, sc_server::lan::Beacon {
            version: VERSION,
            world_id,
            game_port: address.port(),
            name: "LAN".into(),
            mode: sc_world::world_rules::Mode::Survival,
            players: 1,
            max_players: sc_world::server_management::DEFAULT_MAX_ONLINE_PLAYERS,
            join_access: sc_world::server_management::JoinAccess::Allowed,
            save: None,
        });
        let target = directory.target(address);
        directory.lan.clear();
        let root = Path::new("local");
        assert_eq!(
            target.credentials(root),
            sc_transport::server_connection::world_credentials(root, world_id)
        );
    }

    #[test]
    fn presets_validate_ranges_span_whitespace_and_overlaps() {
        assert!(
            parse_presets(include_str!("../../../assets/config/multiplayer-servers.json")).is_ok()
        );

        let presets = parse_presets(
            r#"[
                {"label": "cluster", "directory": "192.0.2.10:40100", "ports": [40101, 40199]},
                {"label": "local", "address": "127.0.0.1:40100"}
            ]"#,
        )
        .unwrap();
        let in_range: SocketAddr = "192.0.2.10:40105".parse().unwrap();
        let out_of_range: SocketAddr = "192.0.2.10:40200".parse().unwrap();
        let local: SocketAddr = "127.0.0.1:40100".parse().unwrap();

        assert!(presets[0].matches(in_range));
        assert!(!presets[0].matches(out_of_range));
        assert_eq!(
            presets[0].web_route(in_range).as_deref(),
            Some("cluster:40105")
        );
        assert_eq!(presets[1].web_route(local).as_deref(), Some("local"));

        assert!(parse_presets("[]").is_err());
        assert!(
            parse_presets(r#"[{"label":"   ","address":"127.0.0.1:40100"}]"#).is_err()
        );
        assert!(
            parse_presets(r#"[{"label":"a:40101","address":"127.0.0.1:40100"}]"#).is_err()
        );
        assert!(
            parse_presets(
                r#"[{"label":"a","directory":"192.0.2.10:40100","ports":[40199,40101]}]"#
            )
            .is_err()
        );
        assert!(
            parse_presets(
                r#"[{"label":"a","directory":"192.0.2.10:40100","ports":[40001,40500]}]"#
            )
            .is_err()
        );
        assert!(
            parse_presets(
                r#"[
                    {"label":"a","directory":"192.0.2.10:40100","ports":[40101,40150]},
                    {"label":"b","address":"192.0.2.10:40120"}
                ]"#
            )
            .is_err()
        );
        assert!(
            parse_presets(
                r#"[
                    {"label":"dup","address":"127.0.0.1:40100"},
                    {"label":"dup","address":"127.0.0.1:40101"}
                ]"#
            )
            .is_err()
        );
    }

    #[test]
    fn scan_reports_failure_only_when_discovery_fails_without_another_server() {
        let mut app = App::new();
        app.add_plugins(ServerDirectory);
        let mut dir = app.world_mut().resource_mut::<Directory>();
        let address: SocketAddr = "127.0.0.1:40100".parse().unwrap();

        for (discovery_succeeded, discovery_failed, online, expected_failure) in [
            (false, false, false, None),
            (true, false, false, None),
            (false, true, false, Some(ScanFailure::All)),
            (false, true, true, Some(ScanFailure::Partial)),
            (true, true, false, Some(ScanFailure::Partial)),
        ] {
            dir.online.clear();
            if online {
                dir.online.insert(address, dummy_status());
            }
            dir.scan = Some(ScanRound {
                targets: [address].into_iter().collect(),
                discoveries: Vec::new(),
                discovery_succeeded,
                failed_directories: discovery_failed.then(|| "test".to_string()).into_iter().collect(),
                inspected_server: online,
                pending: VecDeque::new(),
                active: Vec::new(),
                pruned_after_discovery: false,
            });
            assert_eq!(dir.poll_scan(Path::new("")).1, expected_failure);
        }
    }

    #[test]
    fn failed_discovery_preserves_only_its_previous_servers() {
        let mut app = App::new();
        app.add_plugins(ServerDirectory);
        let mut dir = app.world_mut().resource_mut::<Directory>();
        let failed: SocketAddr = "192.0.2.10:40101".parse().unwrap();
        let succeeded: SocketAddr = "192.0.2.11:40101".parse().unwrap();
        dir.presets = vec![
            Preset::Directory { label: "failed", directory: "192.0.2.10:40100".parse().unwrap(), ports: [40101, 40199] },
            Preset::Directory { label: "succeeded", directory: "192.0.2.11:40100".parse().unwrap(), ports: [40101, 40199] },
        ];
        dir.online.insert(failed, dummy_status());
        dir.online.insert(succeeded, dummy_status());
        dir.scan = Some(ScanRound {
            targets: BTreeSet::new(),
            discoveries: Vec::new(),
            discovery_succeeded: true,
            failed_directories: BTreeSet::from(["failed".into()]),
            inspected_server: false,
            pending: VecDeque::new(),
            active: Vec::new(),
            pruned_after_discovery: false,
        });
        assert_eq!(dir.poll_scan(Path::new("")).1, Some(ScanFailure::Partial));
        assert!(dir.online.contains_key(&failed));
        assert!(!dir.online.contains_key(&succeeded));

        dir.scan = Some(ScanRound {
            targets: BTreeSet::new(),
            discoveries: Vec::new(),
            discovery_succeeded: true,
            failed_directories: BTreeSet::new(),
            inspected_server: false,
            pending: VecDeque::new(),
            active: Vec::new(),
            pruned_after_discovery: false,
        });
        assert_eq!(dir.poll_scan(Path::new("")).1, None);
        assert!(dir.online.is_empty());
    }

    #[test]
    fn managing_cancels_active_scan_and_pruning_clears_vanished_servers() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let booked: SocketAddr = "127.0.0.1:40100".parse().unwrap();
        let discovered: SocketAddr = "192.0.2.10:40105".parse().unwrap();
        let mut app = App::new();
        app.add_plugins(ServerDirectory);
        let mut dir = app.world_mut().resource_mut::<Directory>();
        dir.book = Some(Book {
            addresses: vec![booked],
        });
        dir.online.insert(booked, dummy_status());
        dir.online.insert(discovered, dummy_status());
        dir.selected = Some(discovered);
        dir.scan = Some(ScanRound {
            targets: BTreeSet::from([booked]),
            discoveries: Vec::new(),
            discovery_succeeded: false,
            failed_directories: BTreeSet::new(),
            inspected_server: false,
            pending: VecDeque::new(),
            active: Vec::new(),
            pruned_after_discovery: false,
        });

        // Entering manage mode cancels scanning and clears unbooked selection.
        dir.enter_managing();
        assert!(!dir.scanning());
        assert_eq!(dir.selected, None);

        // Removing an unbooked address leaves Book untouched.
        dir.selected = Some(discovered);
        dir.remove(root).unwrap();
        assert_eq!(dir.addresses(), &[booked]);
        assert_eq!(dir.selected, None);

        // Pruning against a round without `discovered` drops it early.
        dir.selected = Some(discovered);
        assert!(dir.prune_outside(&BTreeSet::from([booked])));
        assert!(dir.online.contains_key(&booked));
        assert!(!dir.online.contains_key(&discovered));
        assert_eq!(dir.selected, None);
    }
}

enum Response {
    Inspected(Inspection),
    Managed(ManagementReply),
}
type Reply = Result<Response, String>;

#[derive(Deserialize)]
struct Discovery {
    addresses: Vec<SocketAddr>,
    succeeded: bool,
    failed_sources: Vec<String>,
}
type DiscoveryReply = Result<Discovery, String>;

#[cfg(not(all(target_arch = "wasm32", feature = "web-preview")))]
mod transport {
    use super::*;
    use bevy::tasks::{IoTaskPool, futures::check_ready};
    use sc_transport::server_connection;

    pub(super) fn route_for(_: &Directory, _: SocketAddr) -> Option<String> {
        None
    }

    pub(super) struct DiscoveryTask(bevy::tasks::Task<DiscoveryReply>);
    impl DiscoveryTask {
        pub(super) fn poll(&mut self) -> Option<DiscoveryReply> {
            check_ready(&mut self.0)
        }
    }

    pub(super) fn start_discoveries(presets: &[Preset]) -> Vec<DiscoveryTask> {
        presets
            .iter()
            .filter_map(|preset| match *preset {
                Preset::Directory {
                    label, directory, ports
                } => Some(DiscoveryTask(IoTaskPool::get().spawn(async move {
                    Ok(match server_connection::list_servers(directory, ports) {
                        Ok(addresses) => Discovery { addresses, succeeded: true, failed_sources: Vec::new() },
                        Err(_) => Discovery { addresses: Vec::new(), succeeded: false, failed_sources: vec![label.into()] },
                    })
                }))),
                Preset::Direct { .. } => None,
            })
            .collect()
    }

    pub(super) struct Task(bevy::tasks::Task<Reply>);
    impl Task {
        pub(super) fn start(
            root: &Path,
            target: ServerTarget,
            _: Option<&str>,
            action: Option<Action>,
        ) -> Result<Self, String> {
            let path = target.credentials(root);
            let address = target.address();
            Ok(Self(IoTaskPool::get().spawn(async move {
                let action = match (target, action) {
                    (ServerTarget::Lan(_, world), None) => {
                        let Some(token) = server_connection::read_token(&path)? else {
                            return Ok(Response::Managed(ManagementReply::Character(None)));
                        };
                        Some(Action::InspectCharacter { world, token })
                    }
                    (_, action) => action,
                };
                match action {
                    Some(action) => {
                        server_connection::manage(address, &path, action).map(Response::Managed)
                    }
                    None => {
                        let mut status = server_connection::inspect(address)?;
                        if let server_connection::Inspection::Compatible(info) = &mut status
                            && info.challenge.is_some()
                            && let Some(world) = info.world.as_mut()
                            && let Some(dir) = path.parent()
                            && let Some(tok) = server_connection::read_token(
                                &server_connection::world_credentials(dir, world.id),
                            )?
                            && let ManagementReply::Character(character) = server_connection::manage(
                                address,
                                &path,
                                Action::InspectCharacter {
                                    world: world.id,
                                    token: tok,
                                },
                            )?
                        {
                            world.character = character;
                        }
                        Ok(Response::Inspected(status))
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

    pub(super) fn token(
        root: &Path,
        target: ServerTarget,
        world: Option<[u8; 16]>,
        _: Option<&str>,
    ) -> Result<Option<String>, String> {
        let path = match world {
            Some(id) => server_connection::world_credentials(root, id),
            None => target.credentials(root),
        };
        server_connection::read_token(&path)
    }

    pub(super) fn clear_token(
        root: &Path,
        target: ServerTarget,
        world: Option<[u8; 16]>,
        _: Option<&str>,
        rejected: &str,
    ) {
        let path = match world {
            Some(id) => server_connection::world_credentials(root, id),
            None => target.credentials(root),
        };
        server_connection::clear_token_if_matches(&path, rejected);
    }
}

#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
mod transport {
    use super::*;
    use crate::web_multiplayer::Socket;
    use bevy::platform::time::Instant;
    use sc_world::protocol::{ClientMessage, ServerMessage, VERSION};
    use std::time::Duration;
    use wasm_bindgen::prelude::wasm_bindgen;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = window)]
        fn loadGameServerBook() -> Option<String>;
        #[wasm_bindgen(js_namespace = window)]
        fn saveGameServerBook(book: &str) -> bool;
        #[wasm_bindgen(js_namespace = window)]
        fn startGameServerDiscovery() -> u32;
        #[wasm_bindgen(js_namespace = window)]
        fn pollGameServerDiscovery(id: u32) -> Option<String>;
        #[wasm_bindgen(js_namespace = window)]
        fn cancelGameServerDiscovery(id: u32);
    }

    pub(super) fn route_for(directory: &Directory, address: SocketAddr) -> Option<String> {
        directory.web_route(address)
    }

    pub(super) struct DiscoveryTask(u32);
    impl DiscoveryTask {
        pub(super) fn poll(&mut self) -> Option<DiscoveryReply> {
            let text = pollGameServerDiscovery(self.0)?;
            #[derive(Deserialize)]
            #[serde(untagged)]
            enum DiscoveryResponse {
                Legacy(Vec<SocketAddr>),
                Current(Discovery),
            }
            Some(serde_json::from_str(&text).map(|response| match response {
                DiscoveryResponse::Legacy(addresses) => Discovery {
                    addresses,
                    succeeded: true,
                    failed_sources: Vec::new(),
                },
                DiscoveryResponse::Current(discovery) => discovery,
            }).map_err(|error| error.to_string()))
        }
    }
    impl Drop for DiscoveryTask {
        fn drop(&mut self) {
            cancelGameServerDiscovery(self.0);
        }
    }

    pub(super) fn start_discoveries(presets: &[Preset]) -> Vec<DiscoveryTask> {
        if presets
            .iter()
            .any(|preset| matches!(preset, Preset::Directory { .. }))
        {
            vec![DiscoveryTask(startGameServerDiscovery())]
        } else {
            Vec::new()
        }
    }

    pub(super) struct Task {
        socket: Socket,
        route: String,
        started: Instant,
        sent: bool,
        pending_status: Option<sc_world::server_management::Status>,
        timeout: Duration,
        managing: bool,
        action: Option<Action>,
    }

    impl Task {
        pub(super) fn start(
            _root: &Path,
            _target: ServerTarget,
            route: Option<&str>,
            action: Option<Action>,
        ) -> Result<Self, String> {
            let route = route.ok_or("ui-server-not-registered")?;
            Ok(Self {
                socket: Socket::open(route),
                route: route.into(),
                started: Instant::now(),
                sent: false,
                pending_status: None,
                timeout: Duration::from_secs(match action {
                    None => 5,
                    Some(Action::Create { .. }) => 30,
                    Some(_) => 10,
                }),
                managing: action.is_some(),
                action,
            })
        }

        pub(super) fn poll(&mut self) -> Option<Reply> {
            if self.started.elapsed() >= self.timeout {
                return Some(Err("Server handshake timed out".into()));
            }
            self.advance().transpose()
        }

        fn advance(&mut self) -> Result<Option<Response>, String> {
            if self.socket.state() == 0 {
                return Ok(None);
            }
            if !self.sent {
                self.socket
                    .send(&ClientMessage::InspectServer { version: VERSION })?;
                self.sent = true;
            }
            for reply in self.socket.receive()? {
                match reply {
                    ServerMessage::ServerInfo(status) => {
                        if let Some(action) = self.action.take() {
                            if status.version != VERSION {
                                return Err("Protocol version mismatch".into());
                            }
                            let challenge =
                                status.challenge.ok_or("ui-server-management-unavailable")?;
                            let ciphertext =
                                crate::web_multiplayer::protect(&self.route, challenge, action)?;
                            self.socket
                                .send(&ClientMessage::ManageServer { ciphertext })?;
                        } else if self.pending_status.is_none()
                            && let Some(challenge) = status.challenge.clone()
                            && let Some(world) = &status.world
                            && let Some(tok) = crate::web_multiplayer::stored_token(
                                &sc_world::server_management::world_id_hex(world.id),
                            )
                        {
                            let ciphertext = crate::web_multiplayer::protect(
                                &self.route,
                                challenge,
                                Action::InspectCharacter {
                                    world: world.id,
                                    token: tok,
                                },
                            )?;
                            self.pending_status = Some(status);
                            self.socket
                                .send(&ClientMessage::ManageServer { ciphertext })?;
                        } else {
                            return Ok(Some(Response::Inspected(Inspection::from_status(status))));
                        }
                    }
                    ServerMessage::ManagementResult(result)
                        if self.pending_status.is_some() =>
                    {
                        let mut status = self.pending_status.take().unwrap();
                        if let ManagementReply::Character(ch) = result?
                            && let Some(world) = status.world.as_mut()
                        {
                            world.character = ch;
                        }
                        return Ok(Some(Response::Inspected(Inspection::from_status(status))));
                    }
                    ServerMessage::ManagementResult(result)
                        if self.managing && self.action.is_none() =>
                    {
                        return result.map(Response::Managed).map(Some);
                    }
                    ServerMessage::Error(error)
                        if !self.managing && error == "Protocol version mismatch" =>
                    {
                        return Ok(Some(Response::Inspected(Inspection::LegacyIncompatible)));
                    }
                    ServerMessage::Error(error) => {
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

    pub(super) fn token(
        _: &Path,
        _: ServerTarget,
        world: Option<[u8; 16]>,
        _: Option<&str>,
    ) -> Result<Option<String>, String> {
        Ok(world
            .map(sc_world::server_management::world_id_hex)
            .and_then(|key| crate::web_multiplayer::stored_token(&key)))
    }

    pub(super) fn clear_token(
        _: &Path,
        _: ServerTarget,
        world: Option<[u8; 16]>,
        _: Option<&str>,
        rejected: &str,
    ) {
        if let Some(id) = world {
            crate::web_multiplayer::clear_token(
                &sc_world::server_management::world_id_hex(id),
                rejected,
            );
        }
    }
}
