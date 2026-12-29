//! Shared client session state, page routing, and camera/UI markers.
use bevy::prelude::*;
use sc_world::player_profile;
use sc_world::{
    calendar, chest, clothing, craft, crafting_table, furnace, health, lightning, metabolism,
    protocol, sickness, sleep, vital_stats, vitals, weapon_editor, weather, world_rules,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    Pause,
    Craft,
    Stats,
    Multiplayer,
    ManageServers,
    Settings,
    Help,
    Recipaedia,
    RecipaediaDescription,
    RecipaediaRecipes,
    Bestiary,
    BestiaryDescription,
    Worlds,
    NewWorld,
    Properties,
    WorldOptions,
    BalanceWeapons,
    CharacterManagement,
    PlayerSetup,
    Loading,
}

impl Page {
    pub fn inventory_open(self) -> bool {
        matches!(self, Self::Craft | Self::Stats)
    }

    pub fn encyclopedia_open(self) -> bool {
        self.encyclopedia_parent().is_some()
    }

    pub fn encyclopedia_parent(self) -> Option<Self> {
        match self {
            Self::Recipaedia | Self::Bestiary => Some(Self::Help),
            Self::RecipaediaDescription | Self::RecipaediaRecipes => Some(Self::Recipaedia),
            Self::BestiaryDescription => Some(Self::Bestiary),
            _ => None,
        }
    }
}

#[derive(Default)]
pub struct MenuNavigation {
    pub switch: Option<MenuSwitch>,
    pub queued: Option<(Page, bool)>,
}

pub struct MenuSwitch {
    pub from: Page,
    pub to: Page,
    pub start: Option<f64>,
    pub swapped: bool,
    pub click: bool,
}

pub struct IntroCameraMove {
    pub home: Vec3,
    pub look_at: Vec3,
}

#[derive(Resource)]
pub struct Session {
    pub stats: Option<vital_stats::View>,
    pub rules: world_rules::Rules,
    pub seed_text: String,
    pub lightning: Option<lightning::View>,
    pub game_time: f64,
    pub weather: weather::View,
    pub environment: calendar::View,
    pub survival: bool,
    pub inventory: craft::Inventory,
    pub bench: craft::Bench,
    pub personal_crafting: crafting_table::Table,
    pub clothes: clothing::View,
    pub vitals: vitals::View,
    pub metabolism: Option<metabolism::View>,
    pub sickness: Option<sickness::View>,
    pub sleep: Option<sleep::View>,
    pub life: Option<health::View>,
    pub clothing_open: bool,
    pub weapon_edit: Option<weapon_editor::Binding>,
    pub crafting: crafting_table::Table,
    pub furnace: furnace::Furnace,
    pub chest: chest::Chest,
    pub health: f32,
    pub food: f32,
    pub air: f32,
    pub intro: Option<IntroCameraMove>,
    pub allow_intro: bool,
    pub external_view: bool,
    pub mining: Option<(IVec3, f32)>,
    pub poking: f32,
    pub dig_time: f32,
    pub map_open: bool,
    pub playing: bool,
    pub started: bool,
    pub just_entered: bool,
    pub page: Page,
    pub pause_underlay: Page,
    pub player_name: String,
    pub player_female: bool,
    pub player_skin: String,
    pub menu_navigation: Option<MenuNavigation>,
    pub selected: usize,
    pub elapsed: f64,
    pub save_now: bool,
    pub sound: bool,
    pub notice: String,
}

impl Session {
    pub fn from_welcome(welcome: &crate::client::Welcome) -> Self {
        Self {
            stats: welcome.stats.clone(),
            rules: welcome.rules.clone(),
            seed_text: welcome.seed_text.clone(),
            lightning: welcome.lightning.clone(),
            game_time: welcome.game_time,
            weather: welcome.weather.clone(),
            environment: welcome.environment.clone(),
            survival: welcome.survival,
            inventory: welcome.you.inventory.clone(),
            bench: default(),
            personal_crafting: welcome.you.personal_crafting.clone(),
            clothes: welcome.you.clothes.clone(),
            vitals: welcome.you.vitals.clone(),
            metabolism: welcome.you.metabolism.clone(),
            sickness: welcome.you.sickness.clone(),
            sleep: welcome.you.sleep.clone(),
            life: welcome.you.life.clone(),
            clothing_open: false,
            weapon_edit: None,
            crafting: welcome.you.personal_crafting.clone(),
            furnace: Default::default(),
            chest: Default::default(),
            health: welcome.you.health,
            food: welcome.you.food,
            air: welcome.you.air,
            intro: None,
            allow_intro: true,
            external_view: false,
            mining: None,
            poking: welcome.you.poking,
            dig_time: welcome.you.dig_time,
            map_open: false,
            playing: false,
            started: welcome.you.id != 0,
            just_entered: false,
            page: if welcome.you.id == 0 {
                Page::Home
            } else {
                Page::Pause
            },
            pause_underlay: Page::Home,
            player_name: welcome.you.name.clone(),
            player_female: welcome.you.female,
            player_skin: player_profile::normalize_skin(&welcome.you.skin, welcome.you.female)
                .into(),
            menu_navigation: None,
            selected: welcome.you.selected as usize,
            elapsed: welcome.elapsed,
            save_now: false,
            sound: true,
            notice: String::new(),
        }
    }

    pub fn held(&self) -> Option<u32> {
        self.inventory.item(self.selected)
    }

    pub fn toggle_camera(&mut self) {
        self.external_view = !self.external_view;
    }

    pub fn external_camera(&self) -> bool {
        self.external_view
            && self.started
            && self.health > 0.
            && self.intro.is_none()
            && !self.sleep.as_ref().is_some_and(sleep::View::blocked)
    }

    pub fn world_ui_page(&self) -> Page {
        if self.page == Page::Pause {
            self.pause_underlay
        } else {
            self.page
        }
    }

    pub fn world_hud_visible(&self) -> bool {
        self.playing || (self.page == Page::Pause && self.pause_underlay == Page::Home)
    }

    pub fn world_view_visible(&self) -> bool {
        self.world_hud_visible() || self.world_ui_page().inventory_open()
    }

    pub fn world_view_animating(&self) -> bool {
        self.playing || self.page.inventory_open()
    }

    pub fn pause_world(&mut self) {
        self.map_open = false;
        self.pause_underlay = self.page;
        self.playing = false;
        self.save_now = true;
        self.page = Page::Pause;
    }

    pub fn resume_pause(&mut self) {
        if self.pause_underlay == Page::Home {
            self.resume();
        } else {
            self.page = std::mem::replace(&mut self.pause_underlay, Page::Home);
        }
    }

    pub fn close_crafting(&mut self, client: &mut crate::client::Client) {
        self.resume();
        client.queue(protocol::Intent::CloseCrafting);
    }

    pub fn toggle_world_map(&mut self, client: &mut crate::client::Client) {
        if self.map_open {
            self.map_open = false;
        } else {
            if self.page.inventory_open() { self.close_crafting(client); }
            self.map_open = true;
        }
    }

    pub fn resume(&mut self) {
        self.map_open = false;
        self.weapon_edit = None;
        self.clothing_open = false;
        self.playing = true;
        self.started = true;
        self.just_entered = true;
        self.page = Page::Home;
        self.pause_underlay = Page::Home;
    }
}

#[derive(Resource)]
pub struct InitialView(pub Vec3, pub Option<crate::player::Player>);

#[derive(Resource)]
pub struct CourseInteraction {
    pub pending: bool,
    pub fire: bool,
    pub body_fire: bool,
    pub campfire: bool,
}

#[derive(Component)]
pub struct Sun;

/// Explicit private graphical acceptance; never a simulation or platform-input setting.
#[derive(Resource)]
pub struct CaptureWindow(pub bool);

#[derive(Component)]
pub struct UiCamera;

impl Session {
    pub fn world_drop_source(
        &self,
        index: usize,
    ) -> Option<(protocol::WorldDropSource, u16)> {
        use protocol::WorldDropSource as Source;
        if !self.slot_exists(index) {
            return None;
        }
        if self.clothing_open {
            return if index < 26 {
                Some((Source::Bag, index as u16))
            } else {
                Some((Source::Clothing, (index - clothing::FIRST) as u16))
            };
        }
        if self.creative_inventory() {
            let slot = self.creative_slot(index)?;
            return Some((
                if slot < 26 {
                    Source::Bag
                } else {
                    Source::Creative
                },
                slot as u16,
            ));
        }
        if index < 26 {
            return Some((Source::Bag, index as u16));
        }
        let slot = if self.bench.chest {
            self.chest.index(index)?
        } else if self.bench.furnace {
            self.furnace.index(index)?
        } else {
            self.crafting.index(index)?
        };
        let source = if let Some(bench) = self.bench.target.clone() {
            Source::Container(bench)
        } else if self.bench.position.is_none() {
            Source::PersonalCrafting
        } else {
            return None;
        };
        Some((source, slot as u16))
    }

    pub fn creative_inventory(&self) -> bool {
        !self.survival
            && self.bench.position.is_none()
            && !self.clothing_open
            && self.weapon_edit.is_none()
    }

    pub fn creative_slot(&self, index: usize) -> Option<usize> {
        if index < self.inventory.visible as usize {
            Some(index)
        } else if (64..96).contains(&index) {
            sc_world::creative::page_slots(self.inventory.category, self.inventory.page)
                .get(index - 64)
                .copied()
        } else {
            None
        }
    }

    pub fn open_bench(&mut self, size: usize) {
        self.map_open = false;
        self.weapon_edit = None;
        self.clothing_open = false;
        self.page = Page::Craft;
        self.playing = false;
        self.bench = craft::Bench::default();
        if size == 2 {
            self.crafting = self.personal_crafting.clone();
        }
    }

    pub fn inventory_panel(&mut self, client: &mut crate::client::Client, equipment: bool) {
        if self.page == Page::Craft
            && self.clothing_open == equipment
            && self.weapon_edit.is_none()
            && self.bench.position.is_none()
        {
            self.close_crafting(client);
        } else {
            self.open_bench(2);
            self.clothing_open = equipment;
            client.queue(protocol::Intent::CloseCrafting);
        }
    }

    pub fn inventory_slot(&self, index: usize) -> sc_world::inventory::Slot {
        if self.weapon_edit.is_some() {
            return self.inventory.slot(index);
        }
        if self.clothing_open {
            return if index < 26 {
                self.inventory.slot(index)
            } else {
                self.clothes
                    .slot(index.wrapping_sub(clothing::FIRST))
            };
        }
        if self.creative_inventory() {
            return self
                .creative_slot(index)
                .map_or(Default::default(), |i| self.inventory.slot(i));
        }
        if index < 26 {
            self.inventory.slot(index)
        } else if self.bench.position.is_some() && self.bench.target.is_none() {
            Default::default()
        } else if self.bench.chest {
            self.chest
                .index(index)
                .map_or(Default::default(), |i| self.chest.slot(i))
        } else if self.bench.furnace {
            self.furnace
                .index(index)
                .map_or(Default::default(), |i| self.furnace.slot(i))
        } else {
            self.crafting
                .index(index)
                .map_or(Default::default(), |i| self.crafting.slot(i))
        }
    }

    pub fn slot_exists(&self, index: usize) -> bool {
        if self.weapon_edit.is_some() {
            return index < 26 && (index >= 10 || index < self.inventory.visible as usize);
        }
        if self.page == Page::Stats {
            return index < self.inventory.visible as usize;
        }
        if index < 10 && index >= self.inventory.visible as usize {
            return false;
        }
        if self.clothing_open {
            return index < 26
                || (clothing::FIRST..clothing::FIRST + 4).contains(&index);
        }
        if self.creative_inventory() {
            return self.creative_slot(index).is_some();
        }
        if index >= 26 && self.bench.position.is_some() && self.bench.target.is_none() {
            return false;
        }
        index < 26
            || if self.bench.chest {
                self.chest.index(index).is_some()
            } else if self.bench.furnace {
                self.furnace.index(index).is_some()
            } else {
                self.crafting.index(index).is_some()
            }
    }

    pub fn acquire_other_slot(&self, source: usize) -> Option<usize> {
        if self.weapon_edit.is_some() {
            return None;
        }
        if self.page == Page::Stats {
            return None;
        }
        if self.creative_inventory() {
            return None;
        }
        let value = self.inventory_slot(source).value;
        let indexes: Vec<_> = if source < 26 {
            if self.clothing_open {
                (clothing::FIRST..clothing::FIRST + 4).collect()
            } else if self.bench.chest {
                (chest::FIRST..chest::FIRST + self.chest.slots.len()).collect()
            } else if self.bench.furnace {
                (0..self.furnace.slots.len())
                    .map(|i| self.furnace.address(i))
                    .collect()
            } else {
                (0..self.crafting.slots.len())
                    .map(|i| self.crafting.address(i))
                    .collect()
            }
        } else {
            (0..26).collect()
        };
        let capacity = |index: usize| {
            if index < 26 {
                self.inventory.capacity(index, value)
            } else if self.clothing_open {
                0
            } else if self.bench.chest {
                self.chest
                    .index(index)
                    .map_or(0, |i| self.chest.capacity(i, value))
            } else if self.bench.furnace {
                self.furnace
                    .index(index)
                    .map_or(0, |i| self.furnace.capacity(i, value))
            } else {
                self.crafting
                    .index(index)
                    .map_or(0, |i| self.crafting.capacity(i, value))
            }
        };
        indexes
            .iter()
            .copied()
            .find(|&i| {
                let s = self.inventory_slot(i);
                s.count > 0 && s.value == value && s.count < capacity(i)
            })
            .or_else(|| {
                indexes
                    .into_iter()
                    .find(|&i| self.inventory_slot(i).count == 0 && capacity(i) > 0)
            })
    }
}
