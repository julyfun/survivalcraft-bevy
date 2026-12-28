use super::*;
use serde::de::DeserializeOwned;

pub(super) fn merge_patch(target: &mut serde_json::Value, patch: &serde_json::Value) {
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

pub(super) fn valid_asset_ref(path: &str) -> bool {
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

impl CreatureDefs {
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
            let stats = out.baseline(name);
            out.unbalanced.insert(name.to_owned(), stats);
            out.extra.push(def.clone());
        }
        out.extra_spawns.sort_by(|a, b| a.template.cmp(&b.template));
        Ok(out)
    }
}
