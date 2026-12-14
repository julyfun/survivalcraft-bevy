//! Client asset references from the original component inheritance tree.
use std::{
    collections::{BTreeMap, HashMap},
    sync::OnceLock,
};

#[derive(Debug)]
pub struct Profile {
    pub model: String,
    pub texture: Option<String>,
}

pub fn profiles() -> Result<&'static BTreeMap<String, Profile>, String> {
    static DATA: OnceLock<Result<BTreeMap<String, Profile>, String>> = OnceLock::new();
    DATA.get_or_init(|| {
        let doc = sc_world::body_profile::original_database()?;
        let by: HashMap<_, _> = doc
            .descendants()
            .filter_map(|n| n.attribute("Guid").map(|id| (id, n)))
            .collect();
        let mut profiles = BTreeMap::new();
        for entity in doc
            .descendants()
            .filter(|n| n.has_tag_name("EntityTemplate"))
        {
            for component in [
                "FourLeggedModel",
                "FishModel",
                "BirdModel",
                "FlightlessBirdModel",
                "HumanModel",
                "SimpleModel",
            ] {
                let values = sc_world::body_profile::component(entity, component, &by, 0)?;
                let Some(model) = values.get("ModelName").filter(|name| !name.is_empty()) else {
                    continue;
                };
                let name = entity.attribute("Name").ok_or("Unnamed visual entity")?;
                let model = model
                    .strip_prefix("Models/")
                    .ok_or_else(|| format!("Invalid model path for {name}: {model}"))?;
                profiles.insert(
                    name.to_owned(),
                    Profile {
                        model: model.to_owned(),
                        texture: values
                            .get("TextureOverride")
                            .filter(|s| !s.is_empty())
                            .cloned(),
                    },
                );
                break;
            }
        }
        Ok(profiles)
    })
    .as_ref()
    .map_err(Clone::clone)
}

pub fn model(template: &str) -> &str {
    profiles()
        .ok()
        .and_then(|p| p.get(template))
        .map(|p| p.model.as_str())
        // Retain the explicit legacy identities used by early saves.
        .or_else(|| {
            sc_world::quadruped::data()
                .profiles
                .get(template)
                .map(|p| p.model.as_str())
        })
        .unwrap_or(template)
}
pub fn texture(template: &str) -> Option<&'static str> {
    profiles()
        .ok()
        .and_then(|p| p.get(template))
        .and_then(|p| p.texture.as_deref())
        .or_else(|| {
            sc_world::creature_chase::profiles()
                .get(template)
                .map(|p| p.texture.as_str())
                .filter(|s| !s.is_empty())
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inherited_creature_models_share_geometry_and_keep_species_skins() {
        let profiles = profiles().unwrap();
        assert!(
            !profiles.contains_key("Creature"),
            "Abstract templates have no visual model"
        );
        for (name, expected) in [
            ("Bass_Sea", "Bass"),
            ("Bass_Freshwater", "Bass"),
            ("Ray_Brown", "Ray"),
            ("Ray_Yellow", "Ray"),
            ("Seagull", "Seagull"),
            ("Cow_Brown", "Cow"),
        ] {
            assert_eq!(model(name), expected, "{name}");
            assert_eq!(
                texture(name),
                Some(format!("Textures/Creatures/{name}").as_str())
            );
        }
        for egg in &sc_world::eggs::data().types {
            let name = &egg.template;
            assert!(
                profiles.contains_key(name),
                "Missing original model: {name}"
            );
        }
        for (name, p) in &sc_world::quadruped::data().profiles {
            assert_eq!(model(name), p.model, "Legacy/model regression: {name}");
        }
    }
    #[test]
    #[ignore = "requires the imported original models and textures"]
    fn registered_creature_visual_references_resolve_real_imported_assets() {
        let root = std::path::Path::new(env!("SC_WORKSPACE_ROOT")).join("assets/imported");
        for egg in &sc_world::eggs::data().types {
            let name = &egg.template;
            let path = root.join(format!("Models/{}.glb", model(name)));
            let bytes =
                std::fs::read(&path).unwrap_or_else(|e| panic!("{name}: {}: {e}", path.display()));
            assert_eq!(&bytes[..4], b"glTF", "{name}");
            let size = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
            let doc: serde_json::Value = serde_json::from_slice(&bytes[20..20 + size]).unwrap();
            assert!(!doc["meshes"].as_array().unwrap().is_empty(), "{name}");
            if let Some(texture) = texture(name) {
                assert!(
                    root.join(format!("{texture}.png")).is_file(),
                    "{name}: {texture}"
                );
            }
        }
    }
}
