//! Persisted, authority-owned world gameplay rules (canonical enum order).
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(u8)]
pub enum Mode {
    Creative,
    Harmless,
    #[default]
    Survival,
    Challenging,
    Cruel,
    Adventure,
}
impl Mode {
    pub const ALL: [Self; 6] = [
        Self::Creative,
        Self::Harmless,
        Self::Survival,
        Self::Challenging,
        Self::Cruel,
        Self::Adventure,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Creative => "Creative",
            Self::Harmless => "Harmless",
            Self::Survival => "Survival",
            Self::Challenging => "Challenging",
            Self::Cruel => "Cruel",
            Self::Adventure => "Adventure",
        }
    }
    pub fn parse(value: &str) -> Result<Self, String> {
        Self::ALL
            .into_iter()
            .find(|m| m.name().eq_ignore_ascii_case(value))
            .ok_or_else(|| format!("Unknown game mode: {value}"))
    }
    pub fn legacy(survival: bool) -> Self {
        if survival {
            Self::Survival
        } else {
            Self::Creative
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rules {
    pub original_serialization_version: String,
    pub name: String,
    pub mode: Mode,
    pub balance: crate::balance::Balance,
    pub live_terrain: crate::horizon::LiveDistance,
    pub adventure_respawn: bool,
    pub survival_mechanics: bool,
    pub supernatural: bool,
    pub friendly_fire: bool,
    pub share_map: bool,
    pub debug_village_protocols: bool,
    pub changing_seasons: bool,
    pub year_days: f32,
    pub year: f32,
    pub continent: crate::geography::Continent,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub extensions: crate::extensions::Capabilities,
    #[serde(skip_serializing_if = "crate::server_management::JoinAccess::is_allowed")]
    pub join_access: crate::server_management::JoinAccess,
    #[serde(
        default = "crate::server_management::default_max_players",
        skip_serializing_if = "crate::server_management::is_default_max_players"
    )]
    pub max_players: u16,
}
impl Default for Rules {
    fn default() -> Self {
        Self {
            original_serialization_version: "2.4".into(),
            name: String::new(),
            mode: Mode::Survival,
            balance: crate::balance::Balance::default(),
            live_terrain: Default::default(),
            adventure_respawn: true,
            survival_mechanics: true,
            supernatural: true,
            friendly_fire: true,
            share_map: false,
            debug_village_protocols: false,
            changing_seasons: true,
            year_days: 24.,
            year: 0.125,
            continent: Default::default(),
            extensions: Default::default(),
            join_access: crate::server_management::JoinAccess::Allowed,
            max_players: crate::server_management::DEFAULT_MAX_ONLINE_PLAYERS,
        }
    }
}
impl Rules {
    pub fn read_seasons(&mut self, calendar: &crate::calendar::State) {
        self.changing_seasons = calendar.changing;
        self.year_days = calendar.year_days;
        self.year = calendar.year;
    }

    pub fn check_continent(&self, original: crate::geography::Continent) -> Result<(), String> {
        if self.continent != original {
            return Err("Terrain generation settings cannot be changed".into());
        }
        Ok(())
    }

    pub fn valid_terrain(&self) -> bool {
        self.continent.valid() && (!self.continent.flat() || self.mode == Mode::Creative)
    }

    pub fn valid_seasons(&self) -> bool {
        crate::calendar::YEAR_DAYS.contains(&self.year_days) && (0.0..1.0).contains(&self.year)
    }

    pub fn valid(&self) -> bool {
        self.valid_terrain() && self.valid_properties()
    }

    pub fn valid_saved(&self) -> bool {
        // Straight-shore flat saves predate the creative-only creation setting.
        self.valid_properties() && (self.valid_terrain()
            || (self.continent.valid() && self.continent.terrain_level == crate::geography::SEA
                && self.continent.shore == 0.))
    }

    fn valid_properties(&self) -> bool {
        (self.name.is_empty() || valid_name(&self.name))
            && self.balance.validate().is_ok()
            && self.valid_seasons()
            && crate::server_management::valid_max_players(self.max_players)
    }
    pub fn legacy(survival: bool) -> Self {
        Self {
            mode: Mode::legacy(survival),
            ..Default::default()
        }
    }
    pub fn respawn_action(&self) -> DeathAction {
        match self.mode {
            Mode::Cruel => DeathAction::Menu,
            Mode::Adventure if !self.adventure_respawn => DeathAction::RestartAdventure,
            _ => DeathAction::Respawn,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeathAction {
    Respawn,
    Menu,
    RestartAdventure,
}
pub const MAX_WORLD_TEXT_LEN: usize = 32;
pub const INVALID_NAME: &str =
    "World names must contain 1–32 characters with no surrounding whitespace, controls or line breaks";

pub fn valid_name_char(c: char) -> bool {
    !c.is_control() && !matches!(c, '\u{2028}' | '\u{2029}')
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name == name.trim()
        && name.chars().count() <= MAX_WORLD_TEXT_LEN
        && name.chars().all(valid_name_char)
}

pub fn import_rules(path: &std::path::Path) -> Result<Rules, String> {
    let xml = std::fs::read_to_string(path.join("Project.xml")).map_err(|e| e.to_string())?;
    let doc = roxmltree::Document::parse(&xml).map_err(|e| e.to_string())?;
    let info = doc
        .descendants()
        .find(|n| n.has_tag_name("Values") && n.attribute("Name") == Some("GameInfo"))
        .ok_or("Original GameInfo missing")?;
    let field = |name| {
        info.children()
            .find(|n| n.attribute("Name") == Some(name))
            .and_then(|n| n.attribute("Value"))
    };
    let boolean = |name| match field(name) {
        None => Ok(true),
        Some(v) if v.eq_ignore_ascii_case("true") => Ok(true),
        Some(v) if v.eq_ignore_ascii_case("false") => Ok(false),
        _ => Err(format!("Invalid original {name}")),
    };
    let r = Rules {
        name: field("WorldName").unwrap_or("").into(),
        mode: Mode::parse(field("GameMode").unwrap_or("Challenging"))?,
        original_serialization_version: field("OriginalSerializationVersion").unwrap_or("").into(),
        adventure_respawn: boolean("IsAdventureRespawnAllowed")?,
        survival_mechanics: boolean("AreAdventureSurvivalMechanicsEnabled")?,
        supernatural: boolean("AreSupernaturalCreaturesEnabled")?,
        friendly_fire: boolean("IsFriendlyFireEnabled")?,
        ..Rules::default()
    };
    if !r.valid() {
        return Err("Invalid original world name".into());
    }
    Ok(r)
}
/// Immutable terrain base for imported Adventure worlds; originals are always read-only.
pub fn freeze_source(
    source: &std::path::Path,
    destination: &std::path::Path,
) -> Result<(), String> {
    fn copy_tree(source: &std::path::Path, destination: &std::path::Path) -> std::io::Result<()> {
        std::fs::create_dir_all(destination)?;
        for entry in std::fs::read_dir(source)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let to = destination.join(entry.file_name());
            if kind.is_symlink() {
                return Err(std::io::Error::other(
                    "Source snapshot cannot contain symlinks",
                ));
            }
            if kind.is_dir() {
                copy_tree(&entry.path(), &to)?;
            } else if kind.is_file() {
                std::fs::copy(entry.path(), to)?;
            }
        }
        Ok(())
    }
    let parent = destination
        .parent()
        .ok_or("Adventure source parent missing")?;
    let temp = tempfile::Builder::new()
        .prefix("adventure-source-")
        .tempdir_in(parent)
        .map_err(|e| e.to_string())?;
    copy_tree(&source.join("Regions"), &temp.path().join("Regions")).map_err(|e| e.to_string())?;
    std::fs::copy(source.join("Project.xml"), temp.path().join("Project.xml"))
        .map_err(|e| e.to_string())?;
    crate::regions::SourceWorld::open(temp.path()).map_err(|e| e.to_string())?;
    std::fs::rename(temp.path(), destination).map_err(|e| e.to_string())?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imported_adventure_source_is_frozen_without_mutating_original() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("original");
        std::fs::create_dir_all(source.join("Regions/sub")).unwrap();
        let xml = "<Project><Subsystems><Values Name=\"GameInfo\"><Value Name=\"WorldName\" Value=\"Adventure 42\"/><Value Name=\"WorldSeed\" Value=\"42\"/><Value Name=\"GameMode\" Value=\"Adventure\"/><Value Name=\"IsAdventureRespawnAllowed\" Value=\"False\"/></Values></Subsystems></Project>";
        std::fs::write(source.join("Project.xml"), xml).unwrap();
        std::fs::write(
            source.join("Regions/sub/region.bin"),
            b"original terrain bytes",
        )
        .unwrap();
        let backup = dir.path().join("frozen");
        freeze_source(&source, &backup).unwrap();
        assert_eq!(
            import_rules(&backup).unwrap().respawn_action(),
            DeathAction::RestartAdventure
        );
        assert_eq!(
            std::fs::read(source.join("Project.xml")).unwrap(),
            xml.as_bytes()
        );
        std::fs::write(
            source.join("Regions/sub/region.bin"),
            b"external source changed",
        )
        .unwrap();
        assert_eq!(
            std::fs::read(backup.join("Regions/sub/region.bin")).unwrap(),
            b"original terrain bytes"
        );
        assert!(freeze_source(&source, &backup).is_err());
        assert_eq!(
            std::fs::read(backup.join("Regions/sub/region.bin")).unwrap(),
            b"original terrain bytes"
        );
    }
}
