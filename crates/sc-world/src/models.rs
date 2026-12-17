//! Entity model profiles loaded from the original database XML.
use bevy::prelude::Resource;
use std::{collections::BTreeMap, sync::Arc};

pub struct Shapeshift {
    pub probability: f32,
    pub day: String,
    pub night: String,
}

pub struct HumanModel {
    pub walk_legs_angle: f32,
    pub walk_animation_speed: f32,
    pub walk_bob_height: f32,
}

#[derive(Resource, Clone)]
pub struct Profiles {
    pub quadrupeds: Arc<crate::quadruped::Data>,
    pub flightless: Arc<crate::flightless::Data>,
    pub birds: Arc<crate::bird_profile::Profiles>,
    pub fish: Arc<crate::fish_profile::Profiles>,
    pub humans: Arc<BTreeMap<String, HumanModel>>,
    pub shapeshifters: Arc<BTreeMap<String, Shapeshift>>,
}

impl Profiles {
    pub fn load() -> Result<Self, String> {
        static DATA: std::sync::OnceLock<Result<Profiles, String>> = std::sync::OnceLock::new();
        DATA.get_or_init(|| Self::from_database(crate::body_profile::original_database()?))
            .clone()
    }

    pub fn from_database(doc: &roxmltree::Document<'_>) -> Result<Self, String> {
        let by = crate::body_profile::guid_index(doc);
        let mut humans = BTreeMap::new();
        let mut shapeshifters = BTreeMap::new();
        for entity in doc
            .descendants()
            .filter(|n| n.has_tag_name("EntityTemplate"))
        {
            let name = entity.attribute("Name").ok_or("Unnamed entity template")?;
            let human = crate::body_profile::component(entity, "HumanModel", &by, 0)?;
            if !human.is_empty() {
                let number = |key| crate::bird_profile::number(&human, key);
                humans.insert(
                    name.to_owned(),
                    HumanModel {
                        walk_legs_angle: number("WalkLegsAngle")?,
                        walk_animation_speed: number("WalkAnimationSpeed")?,
                        walk_bob_height: number("WalkBobHeight")?,
                    },
                );
            }
            let mut values = crate::body_profile::component(entity, "Shapeshifter", &by, 0)?;
            if values.is_empty() {
                continue;
            }
            let probability = crate::bird_profile::number(&values, "Probability")?;
            if probability > 1. {
                return Err(format!("Invalid {name}.Probability"));
            }
            let mut take = |key: &str| {
                values
                    .remove(key)
                    .ok_or_else(|| format!("Missing {name}.{key}"))
            };
            shapeshifters.insert(
                name.to_owned(),
                Shapeshift {
                    probability,
                    day: take("DayEntityTemplateName")?,
                    night: take("NightEntityTemplateName")?,
                },
            );
        }
        Ok(Self {
            humans: Arc::new(humans),
            shapeshifters: Arc::new(shapeshifters),
            quadrupeds: Arc::new(crate::quadruped::data().clone()),
            flightless: Arc::new(crate::flightless::data().clone()),
            birds: Arc::new(crate::bird_profile::from_database(
                doc,
                include_str!("../../../data/bird_bones24.json"),
            )?),
            fish: Arc::new(crate::fish_profile::from_database(doc)?),
        })
    }
}
