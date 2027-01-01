//! Device-independent original world form/settings model. No file IO, input
//! devices or renderer. Options not yet supported by generation stay unavailable.
#![allow(dead_code)] // Source-verified options are retained ahead of their live adapters.
use crate::geography::Continent;
use sc_core::noise::Random;
use crate::world_rules::{self, Mode};
use serde::{Deserialize, Serialize};

pub const NEW_MODES: [u8; 5] = [0, 2, 3, 1, 4];
pub const EDIT_MODES: [u8; 6] = [0, 2, 3, 1, 4, 5];

static WORLD_NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();

#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
pub fn register_world_names(source: &str) {
    WORLD_NAMES.get_or_init(|| {
        source
            .lines()
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect()
    });
}
/// Supported authority-owned world options switches.
/// Other options need their simulation/generation adapters before exposure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerOption {
    Respawn,
    Mechanics,
    FriendlyFire,
    ShareMap,
    VillageProtocols,
}
impl PlayerOption {
    pub const ALL: [Self; 5] = [
        Self::Respawn,
        Self::Mechanics,
        Self::FriendlyFire,
        Self::ShareMap,
        Self::VillageProtocols,
    ];
    pub fn available(self, form: &Settings) -> bool {
        !matches!(self, Self::Respawn | Self::Mechanics) || form.mode == 0
    }
    pub fn value(self, form: &Settings) -> bool {
        match self {
            Self::Respawn => form.respawn,
            Self::Mechanics => form.mechanics,
            Self::FriendlyFire => form.friendly_fire,
            Self::ShareMap => form.share_map,
            Self::VillageProtocols => form.debug_village_protocols,
        }
    }
    pub fn toggle(self, form: &mut Settings) -> bool {
        if !self.available(form) {
            return false;
        }
        let value = match self {
            Self::Respawn => &mut form.respawn,
            Self::Mechanics => &mut form.mechanics,
            Self::FriendlyFire => &mut form.friendly_fire,
            Self::ShareMap => &mut form.share_map,
            Self::VillageProtocols => &mut form.debug_village_protocols,
        };
        *value = !*value;
        true
    }
}
/// Data size formatting: f32 unit conversion, half-up rounding,
/// no fractional KB, and optional fractional digits for MB/GB.
pub fn format_size(bytes: u64, significant_digits: u32) -> String {
    if bytes < 1024 {
        return "1KB".into();
    }
    let (value, unit, digits) = if bytes < 1_048_576 {
        (bytes as f32 / 1024., "KB", 0)
    } else if bytes < 1_073_741_824 {
        (bytes as f32 / 1024. / 1024., "MB", significant_digits)
    } else {
        (
            bytes as f32 / 1024. / 1024. / 1024.,
            "GB",
            significant_digits,
        )
    };
    let order = (f64::from(value).log10() as f32 + 1.) as u32;
    let places = digits.saturating_sub(order) as usize;
    let factor = 10_f64.powi(places as i32);
    // f32 custom numeric formatting first produces seven significant
    // decimal digits. Applying decimal-place rounding directly to the binary
    // float differs near e.g. 1.2349997 MB, which the source displays as 1.24MB.
    let decimal_factor = 10_f64.powi(7 - (f64::from(value).log10().floor() as i32 + 1));
    let decimal = (f64::from(value) * decimal_factor).round() / decimal_factor;
    let rounded = (decimal * factor).round() / factor;
    let number = format!("{rounded:.places$}");
    let number = if places > 0 {
        number.trim_end_matches('0').trim_end_matches('.')
    } else {
        &number
    };
    format!("{number}{unit}")
}
pub const LIVE_FIELDS: [&str; 15] = [
    "WorldName",
    "OriginalSerializationVersion",
    "GameMode",
    "EnvironmentBehaviorMode",
    "TimeOfDayMode",
    "AreSeasonsChanging",
    "YearDays",
    "TimeOfYear",
    "AreWeatherEffectsEnabled",
    "IsAdventureRespawnAllowed",
    "AreAdventureSurvivalMechanicsEnabled",
    "AreSupernaturalCreaturesEnabled",
    "IsFriendlyFireEnabled",
    "BlockTextureName",
    "Palette",
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Palette {
    #[serde(rename = "Colors")]
    pub colors: String,
    #[serde(rename = "Names")]
    pub names: String,
}
impl Default for Palette {
    fn default() -> Self {
        Self {
            colors: ";".repeat(15),
            names: ";".repeat(15),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    #[serde(rename = "WorldName")]
    pub name: String,
    #[serde(rename = "OriginalSerializationVersion")]
    pub original_version: String,
    #[serde(rename = "WorldSeedString")]
    pub seed: String,
    #[serde(rename = "GameMode")]
    pub mode: u8,
    #[serde(rename = "Balance", default)]
    pub balance: crate::balance::Balance,
    #[serde(rename = "LiveTerrain", default)]
    pub live_terrain: crate::horizon::LiveDistance,
    #[serde(rename = "EnvironmentBehaviorMode")]
    pub environment: u8,
    #[serde(rename = "TimeOfDayMode")]
    pub time_mode: u8,
    #[serde(rename = "AreSeasonsChanging")]
    pub seasons: bool,
    #[serde(rename = "YearDays")]
    pub year_days: f32,
    #[serde(rename = "TimeOfYear")]
    pub year: f32,
    #[serde(rename = "AreWeatherEffectsEnabled")]
    pub weather: bool,
    #[serde(rename = "IsAdventureRespawnAllowed")]
    pub respawn: bool,
    #[serde(rename = "AreAdventureSurvivalMechanicsEnabled")]
    pub mechanics: bool,
    #[serde(rename = "AreSupernaturalCreaturesEnabled")]
    pub supernatural: bool,
    #[serde(rename = "IsFriendlyFireEnabled")]
    pub friendly_fire: bool,
    #[serde(rename = "ShareMap", default)]
    pub share_map: bool,
    #[serde(rename = "DebugVillageProtocols", default)]
    pub debug_village_protocols: bool,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub extensions: crate::extensions::Capabilities,
    #[serde(rename = "JoinAccess", default, skip_serializing_if = "crate::server_management::JoinAccess::is_allowed")]
    pub join_access: crate::server_management::JoinAccess,
    #[serde(
        rename = "MaxPlayers",
        default = "crate::server_management::default_max_players",
        skip_serializing_if = "crate::server_management::is_default_max_players"
    )]
    pub max_players: u16,
    #[serde(rename = "StartingPositionMode")]
    pub starting_position: u8,
    #[serde(rename = "TerrainGenerationMode")]
    pub terrain: u8,
    #[serde(rename = "IslandSize")]
    pub island: [f32; 2],
    #[serde(rename = "BiomeSize")]
    pub biome: f32,
    #[serde(rename = "TerrainLevel")]
    pub terrain_level: i32,
    #[serde(rename = "ShoreRoughness")]
    pub shore: f32,
    #[serde(rename = "TerrainBlockIndex")]
    pub terrain_block: i32,
    #[serde(rename = "TerrainOceanBlockIndex")]
    pub ocean_block: i32,
    #[serde(rename = "TemperatureOffset")]
    pub temperature: f32,
    #[serde(rename = "HumidityOffset")]
    pub humidity: f32,
    #[serde(rename = "SeaLevelOffset")]
    pub sea_level: i32,
    #[serde(rename = "BlockTextureName")]
    pub texture: String,
    #[serde(rename = "Palette")]
    pub palette: Palette,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            name: String::new(),
            original_version: String::new(),
            seed: String::new(),
            mode: 2,
            balance: crate::balance::Balance::default(),
            live_terrain: Default::default(),
            environment: 0,
            time_mode: 0,
            seasons: true,
            year_days: 24.,
            year: 0.125,
            weather: true,
            respawn: true,
            mechanics: true,
            supernatural: true,
            friendly_fire: true,
            share_map: false,
            debug_village_protocols: false,
            extensions: crate::extensions::defaults(),
            join_access: crate::server_management::JoinAccess::Allowed,
            max_players: crate::server_management::DEFAULT_MAX_ONLINE_PLAYERS,
            starting_position: 0,
            terrain: 0,
            island: [400.; 2],
            biome: 1.,
            terrain_level: 64,
            shore: 0.5,
            terrain_block: 8,
            ocean_block: 18,
            temperature: 0.,
            humidity: 0.,
            sea_level: 0,
            texture: String::new(),
            palette: Palette::default(),
        }
    }
}
impl Settings {
    pub fn from_rules(rules: &crate::world_rules::Rules, seed: String) -> Self {
        Self {
            name: rules.name.clone(),
            original_version: rules.original_serialization_version.clone(),
            mode: rules.mode as u8,
            balance: rules.balance.clone(),
            live_terrain: rules.live_terrain,
            respawn: rules.adventure_respawn,
            mechanics: rules.survival_mechanics,
            supernatural: rules.supernatural,
            friendly_fire: rules.friendly_fire,
            share_map: rules.share_map,
            debug_village_protocols: rules.debug_village_protocols,
            seasons: rules.changing_seasons,
            year_days: rules.year_days,
            year: rules.year,
            terrain: rules.continent.terrain,
            island: rules.continent.island,
            terrain_level: rules.continent.terrain_level,
            shore: rules.continent.shore,
            terrain_block: rules.continent.terrain_block,
            ocean_block: rules.continent.ocean_block,
            temperature: rules.continent.temperature,
            humidity: rules.continent.humidity,
            biome: rules.continent.biome,
            sea_level: rules.continent.sea_level,
            join_access: rules.join_access,
            max_players: rules.max_players,
            extensions: rules.extensions.clone(),
            seed,
            ..Self::default()
        }
    }

    pub fn rules(&self) -> Result<crate::world_rules::Rules, String> {
        let mode = *Mode::ALL
            .get(self.mode as usize)
            .ok_or("Invalid game mode")?;
        self.balance.validate()?;
        let rules = crate::world_rules::Rules {
            name: self.name.clone(),
            original_serialization_version: self.original_version.clone(),
            mode,
            balance: self.balance.clone(),
            live_terrain: self.live_terrain,
            adventure_respawn: self.respawn,
            survival_mechanics: self.mechanics,
            supernatural: self.supernatural,
            friendly_fire: self.friendly_fire,
            share_map: self.share_map,
            debug_village_protocols: self.debug_village_protocols,
            changing_seasons: self.seasons,
            year_days: self.year_days,
            year: self.year,
            continent: Continent {
                terrain: self.terrain,
                island: self.island,
                terrain_level: self.terrain_level,
                shore: self.shore,
                terrain_block: self.terrain_block,
                ocean_block: self.ocean_block,
                temperature: self.temperature,
                humidity: self.humidity,
                biome: self.biome,
                sea_level: self.sea_level,
            },
            extensions: self.extensions.clone(),
            join_access: self.join_access,
            max_players: self.max_players,
        };
        if !rules.valid_seasons() {
            return Err("Invalid season settings".into());
        }
        if !rules.valid_terrain() {
            return Err("Invalid continent settings".into());
        }
        if !crate::server_management::valid_max_players(rules.max_players) {
            return Err("Invalid max players".into());
        }
        Ok(rules)
    }

    pub fn edited_rules(&self, original: &world_rules::Rules) -> Result<world_rules::Rules, String> {
        let rules = self.rules()?;
        rules.check_continent(original.continent)?;
        Ok(rules)
    }

    pub fn valid_text(&self) -> bool {
        world_rules::valid_name(&self.name)
            && self.seed.chars().count() <= world_rules::MAX_WORLD_TEXT_LEN
            && self.seed.chars().all(world_rules::valid_name_char)
    }

    pub fn validate_supported(&self) -> Result<crate::world_rules::Rules, String> {
        if self.year > crate::calendar::MAX_YEAR {
            return Err("Invalid initial season".into());
        }
        self.validate_settings()
    }

    fn validate_settings(&self) -> Result<crate::world_rules::Rules, String> {
        if !self.valid_text() {
            return Err("Invalid world name or seed length".into());
        }
        let rules = self.rules()?;
        if *self != Self::from_rules(&rules, self.seed.clone()) {
            return Err("These world options are not supported by the generator yet".into());
        }
        Ok(rules)
    }

    pub fn validate_saved(&self, rules: &crate::world_rules::Rules) -> Result<(), String> {
        if self.validate_settings()? != *rules {
            return Err("Saved world settings/rules mismatch".into());
        }
        Ok(())
    }
    /// Text seeds use weighted UTF-16, not parsing
    /// decimal numbers. The caller supplies the session's elapsed milliseconds
    /// for an empty seed (derived from wall-clock time).
    pub fn generator_seed(&self, elapsed_millis: u64) -> u32 {
        if self.seed.is_empty() {
            return elapsed_millis as u32;
        }
        if self.seed == "0" {
            return 0;
        }
        let mut weight = 1u32;
        self.seed.encode_utf16().fold(0u32, |sum, unit| {
            let next = sum.wrapping_add(u32::from(unit).wrapping_mul(weight));
            weight = weight.wrapping_add(29);
            next
        })
    }
    pub fn enter_new(&mut self, from_options: bool, random: &mut Random) {
        if !from_options {
            #[cfg(not(target_arch = "wasm32"))]
            WORLD_NAMES.get_or_init(|| {
                crate::asset_files::find_assets()
                    .ok()
                    .and_then(|path| {
                        crate::asset_files::read_text(&path.join("imported/NewWorldNames.txt")).ok()
                    })
                    .map_or_else(Vec::new, |source| {
                        source
                            .lines()
                            .filter(|name| !name.is_empty())
                            .map(str::to_owned)
                            .collect()
                    })
            });
            let name = if let Some(names) = WORLD_NAMES.get().filter(|names| !names.is_empty()) {
                names[random.range(0, names.len() as i32 - 1) as usize].clone()
            } else {
                format!("World {}", random.range(1000, 9999))
            };
            *self = Self {
                name,
                original_version: "2.4".into(),
                ..Default::default()
            };
        }
    }
    pub fn reset_non_creative(&mut self, original: Option<&Self>) {
        if matches!(self.terrain, 2 | 3) {
            self.terrain -= 2;
        }
        self.environment = 0;
        self.time_mode = 0;
        self.weather = true;
        self.respawn = true;
        self.mechanics = true;
        self.terrain_level = 64;
        self.shore = 0.5;
        self.terrain_block = 8;
        if let Some(o) = original {
            self.seasons = o.seasons;
            self.year_days = o.year_days;
            self.year = o.year;
        }
    }
    pub fn allows_terrain(&self, terrain: u8) -> bool {
        terrain < 2 || (terrain < 4 && self.mode == Mode::Creative as u8)
    }

    pub fn setup_players(&mut self) {
        if self.mode != 0 {
            self.reset_non_creative(None);
        }
    }
    pub fn cycle_start(&mut self) {
        self.starting_position = (self.starting_position + 1) % 3;
    }
    pub fn mode_label(&self) -> &'static str {
        Mode::ALL[self.mode as usize].name()
    }
    pub fn start_label(&self) -> &'static str {
        ["Easy", "Medium", "Hard"][self.starting_position as usize]
    }
    pub fn live_equal(&self, other: &Self) -> bool {
        let same_float = |a: f32, b: f32| a == b || (a.is_nan() && b.is_nan());
        self.name == other.name
            && self.original_version == other.original_version
            && self.mode == other.mode
            && self.balance == other.balance
            && self.live_terrain == other.live_terrain
            && self.environment == other.environment
            && self.time_mode == other.time_mode
            && self.seasons == other.seasons
            && same_float(self.year_days, other.year_days)
            && same_float(self.year, other.year)
            && self.weather == other.weather
            && self.respawn == other.respawn
            && self.mechanics == other.mechanics
            && self.supernatural == other.supernatural
            && self.friendly_fire == other.friendly_fire
            && self.share_map == other.share_map
            && self.debug_village_protocols == other.debug_village_protocols
            && self.extensions == other.extensions
            && self.join_access == other.join_access
            && self.max_players == other.max_players
            && self.texture == other.texture
            && self.palette == other.palette
    }
    pub fn new_status(&self, seed_focused: bool) -> NewStatus {
        let valid = self.valid_text();
        NewStatus {
            play_visible: valid,
            error_visible: !valid,
            blank_seed_visible: self.seed.is_empty() && !seed_focused,
        }
    }
    pub fn modify_status(&self, original: &Self) -> ModifyStatus {
        let valid = self.valid_text();
        let changed = !self.live_equal(original);
        ModifyStatus {
            mode_enabled: original.mode != 4,
            apply_enabled: valid && changed,
            upload_enabled: valid && !changed,
            error_visible: !valid,
            description_visible: valid,
        }
    }
}
#[derive(Debug, PartialEq)]
pub struct NewStatus {
    pub play_visible: bool,
    pub error_visible: bool,
    pub blank_seed_visible: bool,
}
#[derive(Debug, PartialEq)]
pub struct ModifyStatus {
    pub mode_enabled: bool,
    pub apply_enabled: bool,
    pub upload_enabled: bool,
    pub error_visible: bool,
    pub description_visible: bool,
}

#[test]
fn live_terrain_round_trips_through_world_rules() {
    use crate::horizon::LiveDistance;
    let original = Settings {
        name: "Hills".into(),
        ..Settings::default()
    };
    let mut edited = original.clone();
    assert_eq!(edited.live_terrain, LiveDistance::Off);
    edited.live_terrain = LiveDistance::M4096;
    assert!(!edited.live_equal(&original));
    let rules = edited.validate_supported().unwrap();
    let mut json = serde_json::to_value(&rules).unwrap();
    assert_eq!(json["live_terrain"], "M4096");
    let loaded = serde_json::from_value(json.clone()).unwrap();
    edited.validate_saved(&loaded).unwrap();
    assert!(original.validate_saved(&loaded).is_err());
    json["live_terrain"] = "M19456".into();
    assert!(serde_json::from_value::<world_rules::Rules>(json).is_err());
}

#[test]
fn seed_accepts_spaces_but_rejects_controls_and_line_separators() {
    let mut settings = Settings {
        name: "世界".into(),
        seed: " 🌍 ".into(),
        ..Settings::default()
    };
    assert!(settings.valid_text());
    for c in ['\0', '\n', '\t', '\u{2028}', '\u{2029}'] {
        settings.seed = format!("a{c}b");
        assert!(!settings.valid_text());
    }
}
