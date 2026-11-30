//! Original inherited BirdModel properties plus headless model-bone metadata.
use crate::bird_model::Profile;
use std::{
    collections::{BTreeMap, HashMap},
    sync::OnceLock,
};
pub fn profiles() -> &'static BTreeMap<String, Profile> {
    static DATA: OnceLock<BTreeMap<String, Profile>> = OnceLock::new();
    DATA.get_or_init(|| {
        let wings: BTreeMap<String, bool> =
            serde_json::from_str(include_str!("data/bird_bones24.json")).unwrap();
        let doc =
            roxmltree::Document::parse(include_str!("../assets/imported/Database.xml")).unwrap();
        let by: HashMap<_, _> = doc
            .descendants()
            .filter_map(|n| n.attribute("Guid").map(|id| (id, n)))
            .collect();
        doc.descendants()
            .filter(|n| n.has_tag_name("EntityTemplate"))
            .filter_map(|entity| {
                let model = crate::body_profile::component(entity, "BirdModel", &by, 0)
                    .expect("Bird model inheritance");
                let name = model
                    .get("ModelName")
                    .filter(|name| !name.is_empty())?
                    .strip_prefix("Models/")
                    .unwrap()
                    .to_owned();
                let motion = crate::body_profile::component(entity, "Locomotion", &by, 0).unwrap();
                let body = crate::body_profile::component(entity, "Body", &by, 0).unwrap();
                let size: Vec<f32> = body["BoxSize"]
                    .split(',')
                    .map(|v| v.trim().parse().unwrap())
                    .collect();
                Some((
                    entity.attribute("Name").unwrap().to_owned(),
                    Profile {
                        wings: wings[&name],
                        model: name,
                        fly: model["FlyAnimationSpeed"].parse().unwrap(),
                        walk: model["WalkAnimationSpeed"].parse().unwrap(),
                        peck: model["PeckAnimationSpeed"].parse().unwrap(),
                        bob: model["WalkBobHeight"].parse().unwrap(),
                        fly_speed: motion["FlySpeed"].parse().unwrap(),
                        size: size.try_into().unwrap(),
                    },
                ))
            })
            .collect()
    })
}
