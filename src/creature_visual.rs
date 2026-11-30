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

pub fn profiles() -> &'static BTreeMap<String, Profile> {
    static DATA: OnceLock<BTreeMap<String, Profile>> = OnceLock::new();
    DATA.get_or_init(|| {
        let doc =
            roxmltree::Document::parse(include_str!("../assets/imported/Database.xml")).unwrap();
        let by: HashMap<_, _> = doc
            .descendants()
            .filter_map(|n| n.attribute("Guid").map(|id| (id, n)))
            .collect();
        doc.descendants()
            .filter(|n| n.has_tag_name("EntityTemplate"))
            .filter_map(|entity| {
                for component in [
                    "FourLeggedModel",
                    "FishModel",
                    "BirdModel",
                    "FlightlessBirdModel",
                    "HumanModel",
                ] {
                    let values = crate::body_profile::component(entity, component, &by, 0)
                        .expect("Original model inheritance");
                    if let Some(model) = values.get("ModelName").filter(|name| !name.is_empty()) {
                        return Some((
                            entity.attribute("Name").unwrap().to_owned(),
                            Profile {
                                model: model
                                    .strip_prefix("Models/")
                                    .expect("Original model directory")
                                    .to_owned(),
                                texture: values
                                    .get("TextureOverride")
                                    .filter(|s| !s.is_empty())
                                    .cloned(),
                            },
                        ));
                    }
                }
                None
            })
            .collect()
    })
}

pub fn model(template: &str) -> &str {
    profiles()
        .get(template)
        .map(|p| p.model.as_str())
        // Retain the explicit legacy identities used by early saves.
        .or_else(|| {
            crate::quadruped::data()
                .profiles
                .get(template)
                .map(|p| p.model.as_str())
        })
        .unwrap_or(template)
}
pub fn texture(template: &str) -> Option<&'static str> {
    profiles()
        .get(template)
        .and_then(|p| p.texture.as_deref())
        .or_else(|| {
            crate::creature_chase::profiles()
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
        assert!(
            !profiles().contains_key("Creature"),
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
        for egg in &crate::eggs::data().types {
            let name = &egg.template;
            assert!(
                profiles().contains_key(name),
                "Missing original model: {name}"
            );
        }
        for (name, p) in &crate::quadruped::data().profiles {
            assert_eq!(model(name), p.model, "Legacy/model regression: {name}");
        }
    }
    #[test]
    #[ignore = "requires the imported original models and textures"]
    fn registered_creature_visual_references_resolve_real_imported_assets() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/imported");
        for egg in &crate::eggs::data().types {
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
