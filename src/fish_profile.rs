//! Validated FishModel and Locomotion inheritance, cached across worlds.
use crate::fish_model::Profile;
use std::collections::{BTreeMap, HashMap};
#[cfg(any(test, feature = "client"))]
use std::sync::{Arc, OnceLock};
pub type Profiles = BTreeMap<String, Profile>;
#[cfg(any(test, feature = "client"))]
pub fn profiles() -> Result<Arc<Profiles>, String> {
    static DATA: OnceLock<Result<Arc<Profiles>, String>> = OnceLock::new();
    DATA.get_or_init(|| from_xml(include_str!("../assets/imported/Database.xml")).map(Arc::new))
        .clone()
}
#[cfg(any(test, feature = "client"))]
pub(crate) fn from_xml(xml: &str) -> Result<Profiles, String> {
    let doc = roxmltree::Document::parse(xml)
        .map_err(|error| format!("Invalid fish model database: {error}"))?;
    from_database(&doc)
}

pub(crate) fn from_database(doc: &roxmltree::Document<'_>) -> Result<Profiles, String> {
    let by: HashMap<_, _> = doc
        .descendants()
        .filter_map(|node| node.attribute("Guid").map(|id| (id, node)))
        .collect();
    let mut result = BTreeMap::new();
    for entity in doc
        .descendants()
        .filter(|node| node.has_tag_name("EntityTemplate"))
    {
        let model = crate::body_profile::component(entity, "FishModel", &by, 0)?;
        let Some(path) = model.get("ModelName").filter(|name| !name.is_empty()) else {
            continue;
        };
        let motion = crate::body_profile::component(entity, "Locomotion", &by, 0)?;
        let body = crate::body_profile::component(entity, "Body", &by, 0)?;
        let profile = Profile {
            model: path
                .strip_prefix("Models/")
                .ok_or("Fish model path must start with Models/")?
                .to_owned(),
            vertical: model
                .get("HasVerticalTail")
                .ok_or("Fish HasVerticalTail is missing")?
                .eq_ignore_ascii_case("true"),
            swim_speed: crate::bird_profile::number(&model, "SwimAnimationSpeed")?,
            turn_speed: crate::bird_profile::number(&motion, "TurnSpeed")?,
            size: crate::bird_profile::size(&body)?,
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
