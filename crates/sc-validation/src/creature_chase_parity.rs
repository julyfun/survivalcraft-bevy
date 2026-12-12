//! Reference chase, animation, and NPC melee hit fixture validation.
use sc_world::{
    combat::{self, Attacker, Hit, Strike, Target},
    creature_behavior::Voice,
    creature_chase::{self as chase, Actions, Body, Context, State},
    creature_motion::Rotation,
    creature_path::DirectPath,
    locomotion::BodyId,
    material_audio,
    navigation::Pilot,
    quadruped,
};
use sc_core::noise::Random;
use bevy::math::Vec3;
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::Read;
#[derive(Deserialize)]
struct Source {
    traces: Vec<Trace>,
}
#[derive(Deserialize)]
struct Trace {
    case: Case,
    initial: Initial,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
struct Case {
    name: String,
    template: String,
    seed: u32,
    mode: u8,
    sky: f32,
    #[serde(default)]
    fixed: bool,
    #[serde(default)]
    limit: Option<f32>,
    #[serde(default)]
    persistent: bool,
}
#[derive(Deserialize)]
struct Initial {
    position: [f32; 3],
    size: [f32; 3],
    mass: f32,
    target_size: [f32; 3],
    target_mass: f32,
    target_resilience: f32,
}
#[derive(Deserialize)]
struct Frame {
    tick: u32,
    time: f64,
    attacked: bool,
    direct: bool,
    self_health: f32,
    target_position: [f32; 3],
    target_added: bool,
    target_eye: [f32; 3],
    path_stuck: bool,
    hit_before: bool,
    attack_order: bool,
    look: Option<[f32; 3]>,
    hit_after: bool,
    butt: f32,
    butt_phase: f32,
    state: Value,
}
fn body(id: BodyId, position: Vec3, size: Vec3, eye: Vec3, health: f32, added: bool) -> Body {
    let half = Vec3::new(size.x / 2., 0., size.z / 2.);
    Body {
        id,
        position,
        velocity: Vec3::ZERO,
        min: position - half,
        max: position + Vec3::new(half.x, size.y, half.z),
        eye,
        rotation: Rotation::default(),
        category: 2,
        player: matches!(id, BodyId::Player(_)),
        added,
        health,
        immersion: 0.,
        parent: None,
        standing: None,
        hash: 0,
    }
}
fn sound(sound: material_audio::Sound) -> Value {
    json!({"name":sound.name,"volume":sound.volume,"pitch":sound.pitch,"pan":sound.pan,"at":sound.at})
}
pub fn verify() -> Result<Value, String> {
    let combat_profiles = combat::Profiles::load()?;
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(
        &sc_core::test_fixtures::include_fixture_bytes!("chase24/reference.json.gz")[..],
    )
    .read_to_end(&mut raw)
    .map_err(|e| e.to_string())?;
    let source: Source = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let world = crate::pathfinding_parity::world();
    let mut differences = Vec::new();
    let mut maximum = 0.;
    let mut frames = 0;
    let mut moments = 0;
    let mut hits = 0;
    let mut deaths = 0;
    for t in &source.traces {
        let profile = &chase::profiles()[&t.case.template];
        let combat_profile = &combat_profiles.data().profiles[&t.case.template];
        let mut state = State::new(t.case.seed);
        let mut path = DirectPath::default();
        let mut pilot = Pilot::default();
        path.stop(&mut pilot, Vec3::from_array(t.initial.position));
        let mut model = quadruped::State::new(0, 0.);
        let mut miner = combat::Miner::new(77);
        let mut global = Random::new(100);
        let mut voice = Voice::new(t.case.seed + 4);
        let mut audio = material_audio::State::new(0, t.case.seed + 5);
        let mut health = Target {
            health: 1.,
            invulnerable: t.case.mode == 0,
            resilience: t.initial.target_resilience,
            mass: t.initial.target_mass,
            impulse: Vec3::ZERO,
            stun: 0.,
            cause: None,
        };
        for f in &t.frames {
            let position = Vec3::from_array(t.initial.position);
            let size = Vec3::from_array(t.initial.size);
            let own_eye = position + Vec3::Y * 0.95 * size.y + Vec3::NEG_Z * 0.45 * size.z;
            let me = body(
                BodyId::Creature(0),
                position,
                size,
                own_eye,
                f.self_health,
                true,
            );
            let target = body(
                BodyId::Player(1),
                Vec3::from_array(f.target_position),
                Vec3::from_array(t.initial.target_size),
                Vec3::from_array(f.target_eye),
                health.health,
                f.target_added,
            );
            if f.attacked {
                state.attacked(profile, &target);
            }
            if f.direct {
                state.attack(&target, 7., t.case.limit.unwrap_or(60.), t.case.persistent);
            }
            path.stuck = f.path_stuck;
            state.active = me.health > 0. && state.importance > 0.;
            let bodies = [me.clone(), target];
            let context = Context {
                me: &me,
                bodies: &bodies,
                time: f.time,
                dt: 1. / 30.,
                light: t.case.sky,
                mode: t.case.mode,
                fixed: t.case.fixed,
                hit_moment: model.hit,
                feed_available: false,
                reach: if t.case.mode == 0 { 7.5 } else { 5. },
            };
            let before = model.hit;
            let mut queued = Vec::new();
            let actions: Actions = state.update(
                profile,
                &context,
                &mut path,
                &mut pilot,
                &world,
                |_, _, direction| {
                    if let Some(swing) = miner.hit_with(
                        combat_profiles.data(),
                        &Hit {
                            time: f.time,
                            item: 0,
                            power: combat_profile.power,
                            strength: 1.,
                            target_velocity: Vec3::ZERO,
                            player: false,
                            sufficient: true,
                        },
                    ) {
                        let result = combat::attack(
                            &mut global,
                            &mut health,
                            &Strike {
                                power: swing.power,
                                melee: true,
                                direction,
                                attacker: Some(Attacker {
                                    mass: t.initial.mass,
                                    name: &combat_profile.name,
                                    verbs: &combat_profile.verbs,
                                }),
                                friendly_disabled: false,
                            },
                        );
                        hits += 1;
                        deaths += usize::from(result.killed);
                        if let Some(pitch) = result.body_pitch
                            && let Some(selected) = audio.select_paths(
                                &combat_profiles.data().body_sounds,
                                1.,
                                pitch,
                                Vec3::from_array(f.target_position),
                                4.,
                                f.time,
                            )
                        {
                            queued.push(sound(selected));
                        }
                    }
                    health.health
                },
            );
            for call in actions.voices {
                let selected = match call {
                    chase::Voice::Idle => voice.idle(
                        &sc_world::creature_behavior::data().profiles[&t.case.template],
                        false,
                        f.time,
                    ),
                    chase::Voice::Attack => voice.call(
                        &sc_world::creature_fear::data().profiles[&t.case.template].attack,
                        sc_world::creature_fear::data().profiles[&t.case.template].attack_minimum,
                        f.time,
                    ),
                };
                if let Some((directory, pitch, minimum)) = selected {
                    let paths = sc_world::creature_fear::data()
                        .directories
                        .get(directory)
                        .or_else(|| sc_world::creature_behavior::data().directories.get(directory))
                        .ok_or_else(|| format!("Missing chase voice directory {directory}"))?;
                    queued.push(sound(
                        audio
                            .select_paths(paths, 1., pitch, position, minimum, f.time)
                            .ok_or_else(|| format!("No chase voice selected in {directory}"))?,
                    ));
                }
            }
            model.update(
                &quadruped::data().profiles[&t.case.template],
                &quadruped::Context {
                    dt: 1. / 30.,
                    time: f.time,
                    speed: 0.,
                    walk_speed: 4.,
                    slip: None,
                    standing: true,
                    immersion: 0.,
                    feed: false,
                    attack: actions.attack,
                    health: f.self_health,
                    change: 0.,
                    despawn: None,
                    look: [0.; 2],
                },
                false,
                f.time,
            );
            let expected = json!({"hit_before":f.hit_before,"attack_order":f.attack_order,"look":f.look,"hit_after":f.hit_after,"butt":f.butt,"butt_phase":f.butt_phase});
            let actual = json!({"hit_before":before,"attack_order":actions.attack,"look":actions.look.map(|v|v.to_array()),"hit_after":model.hit,"butt":model.butt,"butt_phase":model.butt_phase});
            crate::creature_behavior_parity::compare(
                &actual,
                &expected,
                &format!("{} {} animation", t.case.name, f.tick),
                &mut maximum,
                &mut differences,
            );
            let p = &path.target;
            let actual = json!({"state":state.phase.name(),"active":state.active,"importance":state.importance,"target":state.target.is_some(),"range":state.range,"chase_time":state.remaining,"persistent":state.persistent,"suppression":state.suppression,"in_range":state.in_range_time,"unsuitable":state.unsuitable,"dt":state.dt,"next":state.next,"random":state.random.state(),"destination":p.point.map(|v|v.to_array()),"speed":p.speed,"path_range":p.range,"max_positions":path.max_positions,"random_movements":path.random_movements,"ignore":p.ignore_height,"ray":p.ray,"dont":p.dont.is_some(),"changed":path.changed,"path_next":path.next,"miner_random":miner.random.state(),"miner_last":miner.last,"global_random":global.state(),"target_health":health.health,"cause":health.cause,"impulse":health.impulse.to_array(),"stun":health.stun,"sound_random":voice.random.state(),"last_sound":voice.last,"clip_random":audio.clips.state(),"sounds":queued});
            crate::creature_behavior_parity::compare(
                &actual,
                &f.state,
                &format!("{} {}", t.case.name, f.tick),
                &mut maximum,
                &mut differences,
            );
            frames += 1;
            moments += usize::from(before);
        }
    }
    let report = json!({"traces":source.traces.len(),"frames":frames,"attack_hit_moments":moments,"miner_hits":hits,"player_deaths":deaths,"maximum_error":maximum,"differences":differences});
    std::fs::write(
        sc_core::test_fixtures::workspace_path("validation/chase-source-report.json"),
        serde_json::to_string_pretty(&report).map_err(|error| error.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(report)
}
#[cfg(test)]
mod tests {
    #[test]
    fn reference_chase_animation_and_npc_damage() {
        let r = super::verify().unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
