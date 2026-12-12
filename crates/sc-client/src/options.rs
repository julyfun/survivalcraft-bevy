//! Client preferences data and persistence (UI lives in `sc-ui-menu::client_options`).
use bevy::prelude::*;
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
    pub vsync: bool,
    #[serde(alias = "starter_chests")]
    pub debug_mode: bool,
    pub controls: Controls,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ui_scale: Option<f32>,
    #[cfg(target_os = "android")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scene_resolution: Option<u32>,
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
            vsync: true,
            debug_mode: false,
            controls: Controls::default(),
            ui_scale: None,
            #[cfg(target_os = "android")]
            scene_resolution: None,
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

    #[cfg(target_os = "android")]
    pub fn scene_resolution(&self) -> u32 {
        self.scene_resolution
            .filter(|&percent| matches!(percent, 80 | 100))
            .unwrap_or(if self.view_distance.mesh_radius() >= 8 {
                80
            } else {
                100
            })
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
