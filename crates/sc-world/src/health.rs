//! Health update ordering and scalar arithmetic.
//! Inputs describe the previous Body frame; transport and presentation live elsewhere.
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::Arc};

const AIR_LIMIT: f32 = sc_core::WORLD_HEIGHT as f32 + 3.;
const WORLD_LIMIT: f32 = sc_core::WORLD_HEIGHT as f32 + 40.;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub breathing: String,
    pub air_capacity: f32,
    pub can_strand: bool,
    pub attack: f32,
    pub fall: f32,
    pub fire: f32,
    pub corpse: f32,
    #[serde(default)]
    pub category: Category,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Category {
    Land,
    Water,
    #[default]
    Air,
}
#[derive(bevy::prelude::Resource, Clone)]
pub struct Profiles(Arc<ProfileData>);
#[derive(Clone)]
pub struct Damage {
    pub attack: f32,
    pub fall: f32,
    pub fire: f32,
    pub destruction_sound: String,
}

#[derive(Clone)]
struct ProfileData {
    damage: HashMap<String, Damage>,
    entries: HashMap<String, Profile>,
    fallback: Profile,
}
impl Profiles {
    pub fn load() -> Result<Self, String> {
        static DATA: std::sync::OnceLock<Result<Profiles, String>> = std::sync::OnceLock::new();
        DATA.get_or_init(|| Self::from_xml(crate::body_profile::reference_xml()?))
            .clone()
    }
    pub fn from_xml(xml: &str) -> Result<Self, String> {
        let doc = roxmltree::Document::parse(xml).map_err(|e| format!("Health database: {e}"))?;
        Self::from_database(&doc)
    }

    pub fn from_database(doc: &roxmltree::Document<'_>) -> Result<Self, String> {
        let by = crate::body_profile::guid_index(doc);
        let mut damage = HashMap::new();
        let mut entries = HashMap::new();
        for node in doc
            .descendants()
            .filter(|n| n.has_tag_name("EntityTemplate"))
        {
            let mut values = crate::body_profile::component(node, "Damage", &by, 0)?;
            let destructible = !values.is_empty();
            if !destructible {
                values = crate::body_profile::component(node, "Health", &by, 0)?;
            }
            if values.is_empty() {
                continue;
            }
            let name = node
                .attribute("Name")
                .ok_or("Health template name is missing")?;
            let number = |key: &str| -> Result<f32, String> {
                values
                    .get(key)
                    .ok_or_else(|| format!("Health {name}: missing {key}"))?
                    .parse()
                    .map_err(|e| format!("Health {name}/{key}: {e}"))
            };
            let attack = number("AttackResilience")?;
            let fall = number("FallResilience")?;
            let fire = number("FireResilience")?;
            if !attack.is_finite() || attack <= 0. {
                return Err(format!("Invalid body attack resilience for {name}"));
            }
            if destructible {
                if !fire.is_finite() || fire <= 0. || !fall.is_finite() || fall < 0. {
                    return Err(format!("Invalid damage resilience for {name}"));
                }
                damage.insert(
                    name.to_owned(),
                    Damage {
                        attack,
                        fall,
                        fire,
                        destruction_sound: values.remove("DestructionSoundName").ok_or_else(
                            || format!("Damage {name}: missing DestructionSoundName"),
                        )?,
                    },
                );
                continue;
            }
            let creature = crate::body_profile::component(node, "Creature", &by, 0)?;
            let category = match creature.get("Category").map(String::as_str) {
                Some("LandPredator" | "LandOther") => Category::Land,
                Some("WaterPredator" | "WaterOther") => Category::Water,
                _ => Category::Air,
            };
            entries.insert(
                name.to_owned(),
                Profile {
                    breathing: values
                        .get("BreathingMode")
                        .cloned()
                        .ok_or_else(|| format!("Health {name}: missing BreathingMode"))?,
                    air_capacity: number("AirCapacity")?,
                    can_strand: values
                        .get("CanStrand")
                        .is_some_and(|v| v.eq_ignore_ascii_case("true")),
                    attack,
                    fall,
                    fire,
                    corpse: number("CorpseDuration")?,
                    category,
                },
            );
        }
        let fallback = entries
            .get("Player")
            .cloned()
            .ok_or("Health database has no Player profile")?;
        Ok(Self(Arc::new(ProfileData {
            entries,
            fallback,
            damage,
        })))
    }
    pub fn damage(&self, name: &str) -> Option<&Damage> {
        self.0.damage.get(name)
    }
    pub fn attack(&self, name: &str) -> f32 {
        self.damage(name)
            .map_or_else(|| self.get(name).attack, |p| p.attack)
    }
    pub fn get(&self, name: &str) -> &Profile {
        self.0.entries.get(name).unwrap_or(&self.0.fallback)
    }

    pub fn set_attack(&mut self, name: &str, value: f32) {
        let data = Arc::make_mut(&mut self.0);
        if let Some(d) = data.damage.get_mut(name) {
            d.attack = value;
        }
        if let Some(e) = data.entries.get_mut(name) {
            e.attack = value;
        }
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;
    #[test]
    fn health_profiles_report_invalid_databases_and_preserve_unknown_template_fallback() {
        assert!(Profiles::from_xml("<broken").is_err());
        assert!(Profiles::from_xml("<Database/>").is_err());
        let profiles = Profiles::load().unwrap();
        assert!(profiles.get("Player").attack > 0.);
        assert_eq!(profiles.get("unknown-template"), profiles.get("Player"));
        let xml = crate::body_profile::reference_xml().unwrap();
        let doc = roxmltree::Document::parse(xml).unwrap();
        let parameter = doc
            .descendants()
            .find(|n| n.attribute("Name") == Some("AirCapacity"))
            .unwrap();
        let value = parameter.attribute("Value").unwrap();
        let range = parameter.range();
        let tag = xml[range.clone()].replace(&format!("Value=\"{value}\""), "Value=\"invalid\"");
        let invalid = format!("{}{}{}", &xml[..range.start], tag, &xml[range.end..]);
        let Err(error) = Profiles::from_xml(&invalid) else {
            panic!("Invalid health parameter was accepted");
        };
        assert!(error.contains("AirCapacity"));
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    #[serde(default = "crate::protocol::initial_level")]
    pub air: f32,
    pub death_time: Option<f64>,
    pub cause: String,
    /// Persisted authority clock: reconnecting cannot skip the respawn delay.
    pub death_tick: Option<u64>,
    #[serde(default)]
    pub total_lost: f64,
    #[serde(default)]
    pub despawn_time: Option<f64>,
    #[serde(default)]
    pub drop_random: Option<sc_core::noise::Random>,
    #[serde(skip)]
    pub last: f32,
    #[serde(skip)]
    pub was_standing: bool,
    #[serde(skip)]
    pub red: f32,
    #[serde(skip)]
    pub change: f32,
    #[serde(skip)]
    pub flash: i32,
}
impl Default for State {
    fn default() -> Self {
        Self {
            air: 1.,
            death_time: None,
            cause: String::new(),
            death_tick: None,
            total_lost: 0.,
            despawn_time: None,
            drop_random: None,
            last: 0.,
            was_standing: false,
            red: 0.,
            change: 0.,
            flash: 0,
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub center: [f32; 3],
    pub red: f32,
    pub change: f32,
    pub flash: i32,
    pub cause: String,
    pub respawn_ready: bool,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Context {
    pub time: f64,
    pub age: f64,
    pub dt: f32,
    pub age_delta: f32,
    pub player: bool,
    pub mode: i32,
    pub food: f32,
    pub sleep: f32,
    pub resilience: f32,
    pub invulnerable: bool,
    pub y: f32,
    pub eye_fluid: bool,
    pub immersion: f32,
    pub magma: bool,
    pub embedded: bool,
    pub crushed: f32,
    pub collision: f32,
    pub standing: Option<u32>,
    pub standing_body: bool,
    pub burning: bool,
}
#[derive(Debug, PartialEq)]
pub enum Effect {
    Pain,
    Death,
    Despawn,
    ComeBack,
}
impl State {
    pub fn valid(&self) -> bool {
        self.death_time.is_none_or(|t| t.is_finite() && t >= 0.)
            && self.despawn_time.is_none_or(|t| t.is_finite() && t >= 0.)
            && self.air.is_finite()
            && (0. ..=1.).contains(&self.air)
            && self.cause.len() <= 256
            && self.total_lost.is_finite()
            && self.total_lost >= 0.
    }
    pub fn view(&self, tick: u64) -> View {
        View {
            center: [0.; 3],
            red: self.red,
            change: self.change,
            flash: self.flash,
            cause: self.cause.clone(),
            respawn_ready: self
                .death_tick
                .is_some_and(|t| tick.saturating_sub(t) as f64 > 1.5 * crate::protocol::HZ),
        }
    }
    pub fn injure(
        &mut self,
        health: &mut f32,
        amount: f32,
        invulnerable: bool,
        ignore: bool,
        cause: &str,
    ) {
        if amount.partial_cmp(&0.) != Some(std::cmp::Ordering::Greater) || (invulnerable && !ignore)
        {
            return;
        }
        if *health > 0. {
            self.total_lost += f64::from(amount.min(*health));
            *health = (*health - amount).clamp(0., 1.);
            if *health <= 0. {
                self.cause = cause.into();
            }
        }
    }
    pub fn update(
        &mut self,
        health: &mut f32,
        air: &mut f32,
        p: &Profile,
        c: &Context,
    ) -> Vec<Effect> {
        let mut effects = Vec::new();
        self.red = if self.red > 0.01 {
            self.red * (f64::from(0.2_f32).powf(f64::from(c.dt)) as f32)
        } else {
            0.
        };
        if *health > 0. && *health < 1. {
            let rate = if !c.player {
                0.0011111111
            } else if c.mode == 1 {
                1. / 60.
            } else if c.sleep == 1. && c.food > 0. {
                0.0016666667
            } else if c.food > 0.5 {
                0.0011111111
            } else {
                0.
            };
            let amount = c.age_delta * rate;
            if amount > 0. {
                *health = (*health + amount).clamp(0., 1.);
            }
        }
        match p.breathing.as_str() {
            "Air" => {
                *air = if c.eye_fluid || c.y > AIR_LIMIT {
                    (*air - c.dt / p.air_capacity).clamp(0., 1.)
                } else {
                    1.
                }
            }
            "Water" => {
                *air = if c.immersion > 0.25 || c.embedded {
                    1.
                } else {
                    (*air - c.dt / p.air_capacity).clamp(0., 1.)
                }
            }
            _ => {}
        }
        if c.immersion > 0. && c.magma {
            self.injure(
                health,
                2. * c.immersion * c.dt,
                c.invulnerable,
                false,
                "Burned by magma",
            );
            self.red = self
                .red
                .max((1.1 + 0.1 * (12. * c.time).sin() as f32) * 1.5 * c.immersion);
        }
        let periodic = |period| crate::vitals::periodic(c.time, c.dt, period, 0.);
        if c.crushed > 0. {
            if periodic(1.) && c.crushed > 0.2 {
                self.injure(health, 0.2, c.invulnerable, true, "Crushed");
            }
            self.red = 1.;
        }
        let collision = c.collision.abs();
        if !self.was_standing && collision > p.fall {
            let difference = (collision - p.fall).max(0.);
            let mut amount = difference * difference / 15.;
            if c.player {
                amount /= c.resilience;
            }
            self.injure(
                health,
                amount,
                c.invulnerable,
                false,
                "Impact with the ground",
            );
        }
        self.was_standing = c.standing.is_some() || c.standing_body;
        if (c.y < 0. || c.y > WORLD_LIMIT) && periodic(2.) {
            self.injure(health, 0.1, c.invulnerable, true, "Left the world");
            if c.player {
                effects.push(Effect::ComeBack);
            }
        }
        if periodic(1.) {
            let resilience = if c.player { c.resilience } else { 1. };
            if *air == 0. {
                self.injure(
                    health,
                    0.12 / resilience,
                    c.invulnerable,
                    false,
                    "Suffocated",
                );
            }
            if c.burning {
                self.injure(
                    health,
                    (1. / p.fire) / resilience,
                    c.invulnerable,
                    false,
                    "Burned to death",
                );
            }
            if p.can_strand && c.immersion < 0.25 && (c.standing != Some(0) || c.standing_body) {
                self.injure(health, 0.05, c.invulnerable, false, "Stranded on land");
            }
        }
        self.change = *health - self.last;
        self.last = *health;
        self.flash = 0;
        if self.change < 0. {
            effects.push(Effect::Pain);
            self.red += -4. * self.change;
            if c.player {
                self.flash = ((-self.change * 30.) as i32).clamp(0, 10);
            }
        }
        if *health == 0. && self.change < 0. {
            self.death_time = Some(c.age);
            effects.push(Effect::Death);
        }
        if *health <= 0.
            && p.corpse > 0.
            && self
                .death_time
                .is_some_and(|t| c.age - t > f64::from(p.corpse))
        {
            effects.push(Effect::Despawn);
        }
        effects
    }
}
