//! Validated immutable inherited bird model properties.
use crate::bird_model::Profile;
use crate::body_profile::{EntityDatabase, number, size};
use std::collections::BTreeMap;
pub type Profiles = BTreeMap<String, Profile>;
pub fn from_xml(xml: &str, bones: &str) -> Result<Profiles, String> {
    let doc = roxmltree::Document::parse(xml)
        .map_err(|error| format!("Invalid bird model database: {error}"))?;
    from_database(&EntityDatabase::new(&doc), bones)
}

pub(crate) fn from_database(db: &EntityDatabase<'_, '_>, bones: &str) -> Result<Profiles, String> {
    let wings: BTreeMap<String, bool> = serde_json::from_str(bones)
        .map_err(|error| format!("Invalid bird bone catalog: {error}"))?;
    let mut result = BTreeMap::new();
    for entity in db.entities() {
        let model = db.component(entity, "BirdModel")?;
        let Some(path) = model.get("ModelName").filter(|name| !name.is_empty()) else {
            continue;
        };
        let name = path
            .strip_prefix("Models/")
            .ok_or("Bird model path must start with Models/")?
            .to_owned();
        let motion = db.component(entity, "Locomotion")?;
        let body = db.component(entity, "Body")?;
        let profile = Profile {
            wings: *wings
                .get(&name)
                .ok_or_else(|| format!("Missing bird bone metadata for {name}"))?,
            model: name,
            fly: number(&model, "FlyAnimationSpeed")?,
            walk: number(&model, "WalkAnimationSpeed")?,
            peck: number(&model, "PeckAnimationSpeed")?,
            bob: number(&model, "WalkBobHeight")?,
            fly_speed: number(&motion, "FlySpeed")?,
            size: size(&body)?,
        };
        result.insert(
            entity
                .attribute("Name")
                .ok_or("Bird entity name is missing")?
                .to_owned(),
            profile,
        );
    }
    Ok(result)
}
