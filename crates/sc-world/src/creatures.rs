//! Per-world merged creature registry and inheritance/merge-patch loader.
use crate::{
    balance::{Balance, CreatureStat, Preset, sc25_overrides},
    bird_profile, body_profile, combat, creature_behavior, creature_chase, creature_escape,
    creature_fear, creature_roaming, eggs, fish_profile, flightless, health, loot, milking,
    models, natural_spawn, navigation, on_fire, quadruped, riding,
};
use bevy::math::Vec3;
use roxmltree::Document;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

fn default_visual_scale() -> f32 {
    1.0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GltfAnimations {
    pub idle: u32,
    pub walk: u32,
    pub run: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Visual {
    pub model: String,
    #[serde(default)]
    pub texture: Option<String>,
    #[serde(default = "default_visual_scale")]
    pub scale: f32,
    #[serde(default)]
    pub yaw_offset: f32,
    #[serde(default)]
    pub animations: Option<GltfAnimations>,
}

/// Extra creature definition layered onto a base registry via JSON merge patch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreatureDef {
    pub name: String,
    pub parent: String,
    #[serde(default)]
    pub tables: BTreeMap<String, serde_json::Value>,
}

impl CreatureDef {
    pub(crate) fn valid_name(&self) -> bool {
        !self.name.is_empty()
            && self.name == self.name.trim()
            && !self.name.contains([',', ';'])
            && !self.name.chars().any(char::is_control)
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct UnbalancedStats {
    health_attack: Option<f32>,
    damage_attack: Option<f32>,
    combat_power: Option<f32>,
    walk_speed: Option<f32>,
}

/// Single authoritative per-world registry of all creature data tables.
#[derive(Clone)]
pub struct CreatureDefs {
    pub bodies: BTreeMap<String, body_profile::BodyProfile>,
    pub health: BTreeMap<String, health::Profile>,
    pub damage: BTreeMap<String, health::Damage>,
    health_fallback: health::Profile,
    pub navigation: BTreeMap<String, navigation::Profile>,
    pub combat: BTreeMap<String, combat::Profile>,
    pub behavior: BTreeMap<String, creature_behavior::Profile>,
    pub chase: BTreeMap<String, creature_chase::Profile>,
    pub escape: BTreeMap<String, creature_escape::Profile>,
    pub fear: BTreeMap<String, creature_fear::Profile>,
    pub whistle: BTreeMap<String, crate::herding::Response>,
    pub roaming: BTreeMap<String, creature_roaming::Profile>,
    pub eggs: BTreeMap<String, f32>,
    pub egg_types: Vec<eggs::Type>,
    pub loot: BTreeMap<String, loot::Profile>,
    extra_spawns: Vec<natural_spawn::ExtraSpawnEntry>,
    pub natural_defaults: BTreeMap<String, natural_spawn::Defaults>,
    pub animal_food: BTreeMap<String, [f32; 6]>,
    pub milking: BTreeMap<String, milking::Profile>,
    pub random_feed: BTreeMap<String, bool>,
    pub quadrupeds: BTreeMap<String, quadruped::Profile>,
    pub flightless: BTreeMap<String, flightless::Profile>,
    pub birds: BTreeMap<String, sc_core::bird_model::Profile>,
    pub fish: BTreeMap<String, sc_core::fish_model::Profile>,
    pub humans: BTreeMap<String, models::HumanModel>,
    pub shapeshifters: BTreeMap<String, models::Shapeshift>,
    pub mounts: BTreeMap<String, riding::Mount>,
    pub rider_offset: [f32; 3],
    pub saddled: BTreeMap<String, String>,
    pub ignition: BTreeMap<String, bool>,
    pub visual: BTreeMap<String, Visual>,

    pub player_look_speed: f32,
    pub behavior_directories: BTreeMap<String, Vec<String>>,
    pub fear_directories: BTreeMap<String, Vec<String>>,
    pub escape_wings: Vec<String>,
    pub quadruped_canter: Vec<String>,
    pub quadruped_directories: BTreeMap<String, Vec<String>>,

    templates: BTreeSet<String>,
    unbalanced: BTreeMap<String, UnbalancedStats>,
    extra: Vec<CreatureDef>,
    base: Option<Arc<CreatureDefs>>,
}

fn merge_patch(target: &mut serde_json::Value, patch: &serde_json::Value) {
    let serde_json::Value::Object(src) = patch else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = serde_json::Value::Object(serde_json::Map::new());
    }
    if let serde_json::Value::Object(dst) = target {
        for (k, v) in src {
            if v.is_null() {
                dst.remove(k);
            } else {
                merge_patch(dst.entry(k.clone()).or_insert(serde_json::Value::Null), v);
            }
        }
    }
}

fn valid_plain_asset_ref(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && !path.starts_with('/')
        && !path.contains(':')
        && path
            .split('/')
            .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

fn valid_asset_ref(path: &str) -> bool {
    valid_plain_asset_ref(path)
        || path
            .split_once(':')
            .is_some_and(|(ns, rel)| crate::mods::valid_mod_id(ns) && valid_plain_asset_ref(rel))
}

fn patch_entry<T: Serialize + DeserializeOwned>(
    map: &mut BTreeMap<String, T>,
    table: &str,
    name: &str,
    parent: &str,
    patch: &serde_json::Value,
    validate: impl FnOnce(&T) -> Result<(), String>,
) -> Result<(), String> {
    let parent_val = map
        .get(parent)
        .ok_or_else(|| format!("Creature {name}: parent {parent} has no entry in table {table}"))?;
    let mut json =
        serde_json::to_value(parent_val).map_err(|e| format!("Serialize {table}/{parent}: {e}"))?;
    merge_patch(&mut json, patch);
    let updated: T =
        serde_json::from_value(json).map_err(|e| format!("Invalid {table} patch for {name}: {e}"))?;
    validate(&updated)?;
    map.insert(name.to_owned(), updated);
    Ok(())
}

fn copy_entry<T: Clone>(map: &mut BTreeMap<String, T>, parent: &str, name: &str) {
    if let Some(value) = map.get(parent).cloned() {
        map.insert(name.to_owned(), value);
    }
}

fn visual_from_database(doc: &Document<'_>) -> Result<BTreeMap<String, Visual>, String> {
    let by = body_profile::guid_index(doc);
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
            let values = body_profile::component(entity, component, &by, 0)?;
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

fn validate_behavior_profile(
    name: &str,
    p: &creature_behavior::Profile,
    directories: &BTreeMap<String, Vec<String>>,
) -> Result<(), String> {
    if [p.minimum, p.rare_minimum, p.rare_probability]
        .into_iter()
        .any(|v| !v.is_finite() || v < 0.)
        || p.rare_probability > 1.
    {
        return Err(format!("Invalid behavior profile for {name}"));
    }
    for dir in [&p.idle, &p.rare] {
        if !dir.is_empty() && !directories.contains_key(dir) {
            return Err(format!("Invalid behavior sound directory for {name}: {dir}"));
        }
    }
    Ok(())
}

fn validate_fear_profile(
    name: &str,
    p: &creature_fear::Profile,
    directories: &BTreeMap<String, Vec<String>>,
) -> Result<(), String> {
    if !p.herd_range.is_finite() || p.herd_range < 0. {
        return Err(format!("Invalid fear herd_range for {name}"));
    }
    for (dir, min) in [(&p.pain, p.pain_minimum), (&p.attack, p.attack_minimum)] {
        if !min.is_finite() || min < 0. || (!dir.is_empty() && !directories.contains_key(dir)) {
            return Err(format!("Invalid fear sound directory or distance for {name}"));
        }
    }
    Ok(())
}

impl CreatureDefs {
    pub fn load(xml: &str) -> Result<Self, String> {
        let doc = Document::parse(xml).map_err(|e| format!("Invalid entity database: {e}"))?;
        let bodies = body_profile::load_from_database(&doc)?;
        if !bodies.contains_key("Player") {
            return Err("Entity database has no Player body profile".into());
        }
        let (health_map, damage, health_fallback) = health::from_database(&doc)?;
        let player_look_speed = body_profile::player_look_speed(&doc)?;
        let ignition = on_fire::from_database(&doc)?;
        let (rider_offset, mounts, saddled) = riding::from_database(&doc)?;
        let (humans, shapeshifters) = models::from_database(&doc)?;
        let birds = bird_profile::from_database(&doc, include_str!("../../../data/bird_bones24.json"))?;
        let fish = fish_profile::from_database(&doc)?;
        let visual = visual_from_database(&doc)?;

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
        let raw_nav: RawNav = serde_json::from_str(include_str!("../../../data/navigation24.json"))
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
        let raw_combat: RawCombat = serde_json::from_str(include_str!("../../../data/combat24.json"))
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
            serde_json::from_str(include_str!("../../../data/behavior24.json"))
                .map_err(|e| format!("Invalid behavior24.json: {e}"))?;
        for (name, p) in &raw_behavior.profiles {
            validate_behavior_profile(name, p, &raw_behavior.directories)?;
        }

        let chase: BTreeMap<String, creature_chase::Profile> =
            serde_json::from_str(include_str!("../../../data/chase24.json"))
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
        let raw_escape: RawEscape = serde_json::from_str(include_str!("../../../data/escape24.json"))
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
        let raw_fear: RawFear = serde_json::from_str(include_str!("../../../data/fear24.json"))
            .map_err(|e| format!("Invalid fear24.json: {e}"))?;
        for (name, p) in &raw_fear.profiles {
            validate_fear_profile(name, p, &raw_fear.directories)?;
        }

        let roaming: BTreeMap<String, creature_roaming::Profile> =
            serde_json::from_str(include_str!("../../../data/roaming24.json"))
                .map_err(|e| format!("Invalid roaming24.json: {e}"))?;

        #[derive(Deserialize)]
        struct RawEggs {
            profiles: BTreeMap<String, f32>,
            types: Vec<eggs::Type>,
        }
        let raw_eggs: RawEggs = serde_json::from_str(include_str!("../../../data/eggs24.json"))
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
        let raw_loot: RawLoot = serde_json::from_str(include_str!("../../../data/loot24.json"))
            .map_err(|e| format!("Invalid loot24.json: {e}"))?;

        #[derive(Deserialize)]
        struct RawNaturalDefaults {
            defaults: BTreeMap<String, natural_spawn::Defaults>,
        }
        let raw_natural: RawNaturalDefaults =
            serde_json::from_str(include_str!("../../../data/natural-spawn24.json"))
                .map_err(|e| format!("Invalid natural-spawn24.json defaults: {e}"))?;

        #[derive(Deserialize)]
        struct RawAnimalFood {
            profiles: BTreeMap<String, [f32; 6]>,
        }
        let raw_food: RawAnimalFood =
            serde_json::from_str(include_str!("../../../data/animal-food24.json"))
                .map_err(|e| format!("Invalid animal-food24.json profiles: {e}"))?;

        let milking: BTreeMap<String, milking::Profile> =
            serde_json::from_str(include_str!("../../../data/milking24.json"))
                .map_err(|e| format!("Invalid milking24.json: {e}"))?;

        let random_feed: BTreeMap<String, bool> =
            serde_json::from_str(include_str!("../../../data/random-feed24.json"))
                .map_err(|e| format!("Invalid random-feed24.json: {e}"))?;

        #[derive(Deserialize)]
        struct RawFlightless {
            profiles: BTreeMap<String, flightless::Profile>,
        }
        let raw_flightless: RawFlightless =
            serde_json::from_str(include_str!("../../../data/flightless24.json"))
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
        let raw_quad: RawQuad = serde_json::from_str(include_str!("../../../data/quadruped24.json"))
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

        let mut templates = BTreeSet::new();
        for node in doc
            .descendants()
            .filter(|n| n.has_tag_name("EntityTemplate"))
        {
            if let Some(name) = node.attribute("Name") {
                templates.insert(name.to_owned());
            }
        }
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
            whistle: crate::herding::responses(&doc)?,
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

    fn record_all_baselines(&mut self) {
        self.unbalanced.clear();
        for name in &self.templates {
            let stats = UnbalancedStats {
                health_attack: self.health.get(name).map(|p| p.attack),
                damage_attack: self.damage.get(name).map(|p| p.attack),
                combat_power: self.combat.get(name).map(|p| p.power),
                walk_speed: self.navigation.get(name).map(|p| p.walk_speed),
            };
            if stats.health_attack.is_some()
                || stats.damage_attack.is_some()
                || stats.combat_power.is_some()
                || stats.walk_speed.is_some()
            {
                self.unbalanced.insert(name.clone(), stats);
            }
        }
    }

    fn reset_balance(&mut self) {
        for (name, stats) in &self.unbalanced {
            if let (Some(v), Some(p)) = (stats.health_attack, self.health.get_mut(name)) {
                p.attack = v;
            }
            if let (Some(v), Some(p)) = (stats.damage_attack, self.damage.get_mut(name)) {
                p.attack = v;
            }
            if let (Some(v), Some(p)) = (stats.combat_power, self.combat.get_mut(name)) {
                p.power = v;
            }
            if let (Some(v), Some(p)) = (stats.walk_speed, self.navigation.get_mut(name)) {
                p.walk_speed = v;
            }
        }
        if let Some(player) = self.health.get("Player") {
            self.health_fallback = player.clone();
        }
    }

    /// Applies creature overrides in place, refreshing the Player health fallback.
    pub fn apply_overrides(&mut self, overrides: &crate::balance::Overrides) {
        for (name, stats) in &overrides.creatures {
            for (&stat, &val) in stats {
                let v = val.get();
                match stat {
                    CreatureStat::AttackPower => {
                        if let Some(p) = self.combat.get_mut(name) {
                            p.power = v;
                        }
                    }
                    CreatureStat::AttackResilience => {
                        if let Some(d) = self.damage.get_mut(name) {
                            d.attack = v;
                        }
                        if let Some(e) = self.health.get_mut(name) {
                            e.attack = v;
                        }
                    }
                    CreatureStat::WalkSpeed => {
                        if let Some(p) = self.navigation.get_mut(name) {
                            p.walk_speed = v;
                        }
                    }
                }
            }
        }
        if let Some(player) = self.health.get("Player") {
            self.health_fallback = player.clone();
        }
    }

    /// Applies world balance preset and custom creature overrides in place.
    pub fn apply_balance(&mut self, balance: &Balance) {
        self.reset_balance();
        if balance.preset() == Preset::Sc25 {
            self.apply_overrides(sc25_overrides());
        }
        if let Some(overrides) = balance.overrides() {
            self.apply_overrides(overrides);
        }
    }

    /// Extends this registry with additional creature definitions using JSON merge patch.
    /// Returns an unbalanced registry extended from the baseline; callers holding active
    /// balance rules must re-apply balance afterwards.
    pub fn extend(&self, defs: &[CreatureDef]) -> Result<Self, String> {
        let mut out = self.clone();
        out.reset_balance();
        if defs.is_empty() {
            return Ok(out);
        }
        if out.base.is_none() {
            out.base = Some(Arc::new(out.clone()));
        }
        for def in defs {
            let name = def.name.as_str();
            let parent = def.parent.as_str();
            if !def.valid_name() {
                return Err(format!("Invalid creature definition name: {name:?}"));
            }
            if out.templates.contains(name) {
                return Err(format!("Duplicate creature definition: {name}"));
            }
            if !out.templates.contains(parent) {
                return Err(format!("Creature {name}: unknown parent {parent}"));
            }

            copy_entry(&mut out.bodies, parent, name);
            copy_entry(&mut out.health, parent, name);
            copy_entry(&mut out.damage, parent, name);
            copy_entry(&mut out.navigation, parent, name);
            copy_entry(&mut out.combat, parent, name);
            copy_entry(&mut out.behavior, parent, name);
            copy_entry(&mut out.chase, parent, name);
            copy_entry(&mut out.escape, parent, name);
            copy_entry(&mut out.fear, parent, name);
            copy_entry(&mut out.whistle, parent, name);
            copy_entry(&mut out.roaming, parent, name);
            copy_entry(&mut out.eggs, parent, name);
            copy_entry(&mut out.loot, parent, name);
            copy_entry(&mut out.natural_defaults, parent, name);
            copy_entry(&mut out.animal_food, parent, name);
            copy_entry(&mut out.milking, parent, name);
            copy_entry(&mut out.random_feed, parent, name);
            copy_entry(&mut out.quadrupeds, parent, name);
            copy_entry(&mut out.flightless, parent, name);
            copy_entry(&mut out.birds, parent, name);
            copy_entry(&mut out.fish, parent, name);
            copy_entry(&mut out.humans, parent, name);
            copy_entry(&mut out.shapeshifters, parent, name);
            copy_entry(&mut out.mounts, parent, name);
            copy_entry(&mut out.ignition, parent, name);
            copy_entry(&mut out.visual, parent, name);

            for (table, patch) in &def.tables {
                match table.as_str() {
                    "body" => patch_entry(&mut out.bodies, table, name, parent, patch, |p| {
                        p.valid()
                            .then_some(())
                            .ok_or_else(|| format!("Invalid body profile for {name}"))
                    })?,
                    "health" => patch_entry(&mut out.health, table, name, parent, patch, |p| {
                        if !p.attack.is_finite()
                            || p.attack <= 0.
                            || !p.air_capacity.is_finite()
                            || p.air_capacity <= 0.
                            || !p.fall.is_finite()
                            || p.fall < 0.
                            || !p.fire.is_finite()
                            || p.fire <= 0.
                            || !p.corpse.is_finite()
                            || p.corpse < 0.
                        {
                            return Err(format!("Invalid health profile for {name}"));
                        }
                        Ok(())
                    })?,
                    "damage" => patch_entry(&mut out.damage, table, name, parent, patch, |p| {
                        if !p.attack.is_finite()
                            || p.attack <= 0.
                            || !p.fire.is_finite()
                            || p.fire <= 0.
                            || !p.fall.is_finite()
                            || p.fall < 0.
                        {
                            return Err(format!("Invalid damage profile for {name}"));
                        }
                        Ok(())
                    })?,
                    "navigation" => {
                        patch_entry(&mut out.navigation, table, name, parent, patch, |p| {
                            if [
                                p.walk_speed,
                                p.swim_speed,
                                p.fly_speed,
                                p.turn_speed,
                                p.look_speed,
                                p.in_air_walk_factor,
                                p.walk_speed_when_turning,
                                p.jump_strength,
                            ]
                            .into_iter()
                            .any(|v| !v.is_finite() || v < 0.)
                            {
                                return Err(format!("Invalid navigation profile for {name}"));
                            }
                            Ok(())
                        })?
                    }
                    "combat" => patch_entry(&mut out.combat, table, name, parent, patch, |p| {
                        p.validate(name)
                    })?,
                    "behavior" => {
                        patch_entry(&mut out.behavior, table, name, parent, patch, |p| {
                            validate_behavior_profile(name, p, &out.behavior_directories)
                        })?
                    }
                    "chase" => patch_entry(&mut out.chase, table, name, parent, patch, |p| {
                        p.validate(name)
                    })?,
                    "escape" => patch_entry(&mut out.escape, table, name, parent, patch, |p| {
                        if p.category.count_ones() > 1 {
                            return Err(format!("Invalid collision category for {name}"));
                        }
                        Ok(())
                    })?,
                    "fear" => patch_entry(&mut out.fear, table, name, parent, patch, |p| {
                        validate_fear_profile(name, p, &out.fear_directories)
                    })?,
                    "roaming" => {
                        patch_entry(&mut out.roaming, table, name, parent, patch, |p| {
                            if !p.water_turn.is_finite() || !p.water_sway.is_finite() {
                                return Err(format!("Invalid roaming profile for {name}"));
                            }
                            Ok(())
                        })?
                    }
                    "eggs" => patch_entry(&mut out.eggs, table, name, parent, patch, |v| {
                        if !v.is_finite() || *v < 0. {
                            return Err(format!("Invalid egg interval for {name}"));
                        }
                        Ok(())
                    })?,
                    "loot" => patch_entry(&mut out.loot, table, name, parent, patch, |p| {
                        for e in p.normal.iter().chain(&p.burning) {
                            if e.min < 0
                                || e.max < e.min
                                || !e.probability.is_finite()
                                || !(0. ..=1.).contains(&e.probability)
                            {
                                return Err(format!("Invalid loot entry for {name}"));
                            }
                        }
                        Ok(())
                    })?,
                    // Spawn rules are explicit per template and never inherited.
                    "natural_spawn" => {
                        if patch.is_null() {
                            continue;
                        }
                        if !out.bodies.contains_key(name) {
                            return Err(format!("Creature {name}: natural_spawn requires a body"));
                        }
                        if !patch.is_object() {
                            return Err(format!("Expected natural_spawn object for {name}"));
                        }
                        let rule: natural_spawn::ExtraSpawn = serde_json::from_value(patch.clone())
                            .map_err(|e| format!("Invalid natural_spawn for {name}: {e}"))?;
                        rule.validate(name)?;
                        out.extra_spawns.push(natural_spawn::ExtraSpawnEntry {
                            template: name.to_owned(),
                            rule,
                        });
                    }
                    "natural_defaults" => {
                        patch_entry(&mut out.natural_defaults, table, name, parent, patch, |_| {
                            Ok(())
                        })?
                    }
                    "animal_food" => {
                        patch_entry(&mut out.animal_food, table, name, parent, patch, |p| {
                            if p.iter().any(|v| !v.is_finite() || *v < 0.) {
                                return Err(format!("Invalid animal_food profile for {name}"));
                            }
                            Ok(())
                        })?
                    }
                    "milking" => {
                        patch_entry(&mut out.milking, table, name, parent, patch, |p| {
                            if let Some(u) = &p.udder
                                && (!u.regeneration.is_finite()
                                    || u.regeneration <= 0.
                                    || !u.last.is_finite())
                            {
                                return Err(format!("Invalid milking udder profile for {name}"));
                            }
                            Ok(())
                        })?
                    }
                    "random_feed" => {
                        patch_entry(&mut out.random_feed, table, name, parent, patch, |_| Ok(()))?
                    }
                    "quadruped" => {
                        patch_entry(&mut out.quadrupeds, table, name, parent, patch, |p| {
                            if !p.height.is_finite()
                                || p.height <= 0.
                                || [p.walk, p.front, p.hind, p.canter_angle, p.bob]
                                    .into_iter()
                                    .any(|v| !v.is_finite())
                            {
                                return Err(format!("Invalid quadruped profile for {name}"));
                            }
                            Ok(())
                        })?
                    }
                    "flightless" => {
                        patch_entry(&mut out.flightless, table, name, parent, patch, |p| {
                            if !p.height.is_finite()
                                || p.height <= 0.
                                || [p.walk, p.angle, p.bob].into_iter().any(|v| !v.is_finite())
                                || (p.model.is_empty() && p.neck.is_some())
                            {
                                return Err(format!("Invalid flightless profile for {name}"));
                            }
                            Ok(())
                        })?
                    }
                    "bird" => patch_entry(&mut out.birds, table, name, parent, patch, |p| {
                        if p.model.is_empty()
                            || [p.fly, p.walk, p.peck, p.bob, p.fly_speed]
                                .into_iter()
                                .any(|v| !v.is_finite() || v < 0.)
                            || p.size.iter().any(|v| !v.is_finite() || *v <= 0.)
                        {
                            return Err(format!("Invalid bird profile for {name}"));
                        }
                        Ok(())
                    })?,
                    "fish" => patch_entry(&mut out.fish, table, name, parent, patch, |p| {
                        if p.model.is_empty()
                            || !p.swim_speed.is_finite()
                            || p.swim_speed < 0.
                            || !p.turn_speed.is_finite()
                            || p.turn_speed < 0.
                            || p.size.iter().any(|v| !v.is_finite() || *v <= 0.)
                        {
                            return Err(format!("Invalid fish profile for {name}"));
                        }
                        Ok(())
                    })?,
                    "human" => patch_entry(&mut out.humans, table, name, parent, patch, |p| {
                        if [p.walk_legs_angle, p.walk_animation_speed, p.walk_bob_height]
                            .into_iter()
                            .any(|v| !v.is_finite() || v < 0.)
                        {
                            return Err(format!("Invalid human profile for {name}"));
                        }
                        Ok(())
                    })?,
                    "shapeshifter" => {
                        patch_entry(&mut out.shapeshifters, table, name, parent, patch, |p| {
                            if !p.probability.is_finite() || !(0. ..=1.).contains(&p.probability) {
                                return Err(format!("Invalid shapeshifter probability for {name}"));
                            }
                            Ok(())
                        })?
                    }
                    "mount" => patch_entry(&mut out.mounts, table, name, parent, patch, |p| {
                        if p.mount_offset
                            .iter()
                            .chain(&p.dismount_offset)
                            .any(|v| !v.is_finite())
                            || p.stubborn_probability
                                .is_some_and(|v| !v.is_finite() || !(0. ..=1.).contains(&v))
                        {
                            return Err(format!("Invalid mount profile for {name}"));
                        }
                        Ok(())
                    })?,
                    "ignition" => {
                        patch_entry(&mut out.ignition, table, name, parent, patch, |_| Ok(()))?
                    }
                    "visual" => patch_entry(&mut out.visual, table, name, parent, patch, |p| {
                        if !valid_asset_ref(&p.model) {
                            return Err(format!("Invalid visual model path for {name}"));
                        }
                        if p.texture.as_deref().is_some_and(|t| !valid_asset_ref(t)) {
                            return Err(format!("Invalid visual texture path for {name}"));
                        }
                        if !p.scale.is_finite() || !(0.0001..=100.0).contains(&p.scale) {
                            return Err(format!("Invalid visual scale for {name}: {}", p.scale));
                        }
                        if !p.yaw_offset.is_finite() {
                            return Err(format!("Invalid visual yaw_offset for {name}"));
                        }
                        if let Some(a) = p.animations
                            && [a.idle, a.walk, a.run].into_iter().any(|i| i > 64)
                        {
                            return Err(format!("Invalid visual animation index for {name}"));
                        }
                        Ok(())
                    })?,
                    other => {
                        return Err(format!("Creature {name}: unknown table {other}"));
                    }
                }
            }

            out.templates.insert(name.to_owned());
            let stats = UnbalancedStats {
                health_attack: out.health.get(name).map(|p| p.attack),
                damage_attack: out.damage.get(name).map(|p| p.attack),
                combat_power: out.combat.get(name).map(|p| p.power),
                walk_speed: out.navigation.get(name).map(|p| p.walk_speed),
            };
            out.unbalanced.insert(name.to_owned(), stats);
            out.extra.push(def.clone());
        }
        out.extra_spawns.sort_by(|a, b| a.template.cmp(&b.template));
        Ok(out)
    }

    pub fn extra_spawns(&self) -> &[natural_spawn::ExtraSpawnEntry] {
        &self.extra_spawns
    }

    pub fn extra(&self) -> &[CreatureDef] {
        &self.extra
    }

    pub fn base(&self) -> &Self {
        self.base.as_deref().unwrap_or(self)
    }

    pub fn has_template(&self, name: &str) -> bool {
        self.templates.contains(name)
    }

    pub fn health_of(&self, name: &str) -> &health::Profile {
        self.health.get(name).unwrap_or(&self.health_fallback)
    }

    pub fn damage_of(&self, name: &str) -> Option<&health::Damage> {
        self.damage.get(name)
    }

    pub fn attack_resilience(&self, name: &str) -> f32 {
        self.damage_of(name)
            .map_or_else(|| self.health_of(name).attack, |p| p.attack)
    }

    pub fn chase_profile(&self, name: &str) -> Option<&creature_chase::Profile> {
        self.chase.get(name).filter(|p| p.chase)
    }

    pub fn supports_ignition(&self, name: &str) -> bool {
        self.ignition
            .get(name)
            .or_else(|| self.ignition.get("Player"))
            .copied()
            .unwrap_or(false)
    }

    pub fn egg_type(&self, template: &str) -> Option<&eggs::Type> {
        self.egg_types.iter().find(|t| t.template == template)
    }

    pub fn seat(&self, mount: &riding::Mount) -> Vec3 {
        Vec3::from_array(mount.mount_offset) + Vec3::from_array(self.rider_offset)
    }

    pub fn visual_model<'a>(&'a self, name: &'a str) -> &'a str {
        self.visual.get(name).map_or(name, |v| v.model.as_str())
    }

    pub fn visual_texture(&self, name: &str) -> Option<&str> {
        self.visual.get(name).and_then(|v| v.texture.as_deref())
    }

    pub fn visual_scale(&self, name: &str) -> f32 {
        self.visual.get(name).map_or(1.0, |v| v.scale)
    }

    pub fn visual_yaw_offset(&self, name: &str) -> f32 {
        self.visual.get(name).map_or(0.0, |v| v.yaw_offset)
    }

    pub fn visual_animations(&self, name: &str) -> Option<GltfAnimations> {
        self.visual.get(name).and_then(|v| v.animations)
    }

    pub fn has_rig_model(&self, template: &str) -> bool {
        self.quadrupeds.contains_key(template)
            || self.flightless.contains_key(template)
            || self.birds.contains_key(template)
            || self.fish.contains_key(template)
            || self.humans.contains_key(template)
            || self.egg_type(template).is_some()
    }
}

/// Test/validation fixture helper loading the workspace `assets/imported/Database.xml` once.
#[cfg(not(target_arch = "wasm32"))]
#[doc(hidden)]
pub fn test_xml() -> Result<&'static str, String> {
    static XML: std::sync::OnceLock<Result<String, String>> = std::sync::OnceLock::new();
    XML.get_or_init(|| {
        let root = sc_core::asset_files::find_assets().map_err(|e| e.to_string())?;
        let path = root.join("imported/Database.xml");
        std::fs::read_to_string(&path)
            .map_err(|e| format!("Cannot read {}: {e}", path.display()))
    })
    .as_ref()
    .map(String::as_str)
    .map_err(Clone::clone)
}

#[cfg(not(target_arch = "wasm32"))]
#[doc(hidden)]
pub fn test_defs() -> Result<&'static CreatureDefs, String> {
    static DEFS: std::sync::OnceLock<Result<CreatureDefs, String>> = std::sync::OnceLock::new();
    DEFS.get_or_init(|| CreatureDefs::load(test_xml()?))
        .as_ref()
        .map_err(Clone::clone)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn natural_rules_are_explicit_sorted_and_validated() {
        let base = test_defs().unwrap();
        assert!(base.extra_spawns().is_empty());
        let rule =
            json!({"weight": 0.1, "temperature": [2, 14], "humidity": [4, 15], "ground": [8]});
        let def = |name: &str, parent: &str, patch| CreatureDef {
            name: name.into(),
            parent: parent.into(),
            tables: BTreeMap::from([("natural_spawn".into(), patch)]),
        };
        assert!(
            base.extend(&[def("box", "Chest", rule.clone())])
                .is_err_and(|e| e.contains("requires a body"))
        );
        let mut child = def("child", "parent", json!(null));
        child.tables.clear();
        let defs = base
            .extend(&[
                def("parent", "Wolf_Gray", rule.clone()),
                child,
                def("another", "parent", rule.clone()),
                def("disabled", "parent", json!(null)),
            ])
            .unwrap();
        assert_eq!(
            defs.extra_spawns()
                .iter()
                .map(|e| e.template.as_str())
                .collect::<Vec<_>>(),
            ["another", "parent"]
        );
        for name in ["bad,name", "bad;name"] {
            assert!(
                base.extend(&[def(name, "Wolf_Gray", rule.clone())])
                    .is_err()
            );
        }
        for invalid in [
            json!([1, [0, 1], [0, 1], [8]]),
            json!({"weight": 1}),
            json!({"weight": 0, "temperature": [0, 1], "humidity": [0, 1], "ground": [8]}),
        ] {
            assert!(base.extend(&[def("bad", "Wolf_Gray", invalid)]).is_err());
        }
    }

    #[test]
    fn extend_merges_test_fox_from_wolf_gray_and_rejects_invalid_defs() {
        let base = test_defs().unwrap();
        let fox = CreatureDef {
            name: "test:Fox".into(),
            parent: "Wolf_Gray".into(),
            tables: BTreeMap::from([
                ("body".into(), json!({ "mass": 18.0, "size": [0.6, 0.65, 0.6] })),
                ("navigation".into(), json!({ "walk_speed": 4.9 })),
                ("chase".into(), json!({ "mask": 16, "day_range": 18.0 })),
                (
                    "visual".into(),
                    json!({ "texture": "Textures/Creatures/Wolf_Coyote" }),
                ),
            ]),
        };
        let extended = base.extend(std::slice::from_ref(&fox)).unwrap();
        assert!(extended.bodies.contains_key("test:Fox"));
        assert!(!base.bodies.contains_key("test:Fox"));
        assert_eq!(extended.bodies["test:Fox"].mass, 18.0);
        assert_eq!(extended.bodies["test:Fox"].jump, base.bodies["Wolf_Gray"].jump);
        assert_eq!(extended.navigation["test:Fox"].walk_speed, 4.9);
        assert_eq!(extended.chase["test:Fox"].mask, 16);
        assert_eq!(extended.visual_model("test:Fox"), "Wolf");
        assert_eq!(
            extended.visual_texture("test:Fox"),
            Some("Textures/Creatures/Wolf_Coyote")
        );
        assert_eq!(extended.extra(), std::slice::from_ref(&fox));
        assert_eq!(extended.base().extra().len(), 0);

        // RFC 7396 null clears Option<T> fields.
        let cleared = base
            .extend(&[CreatureDef {
                name: "test:NoTex".into(),
                parent: "Wolf_Gray".into(),
                tables: BTreeMap::from([("visual".into(), json!({ "texture": null }))]),
            }])
            .unwrap();
        assert_eq!(cleared.visual_texture("test:NoTex"), None);

        // Duplicate name against base and against already extended entry.
        let dup_base = CreatureDef {
            name: "Wolf_Gray".into(),
            parent: "Wolf_Gray".into(),
            tables: BTreeMap::new(),
        };
        assert!(base.extend(&[dup_base]).is_err());
        assert!(extended.extend(&[fox]).is_err());

        // Unknown parent.
        let bad_parent = CreatureDef {
            name: "test:Bad".into(),
            parent: "DoesNotExist".into(),
            tables: BTreeMap::new(),
        };
        assert!(base.extend(&[bad_parent]).is_err());

        // Unknown table name.
        let bad_table = CreatureDef {
            name: "test:BadTable".into(),
            parent: "Wolf_Gray".into(),
            tables: BTreeMap::from([("nope".into(), json!({}))]),
        };
        assert!(base.extend(&[bad_table]).is_err());

        // Table absent on parent (Wolf_Gray is not a bird or mount).
        let absent_table = CreatureDef {
            name: "test:FlyingWolf".into(),
            parent: "Wolf_Gray".into(),
            tables: BTreeMap::from([("bird".into(), json!({ "fly": 2.0 }))]),
        };
        assert!(base.extend(&[absent_table]).is_err());

        // Invalid field name caught by deny_unknown_fields.
        let bad_field = CreatureDef {
            name: "test:BadField".into(),
            parent: "Wolf_Gray".into(),
            tables: BTreeMap::from([("navigation".into(), json!({ "warp_speed": 99.0 }))]),
        };
        assert!(base.extend(&[bad_field]).is_err());

        // Invalid value caught by validation.
        let bad_val = CreatureDef {
            name: "test:BadVal".into(),
            parent: "Wolf_Gray".into(),
            tables: BTreeMap::from([("body".into(), json!({ "mass": -5.0 }))]),
        };
        assert!(base.extend(&[bad_val]).is_err());

        // RFC 7396 strips nested null keys when patching an absent/null target object.
        let mut target = json!({ "udder": null });
        merge_patch(
            &mut target,
            &json!({ "udder": { "regeneration": 100.0, "last": 0.0, "removed": null } }),
        );
        assert_eq!(target, json!({ "udder": { "regeneration": 100.0, "last": 0.0 } }));

        // Namespaced mod visual paths are allowed with valid mod IDs and safe relative paths.
        assert!(valid_asset_ref("fox:Textures/Creatures/Fox"));
        assert!(valid_asset_ref("fox:Wolf"));
        for bad_ns in ["C:/evil", "c:evil", "fox:../evil", "fox:/abs"] {
            assert!(!valid_asset_ref(bad_ns), "expected rejection for {bad_ns}");
        }

        // Visual asset path validation rejects traversal and empty textures.
        for bad_visual in [
            json!({ "model": "../Secret" }),
            json!({ "model": "/abs/Wolf" }),
            json!({ "texture": "Textures/../../evil" }),
            json!({ "texture": "Textures\\Wolf" }),
            json!({ "texture": "" }),
        ] {
            assert!(
                base.extend(&[CreatureDef {
                    name: "test:BadVisual".into(),
                    parent: "Wolf_Gray".into(),
                    tables: BTreeMap::from([("visual".into(), bad_visual)]),
                }])
                .is_err()
            );
        }
    }
}
