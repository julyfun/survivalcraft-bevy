//! Client preferences data and persistence (UI lives in `sc-ui-menu::client_options`).
use crate::keybindings::Keybindings;
use bevy::prelude::*;
use sc_world::horizon::{HorizonSettings, SeedDistance};
use serde::{Deserialize, Serialize};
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

#[derive(Resource, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub performance: bool,
    pub seed_gen: HorizonSettings<SeedDistance>,
    pub high_horizon: bool,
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
            seed_gen: HorizonSettings::default(),
            high_horizon: false,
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
            serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?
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
    use super::Options;

    #[test]
    fn disabled_seed_gen_preserves_preferences() {
        use sc_world::horizon::{SeedDistance, VertexQuality};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("options.json");
        let mut options = Options::load(&path).unwrap();
        assert!(options.seed_gen.enabled);
        assert!(!options.high_horizon);
        assert!(!serde_json::from_str::<Options>("{}").unwrap().high_horizon);
        options.high_horizon = true;
        options.seed_gen.enabled = false;
        options.seed_gen.distance = SeedDistance::M9728;
        options.seed_gen.quality = VertexQuality::High;
        options.save().unwrap();
        let saved = Options::load(&path).unwrap();
        assert_eq!(saved.seed_gen, options.seed_gen);
        assert!(saved.high_horizon);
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
