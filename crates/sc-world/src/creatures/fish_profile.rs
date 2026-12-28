//! Validated fish model and locomotion properties.
use crate::body_profile::{EntityDatabase, number, size};
use super::fish_model::Profile;
use std::collections::BTreeMap;
pub type Profiles = BTreeMap<String, Profile>;
pub fn from_xml(xml: &str) -> Result<Profiles, String> {
    let doc = roxmltree::Document::parse(xml)
        .map_err(|error| format!("Invalid fish model database: {error}"))?;
    from_database(&EntityDatabase::new(&doc))
}

pub(crate) fn from_database(db: &EntityDatabase<'_, '_>) -> Result<Profiles, String> {
    let mut result = BTreeMap::new();
    for entity in db.entities() {
        let model = db.component(entity, "FishModel")?;
        let Some(path) = model.get("ModelName").filter(|name| !name.is_empty()) else {
            continue;
        };
        let motion = db.component(entity, "Locomotion")?;
        let body = db.component(entity, "Body")?;
        let profile = Profile {
            model: path
                .strip_prefix("Models/")
                .ok_or("Fish model path must start with Models/")?
                .to_owned(),
            vertical: model
                .get("HasVerticalTail")
                .ok_or("Fish HasVerticalTail is missing")?
                .eq_ignore_ascii_case("true"),
            swim_speed: number(&model, "SwimAnimationSpeed")?,
            turn_speed: number(&motion, "TurnSpeed")?,
            size: size(&body)?,
        };
        result.insert(
            entity
                .attribute("Name")
                .ok_or("Fish entity name is missing")?
                .to_owned(),
            profile,
        );
    }
    Ok(result)
}
