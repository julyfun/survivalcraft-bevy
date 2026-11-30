//! Immutable original FishModel and Locomotion inheritance, resolved once.
use crate::fish_model::Profile;
use std::{
    collections::{BTreeMap, HashMap},
    sync::OnceLock,
};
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
                let model = crate::body_profile::component(entity, "FishModel", &by, 0)
                    .expect("Fish model inheritance");
                let name = model.get("ModelName").filter(|name| !name.is_empty())?;
                let motion = crate::body_profile::component(entity, "Locomotion", &by, 0).unwrap();
                let body = crate::body_profile::component(entity, "Body", &by, 0).unwrap();
                let size: Vec<f32> = body["BoxSize"]
                    .split(',')
                    .map(|n| n.trim().parse().unwrap())
                    .collect();
                Some((
                    entity.attribute("Name").unwrap().to_owned(),
                    Profile {
                        model: name.strip_prefix("Models/").unwrap().to_owned(),
                        vertical: model["HasVerticalTail"].eq_ignore_ascii_case("true"),
                        swim_speed: model["SwimAnimationSpeed"].parse().unwrap(),
                        turn_speed: motion["TurnSpeed"].parse().unwrap(),
                        size: size.try_into().unwrap(),
                    },
                ))
            })
            .collect()
    })
}
