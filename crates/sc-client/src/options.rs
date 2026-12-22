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

pub struct Choice {
    pub id: &'static str,
    pub label: &'static str,
}

pub struct ChoiceSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub default: &'static str,
    pub choices: &'static [Choice],
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct GraphicsOptions {
    overrides: BTreeMap<String, String>,
    #[serde(skip)]
    registered: Vec<&'static ChoiceSpec>,
}

impl GraphicsOptions {
    pub fn register(&mut self, spec: &'static ChoiceSpec) {
        assert!(!spec.id.is_empty() && !spec.label.is_empty());
        assert!(
            !self.choices().any(|s| s.id == spec.id),
            "duplicate graphics option {}",
            spec.id
        );
        assert!(!spec.choices.is_empty());
        for (i, choice) in spec.choices.iter().enumerate() {
            assert!(!choice.id.is_empty() && !choice.label.is_empty());
            assert!(
                !spec.choices[..i].iter().any(|c| c.id == choice.id),
                "duplicate choice {} in {}",
                choice.id,
                spec.id
            );
        }
        assert!(
            spec.choices.iter().any(|c| c.id == spec.default),
            "invalid default for {}",
            spec.id
        );
        self.registered.push(spec);
    }

    pub fn choices(&self) -> impl Iterator<Item = &'static ChoiceSpec> + '_ {
        self.registered.iter().copied()
    }

    fn index(&self, spec: &ChoiceSpec) -> usize {
        let find = |id: &str| spec.choices.iter().position(|c| c.id == id);
        self.overrides
            .get(spec.id)
            .and_then(|id| find(id))
            .or_else(|| find(spec.default))
            .unwrap_or_else(|| panic!("invalid default for {}", spec.id))
    }

    pub fn selected(&self, spec: &ChoiceSpec) -> &'static Choice {
        &spec.choices[self.index(spec)]
    }

    pub fn cycle(&mut self, spec: &ChoiceSpec) {
        let next = &spec.choices[(self.index(spec) + 1) % spec.choices.len()];
        if next.id == spec.default {
            self.overrides.remove(spec.id);
        } else {
            self.overrides.insert(spec.id.into(), next.id.into());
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
    use super::{Choice, ChoiceSpec, GraphicsOptions, Options};

    const QUALITY: &ChoiceSpec = &ChoiceSpec {
        id: "effect.quality",
        label: "quality",
        default: "medium",
        choices: &[
            Choice {
                id: "low",
                label: "low",
            },
            Choice {
                id: "medium",
                label: "medium",
            },
            Choice {
                id: "high",
                label: "high",
            },
        ],
    };

    #[test]
    fn graphics_choices_round_trip_without_the_plugin() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("options.json");
        let mut options = Options::load(&path).unwrap();
        options.graphics.register(QUALITY);
        assert_eq!(options.graphics.selected(QUALITY).id, "medium");
        options.graphics.cycle(QUALITY);
        options.save().unwrap();

        let absent = Options::load(&path).unwrap();
        assert_eq!(absent.graphics.choices().count(), 0);
        absent.save().unwrap();

        let mut restored = Options::load(&path).unwrap();
        restored.graphics.register(QUALITY);
        assert_eq!(restored.graphics.selected(QUALITY).id, "high");
        restored.graphics.cycle(QUALITY);
        assert_eq!(restored.graphics.selected(QUALITY).id, "low");
        restored.graphics.cycle(QUALITY);
        assert_eq!(restored.graphics.selected(QUALITY).id, "medium");
        assert_eq!(
            serde_json::to_value(restored.graphics).unwrap(),
            serde_json::json!({})
        );
    }

    #[test]
    fn unknown_graphics_values_survive_until_edited() {
        let saved = serde_json::json!({"effect.quality": "ultra", "other": "on"});
        let mut graphics: GraphicsOptions = serde_json::from_value(saved.clone()).unwrap();
        graphics.register(QUALITY);
        assert_eq!(graphics.selected(QUALITY).id, "medium");
        assert_eq!(serde_json::to_value(&graphics).unwrap(), saved);
        graphics.cycle(QUALITY);
        assert_eq!(
            serde_json::to_value(graphics).unwrap(),
            serde_json::json!({"effect.quality": "high", "other": "on"})
        );
    }

    #[test]
    #[should_panic(expected = "duplicate graphics option")]
    fn duplicate_graphics_ids_are_rejected() {
        let mut graphics = GraphicsOptions::default();
        graphics.register(QUALITY);
        graphics.register(QUALITY);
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
}
