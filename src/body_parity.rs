//! Reference execution of original two-phase multi-body contacts and velocity exchange.
use crate::body_profile::BodyProfile;
#[cfg(test)]
use crate::{
    body_space::BodySpace, locomotion::Body, locomotion::BodyId, locomotion::Control,
    terrain::Chunk, terrain::Terrain,
};
use bevy::math::IVec3;
#[cfg(test)]
use bevy::math::{IVec2, Vec3};
use serde::Deserialize;
#[cfg(test)]
use serde::Serialize;
use std::collections::BTreeMap;
#[derive(Deserialize)]
#[cfg(test)]
struct Reference {
    format: String,
    version: String,
    assemblies: BTreeMap<String, String>,
    dt: f32,
    profiles: BTreeMap<String, Profile>,
    cases: Vec<Case>,
}
#[derive(Deserialize)]
pub(crate) struct Profile {
    body: BTreeMap<String, String>,
    locomotion: BTreeMap<String, String>,
}
pub(crate) fn profile(p: &Profile) -> Result<BodyProfile, String> {
    let b = |key: &str| {
        p.body
            .get(key)
            .ok_or_else(|| format!("Missing reference body {key}"))
    };
    let number = |v: &str| v.parse::<f32>().map_err(|e| e.to_string());
    let l = |key: &str| {
        p.locomotion
            .get(key)
            .ok_or_else(|| format!("Missing reference locomotion {key}"))
            .and_then(|v| number(v))
    };
    let vector = |key| {
        b(key)?
            .split(',')
            .map(number)
            .collect::<Result<Vec<_>, _>>()
    };
    Ok(BodyProfile {
        size: vector("BoxSize")?
            .try_into()
            .map_err(|_| "Wrong reference BoxSize dimensions")?,
        mass: number(b("Mass")?)?,
        rise: number(b("MaxSmoothRiseHeight")?)?,
        can_crouch: b("CanCrouch")?.eq_ignore_ascii_case("true"),
        can_embed_in_ice: p
            .body
            .get("CanEmbedInIce")
            .is_some_and(|v| v.eq_ignore_ascii_case("true")),
        walk: l("WalkSpeed")?,
        jump: l("JumpSpeed")?,
        ladder: l("LadderSpeed")?,
        acceleration: l("AccelerationFactor")?,
        air_walk: l("InAirWalkFactor")?,
        min_friction: l("MinFrictionFactor")?,
        air_drag: vector("AirDrag")?
            .try_into()
            .map_err(|_| "Wrong reference AirDrag dimensions")?,
        density: number(b("Density")?)?,
        water_drag: vector("WaterDrag")?
            .try_into()
            .map_err(|_| "Wrong reference WaterDrag dimensions")?,
    })
}
pub fn reference_profiles() -> Result<&'static BTreeMap<String, BodyProfile>, String> {
    static PROFILES: std::sync::OnceLock<Result<BTreeMap<String, BodyProfile>, String>> =
        std::sync::OnceLock::new();
    PROFILES
        .get_or_init(|| {
            #[derive(Deserialize)]
            struct Root {
                profiles: BTreeMap<String, Profile>,
            }
            let root: Root =
                serde_json::from_slice(include_bytes!("../tests/fixtures/bodies24/reference.json"))
                    .map_err(|error| format!("Invalid original base profiles: {error}"))?;
            root.profiles
                .into_iter()
                .map(|(name, source)| Ok((name, profile(&source)?)))
                .collect()
        })
        .as_ref()
        .map_err(Clone::clone)
}
#[derive(Deserialize)]
#[cfg(test)]
struct Case {
    name: String,
    ticks: usize,
    order: Vec<usize>,
    actors: Vec<Actor>,
    obstacles: Vec<[i32; 7]>,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Actor {
    template: String,
    position: [f32; 3],
    velocity: [f32; 3],
    walk: [f32; 2],
    idle: bool,
    toggles: Vec<usize>,
    airborne: bool,
    standing_body: i32,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Frame {
    tick: usize,
    bodies: Vec<State>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct State {
    position: [f32; 3],
    velocity: [f32; 3],
    standing: Option<u32>,
    standing_body: i32,
    standing_velocity: [f32; 3],
    contacts: usize,
    crouch: f32,
    target: f32,
    crushed: f32,
}
#[derive(Serialize)]
#[cfg(test)]
pub struct Report {
    pub name: String,
    frames: usize,
    states: usize,
    max_position_error: f32,
    max_velocity_error: f32,
    max_standing_velocity_error: f32,
    max_stance_error: f32,
    standing_mismatches: usize,
    standing_body_mismatches: usize,
    contact_mismatches: usize,
    pub contacts: usize,
    pub final_positions: Vec<[f32; 3]>,
}
#[cfg(test)]
impl Report {
    #[cfg(test)]
    pub fn matches(&self) -> bool {
        [
            self.max_position_error,
            self.max_velocity_error,
            self.max_standing_velocity_error,
            self.max_stance_error,
        ]
        .into_iter()
        .all(|e| e <= 0.00002)
            && self.standing_mismatches == 0
            && self.standing_body_mismatches == 0
            && self.contact_mismatches == 0
    }
}
#[cfg(test)]
pub fn verify() -> Result<Vec<Report>, String> {
    let r: Reference =
        serde_json::from_slice(include_bytes!("../tests/fixtures/bodies24/reference.json"))
            .map_err(|e| e.to_string())?;
    if r.format != "B24/1"
        || r.version != "2.4.40.8"
        || r.assemblies.get("Survivalcraft.exe").map(String::as_str)
            != Some("74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71")
    {
        return Err("Wrong body reference".into());
    }
    let profiles = r
        .profiles
        .iter()
        .map(|(name, p)| Ok((name.clone(), profile(p)?)))
        .collect::<Result<BTreeMap<_, _>, String>>()?;
    let mut reports = Vec::new();
    for c in r.cases {
        let mut world = Terrain::new(42, true);
        world.collidable.fill(false);
        world.collidable[3] = true;
        for x in -2..=3 {
            for z in -2..=2 {
                world.chunks.insert(IVec2::new(x, z), Chunk::empty());
            }
        }
        for x in -32..64 {
            for z in -32..48 {
                world.edit(IVec3::new(x, 64, z), 3);
            }
        }
        for [x0, y0, z0, x1, y1, z1, v] in c.obstacles {
            for x in x0..=x1 {
                for y in y0..=y1 {
                    for z in z0..=z1 {
                        world.edit(IVec3::new(x, y, z), v as u32);
                    }
                }
            }
        }
        let mut space = BodySpace::default();
        let mut bodies: Vec<_> = c
            .actors
            .iter()
            .enumerate()
            .map(|(i, a)| {
                space.update(BodyId::Player(i as u64), Vec3::from_array(a.position));
                Body {
                    position: a.position,
                    velocity: a.velocity,
                    standing: if a.airborne {
                        None
                    } else {
                        Some(if a.standing_body >= 0 { 0 } else { 3 })
                    },
                    standing_body: if a.standing_body >= 0 {
                        Some(BodyId::Player(a.standing_body as u64))
                    } else {
                        None
                    },
                    profile: profiles[&a.template],
                    ..Default::default()
                }
            })
            .collect();
        let mut contacts = vec![0usize; bodies.len()];
        let mut fluids = crate::fluids::Fluids::default();
        let mut report = Report {
            name: c.name,
            frames: c.frames.len(),
            states: c.frames.len() * bodies.len(),
            max_position_error: 0.,
            max_velocity_error: 0.,
            max_standing_velocity_error: 0.,
            max_stance_error: 0.,
            standing_mismatches: 0,
            standing_body_mismatches: 0,
            contact_mismatches: 0,
            contacts: 0,
            final_positions: Vec::new(),
        };
        if c.frames.len() != c.ticks {
            return Err("Incomplete body reference".into());
        }
        for frame in c.frames {
            let inputs: Vec<_> = c
                .actors
                .iter()
                .map(|a| Control {
                    axes: [a.walk[0], 0., -a.walk[1]],
                    toggle_crouch: a.toggles.contains(&frame.tick),
                    walk_order: !a.idle,
                    ..Default::default()
                })
                .collect();
            for (b, input) in bodies.iter_mut().zip(&inputs) {
                b.drive(&world, input, r.dt);
            }
            for &i in &c.order {
                let mut neighbors = space
                    .nearby(Vec3::from_array(bodies[i].position))
                    .into_iter()
                    .filter(|id| *id != BodyId::Player(i as u64))
                    .map(|id| {
                        let BodyId::Player(j) = id else {
                            unreachable!()
                        };
                        bodies[j as usize].neighbor(id)
                    })
                    .collect::<Vec<_>>();
                let outcome = bodies[i].integrate(
                    &world,
                    &inputs[i],
                    r.dt,
                    &mut neighbors,
                    &mut fluids,
                    frame.tick as f64 * r.dt as f64,
                );
                for n in neighbors {
                    let BodyId::Player(j) = n.id else {
                        unreachable!()
                    };
                    bodies[j as usize].velocity = n.velocity.to_array();
                }
                for other in outcome.contacts {
                    let BodyId::Player(j) = other else {
                        unreachable!()
                    };
                    contacts[i] += 1;
                    contacts[j as usize] += 1;
                }
                for position in outcome.positions {
                    space.update(BodyId::Player(i as u64), Vec3::from_array(position));
                }
            }
            for (i, (b, s)) in bodies.iter().zip(frame.bodies).enumerate() {
                for a in 0..3 {
                    report.max_position_error = report
                        .max_position_error
                        .max((b.position[a] - s.position[a]).abs());
                    report.max_velocity_error = report
                        .max_velocity_error
                        .max((b.velocity[a] - s.velocity[a]).abs());
                    report.max_standing_velocity_error = report
                        .max_standing_velocity_error
                        .max((b.standing_velocity[a] - s.standing_velocity[a]).abs());
                }
                report.max_stance_error = report
                    .max_stance_error
                    .max((b.crouch - s.crouch).abs())
                    .max((b.target_crouch - s.target).abs())
                    .max((b.crushed - s.crushed).abs());
                report.standing_mismatches += usize::from(b.standing != s.standing);
                report.standing_body_mismatches += usize::from(
                    b.standing_body
                        != if s.standing_body < 0 {
                            None
                        } else {
                            Some(BodyId::Player(s.standing_body as u64))
                        },
                );
                report.contact_mismatches += usize::from(contacts[i] != s.contacts);
            }
        }
        report.contacts = contacts.iter().sum();
        report.final_positions = bodies.iter().map(|b| b.position).collect();
        reports.push(report);
    }
    Ok(reports)
}
#[cfg(feature = "client")]
pub fn prepare_course(core: &mut crate::authority::Core) {
    crate::movement_parity::prepare_course(core);
    core.simulation.time_mut().elapsed = 0.;
    for x in -4..=20 {
        for z in -3..=12 {
            core.edit(IVec3::new(x, 64, z), 3);
            for y in 65..=69 {
                core.edit(IVec3::new(x, y, z), 0);
            }
        }
    }
    // Two players can push each other against the wall, without any pose-setting intent.
    for y in 65..=67 {
        for z in -2..=2 {
            core.edit(IVec3::new(-3, y, z), 3);
        }
    }
    for (id, model, position, home) in [
        (0, "Cow", [6.5, 65., 4.5], [4.5, 4.5]),
        (1, "Horse", [9.5, 65., 7.5], [4.5, 7.5]),
    ] {
        core.import_creature(crate::authority::Creature {
            constant_spawn: false,
            udder: None,
            navigation: None,
            model_state: None,
            loot: None,
            life: None,
            view: crate::protocol::CreatureView {
                pose: None,
                id,
                model: model.into(),
                health: 1.,
                position,
                yaw: 0.,
                phase: 0.,
                speed: 0.,
            },
            home,
            body: None,
        });
    }
    for x in [-2, 0, 2, 4, 6, 8, 10] {
        core.edit(IVec3::new(x, 64, -2), 73);
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_dynamic_body_frames_and_contacts() {
        let r = super::verify().unwrap();
        let bad: Vec<_> = r.iter().filter(|r| !r.matches()).collect();
        assert!(
            bad.is_empty(),
            "{}",
            serde_json::to_string_pretty(&bad).unwrap()
        );
        assert!(r.iter().all(|r| r.contacts > 0));
        let wall = r.iter().find(|r| r.name == "push_against_wall").unwrap();
        assert_eq!(wall.final_positions[0][0], 2.25);
        assert_eq!(wall.final_positions[1][0], 2.75);
    }
}
