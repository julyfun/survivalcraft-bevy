//! Per-world merged creature registry and inheritance/merge-patch loader.
use crate::{
    balance::{Balance, CreatureStat, Preset, sc25_overrides},
    body_profile, combat, eggs, flightless, health, loot, milking, models, natural_spawn,
    quadruped, riding,
};
use bevy::math::Vec3;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

pub mod behavior;
pub mod bird_model;
pub mod bird_profile;
pub mod chase;
pub mod escape;
pub mod fear;
pub mod fish_model;
pub mod fish_profile;
pub mod model;
pub mod motion;
pub mod navigation;
pub mod path;
pub mod roaming;
mod load;
mod patch;
#[cfg(test)]
mod tests;

fn default_visual_scale() -> f32 {
    1.0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GltfAnimations {
    pub idle: u32,
    pub walk: u32,
    pub run: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Visual {
    pub model: String,
    #[serde(default)]
    pub texture: Option<String>,
    #[serde(default = "default_visual_scale")]
    pub scale: f32,
    #[serde(default)]
    pub yaw_offset: f32,
    #[serde(default)]
    pub animations: Option<GltfAnimations>,
}

/// Extra creature definition layered onto a base registry via JSON merge patch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreatureDef {
    pub name: String,
    pub parent: String,
    #[serde(default)]
    pub tables: BTreeMap<String, serde_json::Value>,
}

impl CreatureDef {
    pub(crate) fn valid_name(&self) -> bool {
        !self.name.is_empty()
            && self.name == self.name.trim()
            && !self.name.contains([',', ';'])
            && !self.name.chars().any(char::is_control)
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct UnbalancedStats {
    health_attack: Option<f32>,
    damage_attack: Option<f32>,
    combat_power: Option<f32>,
    walk_speed: Option<f32>,
}

/// Single authoritative per-world registry of all creature data tables.
#[derive(Clone)]
pub struct CreatureDefs {
    pub bodies: BTreeMap<String, body_profile::BodyProfile>,
    pub health: BTreeMap<String, health::Profile>,
    pub damage: BTreeMap<String, health::Damage>,
    health_fallback: health::Profile,
    pub navigation: BTreeMap<String, crate::navigation::Profile>,
    pub combat: BTreeMap<String, combat::Profile>,
    pub behavior: BTreeMap<String, behavior::Profile>,
    pub chase: BTreeMap<String, chase::Profile>,
    pub escape: BTreeMap<String, escape::Profile>,
    pub fear: BTreeMap<String, fear::Profile>,
    pub whistle: BTreeMap<String, crate::herding::Response>,
    pub roaming: BTreeMap<String, roaming::Profile>,
    pub eggs: BTreeMap<String, f32>,
    pub egg_types: Vec<eggs::Type>,
    pub loot: BTreeMap<String, loot::Profile>,
    extra_spawns: Vec<natural_spawn::ExtraSpawnEntry>,
    pub natural_defaults: BTreeMap<String, natural_spawn::Defaults>,
    pub animal_food: BTreeMap<String, [f32; 6]>,
    pub milking: BTreeMap<String, milking::Profile>,
    pub random_feed: BTreeMap<String, bool>,
    pub quadrupeds: BTreeMap<String, quadruped::Profile>,
    pub flightless: BTreeMap<String, flightless::Profile>,
    pub birds: BTreeMap<String, bird_model::Profile>,
    pub fish: BTreeMap<String, fish_model::Profile>,
    pub humans: BTreeMap<String, models::HumanModel>,
    pub shapeshifters: BTreeMap<String, models::Shapeshift>,
    pub mounts: BTreeMap<String, riding::Mount>,
    pub rider_offset: [f32; 3],
    pub saddled: BTreeMap<String, String>,
    pub ignition: BTreeMap<String, bool>,
    pub visual: BTreeMap<String, Visual>,

    pub player_look_speed: f32,
    pub behavior_directories: BTreeMap<String, Vec<String>>,
    pub fear_directories: BTreeMap<String, Vec<String>>,
    pub escape_wings: Vec<String>,
    pub quadruped_canter: Vec<String>,
    pub quadruped_directories: BTreeMap<String, Vec<String>>,

    templates: BTreeSet<String>,
    unbalanced: BTreeMap<String, UnbalancedStats>,
    extra: Vec<CreatureDef>,
    base: Option<Arc<CreatureDefs>>,
}

fn validate_behavior_profile(
    name: &str,
    p: &behavior::Profile,
    directories: &BTreeMap<String, Vec<String>>,
) -> Result<(), String> {
    if [p.minimum, p.rare_minimum, p.rare_probability]
        .into_iter()
        .any(|v| !v.is_finite() || v < 0.)
        || p.rare_probability > 1.
    {
        return Err(format!("Invalid behavior profile for {name}"));
    }
    for dir in [&p.idle, &p.rare] {
        if !dir.is_empty() && !directories.contains_key(dir) {
            return Err(format!("Invalid behavior sound directory for {name}: {dir}"));
        }
    }
    Ok(())
}

fn validate_fear_profile(
    name: &str,
    p: &fear::Profile,
    directories: &BTreeMap<String, Vec<String>>,
) -> Result<(), String> {
    if !p.herd_range.is_finite() || p.herd_range < 0. {
        return Err(format!("Invalid fear herd_range for {name}"));
    }
    for (dir, min) in [(&p.pain, p.pain_minimum), (&p.attack, p.attack_minimum)] {
        if !min.is_finite() || min < 0. || (!dir.is_empty() && !directories.contains_key(dir)) {
            return Err(format!("Invalid fear sound directory or distance for {name}"));
        }
    }
    Ok(())
}

impl CreatureDefs {
    fn baseline(&self, name: &str) -> UnbalancedStats {
        UnbalancedStats {
            health_attack: self.health.get(name).map(|p| p.attack),
            damage_attack: self.damage.get(name).map(|p| p.attack),
            combat_power: self.combat.get(name).map(|p| p.power),
            walk_speed: self.navigation.get(name).map(|p| p.walk_speed),
        }
    }

    fn record_all_baselines(&mut self) {
        self.unbalanced.clear();
        for name in &self.templates {
            let stats = self.baseline(name);
            if stats.health_attack.is_some()
                || stats.damage_attack.is_some()
                || stats.combat_power.is_some()
                || stats.walk_speed.is_some()
            {
                self.unbalanced.insert(name.clone(), stats);
            }
        }
    }

    fn reset_balance(&mut self) {
        for (name, stats) in &self.unbalanced {
            if let (Some(v), Some(p)) = (stats.health_attack, self.health.get_mut(name)) {
                p.attack = v;
            }
            if let (Some(v), Some(p)) = (stats.damage_attack, self.damage.get_mut(name)) {
                p.attack = v;
            }
            if let (Some(v), Some(p)) = (stats.combat_power, self.combat.get_mut(name)) {
                p.power = v;
            }
            if let (Some(v), Some(p)) = (stats.walk_speed, self.navigation.get_mut(name)) {
                p.walk_speed = v;
            }
        }
        if let Some(player) = self.health.get("Player") {
            self.health_fallback = player.clone();
        }
    }

    /// Applies creature overrides in place, refreshing the Player health fallback.
    pub fn apply_overrides(&mut self, overrides: &crate::balance::Overrides) {
        for (name, stats) in &overrides.creatures {
            for (&stat, &val) in stats {
                let v = val.get();
                match stat {
                    CreatureStat::AttackPower => {
                        if let Some(p) = self.combat.get_mut(name) {
                            p.power = v;
                        }
                    }
                    CreatureStat::AttackResilience => {
                        if let Some(d) = self.damage.get_mut(name) {
                            d.attack = v;
                        }
                        if let Some(e) = self.health.get_mut(name) {
                            e.attack = v;
                        }
                    }
                    CreatureStat::WalkSpeed => {
                        if let Some(p) = self.navigation.get_mut(name) {
                            p.walk_speed = v;
                        }
                    }
                }
            }
        }
        if let Some(player) = self.health.get("Player") {
            self.health_fallback = player.clone();
        }
    }

    /// Applies world balance preset and custom creature overrides in place.
    pub fn apply_balance(&mut self, balance: &Balance) {
        self.reset_balance();
        if balance.preset() == Preset::Sc25 {
            self.apply_overrides(sc25_overrides());
        }
        if let Some(overrides) = balance.overrides() {
            self.apply_overrides(overrides);
        }
    }

    pub fn extra_spawns(&self) -> &[natural_spawn::ExtraSpawnEntry] {
        &self.extra_spawns
    }

    pub fn extra(&self) -> &[CreatureDef] {
        &self.extra
    }

    pub fn base(&self) -> &Self {
        self.base.as_deref().unwrap_or(self)
    }

    pub fn has_template(&self, name: &str) -> bool {
        self.templates.contains(name)
    }

    pub fn health_of(&self, name: &str) -> &health::Profile {
        self.health.get(name).unwrap_or(&self.health_fallback)
    }

    pub fn damage_of(&self, name: &str) -> Option<&health::Damage> {
        self.damage.get(name)
    }

    pub fn attack_resilience(&self, name: &str) -> f32 {
        self.damage_of(name)
            .map_or_else(|| self.health_of(name).attack, |p| p.attack)
    }

    pub fn chase_profile(&self, name: &str) -> Option<&chase::Profile> {
        self.chase.get(name).filter(|p| p.chase)
    }

    pub fn supports_ignition(&self, name: &str) -> bool {
        self.ignition
            .get(name)
            .or_else(|| self.ignition.get("Player"))
            .copied()
            .unwrap_or(false)
    }

    pub fn egg_type(&self, template: &str) -> Option<&eggs::Type> {
        self.egg_types.iter().find(|t| t.template == template)
    }

    pub fn seat(&self, mount: &riding::Mount) -> Vec3 {
        Vec3::from_array(mount.mount_offset) + Vec3::from_array(self.rider_offset)
    }

    pub fn visual_model<'a>(&'a self, name: &'a str) -> &'a str {
        self.visual.get(name).map_or(name, |v| v.model.as_str())
    }

    pub fn visual_texture(&self, name: &str) -> Option<&str> {
        self.visual.get(name).and_then(|v| v.texture.as_deref())
    }

    pub fn visual_scale(&self, name: &str) -> f32 {
        self.visual.get(name).map_or(1.0, |v| v.scale)
    }

    pub fn visual_yaw_offset(&self, name: &str) -> f32 {
        self.visual.get(name).map_or(0.0, |v| v.yaw_offset)
    }

    pub fn visual_animations(&self, name: &str) -> Option<GltfAnimations> {
        self.visual.get(name).and_then(|v| v.animations)
    }

    pub fn has_rig_model(&self, template: &str) -> bool {
        self.quadrupeds.contains_key(template)
            || self.flightless.contains_key(template)
            || self.birds.contains_key(template)
            || self.fish.contains_key(template)
            || self.humans.contains_key(template)
            || self.egg_type(template).is_some()
    }
}

/// Test/validation fixture helper loading the workspace `assets/imported/Database.xml` once.
#[cfg(not(target_arch = "wasm32"))]
#[doc(hidden)]
pub fn test_xml() -> Result<&'static str, String> {
    static XML: std::sync::OnceLock<Result<String, String>> = std::sync::OnceLock::new();
    XML.get_or_init(|| {
        let root = crate::asset_files::find_assets().map_err(|e| e.to_string())?;
        let path = root.join("imported/Database.xml");
        std::fs::read_to_string(&path)
            .map_err(|e| format!("Cannot read {}: {e}", path.display()))
    })
    .as_ref()
    .map(String::as_str)
    .map_err(Clone::clone)
}

#[cfg(not(target_arch = "wasm32"))]
#[doc(hidden)]
pub fn test_defs() -> Result<&'static CreatureDefs, String> {
    static DEFS: std::sync::OnceLock<Result<CreatureDefs, String>> = std::sync::OnceLock::new();
    DEFS.get_or_init(|| CreatureDefs::load(test_xml()?))
        .as_ref()
        .map_err(Clone::clone)
}
