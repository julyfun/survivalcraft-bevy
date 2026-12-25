//! Entity model profile structs loaded from the database XML.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shapeshift {
    pub probability: f32,
    pub day: String,
    pub night: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HumanModel {
    pub walk_legs_angle: f32,
    pub walk_animation_speed: f32,
    pub walk_bob_height: f32,
}

pub(crate) type ParsedModels = (BTreeMap<String, HumanModel>, BTreeMap<String, Shapeshift>);

pub(crate) fn from_database(doc: &roxmltree::Document<'_>) -> Result<ParsedModels, String> {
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
    Ok((humans, shapeshifters))
}
