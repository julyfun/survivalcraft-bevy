use bevy::prelude::*;
use std::{collections::HashMap, path::Path, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InHand {
    pub scale: f32,
    pub offset: [f32; 3],
    pub rotation: [f32; 3],
}

#[derive(Clone)]
pub struct Block {
    pub name: String,
    pub drop_id: u16,
    pub crafting: String,
    pub tile: u8,
    pub collidable: bool,
    pub friction: f32,
    pub no_smooth_rise: bool,
    pub fluid_blocker: bool,
    pub drop_count: f32,
    pub experience_count: f32,
    pub required_tool: u32,
    pub tool_level: u32,
    pub ray_flags: u8,
    pub placeable: bool,
    pub dig: usize,
    pub resilience: f32,
    pub power: [f32; 3],
    pub in_hand: InHand,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Recipe {
    /// Stable manager entry; ad-hoc recipes are new objects on every lookup.
    pub identity: Option<usize>,
    pub pattern: Vec<Vec<String>>,
    pub result: u32,
    pub count: u32,
    pub message: Option<String>,
    pub remains: Option<(u32, u32)>,
    pub heat: f32,
    pub level: f32,
}
#[derive(Resource, Clone)]
pub struct Catalog {
    pub blocks: HashMap<u16, Block>,
    pub recipes: Vec<Recipe>,
    pub bodies: std::collections::BTreeMap<String, crate::body_profile::BodyProfile>,
    pub database: Option<Arc<DatabaseProfiles>>,
}

pub struct DatabaseProfiles {
    pub riding: crate::riding::Profiles,
    pub health: crate::health::Profiles,
    pub look_speed: crate::body_profile::PlayerLookSpeed,
    pub ignition: crate::on_fire::Profiles,
    pub models: crate::models::Profiles,
}

impl DatabaseProfiles {
    fn load(xml: &str) -> Result<Self, String> {
        let doc = roxmltree::Document::parse(xml)
            .map_err(|error| format!("Invalid original entity database: {error}"))?;
        Ok(Self {
            riding: crate::riding::Profiles::from_database(&doc)?,
            health: crate::health::Profiles::from_database(&doc)?,
            look_speed: crate::body_profile::PlayerLookSpeed::from_database(&doc)?,
            ignition: crate::on_fire::Profiles::from_database(&doc)?,
            models: crate::models::Profiles::from_database(&doc)?,
        })
    }

    fn reference() -> Result<&'static Self, String> {
        static PROFILES: std::sync::OnceLock<Result<DatabaseProfiles, String>> =
            std::sync::OnceLock::new();
        PROFILES
            .get_or_init(|| Self::load(crate::body_profile::reference_xml()?))
            .as_ref()
            .map_err(String::clone)
    }
}

pub(crate) fn parse_vec3(value: &str, key: &str, class: &str) -> Result<[f32; 3], String> {
    let mut parts = value.split(',').map(str::trim);
    let (Some(x), Some(y), Some(z), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(format!("Invalid {key} for {class}: {value}"));
    };
    let parse = |s: &str| {
        s.parse::<f32>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("Invalid {key} for {class}: {value}"))
    };
    Ok([parse(x)?, parse(y)?, parse(z)?])
}

fn block_classes() -> Result<HashMap<&'static str, u16>, String> {
    include_str!("../../../data/block_ids.txt")
        .lines()
        .map(|row| {
            let (id, class) = row.split_once(' ').ok_or("Invalid block index row")?;
            let id = id
                .parse::<u16>()
                .map_err(|error| format!("Invalid block index: {error}"))?;
            Ok((class, id))
        })
        .collect()
}

impl Catalog {
    pub fn database_profiles(&self) -> Result<&DatabaseProfiles, String> {
        if self.database.is_none() {
            return DatabaseProfiles::reference();
        }
        self.database
            .as_deref()
            .ok_or_else(|| "Missing entity database profiles".into())
    }

    pub fn icon_tint(&self, value: u32) -> Color {
        crate::creative::catalog()
            .entries
            .iter()
            .find(|e| e.value == value)
            .map_or(Color::WHITE, |e| {
                Color::srgba_u8(e.tint[0], e.tint[1], e.tint[2], e.tint[3])
            })
    }
    pub fn icon_slot(&self, value: u32) -> u32 {
        crate::creative::catalog()
            .entries
            .iter()
            .find(|e| e.value == value)
            .map_or_else(
                || {
                    self.blocks
                        .get(&((value & 1023) as u16))
                        .map_or(0, |b| u32::from(b.tile))
                },
                |e| e.texture_slot,
            )
    }
    pub fn load(assets: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let blocks = sc_core::asset_files::read_text(&assets.join("imported/BlocksData.txt"))?;
        let database = sc_core::asset_files::read_text(&assets.join("imported/Database.xml"))?;
        Self::from_text(&blocks, &database)
    }

    pub fn from_text(
        data: &str,
        database: &str,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        crate::block_properties::validate_metadata()?;
        crate::clothing::validate_metadata()?;
        crate::food::validate_metadata()?;
        crate::shapes::validate_metadata()?;
        crate::thermometer::validate_metadata()?;
        sc_core::torch::validate_metadata()?;
        let mining = crate::miner::Profiles::load()?;
        let classes = block_classes()?;
        let mut lines = data.lines();
        let names: Vec<_> = lines.next().ok_or("Empty BlocksData")?.split(';').collect();
        let mut blocks = HashMap::new();
        for row in lines {
            let cols: Vec<_> = row.split(';').collect();
            let get = |key: &str| {
                names
                    .iter()
                    .position(|&n| n == key)
                    .and_then(|i| cols.get(i))
                    .copied()
                    .unwrap_or("")
            };
            let class = get("Class Name");
            let Some(&id) = classes.get(class) else {
                continue;
            };
            blocks.insert(
                id,
                Block {
                    name: get("DefaultDisplayName").into(),
                    drop_id: get("DefaultDropContent")
                        .parse()
                        .ok()
                        .or_else(|| {
                            classes
                                .get(get("DefaultDropContent").trim_start_matches('#'))
                                .copied()
                        })
                        .unwrap_or(if get("DefaultDropContent") == "#" {
                            id
                        } else {
                            0
                        }),
                    crafting: get("CraftingId").into(),
                    tile: get("DefaultTextureSlot").parse().unwrap_or(0),
                    collidable: get("IsCollidable") != "FALSE",
                    friction: get("FrictionFactor").parse().unwrap_or(1.),
                    no_smooth_rise: get("NoSmoothRise") == "TRUE",
                    fluid_blocker: get("IsFluidBlocker") != "FALSE",
                    drop_count: get("DefaultDropCount").parse().unwrap_or(1.),
                    experience_count: get("DefaultExperienceCount").parse().unwrap_or(0.),
                    required_tool: get("RequiredToolLevel").parse().unwrap_or(0),
                    tool_level: get("ToolLevel").parse().unwrap_or(0),
                    ray_flags: u8::from(get("IsDiggingTransparent") != "TRUE")
                        | (u8::from(
                            get("IsPlacementTransparent") != "TRUE"
                                || get("DefaultIsInteractive") == "TRUE",
                        ) << 1)
                        | (u8::from(get("IsGatherable") == "TRUE") << 2),
                    placeable: get("IsPlaceable") != "FALSE",
                    dig: mining.all().get(&id).map_or_else(
                        || match get("DigMethod") {
                            "Shovel" => 0,
                            "Quarry" => 1,
                            "Hack" => 2,
                            _ => 3,
                        },
                        |p| p.method.checked_sub(1).map_or(3, usize::from),
                    ),
                    resilience: mining.all().get(&id).map_or_else(
                        || get("DigResilience").parse().unwrap_or(1.),
                        |p| p.resilience.unwrap_or(f32::INFINITY),
                    ),
                    power: mining.all().get(&id).map_or_else(
                        || {
                            ["ShovelPower", "QuarryPower", "HackPower"]
                                .map(|key| get(key).parse().unwrap_or(1.))
                        },
                        |p| p.power,
                    ),
                    in_hand: InHand {
                        scale: get("InHandScale")
                            .trim()
                            .parse::<f32>()
                            .ok()
                            .filter(|v| v.is_finite())
                            .ok_or_else(|| format!("Invalid InHandScale for {class}"))?,
                        offset: parse_vec3(get("InHandOffset"), "InHandOffset", class)?,
                        rotation: parse_vec3(get("InHandRotation"), "InHandRotation", class)?,
                    },
                },
            );
        }
        #[derive(serde::Deserialize)]
        struct OriginalRecipe {
            ingredients: Vec<Option<String>>,
            result: u32,
            count: u32,
            remains: u32,
            remains_count: u32,
            heat: f32,
            level: f32,
            message: Option<String>,
        }
        #[derive(serde::Deserialize)]
        struct OriginalRecipes {
            recipes: Vec<OriginalRecipe>,
        }
        let original: OriginalRecipes =
            serde_json::from_str(include_str!("../../../data/crafting-recipes24.json"))?;
        let recipes = original
            .recipes
            .into_iter()
            .enumerate()
            .map(|(identity, r)| Recipe {
                identity: Some(identity),
                pattern: r
                    .ingredients
                    .chunks(3)
                    .map(|row| row.iter().map(|s| s.clone().unwrap_or_default()).collect())
                    .collect(),
                result: r.result,
                count: r.count,
                remains: (r.remains != 0).then_some((r.remains, r.remains_count)),
                heat: r.heat,
                level: r.level,
                message: r.message,
            })
            .collect();
        let bodies = crate::body_profile::load(database)?;
        let database_profiles = DatabaseProfiles::load(database)?;
        crate::body_profile::register_reference_xml(database);
        Ok(Self {
            blocks,
            recipes,
            bodies,
            database: Some(Arc::new(database_profiles)),
        })
    }
    pub fn name(&self, value: u32) -> &str {
        if let Some(e) = crate::creative::catalog()
            .entries
            .iter()
            .find(|e| e.value == value)
        {
            return &e.name;
        }
        self.blocks
            .get(&((value & 1023) as u16))
            .map_or("Unknown", |b| &b.name)
    }
    pub fn matching_recipe(
        &self,
        grid: &[Option<u32>; 9],
        heat: f32,
        level: f32,
    ) -> Option<Recipe> {
        if let Some(recipe) = crate::furnace::dye_recipe(self, grid, heat) {
            return Some(recipe);
        }
        let xs: Vec<_> = (0..9).filter(|&i| grid[i].is_some()).collect();
        let minx = xs.iter().map(|i| i % 3).min()?;
        let miny = xs[0] / 3;
        let recipe = self.recipes.iter().find(|r| {
            let mut used = Vec::new();
            for (y, row) in r.pattern.iter().enumerate() {
                for (x, ingredient) in row.iter().enumerate() {
                    if !ingredient.is_empty() {
                        used.push((x, y, ingredient));
                    }
                }
            }
            if used.len() != xs.len() {
                return false;
            }
            let Some(((min, max), top)) = used
                .iter()
                .map(|(x, _, _)| *x)
                .min()
                .zip(used.iter().map(|(x, _, _)| *x).max())
                .zip(used.iter().map(|(_, y, _)| *y).min())
            else {
                return false;
            };
            [false, true].into_iter().any(|flip| {
                used.iter().all(|(x, y, s)| {
                    let col = minx + if flip { max - x } else { x - min };
                    let row = miny + y - top;
                    if col >= 3 || row >= 3 {
                        return false;
                    }
                    let Some(value) = grid[row * 3 + col] else {
                        return false;
                    };
                    let (id, data) = s
                        .split_once(':')
                        .map_or((s.as_str(), None), |(a, b)| (a, b.parse::<u32>().ok()));
                    self.blocks
                        .get(&((value & 1023) as u16))
                        .is_some_and(|b| b.crafting == id)
                        && data.is_none_or(|d| d == value >> 14)
                })
            })
        })?;
        if heat < recipe.heat {
            return Some(Recipe {
                message: Some(
                    if heat > 0. {
                        "Need more heat to smelt this item, use better fuel"
                    } else {
                        "Use a furnace to smelt this item"
                    }
                    .into(),
                ),
                ..Recipe::default()
            });
        }
        if level < recipe.level {
            return Some(Recipe {
                message: Some(format!(
                    "You must be level {} to {} this item",
                    recipe.level,
                    if recipe.heat > 0. { "smelt" } else { "craft" }
                )),
                ..Recipe::default()
            });
        }
        Some(recipe.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_in_hand_transforms_from_blocks_data() {
        let catalog = Catalog::load(&sc_core::test_fixtures::workspace_path("assets")).unwrap();
        assert_eq!(
            catalog.blocks[&2].in_hand,
            InHand {
                scale: 0.3,
                offset: [0., 0.12, 0.],
                rotation: [0., 0., 45.],
            }
        );
        assert_eq!(
            catalog.blocks[&80].in_hand,
            InHand {
                scale: 0.4,
                offset: [0., 0.2, 0.],
                rotation: [0., 0., 0.],
            }
        );
        assert_eq!(
            catalog.blocks[&212].in_hand,
            InHand {
                scale: 0.4,
                offset: [0., 0.05, 0.],
                rotation: [90., 0., 0.],
            }
        );
        assert_eq!(
            catalog.blocks[&90].in_hand,
            InHand {
                scale: 0.35,
                offset: [0., 0.05, -0.15],
                rotation: [60., 0., 0.],
            }
        );
    }
}
