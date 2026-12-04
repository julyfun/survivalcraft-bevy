//! Validated loadouts placed only by trusted initialization or a checked host debug command.
//! The external versioned manifest uses stable block class names, not UI labels.
use crate::authority::Core;
use bevy::{math::IVec3, prelude::Resource};
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path};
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
        let value: Self = serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        value.resolve()?;
        Ok(value)
    }
    fn resolve(&self) -> Result<Vec<Vec<(u32, u32)>>, String> {
        if self.version != 1 || self.chests.is_empty() || self.chests.len() > 8 {
            return Err("Unsupported starter chest manifest".into());
        }
        let ids: BTreeMap<_, _> = include_str!("block_ids.txt")
            .lines()
            .map(|line| {
                let (id, name) = line.split_once(' ').unwrap();
                (name, id.parse::<u32>().unwrap())
            })
            .collect();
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
                        let value = id | (*data << 14);
                        Ok((
                            value,
                            (*count).min(crate::pickables::properties(value).max_stack),
                        ))
                    })
                    .collect()
            })
            .collect()
    }
    #[cfg(test)]
    pub fn place(&self, core: &mut Core) -> Result<Vec<[i32; 3]>, String> {
        if !(core.simulation.player_count() == 0)
            || !core.simulation.chests_snapshot().is_empty()
            || core.config.source.is_some()
        {
            return Err("Starter supplies require an unoccupied new world".into());
        }
        let spawn = IVec3::new(
            core.spawn[0].floor() as i32,
            (core.spawn[1] - crate::locomotion::EYE).floor() as i32,
            core.spawn[2].floor() as i32,
        );
        self.place_near(core, spawn)
    }
    /// Called only after the authority verifies the debug operator. Position is
    /// taken from the server's body, never supplied by the client.
    pub(crate) fn place_near(
        &self,
        core: &mut Core,
        spawn: IVec3,
    ) -> Result<Vec<[i32; 3]>, String> {
        let loadouts = self.resolve()?;
        let mut cells = Vec::new();
        'search: for radius in 3i32..=10 {
            for z in -radius..=radius {
                for x in -radius..=radius {
                    if x.abs() != radius && z.abs() != radius {
                        continue;
                    }
                    let p = spawn + IVec3::new(x, 0, z);
                    core.world.ensure(crate::terrain::key(p));
                    for dy in (-4..=4).rev() {
                        let p = p + IVec3::Y * dy;
                        if !(1..254).contains(&p.y)
                            || core.world.get(p) != 0
                            || core.world.get(p + IVec3::Y) != 0
                        {
                            continue;
                        }
                        let ground = core.world.get(p - IVec3::Y);
                        if !core.world.collidable[ground as usize]
                            || matches!(ground, 12..=15 | 225 | 256 | 263)
                        {
                            continue;
                        }
                        // Leave a one-block gap: oblique clicks on a chest must
                        // not hit its neighbor before reaching the intended lid.
                        if cells
                            .iter()
                            .any(|old: &IVec3| (old.x - p.x).abs() < 2 && (old.z - p.z).abs() < 2)
                        {
                            continue;
                        }
                        cells.push(p);
                        break;
                    }
                    if cells.len() == loadouts.len() {
                        break 'search;
                    }
                }
            }
        }
        if cells.len() != loadouts.len() {
            return Err("No clear ground near spawn for starter chests".into());
        }
        for (cell, items) in cells.iter().copied().zip(loadouts) {
            core.edit(cell, 45);
            let mut chest = core.add_chest(cell)?;
            for (slot, (value, count)) in items.into_iter().enumerate() {
                if !chest.add(slot, value, count) {
                    return Err("Starter chest slot capacity mismatch".into());
                }
            }
        }
        Ok(cells.into_iter().map(|p| p.to_array()).collect())
    }
}
