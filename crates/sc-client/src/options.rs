//! Client preferences data and persistence (UI lives in `sc-ui-menu::client_options`).
use crate::keybindings::Keybindings;
use bevy::prelude::*;
use sc_world::horizon::{HorizonQuality, MOBILE_OR_WEB};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Controls {
    Mouse,
    Touch,
}

impl Default for Controls {
    fn default() -> Self {
        if cfg!(any(target_os = "android", target_os = "ios")) {
            Self::Touch
        } else {
            Self::Mouse
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ViewDistance(pub u16);

impl Default for ViewDistance {
    fn default() -> Self {
        Self(64)
    }
}

impl ViewDistance {
    pub const LEVELS: [u16; 14] = [
        32, 48, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 448,
    ];

    pub fn from_meters(meters: u16) -> Option<Self> {
        Self::LEVELS.contains(&meters).then_some(Self(meters))
    }

    pub fn index(self) -> usize {
        Self::LEVELS.binary_search(&self.0).unwrap_or_default()
    }

    pub fn at(index: usize) -> Self {
        Self(Self::LEVELS[index.min(Self::LEVELS.len() - 1)])
    }

    pub fn mesh_radius(self) -> i32 {
        i32::from(self.0) / 16
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HorizonDistance {
    Off = 0,
    M512 = 512,
    M1024 = 1024,
    #[serde(alias = "M2432")]
    M2048 = 2048,
    M4864 = 4864,
    M9728 = 9728,
    M19456 = 19456,
}

impl HorizonDistance {
    pub const ALL: [Self; 7] = [
        Self::Off,
        Self::M512,
        Self::M1024,
        Self::M2048,
        Self::M4864,
        Self::M9728,
        Self::M19456,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HorizonOptions {
    pub distance: HorizonDistance,
    pub quality: HorizonQuality,
    pub half: u16,
    pub base_step: u16,
    pub max_step: u16,
    #[serde(alias = "enabled")]
    pub seed_fill: bool,
    pub use_server: bool,
}

impl Default for HorizonOptions {
    fn default() -> Self {
        let (distance, quality) = if MOBILE_OR_WEB {
            (HorizonDistance::M4864, HorizonQuality::Low)
        } else {
            (HorizonDistance::M19456, HorizonQuality::Medium)
        };
        let (half, base_step, max_step) = Self::preset(quality);
        Self {
            distance,
            quality,
            half,
            base_step,
            max_step,
            seed_fill: true,
            use_server: true,
        }
    }
}

impl HorizonOptions {
    pub const BASE_STEPS: [u16; 4] = [1, 2, 4, 8];
    pub const MAX_STEPS: [u16; 12] = [1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048];

    pub fn preset(quality: HorizonQuality) -> (u16, u16, u16) {
        match quality {
            HorizonQuality::Low => (12, 8, 2048),
            HorizonQuality::Medium => (22, 4, 2048),
            HorizonQuality::High => (22, 4, 2048),
            HorizonQuality::Ultra => (40, 2, 256),
        }
    }

    pub fn apply_quality(&mut self, quality: HorizonQuality) {
        self.quality = quality;
        let (half, base_step, max_step) = Self::preset(quality);
        self.half = half;
        self.base_step = base_step;
        self.max_step = max_step;
    }

    pub fn sanitized_half(self) -> u16 {
        self.half.clamp(12, 256)
    }

    pub fn sanitized_base_step(self) -> u16 {
        Self::BASE_STEPS
            .into_iter()
            .rfind(|&s| s <= self.base_step.max(1))
            .unwrap_or(1)
    }

    pub fn sanitized_max_step(self) -> u16 {
        Self::MAX_STEPS
            .into_iter()
            .rfind(|&s| s <= self.max_step.max(1))
            .unwrap_or(1)
    }

    pub fn remote_limit(self, limit: sc_world::horizon::LiveDistance) -> u16 {
        if self.use_server {
            (self.distance as u16).min(limit as u16)
        } else {
            0
        }
    }

    pub fn detailed(self) -> bool {
        matches!(self.quality, HorizonQuality::High | HorizonQuality::Ultra)
    }
}

pub const SHADERPACK: &str = "shaderpack";
pub const SHADERPACK_LABEL: &str = "ui-setting-shaderpack";
pub const FOLIAGE: &str = "foliage";
pub const FOLIAGE_LABEL: &str = "ui-setting-foliage";
pub const FOLIAGE_LUSH: Choice = Choice {
    id: "lush",
    label: "ui-foliage-lush",
};

#[derive(Clone, Copy)]
pub struct Choice {
    pub id: &'static str,
    pub label: &'static str,
}

const VANILLA: Choice = Choice {
    id: "vanilla",
    label: "ui-graphics-vanilla",
};

#[derive(Clone, Copy)]
pub struct GraphicsPage {
    pub id: &'static str,
    pub label: &'static str,
    pub when: (&'static str, &'static str),
}

#[derive(Clone)]
struct GraphicsSlot {
    page: Option<&'static str>,
    label: &'static str,
    choices: Vec<Choice>,
    explicit_default: Option<usize>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct GraphicsOptions {
    overrides: BTreeMap<String, String>,
    #[serde(skip)]
    registered: BTreeMap<&'static str, GraphicsSlot>,
    #[serde(skip)]
    pages: Vec<GraphicsPage>,
}

impl GraphicsOptions {
    pub fn register(&mut self, id: &'static str, label: &'static str, choice: Choice) {
        assert!(!id.is_empty() && !label.is_empty());
        assert!(!choice.id.is_empty() && !choice.label.is_empty());
        let slot = self.registered.entry(id).or_insert_with(|| GraphicsSlot {
            page: None,
            label,
            choices: vec![VANILLA],
            explicit_default: None,
        });
        assert_eq!(slot.label, label, "conflicting labels for {id}");
        assert!(
            !slot.choices.iter().any(|c| c.id == choice.id),
            "duplicate choice {} in {id}",
            choice.id
        );
        slot.choices.push(choice);
    }

    pub fn register_page(&mut self, page: GraphicsPage) {
        assert!(!page.id.is_empty() && !page.label.is_empty());
        assert!(!self.pages.iter().any(|p| p.id == page.id));
        assert!(self.registered.contains_key(page.when.0));
        self.pages.push(page);
    }

    pub fn register_page_slot(&mut self, page: &'static str, id: &'static str, label: &'static str, choices: &[Choice]) {
        assert!(self.pages.iter().any(|p| p.id == page));
        assert!(!id.is_empty() && !label.is_empty() && !choices.is_empty());
        for (i, choice) in choices.iter().enumerate() {
            assert!(!choice.id.is_empty() && !choice.label.is_empty());
            assert!(!choices[..i].iter().any(|c| c.id == choice.id));
        }
        assert!(!self.registered.contains_key(id));
        self.registered.insert(id, GraphicsSlot { page: Some(page), label, choices: choices.to_vec(), explicit_default: None });
    }

    pub fn pages_for<'a>(&'a self, parent: &'a str) -> impl Iterator<Item = GraphicsPage> + 'a {
        self.pages
            .iter()
            .copied()
            .filter(move |page| page.when.0 == parent)
    }

    pub fn visible_pages<'a>(&'a self, parent: &'a str) -> impl Iterator<Item = GraphicsPage> + 'a {
        self.pages_for(parent)
            .filter(move |page| self.selected(parent).id == page.when.1)
    }

    pub fn page_slots<'a>(&'a self, page: &'a str) -> impl Iterator<Item = (&'static str, &'static str)> + 'a {
        self.registered.iter().filter_map(move |(&id, slot)| (slot.page == Some(page)).then_some((id, slot.label)))
    }

    pub fn is_on(&self, id: &str) -> bool {
        self.selected(id).id == "on"
    }

    pub fn set_default(&mut self, id: &str, value: &str) {
        let slot = self
            .registered
            .get_mut(id)
            .unwrap_or_else(|| panic!("unknown graphics slot {id}"));
        assert!(
            slot.explicit_default.is_none(),
            "duplicate default for {id}"
        );
        slot.explicit_default = slot.choices.iter().position(|c| c.id == value);
        assert!(
            slot.explicit_default.is_some(),
            "invalid default {value} for {id}"
        );
    }

    pub fn slots(&self) -> impl Iterator<Item = (&'static str, &'static str)> + '_ {
        self.registered.iter().filter_map(|(&id, slot)| slot.page.is_none().then_some((id, slot.label)))
    }

    fn current(&self, id: &str) -> (&GraphicsSlot, usize) {
        let slot = &self.registered[id];
        let index = self
            .overrides
            .get(id)
            .and_then(|value| slot.choices.iter().position(|c| c.id == value))
            .or(slot.explicit_default)
            .unwrap_or(0);
        (slot, index)
    }

    pub fn selected(&self, id: &str) -> Choice {
        let (slot, index) = self.current(id);
        slot.choices[index]
    }

    pub fn is_selected(&self, id: &str, value: &str) -> bool {
        self.registered.contains_key(id) && self.selected(id).id == value
    }

    pub fn cycle(&mut self, id: &str) {
        let (slot, index) = self.current(id);
        let next = (index + 1) % slot.choices.len();
        if next == slot.explicit_default.unwrap_or(0) {
            self.overrides.remove(id);
        } else {
            let value = slot.choices[next].id;
            self.overrides.insert(id.into(), value.into());
        }
    }
}

#[derive(Resource, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub performance: bool,
    #[serde(alias = "seed_gen")]
    pub horizon: HorizonOptions,
    pub graphics: GraphicsOptions,
    pub vsync: bool,
    pub dark_area_brightness: f32,
    pub move_sensitivity: f32,
    pub look_sensitivity: f32,
    pub controls: Controls,
    #[serde(skip_serializing_if = "Keybindings::has_no_overrides")]
    pub keybindings: Keybindings,
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub disabled_client_mods: std::collections::BTreeSet<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub resource_pack: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ui_scale: Option<f32>,
    #[serde(skip)]
    pub view_distance: ViewDistance,
    #[serde(skip)]
    pub view_distance_path: Option<PathBuf>,
    #[serde(skip)]
    pub path: Option<PathBuf>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            performance: true,
            horizon: HorizonOptions::default(),
            graphics: GraphicsOptions::default(),
            vsync: true,
            dark_area_brightness: sc_world::lighting::DEFAULT_BRIGHTNESS,
            move_sensitivity: crate::sensitivity::DEFAULT,
            look_sensitivity: crate::sensitivity::DEFAULT,
            controls: Controls::default(),
            keybindings: Keybindings::default(),
            disabled_client_mods: std::collections::BTreeSet::new(),
            resource_pack: String::new(),
            ui_scale: None,
            view_distance: ViewDistance::default(),
            view_distance_path: None,
            path: None,
        }
    }
}

impl Options {
    pub fn present_mode(&self) -> bevy::window::PresentMode {
        if self.vsync {
            bevy::window::PresentMode::Fifo
        } else {
            bevy::window::PresentMode::AutoNoVsync
        }
    }

    pub fn mesh_radius(&self, client: &crate::client::Client) -> i32 {
        self.view_distance
            .mesh_radius()
            .min(client.stream_radius() - 1)
    }

    pub fn render_probe() -> Self {
        Self {
            performance: false,
            ..Self::default()
        }
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let mut options = if path.exists() {
            let saved: serde_json::Value =
                serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            let upgrade = saved["high_horizon"] == true && saved.get("horizon").is_none();
            let mut options: Self = serde_json::from_value(saved).map_err(|e| e.to_string())?;
            if upgrade && !options.horizon.detailed() {
                options.horizon.quality = HorizonQuality::High;
            }
            options
        } else {
            Self::default()
        };
        options.dark_area_brightness = options.dark_area_brightness.clamp(0., 1.);
        options.move_sensitivity = crate::sensitivity::sanitize(options.move_sensitivity);
        options.look_sensitivity = crate::sensitivity::sanitize(options.look_sensitivity);
        options.path = Some(path.to_owned());
        Ok(options)
    }

    pub fn with_view_distance(mut self, path: PathBuf) -> Self {
        self.view_distance = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .and_then(ViewDistance::from_meters)
            .unwrap_or_default();
        self.view_distance_path = Some(path);
        self
    }

    pub fn ui_scale(&self) -> f32 {
        self.ui_scale
            .filter(|scale| (0.5..=1.).contains(scale))
            .unwrap_or_else(|| {
                let mobile = cfg!(any(target_os = "android", target_os = "ios"));
                if mobile { 1. } else { 0.7 }
            })
    }

    pub fn dark_area_brightness(&self) -> f32 {
        self.dark_area_brightness.clamp(0., 1.)
    }

    pub fn set_dark_area_brightness(&mut self, brightness: f32) -> Result<(), String> {
        let clamped = brightness.clamp(0., 1.);
        if (clamped - self.dark_area_brightness).abs() < f32::EPSILON {
            return Ok(());
        }
        self.dark_area_brightness = clamped;
        self.save()
    }

    fn update_sensitivity(field: &mut f32, value: f32) -> bool {
        let sanitized = crate::sensitivity::sanitize(value);
        if (sanitized - *field).abs() < f32::EPSILON {
            return false;
        }
        *field = sanitized;
        true
    }

    pub fn set_move_sensitivity(&mut self, value: f32) -> Result<(), String> {
        if Self::update_sensitivity(&mut self.move_sensitivity, value) {
            self.save()?;
        }
        Ok(())
    }

    pub fn set_look_sensitivity(&mut self, value: f32) -> Result<(), String> {
        if Self::update_sensitivity(&mut self.look_sensitivity, value) {
            self.save()?;
        }
        Ok(())
    }

    pub fn set_ui_scale(&mut self, scale: f32) -> Result<(), String> {
        self.ui_scale = Some(scale);
        self.save()
    }

    pub fn set_view_distance(&mut self, distance: ViewDistance) -> Result<(), String> {
        if distance == self.view_distance {
            return Ok(());
        }
        self.view_distance = distance;
        if let Some(path) = &self.view_distance_path {
            sc_core::save::write_atomic(path, &distance.0)?;
        }
        Ok(())
    }

    pub fn save(&self) -> Result<(), String> {
        if let Some(path) = &self.path {
            sc_core::save::write_atomic(path, self)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Choice, GraphicsOptions, GraphicsPage, Options};

    const DAWN: Choice = Choice {
        id: "dawnlight",
        label: "ui-water-dawnlight",
    };
    const STYLIZED: Choice = Choice {
        id: "stylized",
        label: "ui-water-stylized",
    };

    fn register_water(graphics: &mut GraphicsOptions) {
        graphics.register("water", "ui-setting-shaderpack", DAWN);
        graphics.set_default("water", DAWN.id);
    }

    #[test]
    fn graphics_page_visibility_and_sparse_persistence() {
        let mut graphics = GraphicsOptions::default();
        graphics.register("shaderpack", "ui-setting-shaderpack", DAWN);
        graphics.register_page(GraphicsPage {
            id: "details",
            label: "details-label",
            when: ("shaderpack", "dawnlight"),
        });
        graphics.register_page_slot("details", "effect", "effect-label", &[
            Choice { id: "off", label: "off-label" },
            Choice { id: "on", label: "on-label" },
        ]);
        assert_eq!(graphics.visible_pages("shaderpack").count(), 0);
        graphics.cycle("shaderpack");
        assert_eq!(graphics.visible_pages("shaderpack").count(), 1);
        assert!(graphics.page_slots("details").eq([("effect", "effect-label")]));
        assert_eq!(graphics.selected("effect").id, "off");
        graphics.cycle("effect");
        let saved = serde_json::to_value(&graphics).unwrap();
        assert_eq!(saved["effect"], "on");
        let mut restored: GraphicsOptions = serde_json::from_value(saved).unwrap();
        restored.register("shaderpack", "ui-setting-shaderpack", DAWN);
        restored.register_page(GraphicsPage { id: "details", label: "details-label", when: ("shaderpack", "dawnlight") });
        restored.register_page_slot("details", "effect", "effect-label", &[
            Choice { id: "off", label: "off-label" },
            Choice { id: "on", label: "on-label" },
        ]);
        assert_eq!(restored.selected("effect").id, "on");
        restored.cycle("effect");
        assert!(serde_json::to_value(&restored).unwrap().get("effect").is_none());
        restored.overrides.insert("effect".into(), "unknown".into());
        assert_eq!(restored.selected("effect").id, "off");
    }

    #[test]
    fn graphics_choices_round_trip_without_the_plugin() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("options.json");
        let mut options = Options::load(&path).unwrap();
        register_water(&mut options.graphics);
        assert_eq!(options.graphics.selected("water").id, DAWN.id);
        options.graphics.cycle("water");
        options.save().unwrap();

        let absent = Options::load(&path).unwrap();
        assert_eq!(absent.graphics.slots().count(), 0);
        absent.save().unwrap();

        let mut restored = Options::load(&path).unwrap();
        register_water(&mut restored.graphics);
        assert_eq!(restored.graphics.selected("water").id, "vanilla");
        restored.graphics.cycle("water");
        assert_eq!(restored.graphics.selected("water").id, DAWN.id);
        assert_eq!(
            serde_json::to_value(restored.graphics).unwrap(),
            serde_json::json!({})
        );
    }

    #[test]
    fn unknown_graphics_values_survive_until_edited() {
        let saved = serde_json::json!({"water": "stylized", "other": "on"});
        let mut graphics: GraphicsOptions = serde_json::from_value(saved.clone()).unwrap();
        register_water(&mut graphics);
        assert_eq!(graphics.selected("water").id, DAWN.id);
        assert_eq!(serde_json::to_value(&graphics).unwrap(), saved);
        graphics.register("water", "ui-setting-shaderpack", STYLIZED);
        assert_eq!(graphics.selected("water").id, STYLIZED.id);
        graphics.cycle("water");
        assert_eq!(
            serde_json::to_value(graphics).unwrap(),
            serde_json::json!({"water": "vanilla", "other": "on"})
        );
    }

    #[test]
    #[should_panic(expected = "duplicate choice")]
    fn duplicate_graphics_choices_are_rejected() {
        let mut graphics = GraphicsOptions::default();
        register_water(&mut graphics);
        graphics.register("water", "ui-setting-shaderpack", DAWN);
    }

    #[test]
    #[should_panic(expected = "invalid default")]
    fn unknown_graphics_default_is_rejected() {
        let mut graphics = GraphicsOptions::default();
        graphics.register("water", "ui-setting-shaderpack", DAWN);
        graphics.set_default("water", STYLIZED.id);
    }

    #[test]
    #[should_panic(expected = "duplicate default")]
    fn conflicting_graphics_defaults_are_rejected() {
        let mut graphics = GraphicsOptions::default();
        register_water(&mut graphics);
        graphics.set_default("water", "vanilla");
    }

    #[test]
    fn horizon_defaults_and_preferences_round_trip() {
        use super::{HorizonDistance, HorizonOptions, HorizonQuality, MOBILE_OR_WEB};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("options.json");
        let mut options = Options::load(&path).unwrap();
        let h = options.horizon;
        assert_eq!(serde_json::from_str::<Options>("{}").unwrap().horizon, h);
        assert!(h.seed_fill && h.use_server && !h.detailed());
        use sc_world::horizon::LiveDistance;
        for use_server in [false, true] {
            let mut settings = HorizonOptions {
                use_server,
                distance: HorizonDistance::M512,
                ..h
            };
            for limit in [LiveDistance::Off, LiveDistance::M4096] {
                assert_eq!(
                    settings.remote_limit(limit),
                    if use_server && limit != LiveDistance::Off {
                        512
                    } else {
                        0
                    }
                );
            }
            settings.distance = HorizonDistance::Off;
            assert_eq!(settings.remote_limit(LiveDistance::M4096), 0);
        }
        assert_eq!(h.distance as i32, if MOBILE_OR_WEB { 4864 } else { 19456 });
        assert_eq!(
            h.quality,
            if MOBILE_OR_WEB {
                HorizonQuality::Low
            } else {
                HorizonQuality::Medium
            }
        );
        std::fs::write(&path, br#"{"seed_gen":{"enabled":false,"quality":"Medium","distance":"M2432"},"high_horizon":true}"#).unwrap();
        let migrated = Options::load(&path).unwrap().horizon;
        assert_eq!(migrated.distance, HorizonDistance::M2048);
        assert!(!migrated.seed_fill && migrated.detailed());
        for distance in HorizonDistance::ALL {
            for quality in HorizonQuality::ALL {
                options.horizon = HorizonOptions {
                    distance,
                    seed_fill: false,
                    use_server: false,
                    ..Default::default()
                };
                options.horizon.apply_quality(quality);
                options.save().unwrap();
                assert_eq!(Options::load(&path).unwrap().horizon, options.horizon);
            }
        }
    }

    #[test]
    fn dark_area_brightness_defaults_clamps_and_persists() {
        let mut options: Options = serde_json::from_str("{}").unwrap();
        assert_eq!(options.dark_area_brightness(), 0.5);
        options.set_dark_area_brightness(1.5).unwrap();
        assert_eq!(options.dark_area_brightness(), 1.0);
        options.set_dark_area_brightness(-0.2).unwrap();
        assert_eq!(options.dark_area_brightness(), 0.0);

        let path = std::env::temp_dir().join(format!(
            "scb-options-brightness-{}.json",
            std::process::id()
        ));
        std::fs::write(&path, r#"{"dark_area_brightness":2.5}"#).unwrap();
        let mut loaded = Options::load(&path).unwrap();
        assert_eq!(loaded.dark_area_brightness, 1.0);
        loaded.set_dark_area_brightness(0.8).unwrap();
        let reloaded = Options::load(&path).unwrap();
        assert!((reloaded.dark_area_brightness() - 0.8).abs() < 1e-6);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn sensitivities_default_sanitize_and_persist() {
        let mut options: Options = serde_json::from_str("{}").unwrap();
        assert_eq!(options.move_sensitivity, 0.5);
        assert_eq!(options.look_sensitivity, 0.5);
        options.set_move_sensitivity(-1.).unwrap();
        options.set_look_sensitivity(2.).unwrap();
        assert_eq!(options.move_sensitivity, 0.);
        assert_eq!(options.look_sensitivity, 1.);
        options.set_move_sensitivity(f32::NAN).unwrap();
        assert_eq!(options.move_sensitivity, 0.5);

        let path = std::env::temp_dir().join(format!(
            "scb-options-sensitivity-{}.json",
            std::process::id()
        ));
        std::fs::write(
            &path,
            r#"{"move_sensitivity":-0.5,"look_sensitivity":3.0}"#,
        )
        .unwrap();
        let mut loaded = Options::load(&path).unwrap();
        assert_eq!(loaded.move_sensitivity, 0.);
        assert_eq!(loaded.look_sensitivity, 1.);
        loaded.set_move_sensitivity(0.25).unwrap();
        loaded.set_look_sensitivity(0.75).unwrap();
        let reloaded = Options::load(&path).unwrap();
        assert!((reloaded.move_sensitivity - 0.25).abs() < 1e-6);
        assert!((reloaded.look_sensitivity - 0.75).abs() < 1e-6);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn disabled_client_mods_stays_sparse_and_persists() {
        let mut options = Options::default();
        let json = serde_json::to_string(&options).unwrap();
        assert!(!json.contains("disabled_client_mods"));

        options.disabled_client_mods.insert("ui_pack".into());
        let json = serde_json::to_string(&options).unwrap();
        assert!(json.contains("disabled_client_mods"));

        let decoded: Options = serde_json::from_str(&json).unwrap();
        assert!(decoded.disabled_client_mods.contains("ui_pack"));
    }

    #[test]
    fn resource_pack_stays_sparse_and_persists() {
        let mut options = Options::default();
        let json = serde_json::to_string(&options).unwrap();
        assert!(!json.contains("resource_pack"));

        options.resource_pack = "patrix".into();
        let json = serde_json::to_string(&options).unwrap();
        assert!(json.contains("resource_pack"));

        let decoded: Options = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.resource_pack, "patrix");
    }
}
