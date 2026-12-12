//! Reference combat fixture validation.
use sc_world::{
    combat::{self, Attacker, Hit, Miner, Strike, Target},
    material_audio,
};
use sc_core::noise::Random;
use bevy::math::Vec3;
use serde::Deserialize;
use serde_json::{Value, json};
#[derive(Deserialize)]
struct Source {
    traces: Vec<Trace>,
}
#[derive(Deserialize)]
struct Trace {
    case: Case,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
struct Case {
    name: String,
    #[serde(default)]
    tool: u32,
    #[serde(default)]
    velocity: [f32; 3],
    #[serde(default)]
    creative: bool,
    #[serde(default)]
    npc: bool,
    #[serde(default)]
    invulnerable: bool,
    #[serde(default)]
    friendly_disabled: bool,
    power: Option<f32>,
    level: Option<f32>,
    strength: Option<f32>,
}
#[derive(Deserialize)]
struct Frame {
    tick: u32,
    time: f64,
    state: Expected,
}
#[derive(Deserialize, PartialEq)]
struct SoundEvidence {
    name: String,
    pitch: f32,
    at: f64,
}
#[derive(Deserialize)]
struct ExperienceEvidence {
    velocity: [f32; 3],
}
#[derive(Deserialize, PartialEq)]
struct TextEvidence {
    text: String,
    position: [f32; 3],
    velocity: [f32; 3],
}
impl From<sc_world::hit_values::Emission> for TextEvidence {
    fn from(value: sc_world::hit_values::Emission) -> Self {
        Self {
            text: value.text,
            position: value.position,
            velocity: value.velocity,
        }
    }
}
#[derive(Deserialize)]
struct Expected {
    health: f32,
    cause: Option<String>,
    impulse: [f32; 3],
    stun: f32,
    last: f64,
    phase: f32,
    random: u64,
    global_random: u64,
    health_random: u64,
    clips: u64,
    tool: u32,
    count: u32,
    sounds: Vec<SoundEvidence>,
    stats: Value,
    experience: Vec<ExperienceEvidence>,
    texts: Vec<TextEvidence>,
}
pub fn verify() -> Result<Value, String> {
    let mining = sc_world::miner::Profiles::load()?;
    let source: Source = serde_json::from_slice(sc_core::test_fixtures::include_json!(
        "combat24/reference.json"
    ))
    .map_err(|e| e.to_string())?;
    let combat_profiles = combat::Profiles::load()?;
    let bodies = sc_world::body_profile::load(sc_world::body_profile::reference_xml()?)?;
    let cow = bodies
        .get("Cow")
        .ok_or("Missing Cow body profile for combat fixture")?;
    let mut differences = Vec::new();
    let mut maximum = 0_f32;
    let mut frames = 0;
    let mut attempts = 0;
    let mut hits = 0;
    let mut kills = 0;
    let mut experience = 0;
    for t in &source.traces {
        let mut miner = Miner::new(42);
        let mut global = Random::new(100);
        let mut health_random = Random::new(77);
        let mut audio = material_audio::State::new(0, 11);
        let mut tool = t.case.tool;
        let mut count = u32::from(tool != 0);
        let mut phase = sc_world::miner::State::default();
        let mut target = Target {
            health: 1.,
            invulnerable: t.case.invulnerable,
            resilience: 35.,
            mass: cow.mass,
            impulse: Vec3::ZERO,
            stun: 0.,
            cause: None,
        };
        let mut xp = Vec::new();
        for f in &t.frames {
            phase.update(sc_world::protocol::DT, f.tick as u64, t.case.creative, 0.2);
            let mut sounds = Vec::new();
            let mut texts = Vec::new();
            if let Some(swing) = miner.hit_with(
                combat_profiles.data(),
                &Hit {
                    time: f.time,
                    item: tool,
                    power: t.case.power.unwrap_or(1.),
                    strength: t.case.strength.unwrap_or(1.),
                    target_velocity: Vec3::from_array(t.case.velocity),
                    player: !t.case.npc,
                    sufficient: mining.sufficient(
                        (tool & 1023) as u16,
                        t.case.level.unwrap_or(100.),
                        t.case.creative,
                        true,
                    ),
                },
            ) {
                if let Some(pitch) = swing.swoosh {
                    sounds.push(SoundEvidence {
                        name: combat_profiles.data().swoosh.clone(),
                        pitch,
                        at: f.time,
                    });
                }
                if swing.insufficient || (swing.hit && t.case.friendly_disabled) {
                    sounds.push(SoundEvidence {
                        name: "Audio/UI/Message".into(),
                        pitch: 0.,
                        at: f.time,
                    });
                }
                if !swing.insufficient && !swing.hit {
                    let p = sc_world::hit_values::Emission::new(
                        Vec3::new(0.5, 66., 0.25),
                        Vec3::NEG_Z,
                        "Miss".into(),
                        f.time,
                        &mut Random::new(123),
                    );
                    texts.push(TextEvidence::from(p));
                }
                if !swing.insufficient && swing.hit {
                    let verbs = vec!["killed".into()];
                    let result = combat::attack(
                        &mut global,
                        &mut target,
                        &Strike {
                            power: swing.power,
                            melee: true,
                            direction: Vec3::NEG_Z,
                            attacker: Some(Attacker {
                                mass: 75.,
                                name: "Player",
                                verbs: &verbs,
                            }),
                            friendly_disabled: t.case.friendly_disabled,
                        },
                    );
                    if result.killed && !t.case.npc {
                        miner.kills += 1;
                        for v in combat::experience(&mut health_random, 35.) {
                            xp.push(v.to_array());
                        }
                    }
                    if result.damage > 0. && !t.case.npc {
                        let p = sc_world::hit_values::Emission::new(
                            Vec3::new(0.5, 66., 0.25),
                            Vec3::NEG_Z,
                            format!("{:.0}", -result.damage),
                            f.time,
                            &mut Random::new(123),
                        );
                        texts.push(TextEvidence::from(p));
                    }
                    if let Some(pitch) = result.body_pitch {
                        let s = audio
                            .select_paths(
                                &combat_profiles.data().body_sounds,
                                1.,
                                pitch,
                                Vec3::new(0.5, 65., 0.5),
                                4.,
                                f.time,
                            )
                            .ok_or_else(|| {
                                format!(
                                    "Missing body strike audio for {} at tick {}",
                                    t.case.name, f.tick
                                )
                            })?;
                        sounds.push(SoundEvidence {
                            name: s.name,
                            pitch: s.pitch,
                            at: s.at,
                        });
                    }
                    if !t.case.creative && tool != 0 {
                        tool = sc_world::item_damage::damage(tool, 1);
                        if tool == 0 {
                            count -= 1;
                        }
                    }
                }
                phase.poke(false);
            }
            let e = &f.state;
            let error = (target.health - e.health)
                .abs()
                .max(
                    (target.impulse - Vec3::from_array(e.impulse))
                        .abs()
                        .max_element(),
                )
                .max((target.stun - e.stun).abs())
                .max((phase.phase - e.phase).abs());
            maximum = maximum.max(error);
            let stats = if t.case.npc {
                Value::Null
            } else {
                json!({"attempts":miner.attempts,"hits":miner.hits,"kills":miner.kills})
            };
            let sounds_same = sounds == e.sounds;
            let xp_same = xp
                .iter()
                .copied()
                .eq(e.experience.iter().map(|sample| sample.velocity));
            let text_same = texts == e.texts;
            if (error > 0.000004
                || target.cause != e.cause
                || miner.last != e.last
                || miner.random.state() != e.random
                || global.state() != e.global_random
                || health_random.state() != e.health_random
                || audio.clips.state() != e.clips
                || tool != e.tool
                || count != e.count
                || stats != e.stats
                || !sounds_same
                || !xp_same
                || !text_same)
                && differences.len() < 20
            {
                differences.push(format!("{} tick {} error {error} health {}/{}, random {}/{}, global {}/{}, clips {}/{}, sounds {}, xp {}, tool {}/{}",t.case.name,f.tick,target.health,e.health,miner.random.state(),e.random,global.state(),e.global_random,audio.clips.state(),e.clips,sounds_same,xp_same,tool,e.tool));
            }
            frames += 1;
        }
        attempts += miner.attempts;
        hits += miner.hits;
        kills += miner.kills;
        experience += xp.len();
    }
    let report = json!({"traces":source.traces.len(),"frames":frames,"attempts":attempts,"hits":hits,"kills":kills,"experience_pickables":experience,"maximum_error":maximum,"differences":differences});
    std::fs::write(
        sc_core::test_fixtures::workspace_path("validation/combat-source-report.json"),
        serde_json::to_string_pretty(&report).map_err(|error| error.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(report)
}
#[cfg(test)]
mod tests {
    #[test]
    fn reference_miner_hit_and_attack_body() {
        let r = super::verify().unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
