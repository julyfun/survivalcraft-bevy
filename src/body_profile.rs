//! Physical base properties from the original entity/component inheritance tree.
use roxmltree::{Document, Node};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BodyProfile {
    pub size: [f32; 3],
    pub mass: f32,
    pub rise: f32,
    pub can_crouch: bool,
    #[serde(default)]
    pub can_embed_in_ice: bool,
    pub walk: f32,
    pub jump: f32,
    #[serde(default)]
    pub ladder: f32,
    pub acceleration: f32,
    pub air_walk: f32,
    pub min_friction: f32,
    pub air_drag: [f32; 2],
    #[serde(default = "default_density")]
    pub density: f32,
    #[serde(default = "default_water_drag")]
    pub water_drag: [f32; 2],
}
fn default_density() -> f32 {
    0.8
}
fn default_water_drag() -> [f32; 2] {
    [5., 4.]
}
impl Default for BodyProfile {
    fn default() -> Self {
        Self {
            size: [0.5, 1.77, 0.5],
            mass: 70.,
            rise: 0.51,
            can_crouch: true,
            can_embed_in_ice: false,
            walk: 3.1,
            jump: 4.5,
            ladder: 2.5,
            acceleration: 1.,
            air_walk: 0.4,
            min_friction: 0.,
            air_drag: [0.25, 0.25],
            density: default_density(),
            water_drag: default_water_drag(),
        }
    }
}
impl BodyProfile {
    pub fn valid(&self) -> bool {
        self.size.iter().all(|v| v.is_finite() && *v > 0.)
            && self.mass.is_finite()
            && self.mass > 0.
            && self.density.is_finite()
            && self.density > 0.
            && [
                self.rise,
                self.walk,
                self.jump,
                self.ladder,
                self.acceleration,
                self.air_walk,
                self.min_friction,
                self.air_drag[0],
                self.air_drag[1],
                self.water_drag[0],
                self.water_drag[1],
            ]
            .into_iter()
            .all(|v| v.is_finite() && v >= 0.)
    }
}
type Values = BTreeMap<String, String>;
fn parameters(node: Node, by: &HashMap<&str, Node>, depth: usize) -> Result<Values, String> {
    if depth > 64 {
        return Err("Entity inheritance cycle".into());
    }
    let mut result = if let Some(parent) = node.attribute("InheritanceParent") {
        parameters(
            *by.get(parent)
                .ok_or("Missing component inheritance parent")?,
            by,
            depth + 1,
        )?
    } else {
        Values::new()
    };
    for p in node.children().filter(|p| p.has_tag_name("Parameter")) {
        if let (Some(name), Some(value)) = (p.attribute("Name"), p.attribute("Value")) {
            result.insert(name.into(), value.into());
        }
    }
    Ok(result)
}
pub(crate) fn component(
    node: Node,
    name: &str,
    by: &HashMap<&str, Node>,
    depth: usize,
) -> Result<Values, String> {
    if depth > 64 {
        return Err("Entity inheritance cycle".into());
    }
    let mut result = if let Some(parent) = node.attribute("InheritanceParent") {
        component(
            *by.get(parent).ok_or("Missing entity inheritance parent")?,
            name,
            by,
            depth + 1,
        )?
    } else {
        Values::new()
    };
    if let Some(child) = node
        .children()
        .find(|p| p.has_tag_name("MemberComponentTemplate") && p.attribute("Name") == Some(name))
    {
        result.extend(parameters(child, by, 0)?);
    }
    Ok(result)
}
pub fn load(xml: &str) -> Result<BTreeMap<String, BodyProfile>, String> {
    let doc = Document::parse(xml).map_err(|e| e.to_string())?;
    let by: HashMap<_, _> = doc
        .descendants()
        .filter_map(|n| n.attribute("Guid").map(|id| (id, n)))
        .collect();
    let mut profiles = BTreeMap::new();
    for entity in doc
        .descendants()
        .filter(|n| n.has_tag_name("EntityTemplate"))
    {
        let body = component(entity, "Body", &by, 0)?;
        if body.get("Class").map(String::as_str) != Some("Game.ComponentBody") {
            continue;
        }
        let loco = component(entity, "Locomotion", &by, 0)?;
        let parse = |values: &Values, key: &str, default: f32| -> Result<f32, String> {
            values.get(key).map_or(Ok(default), |v| {
                v.parse().map_err(|_| format!("Invalid body profile {key}"))
            })
        };
        let vector = |key: &str, len: usize| -> Result<Vec<f32>, String> {
            let v = body
                .get(key)
                .ok_or_else(|| format!("Missing body {key}"))?
                .split(',')
                .map(|v| v.parse::<f32>().map_err(|e| e.to_string()))
                .collect::<Result<Vec<_>, _>>()?;
            if v.len() != len {
                return Err(format!("Wrong body {key} dimensions"));
            }
            Ok(v)
        };
        let size = vector("BoxSize", 3)?;
        let drag = vector("AirDrag", 2)?;
        let water_drag = vector("WaterDrag", 2)?;
        let profile = BodyProfile {
            size: [size[0], size[1], size[2]],
            mass: parse(&body, "Mass", 70.)?,
            rise: parse(&body, "MaxSmoothRiseHeight", 0.)?,
            can_crouch: body
                .get("CanCrouch")
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            can_embed_in_ice: body
                .get("CanEmbedInIce")
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            walk: parse(&loco, "WalkSpeed", 0.)?,
            jump: parse(&loco, "JumpSpeed", 0.)?,
            ladder: parse(&loco, "LadderSpeed", 0.)?,
            acceleration: parse(&loco, "AccelerationFactor", 1.)?,
            air_walk: parse(&loco, "InAirWalkFactor", 0.)?,
            min_friction: parse(&loco, "MinFrictionFactor", 0.)?,
            air_drag: [drag[0], drag[1]],
            density: parse(&body, "Density", 0.8)?,
            water_drag: [water_drag[0], water_drag[1]],
        };
        if !profile.valid() {
            return Err("Invalid physical base profile".into());
        }
        profiles.insert(
            entity
                .attribute("Name")
                .ok_or("Unnamed physical entity")?
                .into(),
            profile,
        );
    }
    Ok(profiles)
}
#[cfg(any(test, feature = "client"))]
pub(crate) fn original_database() -> Result<&'static Document<'static>, String> {
    static DOC: std::sync::OnceLock<Result<Document<'static>, String>> = std::sync::OnceLock::new();
    DOC.get_or_init(|| {
        Document::parse(include_str!("../assets/imported/Database.xml"))
            .map_err(|error| format!("Invalid original entity database: {error}"))
    })
    .as_ref()
    .map_err(Clone::clone)
}

#[derive(bevy::prelude::Resource, Clone, Copy)]
pub(crate) struct PlayerLookSpeed(pub f32);

impl PlayerLookSpeed {
    #[cfg(test)]
    pub(crate) fn load() -> Result<Self, String> {
        static SPEED: std::sync::OnceLock<Result<PlayerLookSpeed, String>> =
            std::sync::OnceLock::new();
        SPEED
            .get_or_init(|| Self::from_database(original_database()?))
            .clone()
    }

    pub(crate) fn from_database(doc: &Document<'_>) -> Result<Self, String> {
        let by = doc
            .descendants()
            .filter_map(|n| n.attribute("Guid").map(|id| (id, n)))
            .collect();
        let player = doc
            .descendants()
            .find(|n| n.has_tag_name("EntityTemplate") && n.attribute("Name") == Some("Player"))
            .ok_or("Missing original Player template")?;
        let values = component(player, "Locomotion", &by, 0)?;
        let value = values
            .get("LookSpeed")
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or("Invalid original Player locomotion LookSpeed")?;
        Ok(Self(value))
    }
}
