//! Physical base properties from the original entity/component inheritance tree.
use roxmltree::{Document, Node};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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
fn component(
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

pub(crate) struct EntityDatabase<'a, 'input> {
    entities: Vec<Node<'a, 'input>>,
    by_guid: HashMap<&'a str, Node<'a, 'input>>,
}

impl<'a, 'input> EntityDatabase<'a, 'input> {
    pub(crate) fn new(doc: &'a Document<'input>) -> Self {
        let mut entities = Vec::new();
        let mut by_guid = HashMap::new();
        for node in doc.descendants() {
            if node.has_tag_name("EntityTemplate") {
                entities.push(node);
            }
            if let Some(id) = node.attribute("Guid") {
                by_guid.insert(id, node);
            }
        }
        Self { entities, by_guid }
    }

    pub(crate) fn entities(&self) -> impl Iterator<Item = Node<'a, 'input>> + '_ {
        self.entities.iter().copied()
    }

    pub(crate) fn component(&self, node: Node, name: &str) -> Result<Values, String> {
        component(node, name, &self.by_guid, 0)
    }
}

pub(crate) fn number(values: &Values, key: &str) -> Result<f32, String> {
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
pub(crate) fn size(values: &Values) -> Result<[f32; 3], String> {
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

pub(crate) fn load_from_database(
    db: &EntityDatabase<'_, '_>,
) -> Result<BTreeMap<String, BodyProfile>, String> {
    let mut profiles = BTreeMap::new();
    for entity in db.entities() {
        let body = db.component(entity, "Body")?;
        if body.get("Class").map(String::as_str) != Some("Game.ComponentBody") {
            continue;
        }
        let loco = db.component(entity, "Locomotion")?;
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

pub fn load(xml: &str) -> Result<BTreeMap<String, BodyProfile>, String> {
    let doc = Document::parse(xml).map_err(|e| e.to_string())?;
    load_from_database(&EntityDatabase::new(&doc))
}

pub(crate) fn player_look_speed(db: &EntityDatabase<'_, '_>) -> Result<f32, String> {
    let player = db
        .entities()
        .find(|n| n.attribute("Name") == Some("Player"))
        .ok_or("Missing original Player template")?;
    let values = db.component(player, "Locomotion")?;
    values
        .get("LookSpeed")
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|v| v.is_finite() && *v >= 0.)
        .ok_or_else(|| "Invalid original Player locomotion LookSpeed".into())
}

#[test]
fn model_size_rejects_nonfinite_dimensions() {
    let sizes = Values::from([("BoxSize".into(), "1,NaN,2".into())]);
    assert!(size(&sizes).is_err());
}
