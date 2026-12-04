#[cfg(test)]
use crate::on_fire::{self, Body, State, World};
use bevy::math::IVec3;
#[cfg(test)]
use bevy::math::Vec3;
#[cfg(test)]
use serde::{Deserialize, Serialize};
#[cfg(test)]
use std::collections::BTreeMap;
#[derive(Deserialize)]
#[cfg(test)]
struct Ref {
    cases: Vec<Case>,
    contacts: Vec<Contact>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Contact {
    value: u32,
    min: [f32; 3],
    max: [f32; 3],
    touches: bool,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Case {
    name: String,
    dt: f32,
    added: bool,
    initial_duration: f32,
    fluid: u16,
    factor: f32,
    cells: Vec<[i32; 4]>,
    actions: Vec<Action>,
    health: bool,
    invulnerable: bool,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Action {
    tick: usize,
    kind: String,
    point: Option<[i32; 3]>,
    value: Option<f32>,
    duration: Option<f32>,
    owner: Option<u64>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Frame {
    tick: usize,
    time: f64,
    duration: f32,
    touches: bool,
    count: i32,
    next: f64,
    random: u64,
    attacker: u64,
    particles: bool,
    particle_position: [f32; 3],
    radius: f32,
    sound_volume: f32,
    sounds: Vec<Sound>,
    health: Option<f32>,
    saved_duration: Option<f32>,
}
#[derive(Clone, Deserialize, Serialize, PartialEq, Debug)]
#[cfg(test)]
struct Sound {
    name: String,
    pitch: f32,
    volume: f32,
    time: f64,
}
#[derive(Default)]
#[cfg(test)]
struct Grid {
    values: BTreeMap<[i32; 3], u32>,
    time: f64,
    sounds: Vec<Sound>,
}
#[cfg(test)]
impl World for Grid {
    fn value(&self, p: IVec3) -> u32 {
        self.values.get(&p.to_array()).copied().unwrap_or(0)
    }
    fn listener(&self, p: Vec3) -> f32 {
        crate::explosions::length(Vec3::new(17., 73., -11.) - p)
    }
    fn sizzle(&mut self, p: Vec3) {
        let distance = self.listener(p);
        let volume = if distance > 4. {
            4. / (4. + 2. * (distance - 4.))
        } else {
            1.
        };
        if volume > 0.005 {
            self.sounds.push(Sound {
                name: "Audio/SizzleLong".into(),
                pitch: 0.,
                volume,
                time: self.time + f64::from((distance / 120.).min(3.)),
            });
        }
    }
}
#[derive(Default, Serialize)]
#[cfg(test)]
pub struct Report {
    pub cases: usize,
    pub frames: usize,
    pub contacts: usize,
    pub differences: Vec<String>,
}
#[cfg(test)]
pub fn verify() -> Result<Report, String> {
    use std::io::Read;
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        include_bytes!("../tests/fixtures/onfire24/reference.json.gz").as_slice(),
    )
    .read_to_string(&mut raw)
    .map_err(|e| e.to_string())?;
    let r: Ref = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let mut report = Report::default();
    for c in r.contacts {
        report.contacts += 1;
        let v = on_fire::touches(Vec3::from_array(c.min), Vec3::from_array(c.max), |p| {
            if p == IVec3::new(0, 65, 0) {
                c.value
            } else {
                0
            }
        });
        if v != c.touches && report.differences.len() < 10 {
            report
                .differences
                .push(format!("contact {}", report.contacts));
        }
    }
    for c in r.cases {
        report.cases += 1;
        let mut s = State::load_duration(42, c.initial_duration);
        let mut world = Grid::default();
        for [x, y, z, v] in c.cells {
            world.values.insert([x, y, z], v as u32);
        }
        let mut time = 0.;
        let mut crouch = 0.;
        let mut health = 1.;
        let mut saved = None;
        for f in c.frames {
            time += f64::from(c.dt);
            for a in c.actions.iter().filter(|a| a.tick == f.tick) {
                match a.kind.as_str() {
                    "cell" => {
                        world
                            .values
                            .insert(a.point.unwrap(), a.value.unwrap() as u32);
                    }
                    "set" => s.set(a.owner, a.duration.unwrap()),
                    "extinguish" => s.extinguish(),
                    "crouch" => crouch = a.value.unwrap(),
                    "equal_check" => time = s.next,
                    "reload" => {
                        saved = Some(s.duration);
                        s = State::load_duration(42, s.duration);
                    }
                    _ => unreachable!(),
                }
            }
            let size_y = if crouch >= 0.8 { 0.5 * 1.77 } else { 1.77 };
            let body = Body {
                min: Vec3::new(0.25, 65., 0.25),
                max: Vec3::new(0.75, 65. + size_y, 0.75),
                feet: Vec3::new(0.5, 65., 0.5),
                immersion: c.factor,
                water: c.fluid == 18,
                magma: c.fluid == 92,
                added: c.added,
            };
            world.time = time;
            s.update(&mut world, body, time, time, c.dt);
            if c.health {
                health = s.injure(
                    health,
                    body,
                    on_fire::Health {
                        fire_resilience: 100.,
                        level_resilience: 1.,
                        invulnerable: c.invulnerable,
                    },
                    time,
                    c.dt,
                );
            }
            report.frames += 1;
            let checks = [
                ("clock", time == f.time),
                ("duration", s.duration == f.duration),
                ("touch", s.touches == f.touches),
                ("count", s.count == f.count),
                ("next", s.next == f.next),
                ("RNG", s.random.state() == f.random),
                ("attacker", s.attacker.unwrap_or(0) == f.attacker),
                ("particles", s.particles == f.particles),
                ("position", s.particle_position == f.particle_position),
                ("radius", s.radius == f.radius),
                ("volume", s.sound_volume == f.sound_volume),
                ("sounds", world.sounds == f.sounds),
                ("health", !c.health || Some(health) == f.health),
                ("save/load", saved == f.saved_duration),
            ];
            for (name, ok) in checks {
                if !ok && report.differences.len() < 14 {
                    report
                        .differences
                        .push(format!("{} frame {} {}", c.name, f.tick, name));
                }
            }
        }
    }
    Ok(report)
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_body_match_modes_rng_and_attacker() {
        let r = super::verify_matches().unwrap();
        std::fs::write(
            "validation/onfire24-matches-report.json",
            serde_json::to_vec_pretty(&r).unwrap(),
        )
        .unwrap();
        assert!(r.differences.is_empty(), "{:?}", r.differences);
    }
    #[test]
    fn original_on_fire_contacts_cadence_extinguish_health_and_load() {
        let r = super::verify().unwrap();
        std::fs::write(
            "validation/onfire24-reference-report.json",
            serde_json::to_vec_pretty(&r).unwrap(),
        )
        .unwrap();
        assert!(r.differences.is_empty(), "{:?}", r.differences);
    }
}
#[derive(Default, Serialize)]
#[cfg(test)]
pub struct MatchReport {
    pub cases: usize,
    pub calls: usize,
    pub differences: Vec<String>,
}
pub fn prepare_course(core: &mut crate::authority::Core) -> Result<(), String> {
    crate::fire_parity::prepare_course(core)?;
    for x in -1..=1 {
        core.edit(IVec3::new(x, 65, 1), 0);
    }
    core.simulation.clear_tables();
    core.import_creature(crate::authority::Creature {
        constant_spawn: false,
        udder: None,
        navigation: None,
        model_state: None,
        loot: None,
        life: None,
        view: crate::protocol::CreatureView {
            pose: None,
            id: 900,
            model: "Cow".into(),
            position: [0.5, 65., 1.],
            yaw: 0.,
            phase: 0.,
            speed: 0.,
            health: 1.,
        },
        body: None,
        home: [0.5, 1.],
    });
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |a| {
            a.view.pitch = -0.15;
        })?;
    }
    core.save()
}
#[cfg(test)]
pub fn verify_matches() -> Result<MatchReport, String> {
    #[derive(Deserialize)]
    struct Reference {
        cases: Vec<Case>,
    }
    #[derive(Deserialize)]
    struct Case {
        mode: String,
        has_component: bool,
        challenging: bool,
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Frame {
        accepted: bool,
        duration: f32,
        attacker: bool,
        random: u64,
        pitch: Option<f32>,
        sound_count: usize,
    }
    let r: Reference =
        serde_json::from_str(include_str!("../tests/fixtures/onfire24/matches.json"))
            .map_err(|e| e.to_string())?;
    let mut report = MatchReport::default();
    for c in r.cases {
        report.cases += 1;
        let mut rng = crate::noise::Random::new(42);
        let mut state = State::new(0);
        let mut count = 0;
        for f in c.frames {
            let pitch = if c.has_component {
                count += 1;
                Some(on_fire::use_match(
                    &mut rng,
                    &mut state,
                    Some(1),
                    c.challenging,
                ))
            } else {
                None
            };
            report.calls += 1;
            if (f.accepted != c.has_component
                || state.duration != f.duration
                || state.attacker.is_some() != f.attacker
                || rng.state() != f.random
                || pitch != f.pitch
                || count != f.sound_count)
                && report.differences.len() < 10
            {
                report
                    .differences
                    .push(format!("{} call {}", c.mode, count));
            }
        }
    }
    Ok(report)
}
