use crate::{
    body_profile::{component, guid_index},
    catalog::parse_vec3,
};
use roxmltree::Document;
use std::collections::HashMap;

pub struct Mount {
    pub mount_offset: [f32; 3],
    pub dismount_offset: [f32; 3],
    pub steed: bool,
    pub dump_rider: bool,
    pub stubborn_probability: Option<f32>,
}

pub struct Profiles {
    pub rider_offset: [f32; 3],
    pub mounts: HashMap<String, Mount>,
    pub saddled: HashMap<String, String>,
}

impl Profiles {
    pub(crate) fn from_database(doc: &Document<'_>) -> Result<Self, String> {
        let by = guid_index(doc);
        let templates: HashMap<_, _> = doc
            .descendants()
            .filter(|n| n.has_tag_name("EntityTemplate"))
            .filter_map(|n| Some((n.attribute("Name")?, n)))
            .collect();
        let player = *templates.get("Player").ok_or("Missing Player template")?;
        let rider = component(player, "Rider", &by, 0)?;
        let rider_offset = parse_vec3(
            rider.get("RiderOffset").ok_or("Missing RiderOffset")?,
            "RiderOffset",
            "Player",
        )?;
        let mut mounts = HashMap::new();
        let mut saddled = HashMap::new();
        for (&name, &node) in &templates {
            if let Some(base) = name.strip_suffix("_Saddled")
                && templates.contains_key(base)
            {
                saddled.insert(base.to_owned(), name.to_owned());
            }
            let get = |key| component(node, key, &by, 0);
            let mount = get("Mount")?;
            if mount.is_empty() {
                continue;
            }
            let offset = |key: &str| {
                parse_vec3(
                    mount
                        .get(key)
                        .ok_or_else(|| format!("Missing {key} for {name}"))?,
                    key,
                    name,
                )
            };
            let stubborn = get("StubbornSteedBehavior")?;
            let stubborn_probability = if stubborn.is_empty() {
                None
            } else {
                Some(
                    stubborn
                        .get("StubbornProbability")
                        .and_then(|v| v.parse::<f32>().ok())
                        .filter(|v| v.is_finite() && *v >= 0.)
                        .ok_or_else(|| format!("Invalid StubbornProbability for {name}"))?,
                )
            };
            mounts.insert(
                name.to_owned(),
                Mount {
                    mount_offset: offset("MountOffset")?,
                    dismount_offset: offset("DismountOffset")?,
                    steed: !get("SteedBehavior")?.is_empty(),
                    dump_rider: !get("DumpRiderBehavior")?.is_empty(),
                    stubborn_probability,
                },
            );
        }
        Ok(Self {
            rider_offset,
            mounts,
            saddled,
        })
    }
}

#[test]
fn riding_templates_inherit_offsets_and_behavior_overrides() {
    let p = Profiles::from_database(crate::body_profile::original_database().unwrap()).unwrap();
    assert_eq!(p.rider_offset, [0., -0.71, 0.]);
    assert_eq!(p.saddled.len(), 7);
    assert!(!p.saddled.contains_key("Zebra"));
    for name in [
        "Horse_Bay",
        "Horse_Black",
        "Horse_Chestnut",
        "Horse_Palomino",
        "Horse_White",
        "Donkey",
        "Camel",
    ] {
        assert_eq!(p.saddled[name], format!("{name}_Saddled"));
        let m = &p.mounts[&p.saddled[name]];
        assert!(m.steed);
        assert_eq!(m.dump_rider, name != "Donkey");
        assert_eq!(m.dismount_offset, [1.5, 0.3, 0.]);
        let (offset, probability) = match name {
            "Donkey" => ([0., 1.27, 0.1], 0.025),
            "Camel" => ([0., 1.86, 0.12], 0.0025),
            "Horse_Palomino" => ([0., 1.35, 0.15], 0.),
            _ => ([0., 1.35, 0.15], 0.00125),
        };
        assert_eq!(m.mount_offset, offset);
        assert_eq!(m.stubborn_probability, Some(probability));
    }
    assert_eq!(p.mounts["Donkey"].stubborn_probability, Some(0.5));
    let boat = &p.mounts["Boat"];
    assert!(!boat.steed && !boat.dump_rider && boat.stubborn_probability.is_none());
}
