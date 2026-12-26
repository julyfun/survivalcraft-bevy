//! Client asset references from the world's creature definitions.
use sc_world::catalog::Catalog;

pub fn model<'a>(catalog: &'a Catalog, template: &'a str) -> &'a str {
    catalog.creatures.visual_model(template)
}

pub fn texture<'a>(catalog: &'a Catalog, template: &str) -> Option<&'a str> {
    catalog.creatures.visual_texture(template)
}

pub fn model_glb_path(catalog: &Catalog, template: &str) -> String {
    match model(catalog, template).split_once(':') {
        Some((ns, rel)) => format!("mods/{ns}/Models/{rel}.glb"),
        None => format!("imported/Models/{}.glb", model(catalog, template)),
    }
}

pub fn model_asset_path(catalog: &Catalog, template: &str) -> String {
    format!("{}#Scene0", model_glb_path(catalog, template))
}

pub fn scale(catalog: &Catalog, template: &str) -> f32 {
    catalog.creatures.visual_scale(template)
}

pub fn yaw_offset(catalog: &Catalog, template: &str) -> f32 {
    catalog.creatures.visual_yaw_offset(template)
}

pub fn animations(catalog: &Catalog, template: &str) -> Option<sc_world::creatures::GltfAnimations> {
    catalog.creatures.visual_animations(template)
}

pub fn texture_asset_path(catalog: &Catalog, template: &str) -> Option<String> {
    texture(catalog, template).map(|path| match path.split_once(':') {
        Some((ns, rel)) => format!("mods/{ns}/{rel}.png"),
        None => format!("imported/{path}.png"),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn inherited_creature_models_share_geometry_and_keep_species_skins() {
        let defs = sc_world::creatures::test_defs().unwrap();
        assert!(
            !defs.visual.contains_key("Creature"),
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
            assert_eq!(defs.visual_model(name), expected, "{name}");
            assert_eq!(
                defs.visual_texture(name),
                Some(format!("Textures/Creatures/{name}").as_str())
            );
        }
        for egg in &defs.egg_types {
            let name = &egg.template;
            assert!(
                defs.visual.contains_key(name),
                "Missing original model: {name}"
            );
        }
        for (name, p) in &defs.quadrupeds {
            assert_eq!(
                defs.visual_model(name),
                p.model,
                "Legacy/model regression: {name}"
            );
        }
    }
    #[test]
    #[ignore = "requires the imported original models and textures"]
    fn registered_creature_visual_references_resolve_real_imported_assets() {
        let defs = sc_world::creatures::test_defs().unwrap();
        let root = std::path::Path::new(env!("SC_WORKSPACE_ROOT")).join("assets/imported");
        for egg in &defs.egg_types {
            let name = &egg.template;
            let path = root.join(format!("Models/{}.glb", defs.visual_model(name)));
            let bytes =
                std::fs::read(&path).unwrap_or_else(|e| panic!("{name}: {}: {e}", path.display()));
            assert_eq!(&bytes[..4], b"glTF", "{name}");
            let size = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
            let doc: serde_json::Value = serde_json::from_slice(&bytes[20..20 + size]).unwrap();
            assert!(!doc["meshes"].as_array().unwrap().is_empty(), "{name}");
            if let Some(texture) = defs.visual_texture(name) {
                assert!(
                    root.join(format!("{texture}.png")).is_file(),
                    "{name}: {texture}"
                );
            }
        }
    }
}
