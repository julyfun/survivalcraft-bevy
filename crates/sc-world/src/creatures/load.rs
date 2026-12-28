use super::*;
use crate::{bird_profile, fish_profile, on_fire};
use roxmltree::Document;

fn visual_from_database(
    db: &body_profile::EntityDatabase<'_, '_>,
) -> Result<BTreeMap<String, Visual>, String> {
    let mut profiles = BTreeMap::new();
    for entity in db.entities() {
        for component in [
            "FourLeggedModel",
            "FishModel",
            "BirdModel",
            "FlightlessBirdModel",
            "HumanModel",
            "SimpleModel",
        ] {
            let values = db.component(entity, component)?;
            let Some(model) = values.get("ModelName").filter(|name| !name.is_empty()) else {
                continue;
            };
            let name = entity.attribute("Name").ok_or("Unnamed visual entity")?;
            let model = model
                .strip_prefix("Models/")
                .ok_or_else(|| format!("Invalid model path for {name}: {model}"))?;
            profiles.insert(
                name.to_owned(),
                Visual {
                    model: model.to_owned(),
                    texture: values
                        .get("TextureOverride")
                        .filter(|s| !s.is_empty())
                        .cloned(),
                    scale: 1.0,
                    yaw_offset: 0.0,
                    animations: None,
                },
            );
            break;
        }
    }
    Ok(profiles)
}

impl CreatureDefs {
    pub fn load(xml: &str) -> Result<Self, String> {
        let doc = Document::parse(xml).map_err(|e| format!("Invalid entity database: {e}"))?;
        let db = body_profile::EntityDatabase::new(&doc);
        let bodies = body_profile::load_from_database(&db)?;
        if !bodies.contains_key("Player") {
            return Err("Entity database has no Player body profile".into());
        }
        let (health_map, damage, health_fallback) = health::from_database(&db)?;
        let player_look_speed = body_profile::player_look_speed(&db)?;
        let ignition = on_fire::from_database(&db)?;
        let (rider_offset, mounts, saddled) = riding::from_database(&db)?;
        let (humans, shapeshifters) = models::from_database(&db)?;
        let birds = bird_profile::from_database(&db, include_str!("../../../../data/bird_bones24.json"))?;
        let fish = fish_profile::from_database(&db)?;
        let visual = visual_from_database(&db)?;

        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct RawNavProfile {
            walk_speed: f32,
            swim_speed: f32,
            fly_speed: f32,
            turn_speed: f32,
            look_speed: f32,
            in_air_walk_factor: f32,
            walk_speed_when_turning: f32,
            look_auto_level_x: bool,
            look_auto_level_y: bool,
            #[serde(default)]
            auto_jump: bool,
            #[serde(default)]
            jump_strength: f32,
        }
        #[derive(Deserialize)]
        struct RawNav {
            profiles: BTreeMap<String, RawNavProfile>,
        }
        let raw_nav: RawNav = serde_json::from_str(include_str!("../../../../data/navigation24.json"))
            .map_err(|e| format!("Invalid navigation24.json: {e}"))?;
        let navigation: BTreeMap<String, navigation::Profile> = raw_nav
            .profiles
            .into_iter()
            .map(|(k, p)| {
                (
                    k,
                    navigation::Profile {
                        walk_speed: p.walk_speed,
                        swim_speed: p.swim_speed,
                        fly_speed: p.fly_speed,
                        turn_speed: p.turn_speed,
                        look_speed: p.look_speed,
                        in_air_walk_factor: p.in_air_walk_factor,
                        walk_speed_when_turning: p.walk_speed_when_turning,
                        look_auto_level_x: p.look_auto_level_x,
                        look_auto_level_y: p.look_auto_level_y,
                        auto_jump: p.auto_jump,
                        jump_strength: p.jump_strength,
                        climb: false,
                    },
                )
            })
            .collect();

        #[derive(Deserialize)]
        struct RawCombat {
            profiles: BTreeMap<String, combat::Profile>,
        }
        let raw_combat: RawCombat = serde_json::from_str(include_str!("../../../../data/combat24.json"))
            .map_err(|e| format!("Invalid combat24.json: {e}"))?;
        if !raw_combat.profiles.contains_key("Player") {
            return Err("Combat catalog has no Player profile".into());
        }
        for (name, p) in &raw_combat.profiles {
            p.validate(name)?;
        }

        #[derive(Deserialize)]
        struct RawBehavior {
            profiles: BTreeMap<String, creature_behavior::Profile>,
            directories: BTreeMap<String, Vec<String>>,
        }
        let raw_behavior: RawBehavior =
            serde_json::from_str(include_str!("../../../../data/behavior24.json"))
                .map_err(|e| format!("Invalid behavior24.json: {e}"))?;
        for (name, p) in &raw_behavior.profiles {
            validate_behavior_profile(name, p, &raw_behavior.directories)?;
        }

        let chase: BTreeMap<String, creature_chase::Profile> =
            serde_json::from_str(include_str!("../../../../data/chase24.json"))
                .map_err(|e| format!("Invalid chase24.json: {e}"))?;
        for (name, p) in &chase {
            p.validate(name)?;
        }

        #[derive(Deserialize)]
        struct RawEscapeProfile {
            category: u32,
            fly: bool,
            swim: bool,
            #[serde(default)]
            #[allow(dead_code)]
            category_valid: bool,
        }
        #[derive(Deserialize)]
        struct RawEscape {
            profiles: BTreeMap<String, RawEscapeProfile>,
            wings: Vec<String>,
        }
        let raw_escape: RawEscape = serde_json::from_str(include_str!("../../../../data/escape24.json"))
            .map_err(|e| format!("Invalid escape24.json: {e}"))?;
        let escape: BTreeMap<String, creature_escape::Profile> = raw_escape
            .profiles
            .into_iter()
            .map(|(name, p)| {
                if p.category.count_ones() > 1 {
                    return Err(format!("Invalid collision category for {name}"));
                }
                Ok((
                    name,
                    creature_escape::Profile {
                        category: p.category,
                        fly: p.fly,
                        swim: p.swim,
                    },
                ))
            })
            .collect::<Result<_, String>>()?;

        #[derive(Deserialize)]
        struct RawFear {
            profiles: BTreeMap<String, creature_fear::Profile>,
            directories: BTreeMap<String, Vec<String>>,
        }
        let raw_fear: RawFear = serde_json::from_str(include_str!("../../../../data/fear24.json"))
            .map_err(|e| format!("Invalid fear24.json: {e}"))?;
        for (name, p) in &raw_fear.profiles {
            validate_fear_profile(name, p, &raw_fear.directories)?;
        }

        let roaming: BTreeMap<String, creature_roaming::Profile> =
            serde_json::from_str(include_str!("../../../../data/roaming24.json"))
                .map_err(|e| format!("Invalid roaming24.json: {e}"))?;

        #[derive(Deserialize)]
        struct RawEggs {
            profiles: BTreeMap<String, f32>,
            types: Vec<eggs::Type>,
        }
        let raw_eggs: RawEggs = serde_json::from_str(include_str!("../../../../data/eggs24.json"))
            .map_err(|e| format!("Invalid eggs24.json: {e}"))?;
        if raw_eggs.types.len() > 4096
            || raw_eggs
                .types
                .iter()
                .enumerate()
                .any(|(i, egg)| egg.index as usize != i || egg.template.is_empty())
            || raw_eggs
                .profiles
                .values()
                .any(|interval| !interval.is_finite() || *interval < 0.)
        {
            return Err("Invalid egg types or laying intervals".into());
        }

        #[derive(Deserialize)]
        struct RawLoot {
            profiles: BTreeMap<String, loot::Profile>,
        }
        let raw_loot: RawLoot = serde_json::from_str(include_str!("../../../../data/loot24.json"))
            .map_err(|e| format!("Invalid loot24.json: {e}"))?;

        #[derive(Deserialize)]
        struct RawNaturalDefaults {
            defaults: BTreeMap<String, natural_spawn::Defaults>,
        }
        let raw_natural: RawNaturalDefaults =
            serde_json::from_str(include_str!("../../../../data/natural-spawn24.json"))
                .map_err(|e| format!("Invalid natural-spawn24.json defaults: {e}"))?;

        #[derive(Deserialize)]
        struct RawAnimalFood {
            profiles: BTreeMap<String, [f32; 6]>,
        }
        let raw_food: RawAnimalFood =
            serde_json::from_str(include_str!("../../../../data/animal-food24.json"))
                .map_err(|e| format!("Invalid animal-food24.json profiles: {e}"))?;

        let milking: BTreeMap<String, milking::Profile> =
            serde_json::from_str(include_str!("../../../../data/milking24.json"))
                .map_err(|e| format!("Invalid milking24.json: {e}"))?;

        let random_feed: BTreeMap<String, bool> =
            serde_json::from_str(include_str!("../../../../data/random-feed24.json"))
                .map_err(|e| format!("Invalid random-feed24.json: {e}"))?;

        #[derive(Deserialize)]
        struct RawFlightless {
            profiles: BTreeMap<String, flightless::Profile>,
        }
        let raw_flightless: RawFlightless =
            serde_json::from_str(include_str!("../../../../data/flightless24.json"))
                .map_err(|e| format!("Invalid flightless24.json: {e}"))?;
        for (name, p) in &raw_flightless.profiles {
            if !p.height.is_finite() || p.height <= 0. || (p.model.is_empty() && p.neck.is_some()) {
                return Err(format!("Invalid flightless bird dimensions or model for {name}"));
            }
        }

        #[derive(Deserialize)]
        struct RawQuadProfile {
            model: String,
            height: f32,
            neck: Option<bool>,
            walk: f32,
            front: f32,
            hind: f32,
            canter_angle: f32,
            bob: f32,
            can_canter: bool,
            can_trot: bool,
            canter_sound: bool,
            custom: BTreeMap<String, String>,
            #[serde(default)]
            #[allow(dead_code)]
            feed_leg: bool,
        }
        #[derive(Deserialize)]
        struct RawQuad {
            profiles: BTreeMap<String, RawQuadProfile>,
            canter: Vec<String>,
            directories: BTreeMap<String, Vec<String>>,
        }
        let raw_quad: RawQuad = serde_json::from_str(include_str!("../../../../data/quadruped24.json"))
            .map_err(|e| format!("Invalid quadruped24.json: {e}"))?;
        let quadrupeds: BTreeMap<String, quadruped::Profile> = raw_quad
            .profiles
            .into_iter()
            .map(|(k, p)| {
                (
                    k,
                    quadruped::Profile {
                        model: p.model,
                        height: p.height,
                        neck: p.neck,
                        walk: p.walk,
                        front: p.front,
                        hind: p.hind,
                        canter_angle: p.canter_angle,
                        bob: p.bob,
                        can_canter: p.can_canter,
                        can_trot: p.can_trot,
                        canter_sound: p.canter_sound,
                        custom: p.custom,
                    },
                )
            })
            .collect();

        let mut templates: BTreeSet<_> = db
            .entities()
            .filter_map(|node| node.attribute("Name").map(str::to_owned))
            .collect();
        for key in bodies
            .keys()
            .chain(health_map.keys())
            .chain(damage.keys())
            .chain(navigation.keys())
            .chain(raw_combat.profiles.keys())
            .chain(raw_behavior.profiles.keys())
            .chain(chase.keys())
            .chain(escape.keys())
            .chain(raw_fear.profiles.keys())
            .chain(roaming.keys())
            .chain(raw_eggs.profiles.keys())
            .chain(raw_loot.profiles.keys())
            .chain(raw_natural.defaults.keys())
            .chain(raw_food.profiles.keys())
            .chain(milking.keys())
            .chain(random_feed.keys())
            .chain(quadrupeds.keys())
            .chain(raw_flightless.profiles.keys())
            .chain(birds.keys())
            .chain(fish.keys())
            .chain(humans.keys())
            .chain(shapeshifters.keys())
            .chain(mounts.keys())
            .chain(ignition.keys())
            .chain(visual.keys())
        {
            templates.insert(key.clone());
        }

        let mut defs = Self {
            bodies,
            health: health_map,
            damage,
            health_fallback,
            navigation,
            combat: raw_combat.profiles,
            behavior: raw_behavior.profiles,
            chase,
            escape,
            fear: raw_fear.profiles,
            whistle: crate::herding::responses(&db)?,
            roaming,
            eggs: raw_eggs.profiles,
            egg_types: raw_eggs.types,
            loot: raw_loot.profiles,
            extra_spawns: Vec::new(),
            natural_defaults: raw_natural.defaults,
            animal_food: raw_food.profiles,
            milking,
            random_feed,
            quadrupeds,
            flightless: raw_flightless.profiles,
            birds,
            fish,
            humans,
            shapeshifters,
            mounts,
            rider_offset,
            saddled,
            ignition,
            visual,
            player_look_speed,
            behavior_directories: raw_behavior.directories,
            fear_directories: raw_fear.directories,
            escape_wings: raw_escape.wings,
            quadruped_canter: raw_quad.canter,
            quadruped_directories: raw_quad.directories,
            templates,
            unbalanced: BTreeMap::new(),
            extra: Vec::new(),
            base: None,
        };
        defs.record_all_baselines();
        Ok(defs)
    }
}
