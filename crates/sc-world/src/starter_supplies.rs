//! Validated loadouts placed only by trusted initialization or a checked host debug command.
//! The external versioned manifest uses stable block class names, not UI labels.
use bevy::prelude::Resource;
use serde::Deserialize;
use std::path::Path;
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    version: u32,
    chests: Vec<Loadout>,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Loadout {
    id: String,
    items: Vec<(String, u32, u32)>,
}
#[derive(Resource, Clone)]
pub struct Content(pub Manifest);
impl Manifest {
    pub fn load(path: &Path) -> Result<Self, String> {
        let value: Self =
            serde_json::from_slice(&sc_core::asset_files::read(path).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        value.resolve()?;
        Ok(value)
    }
    pub fn resolve(&self) -> Result<Vec<Vec<(u32, u32)>>, String> {
        if self.version != 1 || self.chests.is_empty() || self.chests.len() > 8 {
            return Err("Unsupported starter chest manifest".into());
        }
        let ids = crate::catalog::block_classes()?;
        let mut names = std::collections::BTreeSet::new();
        self.chests
            .iter()
            .map(|chest| {
                if chest.id.is_empty()
                    || !names.insert(&chest.id)
                    || chest.items.is_empty()
                    || chest.items.len() > crate::chest::SLOTS
                {
                    return Err("Invalid starter chest category or slot count".into());
                }
                chest
                    .items
                    .iter()
                    .map(|(name, data, count)| {
                        let id = *ids
                            .get(name.as_str())
                            .ok_or_else(|| format!("Unknown starter item class: {name}"))?;
                        if *data > 0x3ffff || *count == 0 || id == 0 {
                            return Err("Invalid starter item data/count".into());
                        }
                        let value = u32::from(id) | (*data << 14);
                        Ok((
                            value,
                            (*count).min(crate::pickables::properties(value).max_stack),
                        ))
                    })
                    .collect()
            })
            .collect()
    }
}
