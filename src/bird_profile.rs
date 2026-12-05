//! Validated immutable inherited BirdModel properties, cached across worlds.
use crate::bird_model::Profile;
use std::collections::{BTreeMap, HashMap};
#[cfg(any(test, feature = "client"))]
use std::sync::{Arc, OnceLock};
pub type Profiles = BTreeMap<String, Profile>;
#[cfg(any(test, feature = "client"))]
pub fn profiles() -> Result<Arc<Profiles>, String> {
    static DATA: OnceLock<Result<Arc<Profiles>, String>> = OnceLock::new();
    DATA.get_or_init(|| {
        from_xml(
            include_str!("../assets/imported/Database.xml"),
            include_str!("data/bird_bones24.json"),
        )
        .map(Arc::new)
    })
    .clone()
}
#[cfg(any(test, feature = "client"))]
pub(crate) fn from_xml(xml: &str, bones: &str) -> Result<Profiles, String> {
    let doc = roxmltree::Document::parse(xml)
        .map_err(|error| format!("Invalid bird model database: {error}"))?;
    from_database(&doc, bones)
}

pub(crate) fn from_database(
    doc: &roxmltree::Document<'_>,
    bones: &str,
) -> Result<Profiles, String> {
    let wings: BTreeMap<String, bool> = serde_json::from_str(bones)
        .map_err(|error| format!("Invalid bird bone catalog: {error}"))?;
    let by: HashMap<_, _> = doc
        .descendants()
        .filter_map(|node| node.attribute("Guid").map(|id| (id, node)))
        .collect();
    let mut result = BTreeMap::new();
    for entity in doc
        .descendants()
        .filter(|node| node.has_tag_name("EntityTemplate"))
    {
        let model = crate::body_profile::component(entity, "BirdModel", &by, 0)?;
        let Some(path) = model.get("ModelName").filter(|name| !name.is_empty()) else {
            continue;
        };
        let name = path
            .strip_prefix("Models/")
            .ok_or("Bird model path must start with Models/")?
            .to_owned();
        let motion = crate::body_profile::component(entity, "Locomotion", &by, 0)?;
        let body = crate::body_profile::component(entity, "Body", &by, 0)?;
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
pub(crate) fn number(values: &BTreeMap<String, String>, key: &str) -> Result<f32, String> {
    let value = values
        .get(key)
        .ok_or_else(|| format!("Model property {key} is missing"))?
        .parse::<f32>()
        .map_err(|error| format!("Invalid model property {key}: {error}"))?;
    if !value.is_finite() || value < 0. {
        return Err(format!(
            "Model property {key} must be finite and nonnegative"
        ));
    }
    Ok(value)
}
pub(crate) fn size(values: &BTreeMap<String, String>) -> Result<[f32; 3], String> {
    let values = values
        .get("BoxSize")
        .ok_or("Model BoxSize is missing")?
        .split(',')
        .map(|value| {
            value
                .trim()
                .parse::<f32>()
                .map_err(|error| format!("Invalid model BoxSize: {error}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let size: [f32; 3] = values
        .try_into()
        .map_err(|_| "Model BoxSize must have three dimensions")?;
    if size.iter().any(|value| !value.is_finite() || *value <= 0.) {
        return Err("Model BoxSize dimensions must be finite and positive".into());
    }
    Ok(size)
}
