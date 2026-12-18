//! World balance presets (SC 2.4 / SC 2.5) and sparse custom overrides.
use crate::{combat, explosions, health, item_damage, miner, navigation};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(bevy::prelude::Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Preset {
    Sc24,
    #[default]
    Sc25,
}

impl Preset {
    pub const ALL: [Self; 2] = [Self::Sc24, Self::Sc25];

    pub fn name(self) -> &'static str {
        match self {
            Self::Sc24 => "SC 2.4",
            Self::Sc25 => "SC 2.5",
        }
    }
}

/// Finite, canonicalized f32 so Rules/Settings can derive Eq and reject NaN/Inf.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Number(f32);

impl Eq for Number {}

impl Number {
    pub fn new(value: f32) -> Result<Self, String> {
        if !value.is_finite() {
            return Err("Balance value must be finite".into());
        }
        Ok(Self(if value == 0. { 0. } else { value }))
    }

    pub fn get(self) -> f32 {
        self.0
    }
}

impl Serialize for Number {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_f32(self.0)
    }
}

impl<'de> Deserialize<'de> for Number {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = f32::deserialize(deserializer)?;
        Self::new(value).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ItemStat {
    MeleePower,
    ShovelPower,
    QuarryPower,
    HackPower,
    BreakProbability,
    Durability,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CreatureStat {
    AttackPower,
    AttackResilience,
    WalkSpeed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ExplosionStat {
    MinimumFactor,
    PressureExponent,
    Damping,
    DampingStart,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Overrides {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub items: BTreeMap<u16, BTreeMap<ItemStat, Number>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub creatures: BTreeMap<String, BTreeMap<CreatureStat, Number>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub explosion: BTreeMap<ExplosionStat, Number>,
}

impl Overrides {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.creatures.is_empty() && self.explosion.is_empty()
    }

    pub fn set_item(&mut self, id: u16, stat: ItemStat, value: Number) {
        self.items.entry(id).or_default().insert(stat, value);
    }

    pub fn clear_item(&mut self, id: u16, stat: ItemStat) {
        if let Some(stats) = self.items.get_mut(&id) {
            stats.remove(&stat);
            if stats.is_empty() {
                self.items.remove(&id);
            }
        }
    }

    pub fn export_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn import_json(json: &str) -> Result<Self, String> {
        let parsed: Self = serde_json::from_str(json).map_err(|e| format!("Invalid overrides JSON: {e}"))?;
        parsed.validate()?;
        Ok(parsed)
    }

    pub fn validate(&self) -> Result<(), String> {
        for (&id, stats) in &self.items {
            if id >= 1024 {
                return Err(format!("Invalid item id {id}"));
            }
            for (&stat, &val) in stats {
                let v = val.get();
                match stat {
                    ItemStat::BreakProbability if !(0. ..=1.).contains(&v) => {
                        return Err(format!("Item {id} BreakProbability must be in [0, 1]"));
                    }
                    ItemStat::Durability => {
                        if v.fract() != 0. || !(-1. ..=255.).contains(&v) {
                            return Err(format!("Item {id} Durability must be an integer in [-1, 255]"));
                        }
                    }
                    _ if v < 0. => {
                        return Err(format!("Item {id} {stat:?} must be non-negative"));
                    }
                    _ => {}
                }
            }
        }
        for (name, stats) in &self.creatures {
            for (&stat, &val) in stats {
                let v = val.get();
                match stat {
                    CreatureStat::AttackResilience if v <= 0. => {
                        return Err(format!("Creature {name} AttackResilience must be > 0"));
                    }
                    _ if v < 0. => {
                        return Err(format!("Creature {name} {stat:?} must be non-negative"));
                    }
                    _ => {}
                }
            }
        }
        for (&stat, &val) in &self.explosion {
            let v = val.get();
            match stat {
                ExplosionStat::PressureExponent if v <= 0. => {
                    return Err("Explosion PressureExponent must be > 0".into());
                }
                ExplosionStat::DampingStart if v.fract() != 0. || v < 0. => {
                    return Err("Explosion DampingStart must be a non-negative integer".into());
                }
                _ if v < 0. => return Err(format!("Explosion {stat:?} must be non-negative")),
                _ => {}
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Balance {
    Preset(Preset),
    Custom {
        base: Preset,
        #[serde(default)]
        overrides: Overrides,
    },
}

impl Default for Balance {
    fn default() -> Self {
        Self::Preset(Preset::default())
    }
}

impl Balance {
    pub fn preset(&self) -> Preset {
        match *self {
            Self::Preset(p) => p,
            Self::Custom { base, .. } => base,
        }
    }

    pub fn overrides(&self) -> Option<&Overrides> {
        match self {
            Self::Preset(_) => None,
            Self::Custom { overrides, .. } => Some(overrides),
        }
    }

    pub fn matching_preset(&self) -> Result<Option<Preset>, String> {
        let Self::Custom { overrides, .. } = self else {
            return Ok(Some(self.preset()));
        };
        let current = self.resolve(None)?;
        // Only the preset delta and explicit edits can differ from the shared baseline.
        for preset in Preset::ALL {
            let candidate = Self::Preset(preset).resolve(None)?;
            if current.propagation == candidate.propagation
                && [sc25_overrides(), overrides].into_iter().all(|changes| {
                    changes.items.iter().all(|(&id, stats)| {
                        stats.keys().all(|&stat| {
                            current.item_value(id, stat) == candidate.item_value(id, stat)
                        })
                    }) && changes.creatures.keys().all(|name| {
                        current.creature_values(name) == candidate.creature_values(name)
                    })
                })
            {
                return Ok(Some(preset));
            }
        }
        Ok(None)
    }

    pub fn validate(&self) -> Result<(), String> {
        if let Self::Custom { overrides, .. } = self {
            overrides.validate()?;
        }
        Ok(())
    }

    pub fn resolve(&self, base_health: Option<&health::Profiles>) -> Result<ResolvedBalance, String> {
        self.validate()?;
        let health = match base_health {
            Some(h) => h.clone(),
            None => health::Profiles::load()?,
        };
        let combat = combat::Profiles::load()?;
        let miner = miner::Profiles::load()?;
        let navigation = navigation::Profiles::load()?;
        let item_damage = item_damage::Profiles::default();
        let propagation = explosions::Propagation::default();

        let preset = self.preset();
        let mut resolved = ResolvedBalance {
            preset,
            health,
            combat,
            miner,
            navigation,
            item_damage,
            propagation,
        };
        if preset == Preset::Sc25 {
            resolved.apply(sc25_overrides());
        }
        if let Self::Custom { overrides, .. } = self {
            resolved.apply(overrides);
        }
        Ok(resolved)
    }
}

pub struct ResolvedBalance {
    pub preset: Preset,
    pub health: health::Profiles,
    pub combat: combat::Profiles,
    pub miner: miner::Profiles,
    pub navigation: navigation::Profiles,
    pub item_damage: item_damage::Profiles,
    pub propagation: explosions::Propagation,
}

impl ResolvedBalance {
    pub fn item_value(&self, id: u16, stat: ItemStat) -> f32 {
        let power = |slot: usize| self.miner.all().get(&id).map_or(0., |p| p.power[slot]);
        match stat {
            ItemStat::MeleePower => self.combat.block_power(id),
            ItemStat::ShovelPower => power(0),
            ItemStat::QuarryPower => power(1),
            ItemStat::HackPower => power(2),
            ItemStat::BreakProbability => self.item_damage.break_probability(id),
            ItemStat::Durability => self.item_damage.durability(id) as f32,
        }
    }

    fn creature_values(&self, name: &str) -> (Option<f32>, f32, Option<f32>) {
        (
            self.combat.all_profiles().get(name).map(|p| p.power),
            self.health.attack(name),
            self.navigation.all().profiles.get(name).map(|p| p.walk_speed),
        )
    }

    pub fn apply(&mut self, overrides: &Overrides) {
        for (&id, stats) in &overrides.items {
            for (&stat, &val) in stats {
                let v = val.get();
                match stat {
                    ItemStat::MeleePower => self.combat.set_block_power(id, v),
                    ItemStat::ShovelPower => self.miner.set_power(id, 0, v),
                    ItemStat::QuarryPower => self.miner.set_power(id, 1, v),
                    ItemStat::HackPower => self.miner.set_power(id, 2, v),
                    ItemStat::BreakProbability => {
                        self.item_damage.break_probability.insert(id, v);
                    }
                    ItemStat::Durability => {
                        self.item_damage.durability.insert(id, v as i32);
                    }
                }
            }
        }
        for (name, stats) in &overrides.creatures {
            for (&stat, &val) in stats {
                let v = val.get();
                match stat {
                    CreatureStat::AttackPower => self.combat.set_creature_power(name, v),
                    CreatureStat::AttackResilience => self.health.set_attack(name, v),
                    CreatureStat::WalkSpeed => self.navigation.set_walk_speed(name, v),
                }
            }
        }
        for (&stat, &val) in &overrides.explosion {
            let v = val.get();
            match stat {
                ExplosionStat::MinimumFactor => self.propagation.minimum_factor = v,
                ExplosionStat::PressureExponent => self.propagation.pressure_exponent = v,
                ExplosionStat::Damping => self.propagation.damping = v,
                ExplosionStat::DampingStart => self.propagation.damping_start = v as usize,
            }
        }
    }
}

pub fn sc25_overrides() -> &'static Overrides {
    static DATA: OnceLock<Overrides> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut o = Overrides::default();
        let n = |v: f32| Number(v);
        // Stick break probability (ID 23)
        o.set_item(23, ItemStat::BreakProbability, n(0.2));
        // 6 tools/weapons nerfed in SC 2.5
        o.set_item(29, ItemStat::MeleePower, n(2.5)); // StoneAxe
        o.set_item(165, ItemStat::HackPower, n(4.0)); // CopperAxe
        o.set_item(165, ItemStat::MeleePower, n(4.0));
        o.set_item(37, ItemStat::HackPower, n(5.0)); // IronAxe
        o.set_item(37, ItemStat::MeleePower, n(5.0));
        o.set_item(114, ItemStat::HackPower, n(6.0)); // DiamondAxe
        o.set_item(114, ItemStat::MeleePower, n(6.0));
        o.set_item(122, ItemStat::MeleePower, n(2.5)); // WoodenClub
        o.set_item(123, ItemStat::MeleePower, n(3.5)); // StoneClub

        // 17 animal templates updated in SC 2.5
        for bull in ["Bull", "Bull_Brown", "Bull_Black"] {
            o.creatures.entry(bull.into()).or_default().insert(CreatureStat::AttackPower, n(2.0));
        }
        let mut creature = |name: &str, stats: &[(CreatureStat, f32)]| {
            let entry = o.creatures.entry(name.into()).or_default();
            for &(s, v) in stats {
                entry.insert(s, n(v));
            }
        };
        creature("Bear_Brown", &[(CreatureStat::AttackResilience, 80.), (CreatureStat::AttackPower, 4.0), (CreatureStat::WalkSpeed, 4.5)]);
        creature("Bear_Polar", &[(CreatureStat::AttackResilience, 90.), (CreatureStat::AttackPower, 4.5)]);
        creature("Bison", &[(CreatureStat::AttackResilience, 80.), (CreatureStat::AttackPower, 3.5)]);
        creature("Cassowary", &[(CreatureStat::AttackResilience, 20.)]);
        creature("Giraffe", &[(CreatureStat::AttackPower, 2.5)]);
        creature("Jaguar", &[(CreatureStat::AttackResilience, 40.)]);
        creature("Lion", &[(CreatureStat::AttackResilience, 50.), (CreatureStat::AttackPower, 4.0)]);
        creature("Moose", &[(CreatureStat::AttackResilience, 65.), (CreatureStat::AttackPower, 2.5)]);
        creature("Ostrich", &[(CreatureStat::AttackResilience, 25.)]);
        creature("Rhino", &[(CreatureStat::AttackResilience, 180.)]);
        creature("Tiger", &[(CreatureStat::AttackResilience, 60.), (CreatureStat::AttackPower, 4.5)]);
        creature("Tiger_White", &[(CreatureStat::AttackResilience, 60.), (CreatureStat::AttackPower, 4.5)]);
        creature("Werewolf", &[(CreatureStat::AttackResilience, 50.)]);
        creature("Wildboar", &[(CreatureStat::AttackResilience, 35.)]);
        o
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_sc24_and_sc25_independently() {
        let b24 = Balance::Preset(Preset::Sc24).resolve(None).unwrap();
        let b25 = Balance::Preset(Preset::Sc25).resolve(None).unwrap();

        assert_eq!(b24.item_damage.break_probability(23), 0.0);
        assert_eq!(b25.item_damage.break_probability(23), 0.2);

        assert_eq!(b24.health.get("Rhino").attack, 150.0);
        assert_eq!(b25.health.get("Rhino").attack, 180.0);
        assert_eq!(b24.health.get("Bear_Brown").attack, 70.0);
        assert_eq!(b25.health.get("Bear_Brown").attack, 80.0);

        assert_eq!(b24.combat.all_profiles()["Bear_Brown"].power, 3.5);
        assert_eq!(b25.combat.all_profiles()["Bear_Brown"].power, 4.0);
        assert_eq!(b25.combat.all_profiles()["Tiger_White"].power, 4.5);

        assert_eq!(b24.navigation.all().profiles["Bear_Brown"].walk_speed, 4.3);
        assert_eq!(b25.navigation.all().profiles["Bear_Brown"].walk_speed, 4.5);

        assert_eq!(b24.miner.all()[&114].power[2], 8.0);
        assert_eq!(b25.miner.all()[&114].power[2], 6.0);
        assert_eq!(b24.combat.block_power(114), 8.0);
        assert_eq!(b25.combat.block_power(114), 6.0);

        assert_eq!(b24.preset, Preset::Sc24);
        assert_eq!(b25.preset, Preset::Sc25);
    }

    #[test]
    fn preset_matching_uses_effective_values() {
        let matched = |base, overrides: &Overrides| {
            Balance::Custom { base, overrides: overrides.clone() }.matching_preset().unwrap()
        };
        let mut edits = Overrides::default();
        for preset in Preset::ALL {
            assert_eq!(matched(preset, &edits), Some(preset));
        }
        edits.set_item(23, ItemStat::BreakProbability, Number(0.5));
        assert_eq!(matched(Preset::Sc25, &edits), None);
        edits.set_item(23, ItemStat::BreakProbability, Number(0.2));
        assert_eq!(matched(Preset::Sc25, &edits), Some(Preset::Sc25));
        assert_eq!(matched(Preset::Sc24, &edits), None);

        let mut edits = sc25_overrides().clone();
        assert_eq!(matched(Preset::Sc24, &edits), Some(Preset::Sc25));
        edits.creatures.remove("Rhino");
        assert_eq!(matched(Preset::Sc24, &edits), None);
        edits.explosion.insert(ExplosionStat::Damping, Number(6.));
        assert_eq!(matched(Preset::Sc25, &edits), None);
    }

    #[test]
    fn custom_overrides_validate_and_roundtrip_json() {
        let mut o = Overrides::default();
        o.set_item(114, ItemStat::MeleePower, Number::new(12.5).unwrap());
        let json = o.export_json().unwrap();
        let back = Overrides::import_json(&json).unwrap();
        assert_eq!(o, back);

        assert!(Number::new(f32::NAN).is_err());
        assert!(Number::new(f32::INFINITY).is_err());

        let mut bad = Overrides::default();
        bad.set_item(23, ItemStat::BreakProbability, Number::new(1.5).unwrap());
        assert!(bad.validate().is_err());
    }
}
